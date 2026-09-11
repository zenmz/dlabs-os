<?php

namespace DLabs\DWalletIssuerKit\Issuance;

use App\Support\Canonical;
use App\Wallet\AccountId;
use App\Wallet\Cert\WalletBindingCert;
use App\Wallet\Holder\RecoveryPolicy;
use App\Wallet\Holder\WalletActivationReceipt;
use App\Wallet\Holder\WalletRegistrationRequest;
use App\Wallet\Ledger\Action;
use App\Wallet\Ledger\LedgerTransaction;
use App\Wallet\Ledger\PoolBlock;
use App\Wallet\Ledger\Validation\TrustDirectoryView;
use App\Wallet\Store\Models\DirectoryEventRecord;
use App\Wallet\Store\Models\RecoveryPolicyRecord;
use App\Wallet\Store\Models\WalletAccountRecord;
use App\Wallet\Store\Models\WalletBindingRecord;
use DLabs\DWalletIssuerKit\Store\Models\IssuedBlock;
use DLabs\DWalletIssuerKit\Store\Models\IssuedTransaction;
use DLabs\DWalletIssuerKit\Store\Models\RegistrationJournalEntry;
use Illuminate\Support\Facades\DB;
use SensitiveParameter;

/**
 * Penerbitan wallet: validasi issuer (12-wallet-creation.md §6) lalu binding +
 * `account_open` **atomic** (§7).
 *
 * Dua sifat yang menentukan seluruh bentuk kelas ini, dan keduanya soal apa yang
 * terjadi saat proses mati di tengah — bukan saat semuanya lancar:
 *
 * 1. **Jurnal write-ahead lebih dulu, di transaksi TERPISAH yang commit sendiri.**
 *    Kalau jurnal ikut di dalam transaksi penerbitan, ia ikut ter-rollback saat
 *    crash — dan retry sesudahnya tak menemukan jejak apa pun lalu membuat
 *    account KEDUA atas master key yang sama. Account kedua itu keadaan yang tak
 *    punya jalan pulang: `account_id` diturunkan dari master pubkey, jadi
 *    keduanya sah-sah saja menurut kriptografinya.
 * 2. **Binding, `account_open`, block, dan directory event dalam SATU transaksi.**
 *    Binding tanpa `account_open` berarti wallet yang terdaftar tapi tak punya
 *    account; `account_open` tanpa binding berarti account yang tak dimiliki
 *    siapa pun. Keduanya tak menimbulkan error di mana pun — mereka cuma ada,
 *    diam, sampai seseorang mencoba bertransaksi.
 */
final class WalletIssuanceService
{
    public function __construct(
        private readonly TrustDirectoryView $directory,
        private readonly string $issuerId,
        #[SensitiveParameter] private readonly string $issuerSeedHex,
        private readonly string $assetSpecId = 'assetspec_gold_995_v1',
        private readonly string $policyBundleHash = '',
        private readonly int $minimumEndorsements = 2,
    ) {}

