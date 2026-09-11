<?php

namespace App\Wallet\Ledger;

use App\Wallet\Amount\FineMg;
use App\Wallet\DomainSeparation;
use App\Wallet\SignedStruct;

/**
 * Transaksi canonical PoolLedger (30-asset-chain-schema.md §Canonical
 * transaction) — unit terkecil yang mengubah state.
 *
 * **`tx_id` tidak disimpan sebagai field**, melainkan diturunkan:
 * `tx_id = contentHash(payload)`. Pola yang sama dipakai `block_hash` di
 * {@see PoolBlock} dan `settlement_id` di {@see SettlementCommit}, dan
 * alasannya sama: ID yang bebas dipilih membuat penyerang bisa menabrakkan ID
 * milik orang lain (memicu penolakan duplikat #12 atas transaksi yang sah),
 * sedangkan ID yang diturunkan dari isi tidak mungkin dipalsukan tanpa
 * mengubah isinya. Konsekuensi turunannya: dedup `tx_id` di #12 jadi gratis
 * dan tak bisa dikelabui.
 *
 * `intent_ref` menunjuk `TransactionIntent` yang mengotorisasi debit-nya.
 * Verifikasi bahwa intent-nya ada, sah, dan milik holder yang benar adalah
 * aturan validasi #5 — pekerjaan F1b, bukan tugas struct ini.
 *
 * **Cermin intent: `subject_*` + `account_seq`.** Empat field ini menutup
 * lubang di §Canonical transaction: struct di dokumen hanya punya `debits`/
 * `credits`, sehingga action yang tidak menyentuh nilai sama sekali
 * (`account_open`, `key_rotate`, `account_freeze`) tidak menyebut account mana
 * pun — padahal aturan #8 menuntut `account_seq` kontinu **per account** dan
 * `TransactionIntent` memang selalu punya tepat satu `account_id`. Tanpa
 * cerminnya di transaksi, urutan per-account tak bisa ditegakkan tanpa
 * membuka intent, dan replay `key_rotate` jadi tak terdeteksi. `subject_member_id`
 * dan `subject_binding_ref` ikut karena `account_open` — satu-satunya action
 * yang MEMBUAT account — tak punya baris debit/credit untuk menyimpannya.
 * Kecocokan keempat field ini dengan intent yang dirujuk adalah aturan #5/#8
 * (F1b); di sini mereka cuma dibawa, belum dihakimi.
 */
