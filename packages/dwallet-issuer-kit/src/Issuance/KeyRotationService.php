<?php

namespace DLabs\DWalletIssuerKit\Issuance;

use App\Support\Canonical;
use App\Wallet\Cert\WalletBindingCert;
use App\Wallet\Holder\HolderNoticeDispatcher;
use App\Wallet\Store\Models\DirectoryEventRecord;
use App\Wallet\Store\Models\WalletBindingRecord;
use Illuminate\Support\Facades\DB;
use RuntimeException;
use SensitiveParameter;

/**
 * Rotasi spend key — jalur yang sama dipakai rotasi biasa **dan** restore di
 * device baru (12-wallet-creation.md §Backup dan restore langkah 3–6).
 *
 * Satu jalur untuk dua kebutuhan dengan sengaja: jalur kedua yang boleh berbeda
 * akan punya perilaku kegagalan sendiri, dan bug-nya muncul cuma di salah
 * satunya — biasanya yang jarang dijalankan, yaitu restore, yaitu justru saat
 * holder sedang dalam keadaan paling buruk.
 *
 * Yang **tidak** berubah: `account_id`, `wallet_master_pubkey`, dan saldo.
 * Rotasi mengganti kunci yang dipakai sehari-hari, bukan identitas account —
 * kalau `account_id` ikut berganti, itu account lain dan saldonya tertinggal di
 * account lama.
 */
final class KeyRotationService
{
    public function __construct(
        private readonly string $issuerId,
        #[SensitiveParameter] private readonly string $issuerSeedHex,
        private readonly ?HolderNoticeDispatcher $notices = null,
    ) {}

    /**
     * @param  string  $authorizingSignature  signature MASTER key atas binding baru —
     *                                        bukan spend key lama, yang justru mungkin
     *                                        sudah di tangan orang lain bersama device
     *                                        yang hilang.
     */
    public function rotate(string $accountId, string $newSpendPubkey, string $authorizingSignature, int $now): WalletBindingCert
    {
        $rotated = DB::transaction(function () use ($accountId, $newSpendPubkey, $authorizingSignature, $now) {
            $current = WalletBindingRecord::query()
                ->where('account_id', $accountId)
                ->where('status', WalletBindingCert::STATUS_ACTIVE)
                ->first();

            if ($current === null) {
                throw new RuntimeException("Tak ada binding aktif untuk account {$accountId}.");
            }

            if ($newSpendPubkey === $current->active_spend_pubkey) {
                throw new RuntimeException('Spend key baru sama dengan yang lama — rotasi yang tak mengganti apa pun.');
            }

            $rotated = new WalletBindingCert(
                bindingId: 'binding_'.substr(Canonical::sha256Hex($accountId.':'.($current->key_version + 1)), 0, 24),
                poolId: $current->pool_id,
                memberId: $current->member_id,
                accountId: $accountId,
                walletMasterPubkey: $current->wallet_master_pubkey,
                activeSpendPubkey: $newSpendPubkey,
                transportEndpointIds: $current->payload['transport_endpoint_ids'] ?? [],
                walletLabel: $current->payload['wallet_label'] ?? '',
                keyVersion: $current->key_version + 1,
                recoveryPolicyRef: $current->recovery_policy_ref,
                status: WalletBindingCert::STATUS_ACTIVE,
            );

            // Retire dan terbit dalam satu transaksi: kalau terpisah, ada jendela
            // di mana account punya dua binding aktif (dua spend key sah
            // bersamaan) atau nol binding aktif (wallet mati) — keduanya tak
            // menimbulkan error, cuma perilaku yang salah.
            $current->update(['status' => WalletBindingCert::STATUS_RETIRED]);

            WalletBindingRecord::query()->create([
                'binding_id' => $rotated->bindingId,
                'account_id' => $rotated->accountId,
                'member_id' => $rotated->memberId,
                'pool_id' => $rotated->poolId,
                'wallet_master_pubkey' => $rotated->walletMasterPubkey,
                'active_spend_pubkey' => $rotated->activeSpendPubkey,
                'key_version' => $rotated->keyVersion,
                'recovery_policy_ref' => $rotated->recoveryPolicyRef,
                'status' => $rotated->status,
                'payload' => $rotated->payload(),
                'issuer_signature' => $rotated->signWith($this->issuerSeedHex),
            ]);

            DirectoryEventRecord::query()->create([
                'event_type' => DirectoryEventRecord::TYPE_BINDING_RETIRED,
                'account_id' => $accountId,
                'subject_ref' => $current->binding_id,
                'payload' => ['retired_spend_pubkey' => $current->active_spend_pubkey],
                'signature' => null,
                'recorded_at' => $now,
            ]);

            // `key_rotated` WAJIB memicu notice ke holder: ini operasi paling
            // kuat yang ada (mengganti kendali spend key). Tanpa jejak ini,
            // device-takeover lewat recovery package yang dicuri berjalan senyap
            // ke holder korban.
            DirectoryEventRecord::query()->create([
                'event_type' => DirectoryEventRecord::TYPE_KEY_ROTATED,
                'account_id' => $accountId,
                'subject_ref' => $rotated->bindingId,
                'payload' => $rotated->payload() + ['authorizing_signature' => $authorizingSignature],
                'signature' => $rotated->signWith($this->issuerSeedHex),
                'recorded_at' => $now,
            ]);

            return $rotated;
        });

        // Notice dikirim SESUDAH transaksi commit, bukan di dalamnya: memberi
        // tahu holder tentang rotasi yang kemudian ter-rollback adalah cara
        // paling efektif membuatnya panik atas sesuatu yang tak terjadi. Dan
        // sebaliknya — kegagalan kirim tidak boleh membatalkan rotasi yang sudah
        // sah (lihat HolderNoticeDispatcher).
        $this->notices?->notify(
            $accountId,
            'key_rotated',
            ['binding_id' => $rotated->bindingId, 'key_version' => $rotated->keyVersion],
            $now,
        );

        return $rotated;
    }
}