    /**
     * @param  list<string>  $endorsementRefs
     *
     * @throws IssuanceRejected
     */
    public function register(
        WalletRegistrationRequest $request,
        string $masterSignature,
        string $memberSignature,
        RecoveryPolicy $recoveryPolicy,
        string $recoveryPolicyMemberSignature,
        array $endorsementRefs,
        int $now,
    ): WalletActivationReceipt {
        $existing = RegistrationJournalEntry::query()->find($request->requestId);

        // Retry dengan `request_id` sama mengembalikan RECEIPT LAMA, bukan
        // account kedua. Ini jalur pertama yang diperiksa — sebelum validasi apa
        // pun — karena permintaan yang sudah selesai tidak perlu divalidasi
        // ulang, dan memvalidasinya ulang justru bisa menolaknya sekarang
        // (mis. spend key-nya kini "sudah dipakai" — oleh dirinya sendiri).
        if ($existing !== null && $existing->isPublished()) {
            return $this->receiptFromJournal($existing);
        }

        $this->validate($request, $masterSignature, $memberSignature, $recoveryPolicy, $endorsementRefs);

        if ($existing === null) {
            RegistrationJournalEntry::query()->create([
                'request_id' => $request->requestId,
                'account_id' => $request->accountId,
                'member_id' => $request->memberId,
                'status' => RegistrationJournalEntry::STATUS_PENDING,
                'unsigned_payload' => [
                    'request' => $request->payload(),
                    'master_signature' => $masterSignature,
                    'member_signature' => $memberSignature,
                    'recovery_policy' => $recoveryPolicy->payload(),
                ],
            ]);
        }

        CrashPoint::reachIfArmed(CrashPoint::AFTER_JOURNAL);

        return DB::transaction(function () use ($request, $recoveryPolicy, $recoveryPolicyMemberSignature, $now) {
            $binding = $this->issueBinding($request, $now);

            CrashPoint::reachIfArmed(CrashPoint::AFTER_BINDING);

            $accountOpen = $this->appendAccountOpen($request, $binding, $now);

            CrashPoint::reachIfArmed(CrashPoint::AFTER_ACCOUNT_OPEN);

            RecoveryPolicyRecord::query()->create([
                'policy_id' => $recoveryPolicy->policyId,
                'account_id' => $recoveryPolicy->accountId,
                'version' => $recoveryPolicy->version,
                'recovery_key_enrolled' => $recoveryPolicy->recoveryKeyEnrolled,
                'guardian_quorum' => $recoveryPolicy->guardianQuorum,
                'payload' => $recoveryPolicy->payload(),
                'member_signature' => $recoveryPolicyMemberSignature,
                'issuer_signature' => $recoveryPolicy->signWith($this->issuerSeedHex),
            ]);

            $receipt = new WalletActivationReceipt(
                requestId: $request->requestId,
                accountId: $request->accountId,
                memberId: $request->memberId,
                bindingCertRef: $binding->bindingId,
                accountOpenTxRef: $accountOpen['tx_id'],
                directoryCheckpointRef: 'tdcheckpoint_'.$accountOpen['sequence'],
                poolCheckpointRef: 'poolcheckpoint_'.$accountOpen['sequence'],
                issuedAt: $now,
            );

            RegistrationJournalEntry::query()->whereKey($request->requestId)->update([
                'status' => RegistrationJournalEntry::STATUS_PUBLISHED,
                'receipt' => $receipt->payload(),
                'receipt_signature' => $receipt->signWith($this->issuerSeedHex),
                'updated_at' => now(),
            ]);

            return $receipt;
        });
    }