final readonly class LedgerTransaction extends SignedStruct
{
    /**
     * @param  list<Debit>  $debits
     * @param  list<Credit>  $credits
     * @param  array<string, mixed>|null  $reserveEffect
     * @param  list<array<string, mixed>>  $fiatFeeRefs
     */
    public function __construct(
        public string $intentRef,
        public Action $action,
        public string $subjectAccountId,
        public string $subjectMemberId,
        public string $subjectBindingRef,
        public int $accountSeq,
        public array $debits,
        public array $credits,
        public string $policyBundleHash,
        public int $acceptedAt,
        public int $issuerSequence,
        public ?array $reserveEffect = null,
        public ?string $settlementRef = null,
        public ?string $redemptionRef = null,
        public ?string $poolRuleRef = null,
        public array $fiatFeeRefs = [],
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_LEDGER_TRANSACTION;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'intent_ref' => $this->intentRef,
            'action' => $this->action->value,
            'subject_account_id' => $this->subjectAccountId,
            'subject_member_id' => $this->subjectMemberId,
            'subject_binding_ref' => $this->subjectBindingRef,
            'account_seq' => $this->accountSeq,
            'debits' => array_map(fn (Debit $d) => $d->payload(), $this->debits),
            'credits' => array_map(fn (Credit $c) => $c->payload(), $this->credits),
            'reserve_effect' => $this->reserveEffect,
            'settlement_ref' => $this->settlementRef,
            'redemption_ref' => $this->redemptionRef,
            'pool_rule_ref' => $this->poolRuleRef,
            'fiat_fee_refs' => $this->fiatFeeRefs,
            'policy_bundle_hash' => $this->policyBundleHash,
            'accepted_at' => $this->acceptedAt,
            'issuer_sequence' => $this->issuerSequence,
        ];
    }

    /**
     * Rekonstruksi dari payload yang tersimpan.
     *
     * Wajib menghasilkan objek yang `payload()`-nya **byte-identik** dengan yang
     * masuk — kalau tidak, `txId()` bergeser dan block hasil rebuild punya
     * `transactions_root` yang berbeda dari yang ditandatangani. Karena itu tiap
     * field dibaca eksplisit dan tak ada satu pun yang punya nilai default
     * diam-diam di sini.
     *
     * @param  array<string, mixed>  $payload
     */
    public static function fromPayload(array $payload): self
    {
        return new self(
            intentRef: $payload['intent_ref'],
            action: Action::from($payload['action']),
            subjectAccountId: $payload['subject_account_id'],
            subjectMemberId: $payload['subject_member_id'],
            subjectBindingRef: $payload['subject_binding_ref'],
            accountSeq: $payload['account_seq'],
            debits: array_map(
                fn (array $d) => new Debit($d['member_id'], $d['account_id'], $d['binding_ref'], FineMg::of($d['fine_mg'])),
                $payload['debits'],
            ),
            credits: array_map(
                fn (array $c) => new Credit(
                    $c['member_id'],
                    $c['account_id'],
                    $c['binding_ref'],
                    FineMg::of($c['fine_mg']),
                    CreditRole::from($c['role']),
                ),
                $payload['credits'],
            ),
            policyBundleHash: $payload['policy_bundle_hash'],
            acceptedAt: $payload['accepted_at'],
            issuerSequence: $payload['issuer_sequence'],
            reserveEffect: $payload['reserve_effect'],
            settlementRef: $payload['settlement_ref'],
            redemptionRef: $payload['redemption_ref'],
            poolRuleRef: $payload['pool_rule_ref'],
            fiatFeeRefs: $payload['fiat_fee_refs'],
            schemaVersion: $payload['schema_version'],
        );
    }

    public function txId(): string
    {
        return $this->contentHash();
    }

    /** Untuk transaksi yang datang dari jaringan membawa `tx_id` klaim. */
    public function idConsistent(string $claimedTxId): bool
    {
        return hash_equals($this->txId(), $claimedTxId);
    }

    public function totalDebits(): FineMg
    {
        return FineMg::sum(array_map(fn (Debit $d) => $d->amount, $this->debits));
    }

    public function totalCredits(): FineMg
    {
        return FineMg::sum(array_map(fn (Credit $c) => $c->amount, $this->credits));
    }

    /**
     * Bentuk debit/credit yang sah untuk tiap action — inilah yang menjaga
     * agar tidak ada logam yang lahir di luar `mint`.
     *
     * Aturan #9 di dokumen berbunyi "debit = credit **untuk transfer**", dan
     * batasan itu penting: kalau persamaan yang sama dipaksakan ke semua
     * action, `mint` (yang memang tak punya debit) jadi ilegal, dan kalau
     * dilonggarkan jadi "boleh timpang", `transfer` bisa mencetak. Karena itu
     * tiap action dinyatakan bentuknya di satu tempat, bukan lewat `if` yang
     * tersebar di pemanggil.
     *
     * `exchange_lock`/`redemption_lock` membawa jumlah yang dikunci di
     * `debits` dan **tidak** punya credit: logamnya tidak pindah pemilik, ia
     * cuma berpindah dari `available` ke `active_locks` — liability holder
     * tidak berubah sedikit pun (§Materialized state, "lock tidak menambah
     * liability").
     */
    public function shapeValidForAction(): bool
    {
        if (! $this->action->isSupportedInLedgerFold()) {
            throw UnsupportedAction::for($this->action);
        }

        $hasDebits = $this->debits !== [];
        $hasCredits = $this->credits !== [];

        return match ($this->action) {
            Action::Transfer => $hasDebits && $hasCredits && Conservation::metalBalanced(
                array_map(fn (Debit $d) => $d->amount, $this->debits),
                array_map(fn (Credit $c) => $c->amount, $this->credits),
            ),
            // Mint: logam masuk sirkulasi dari reserve, jadi credit tanpa debit
            // memang benar. Yang menyeimbangkannya `ReserveAllocation`
            // (invariant #2) — ditegakkan aturan #10 di F1b, bukan di sini.
            Action::Mint => ! $hasDebits && $hasCredits,
            Action::ExchangeLock, Action::ExchangeUnlock,
            Action::RedemptionLock, Action::RedemptionUnlock,
            Action::RedemptionCommit => $hasDebits && ! $hasCredits,
            Action::AccountOpen, Action::KeyRotate,
            Action::AccountFreeze, Action::AccountUnfreeze => ! $hasDebits && ! $hasCredits,
            default => throw UnsupportedAction::for($this->action),
        };
    }

    /**
     * `nilai(tx)` gross untuk akumulasi `at_risk_fine_mg`
     * (§Trigger checkpoint berbasis exposure). **Tidak pernah di-net**, dan
     * `mint`/`redemption_lock` wajib ikut terhitung — justru merekalah operasi
     * paling berbahaya di bawah fork. Dipakai aturan #14/#17 di fase bond
     * (F6); ditulis sekarang karena rumusnya milik transaksi, bukan milik
     * penegaknya.
     */
    public function grossValue(): FineMg
    {
        return match ($this->action) {
            Action::Mint => $this->totalCredits(),
            Action::RedemptionCommit => FineMg::zero(),
            default => $this->totalDebits(),
        };
    }
}
