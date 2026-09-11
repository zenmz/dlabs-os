<?php

namespace DLabs\DWalletIssuerKit\Issuance;

use App\Wallet\Holder\HolderFreezeRequest;
use App\Wallet\Holder\HolderNoticeDispatcher;
use App\Wallet\Holder\RecoveryPolicy;
use App\Wallet\Ledger\Action;
use App\Wallet\Ledger\LedgerTransaction;
use App\Wallet\Ledger\PoolBlock;
use App\Wallet\Ledger\State\AccountStatus;
use App\Wallet\Store\Models\DirectoryEventRecord;
use App\Wallet\Store\Models\FreezeRequestRecord;
use App\Wallet\Store\Models\NoticeChannelRecord;
use App\Wallet\Store\Models\WalletAccountRecord;
use App\Wallet\Store\Models\WalletBindingRecord;
use DLabs\DWalletIssuerKit\Store\Models\IssuedBlock;
use DLabs\DWalletIssuerKit\Store\Models\IssuedTransaction;
use Illuminate\Support\Facades\DB;
use RuntimeException;

/**
 * Freeze self-service (32-wallet-mechanism.md §Self-service freeze) — "membekukan
 * kartu", bukan menyerahkan kendali seperti recovery penuh.
 *
 * Penjaga yang paling mudah luput dan paling menentukan: **freeze sepihak
 * guardian ditolak kalau account tak punya `HolderNoticeChannel` terdaftar.**
 * Kanal notice opt-in di v1, jadi tanpa syarat ini kewajiban "beri tahu holder"
 * bersandar pada objek yang boleh tak eksis — artinya seseorang bisa membekukan
 * wallet orang lain tanpa satu pun jalur untuk memberitahunya.
 */
final class FreezeService
{
    public function __construct(
        private readonly string $issuerId = 'issuer_a',
        #[\SensitiveParameter] private readonly string $issuerSeedHex = '',
        private readonly string $assetSpecId = 'assetspec_gold_995_v1',
        private readonly string $policyBundleHash = '',
        private readonly ?HolderNoticeDispatcher $notices = null,
    ) {}

    public function apply(HolderFreezeRequest $request, string $authorizingSignature, ?RecoveryPolicy $policy, int $now): void
    {
        $noticeRegistered = NoticeChannelRecord::query()->where('account_id', $request->accountId)->exists();

        if (! $request->guardianPathAllowed($noticeRegistered)) {
            throw new RuntimeException(
                'Freeze via guardian ditolak: account tidak punya HolderNoticeChannel terdaftar, '
                .'jadi holder tak punya jalur untuk diberi tahu. Jalur yang tersisa: recovery_key holder.'
            );
        }

        if ($request->initiatedBy === HolderFreezeRequest::BY_GUARDIAN) {
            if ($policy === null || ! $policy->guardianRegistered((string) $request->guardianMemberId)) {
                throw new RuntimeException("Guardian {$request->guardianMemberId} tidak terdaftar di RecoveryPolicy account ini.");
            }

            $ackPubkey = $policy->guardianAckPubkey((string) $request->guardianMemberId);

            if ($ackPubkey === null || ! $request->signatureValidFor($authorizingSignature, $ackPubkey)) {
                throw new RuntimeException('Signature guardian tidak valid atas permintaan freeze ini.');
            }
        }

        DB::transaction(function () use ($request, $authorizingSignature, $now) {
            FreezeRequestRecord::query()->updateOrCreate(
                ['request_id' => $request->requestId],
                [
                    'account_id' => $request->accountId,
                    'initiated_by' => $request->initiatedBy,
                    'guardian_member_id' => $request->guardianMemberId,
                    'status' => FreezeRequestRecord::STATUS_APPLIED,
                    'reason' => $request->reason,
                    'payload' => $request->payload(),
                    'authorizing_signature' => $authorizingSignature,
                    'requested_at' => $request->requestedAt,
                ],
            );

            // Freeze WAJIB masuk ledger, bukan cuma tabel + directory event.
            // Tanpa ini, node yang membangun ulang state dari block tidak
            // pernah melihat akun ini beku: dua sumber kebenaran untuk satu
            // status, dan yang satu diam. `Action::AccountFreeze` sudah ada dan
            // sudah ditangani LedgerFold sejak F1a — yang hilang cuma
            // pemakaiannya.
            $this->appendStatusTransaction($request->accountId, Action::AccountFreeze, $request->requestId, $now);

            WalletAccountRecord::query()->whereKey($request->accountId)->update(['status' => AccountStatus::Frozen->value]);
            WalletBindingRecord::query()
                ->where('account_id', $request->accountId)
                ->where('status', 'active')
                ->update(['status' => 'frozen']);

            DirectoryEventRecord::query()->create([
                'event_type' => DirectoryEventRecord::TYPE_FREEZE_APPLIED,
                'account_id' => $request->accountId,
                'subject_ref' => $request->requestId,
                // Ter-atribusi: siapa yang membekukan tercatat. Tidak
                // menghilangkan griefing guardian, tapi membuatnya terlihat.
                'payload' => $request->payload(),
                'signature' => $authorizingSignature,
                'recorded_at' => $now,
            ]);
        });

        // Notice sesudah commit. Peristiwa ini ada di NOTIFIABLE_EVENTS justru
        // untuk jalur guardian: yang dibekukan adalah wallet orang lain, dan
        // syarat "punya kanal notice terdaftar" di atas kehilangan artinya
        // kalau kanalnya tak pernah dipakai.
        $this->notices?->notify(
            $request->accountId,
            'freeze_request_processed',
            ['request_id' => $request->requestId, 'state' => 'applied', 'initiated_by' => $request->initiatedBy],
            $now,
        );
    }