    /** @param  list<string>  $endorsementRefs */
    private function validate(
        WalletRegistrationRequest $request,
        string $masterSignature,
        string $memberSignature,
        RecoveryPolicy $recoveryPolicy,
        array $endorsementRefs,
    ): void {
        // Status member dievaluasi pada sequence block yang AKAN ditulis, bukan
        // pada sequence 0 atau "sekarang" — itu sequence yang sama dengan yang
        // dipakai node lain saat memverifikasi ulang block ini nanti.
        $membership = $this->directory->membershipFor($request->memberId, $this->nextSequence());

        if ($membership === null || ! $membership->canTransact()) {
            throw IssuanceRejected::because(IssuanceRejected::MEMBER_NOT_ACTIVE, $request->memberId);
        }

        if (! AccountId::matches($request->accountId, $request->walletMasterPubkey)) {
            throw IssuanceRejected::because(IssuanceRejected::ACCOUNT_ID_MISMATCH, $request->accountId);
        }

        // Proof-of-possession: master signature membuktikan requester MENGUASAI
        // master key; tanpa ini siapa pun bisa mendaftarkan account atas master
        // pubkey orang lain (pubkey-nya publik).
        if (! $request->signatureValidFor($masterSignature, $request->walletMasterPubkey)) {
            throw IssuanceRejected::because(IssuanceRejected::MASTER_PROOF_INVALID, $request->requestId);
        }

        // Member signature menyatakan account itu MILIK member tersebut — beda
        // pertanyaan dari yang di atas, jadi beda kunci dan beda pemeriksaan.
        if (! $request->signatureValidFor($memberSignature, $membership->memberIdentityPubkey)) {
            throw IssuanceRejected::because(IssuanceRejected::MEMBER_PROOF_INVALID, $request->memberId);
        }

        if (WalletBindingRecord::query()->where('active_spend_pubkey', $request->activeSpendPubkey)->exists()) {
            throw IssuanceRejected::because(IssuanceRejected::SPEND_KEY_IN_USE, $request->activeSpendPubkey);
        }

        if (WalletAccountRecord::query()->whereKey($request->accountId)->exists()) {
            throw IssuanceRejected::because(IssuanceRejected::ACCOUNT_EXISTS, $request->accountId);
        }

        if ($recoveryPolicy->accountId !== $request->accountId || $recoveryPolicy->policyId !== $request->recoveryPolicyRef) {
            throw IssuanceRejected::because(IssuanceRejected::RECOVERY_POLICY_MISMATCH, $recoveryPolicy->policyId);
        }

        // Wallet tanpa satu pun jalur recovery yang bisa dieksekusi ditolak DI
        // SINI — saat binding, bukan saat holder kehilangan akses. Setelah
        // wallet aktif, tak ada lagi tempat yang wajar untuk menolaknya.
        if (! $recoveryPolicy->hasExecutablePath()) {
            throw IssuanceRejected::because(
                IssuanceRejected::NO_EXECUTABLE_RECOVERY_PATH,
                "policy {$recoveryPolicy->policyId}: recovery_key_enrolled=false dan guardian quorum tak dapat dipenuhi",
            );
        }

        if (count($endorsementRefs) < $this->minimumEndorsements) {
            throw IssuanceRejected::because(
                IssuanceRejected::ENDORSEMENT_INSUFFICIENT,
                count($endorsementRefs).' dari '.$this->minimumEndorsements,
            );
        }
    }

    private function nextSequence(): int
    {
        $prev = IssuedBlock::query()
            ->where('issuer_id', $this->issuerId)
            ->orderByDesc('sequence')
            ->first();

        return $prev === null ? 0 : $prev->sequence + 1;
    }

    private function issueBinding(WalletRegistrationRequest $request, int $now): WalletBindingCert
    {
        $binding = new WalletBindingCert(
            bindingId: 'binding_'.substr(Canonical::sha256Hex($request->requestId), 0, 24),
            poolId: $request->poolId,
            memberId: $request->memberId,
            accountId: $request->accountId,
            walletMasterPubkey: $request->walletMasterPubkey,
            activeSpendPubkey: $request->activeSpendPubkey,
            transportEndpointIds: $request->transportEndpointIds,
            walletLabel: $request->walletLabel,
            keyVersion: 1,
            recoveryPolicyRef: $request->recoveryPolicyRef,
            status: WalletBindingCert::STATUS_ACTIVE,
        );

        WalletBindingRecord::query()->create([
            'binding_id' => $binding->bindingId,
            'account_id' => $binding->accountId,
            'member_id' => $binding->memberId,
            'pool_id' => $binding->poolId,
            'wallet_master_pubkey' => $binding->walletMasterPubkey,
            'active_spend_pubkey' => $binding->activeSpendPubkey,
            'key_version' => $binding->keyVersion,
            'recovery_policy_ref' => $binding->recoveryPolicyRef,
            'status' => $binding->status,
            // Binding berlaku mulai sequence block yang AKAN ditulis, bukan 0.
            // Node lain menilai keabsahan transaksi pada sequence transaksi itu;
            // binding yang mengaku berlaku sejak awal waktu akan mengesahkan
            // transaksi yang terjadi sebelum wallet-nya ada.
            'effective_sequence' => $this->nextSequence(),
            'payload' => $binding->payload(),
            'issuer_signature' => $binding->signWith($this->issuerSeedHex),
        ]);

        DirectoryEventRecord::query()->create([
            'event_type' => DirectoryEventRecord::TYPE_BINDING_ISSUED,
            'account_id' => $binding->accountId,
            'subject_ref' => $binding->bindingId,
            'payload' => $binding->payload(),
            'signature' => $binding->signWith($this->issuerSeedHex),
            'recorded_at' => $now,
        ]);

        return $binding;
    }

