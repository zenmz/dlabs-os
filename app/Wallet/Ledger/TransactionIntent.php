<?php

namespace App\Wallet\Ledger;

use App\Wallet\DomainSeparation;
use App\Wallet\SignedStruct;

/**
 * Otorisasi holder atas satu operasi (30-asset-chain-schema.md §Transaction
 * intent holder). **Setiap** debit saldo holder wajib merujuk intent yang
 * ditandatangani `spend_key` — issuer tidak pernah boleh memindahkan saldo
 * sepihak (invariant #3).
 *
 * Tiga field yang gampang dikira administratif padahal masing-masing menutup
 * satu serangan:
 * - `account_seq` — urutan deterministik per account, penutup replay.
 * - `expectedLedgerCheckpoint` — mencegah holder menandatangani state/policy
 *   yang sudah basi; ambang "material"-nya berupa angka (`max_staleness_sequence`)
 *   supaya issuer tak bisa menunda transaksi selektif dengan dalih "checkpoint
 *   kamu basi" (soft censorship yang plausible-deniable).
 * - `pluginIntegrityRef` — hash bundle plugin klien; issuer menolak intent dari
 *   kode yang bukan build resmi sebelum apa pun masuk pipeline commit.
 */
final readonly class TransactionIntent extends SignedStruct
{
    /** @param  array<string, mixed>  $payloadBody */
    public function __construct(
        public string $intentId,
        public string $action,
        public string $memberId,
        public string $accountId,
        public string $walletBindingRef,
        public int $accountSeq,
        public string $issuerId,
        public string $assetSpecId,
        public int $validUntil,
        public string $expectedLedgerCheckpoint,
        public string $policyBundleHash,
        public array $payloadBody,
        public string $holderSpendPubkey,
        public string $pluginIntegrityRef,
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_TRANSACTION_INTENT;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'intent_id' => $this->intentId,
            'action' => $this->action,
            'member_id' => $this->memberId,
            'account_id' => $this->accountId,
            'wallet_binding_ref' => $this->walletBindingRef,
            'account_seq' => $this->accountSeq,
            'issuer_id' => $this->issuerId,
            'asset_spec_id' => $this->assetSpecId,
            'valid_until' => $this->validUntil,
            'expected_ledger_checkpoint' => $this->expectedLedgerCheckpoint,
            'policy_bundle_hash' => $this->policyBundleHash,
            'payload' => $this->payloadBody,
            'holder_spend_pubkey' => $this->holderSpendPubkey,
            'plugin_integrity_ref' => $this->pluginIntegrityRef,
        ];
    }

    /**
     * `valid_until` hanya berlaku SEBELUM issuer menerima intent — ia deadline
     * pre-commit, bukan pembatal transaksi yang sudah commit (invariant #4:
     * "commit historis tidak menjadi invalid").
     */
    public function expiredAt(int $now): bool
    {
        return $now > $this->validUntil;
    }
}