    /**
     * Satu block berisi satu transaksi perubahan status.
     *
     * `account_seq` diambil dari state cache lalu dinaikkan — bukan dihitung
     * ulang dari ledger — karena pemanggilnya sudah berada di dalam transaksi DB
     * yang sama, jadi keduanya commit atau tidak sama sekali.
     */
    private function appendStatusTransaction(string $accountId, Action $action, string $requestId, int $now): void
    {
        $account = WalletAccountRecord::query()->findOrFail($accountId);
        $binding = WalletBindingRecord::query()
            ->where('account_id', $accountId)
            ->orderByDesc('key_version')
            ->firstOrFail();

        $prev = IssuedBlock::query()
            ->where('issuer_id', $this->issuerId)
            ->orderByDesc('sequence')
            ->first();

        $sequence = $prev === null ? 0 : $prev->sequence + 1;

        $tx = new LedgerTransaction(
            // Otorisasinya `HolderFreezeRequest` (tanda tangan spend/recovery
            // key holder, atau ack guardian), bukan `TransactionIntent`.
            intentRef: 'freeze:'.$requestId.':'.$action->value,
            action: $action,
            subjectAccountId: $accountId,
            subjectMemberId: $account->member_id,
            subjectBindingRef: $binding->binding_id,
            accountSeq: $account->account_seq + 1,
            debits: [],
            credits: [],
            policyBundleHash: $this->policyBundleHash,
            acceptedAt: $now,
            issuerSequence: $sequence,
        );

        $block = PoolBlock::of(
            issuerId: $this->issuerId,
            assetSpecId: $this->assetSpecId,
            ledgerEpoch: 1,
            sequence: $sequence,
            prevBlockHash: $prev?->block_hash,
            createdAt: $now,
            trustDirectoryCheckpointRef: 'tdcheckpoint_'.$sequence,
            policyBundleHash: $this->policyBundleHash,
            transactions: [$tx],
        );

        IssuedBlock::query()->create([
            'block_hash' => $block->blockHash(),
            'issuer_id' => $block->issuerId,
            'ledger_epoch' => $block->ledgerEpoch,
            'sequence' => $block->sequence,
            'prev_block_hash' => $block->prevBlockHash,
            'header' => $block->payload(),
            'issuer_signature' => $this->issuerSeedHex === '' ? '' : $block->signWith($this->issuerSeedHex),
            'created_at' => $now,
        ]);

        IssuedTransaction::query()->create([
            'tx_id' => $tx->txId(),
            'block_hash' => $block->blockHash(),
            'intent_ref' => $tx->intentRef,
            'action' => $tx->action->value,
            'subject_account_id' => $tx->subjectAccountId,
            'account_seq' => $tx->accountSeq,
            'position' => 0,
            'payload' => $tx->payload(),
        ]);

        $account->update(['account_seq' => $tx->accountSeq]);

    }

    /**
     * Unfreeze cuma butuh signature `spend_key`/`master_key` holder — tanpa
     * cooling-off seperti recovery penuh, karena tak ada kendali yang berpindah.
     *
     * **Batas yang diakui:** unfreeze lewat `spend_key` tidak menambah proteksi
     * kalau `spend_key` itu sendiri yang dikompromikan — penyerang yang
     * memegangnya bisa juga meng-unfreeze. Mitigasinya jalur `recovery_key`,
     * dan itu baru berguna kalau holder *sadar* device-nya dicurigai.
     */
    public function lift(string $requestId, int $now): void
    {
        DB::transaction(function () use ($requestId, $now) {
            $record = FreezeRequestRecord::query()->findOrFail($requestId);
            $record->update(['status' => FreezeRequestRecord::STATUS_LIFTED]);

            $this->appendStatusTransaction($record->account_id, Action::AccountUnfreeze, $requestId, $now);

            WalletAccountRecord::query()->whereKey($record->account_id)->update(['status' => AccountStatus::Active->value]);
            WalletBindingRecord::query()
                ->where('account_id', $record->account_id)
                ->where('status', 'frozen')
                ->update(['status' => 'active']);

            DirectoryEventRecord::query()->create([
                'event_type' => DirectoryEventRecord::TYPE_FREEZE_LIFTED,
                'account_id' => $record->account_id,
                'subject_ref' => $requestId,
                'payload' => ['lifted_at' => $now],
                'signature' => null,
                'recorded_at' => $now,
            ]);
        });

        $lifted = FreezeRequestRecord::query()->findOrFail($requestId);

        $this->notices?->notify(
            $lifted->account_id,
            'freeze_request_processed',
            ['request_id' => $requestId, 'state' => 'lifted'],
            $now,
        );
    }
}