    /** @return array{tx_id: string, sequence: int} */
    private function appendAccountOpen(WalletRegistrationRequest $request, WalletBindingCert $binding, int $now): array
    {
        $prev = IssuedBlock::query()
            ->where('issuer_id', $this->issuerId)
            ->orderByDesc('sequence')
            ->first();

        $sequence = $this->nextSequence();

        $tx = new LedgerTransaction(
            // Otorisasi `account_open` adalah `WalletRegistrationRequest` itu
            // sendiri (ditandatangani master + member identity key), bukan
            // `TransactionIntent` — account-nya belum ada saat permintaan dibuat,
            // jadi belum ada spend key yang terdaftar untuk menandatanganinya.
            intentRef: 'walletreg:'.$request->requestId,
            action: Action::AccountOpen,
            subjectAccountId: $request->accountId,
            subjectMemberId: $request->memberId,
            subjectBindingRef: $binding->bindingId,
            accountSeq: 0,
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
            'issuer_signature' => $block->signWith($this->issuerSeedHex),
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

        WalletAccountRecord::query()->create([
            'account_id' => $request->accountId,
            'pool_id' => $request->poolId,
            'member_id' => $request->memberId,
            'status' => 'active',
            'account_seq' => 0,
        ]);

        DirectoryEventRecord::query()->create([
            'event_type' => DirectoryEventRecord::TYPE_ACCOUNT_OPENED,
            'account_id' => $request->accountId,
            'subject_ref' => $tx->txId(),
            'payload' => $tx->payload(),
            'signature' => null,
            'recorded_at' => $now,
        ]);

        return ['tx_id' => $tx->txId(), 'sequence' => $sequence];
    }

    /**
     * Receipt dibaca ulang dari jurnal — **dengan signature-nya diverifikasi**
     * (utang audit A5, ditutup di F3).
     *
     * Sebelum ini `receipt_signature` ditulis tapi tak pernah diperiksa saat
     * dibaca kembali, dan itu kelas cacat yang sama dengan yang lain di klaster
     * ini: satu baris jurnal yang diubah menghasilkan receipt palsu **dengan
     * tenang** — retry registrasi yang wajar mengembalikan bukti aktivasi untuk
     * account yang bukan miliknya, dan tak satu pun lapisan menyalak. Signature
     * yang ditulis tapi tak pernah diverifikasi bukan perlindungan, ia hiasan.
     *
     * Melempar, bukan mengembalikan null: pemanggilnya adalah jalur retry yang
     * mengharapkan receipt, dan "tidak ada receipt" akan diterjemahkan jadi
     * "belum pernah terbit" lalu menerbitkan account kedua.
     *
     * @throws IssuanceRejected
     */
    private function receiptFromJournal(RegistrationJournalEntry $entry): WalletActivationReceipt
    {
        $r = $entry->receipt;

        $receipt = new WalletActivationReceipt(
            requestId: $r['request_id'],
            accountId: $r['account_id'],
            memberId: $r['member_id'],
            bindingCertRef: $r['binding_cert_ref'],
            accountOpenTxRef: $r['account_open_tx_ref'],
            directoryCheckpointRef: $r['directory_checkpoint_ref'],
            poolCheckpointRef: $r['pool_checkpoint_ref'],
            issuedAt: $r['issued_at'],
        );

        $issuerPubkey = Canonical::keypairFromSeed($this->issuerSeedHex)['public_hex'];

        if (! is_string($entry->receipt_signature) || ! $receipt->signatureValidFor($entry->receipt_signature, $issuerPubkey)) {
            throw IssuanceRejected::because(
                IssuanceRejected::RECEIPT_SIGNATURE_INVALID,
                "jurnal {$entry->request_id}: receipt tak cocok dengan signature-nya",
            );
        }

        return $receipt;
    }
}
