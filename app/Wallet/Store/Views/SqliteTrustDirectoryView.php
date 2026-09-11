<?php

namespace App\Wallet\Store\Views;

use App\Wallet\Cert\MembershipCert;
use App\Wallet\Cert\WalletBindingCert;
use App\Wallet\Ledger\Validation\TrustDirectoryView;
use App\Wallet\Store\Models\MembershipRecord;
use App\Wallet\Store\Models\WalletBindingRecord;

/**
 * TrustDirectory dari tabel — implementasi yang di F1b sengaja ditunda ke F3
 * ("di F1b yang ada baru double in-memory di tests/").
 *
 * Setiap query memakai `effective_sequence <= $atSequence` dan mengambil baris
 * TERBARU yang memenuhi. Itu bukan detail: yang ditanyakan validator adalah
 * status pada sequence transaksi, dan menjawabnya dengan status hari ini
 * membuat node menolak block yang dulu ia terima sendiri begitu seorang member
 * keluar dari pool.
 */
final class SqliteTrustDirectoryView implements TrustDirectoryView
{
    public function membershipFor(string $memberId, int $atSequence): ?MembershipCert
    {
        $row = MembershipRecord::query()
            ->where('member_id', $memberId)
            ->where('effective_sequence', '<=', $atSequence)
            ->orderByDesc('effective_sequence')
            ->orderByDesc('id')
            ->first();

        if ($row === null) {
            return null;
        }

        return new MembershipCert(
            memberId: $row->member_id,
            poolId: $row->pool_id,
            memberIdentityPubkey: $row->member_identity_pubkey,
            memberProfileHash: $row->member_profile_hash,
            endorsementRefs: array_values($row->endorsement_refs ?? []),
            validFrom: $row->valid_from,
            status: $row->status,
            issuerId: $row->issuer_id,
        );
    }

    /**
     * Status keanggotaan TERBARU yang diketahui node ini — pertanyaan yang
     * berbeda dari `membershipFor($id, $atSequence)`.
     *
     * Keduanya dibutuhkan dan mudah tertukar. **Memvalidasi block lama** harus
     * memakai status pada sequence block itu (invariant #4: commit historis
     * tidak menjadi invalid). **Memutuskan boleh-tidaknya bertransaksi
     * SEKARANG** harus memakai status terbaru — kalau ia dinilai pada sequence
     * head, suspension yang berlaku mulai sequence berikutnya tidak menahan
     * apa pun sampai kebetulan ada block baru terbit, dan di pool yang sedang
     * sepi itu bisa berarti tak pernah.
     *
     * Ketahuan di harness F3: suspension menyebar ke seluruh peer dengan benar,
     * dan tak satu pun peer berhenti melayani.
     */
    public function membershipNow(string $memberId): ?MembershipCert
    {
        return $this->membershipFor($memberId, PHP_INT_MAX);
    }

    public function bindingFor(string $bindingRef, int $atSequence): ?WalletBindingCert
    {
        $row = WalletBindingRecord::query()
            ->whereKey($bindingRef)
            ->where('effective_sequence', '<=', $atSequence)
            ->first();

        return $row === null ? null : $this->hydrate($row);
    }

    public function bindingForAccount(string $accountId, int $atSequence): ?WalletBindingCert
    {
        $row = WalletBindingRecord::query()
            ->where('account_id', $accountId)
            ->where('effective_sequence', '<=', $atSequence)
            ->where('status', WalletBindingCert::STATUS_ACTIVE)
            ->orderByDesc('key_version')
            ->first();

        return $row === null ? null : $this->hydrate($row);
    }

    private function hydrate(WalletBindingRecord $row): WalletBindingCert
    {
        $payload = $row->payload;

        return new WalletBindingCert(
            bindingId: $payload['binding_id'],
            poolId: $payload['pool_id'],
            memberId: $payload['member_id'],
            accountId: $payload['account_id'],
            walletMasterPubkey: $payload['wallet_master_pubkey'],
            activeSpendPubkey: $payload['active_spend_pubkey'],
            transportEndpointIds: array_values($payload['transport_endpoint_ids'] ?? []),
            walletLabel: $payload['wallet_label'],
            keyVersion: $payload['key_version'],
            recoveryPolicyRef: $payload['recovery_policy_ref'],
            status: $payload['status'],
            schemaVersion: $payload['schema_version'],
        );
    }
}
