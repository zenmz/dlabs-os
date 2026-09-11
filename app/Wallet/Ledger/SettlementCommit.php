<?php

namespace App\Wallet\Ledger;

use App\Wallet\Amount\FineMg;
use App\Wallet\DomainSeparation;
use App\Wallet\SettlementId;
use App\Wallet\SignedStruct;

/**
 * Satu-satunya event authoritative untuk exchange lintas-pool
 * (45-cross-pool-exchange.md). Kontrak 4-signature yang dirujuk dua chain
 * **belum** otomatis atomic — satu issuer masih bisa append sementara yang lain
 * gagal. Karena itu v1 memindahkan sumber kebenaran ke satu commit global:
 * ia yang mengurangi saldo pool asal, menambah pool tujuan, dan merealokasi
 * reserve. Entri mirror per-pool cuma index.
 *
 * Dua penjaga yang ikut dikodekan di sini:
 * - `settlement_id` **wajib** cocok derivasi content-address-nya
 *   ({@see self::idConsistent()}) — dengan ID bebas pilih, pihak jahat bisa
 *   memicu conflict/incident sepihak cuma dengan menebak ID milik orang lain.
 * - fee gram dan fee fiat untuk fee DLabs yang sama **tidak boleh hadir
 *   bersamaan** ({@see self::feeChannelExclusive()}) — validasi #11 sebelumnya
 *   cuma menuntut "yang hadir cocok policy", yang membuka double-charge.
 */
final readonly class SettlementCommit extends SignedStruct
{
    public const string MODE_ASSET_CREDIT = 'asset_credit';

    public const string MODE_FIAT_ISSUER_BATCH = 'fiat_issuer_batch';

    public const string MODE_FIAT_DIRECT = 'fiat_direct';

    /**
     * @param  list<array{account_id: string, pool_id: string, role: string, fine_mg: FineMg}>  $assetFeeCredits
     * @param  null|array{currency: string, amount_minor: int, policy_ref: string, payment_receipt_ref: ?string}  $dlabsFiatFee
     * @param  list<string>  $sourceAllocationRefs
     */
    public function __construct(
        public string $settlementId,
        public string $fromIssuerId,
        public string $toIssuerId,
        public string $assetSpecId,
        public string $senderMemberId,
        public string $senderAccountId,
        public string $senderBindingRef,
        public string $recipientMemberId,
        public string $recipientAccountId,
        public string $recipientBindingRef,
        public string $sourceLockTxRef,
        public string $quoteId,
        public FineMg $grossSource,
        public FineMg $recipientCredit,
        public array $assetFeeCredits,
        public array $sourceAllocationRefs,
        public string $destinationAllocationEffect,
        public string $quotePolicyHash,
        public string $settlementMode,
        public int $createdAt,
        public int $commitDeadline,
        public ?array $dlabsFiatFee = null,
        public ?string $slashDistributionRef = null,
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_SETTLEMENT_COMMIT;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'settlement_id' => $this->settlementId,
            'from_issuer_id' => $this->fromIssuerId,
            'to_issuer_id' => $this->toIssuerId,
            'asset_spec_id' => $this->assetSpecId,
            'sender_member_id' => $this->senderMemberId,
            'sender_account_id' => $this->senderAccountId,
            'sender_binding_ref' => $this->senderBindingRef,
            'recipient_member_id' => $this->recipientMemberId,
            'recipient_account_id' => $this->recipientAccountId,
            'recipient_binding_ref' => $this->recipientBindingRef,
            'source_lock_tx_ref' => $this->sourceLockTxRef,
            'quote_id' => $this->quoteId,
            'gross_source_fine_mg' => $this->grossSource->toInt(),
            'recipient_credit_fine_mg' => $this->recipientCredit->toInt(),
            'asset_fee_credits' => array_map(
                fn (array $c) => [
                    'account_id' => $c['account_id'],
                    // pool_id menentukan pool mana yang eligible_reserve/
                    // liability-nya naik saat reallocation — tanpa itu, fee
                    // "ikut saja" dan invariant #2 kehilangan alamat.
                    'pool_id' => $c['pool_id'],
                    'role' => $c['role'],
                    'fine_mg' => $c['fine_mg']->toInt(),
                ],
                $this->assetFeeCredits
            ),
            'source_allocation_refs' => $this->sourceAllocationRefs,
            'destination_allocation_effect' => $this->destinationAllocationEffect,
            'quote_policy_hash' => $this->quotePolicyHash,
            'settlement_mode' => $this->settlementMode,
            'created_at' => $this->createdAt,
            'commit_deadline' => $this->commitDeadline,
            'dlabs_fiat_fee' => $this->dlabsFiatFee,
            'slash_distribution_ref' => $this->slashDistributionRef,
        ];
    }

    public function idConsistent(): bool
    {
        return hash_equals(
            SettlementId::derive(
                $this->fromIssuerId,
                $this->toIssuerId,
                $this->senderAccountId,
                $this->recipientAccountId,
                $this->sourceLockTxRef,
                $this->createdAt,
                $this->quoteId,
            ),
            $this->settlementId
        );
    }

    /** `gross = recipient_credit + Σ asset_fee_credits` (persamaan wajib §PoolExchangeContract). */
    public function amountsBalanced(): bool
    {
        $fees = FineMg::sum(array_map(fn (array $c) => $c['fine_mg'], $this->assetFeeCredits));

        return $this->grossSource->equals($this->recipientCredit->plus($fees));
    }

    /**
     * Kanal fee DLabs terkunci `settlement_mode`: credit `asset_network_fee`
     * hanya boleh ada di mode `asset_credit`, `dlabs_fiat_fee` hanya di mode
     * fiat. Keduanya sekaligus = double-charge, ditolak.
     */
    public function feeChannelExclusive(): bool
    {
        $hasNetworkFeeCredit = false;

        foreach ($this->assetFeeCredits as $credit) {
            if ($credit['role'] === 'asset_network_fee') {
                $hasNetworkFeeCredit = true;
                break;
            }
        }

        $hasFiatFee = $this->dlabsFiatFee !== null;

        return match ($this->settlementMode) {
            self::MODE_ASSET_CREDIT => ! $hasFiatFee,
            self::MODE_FIAT_ISSUER_BATCH, self::MODE_FIAT_DIRECT => ! $hasNetworkFeeCredit,
            default => false,
        };
    }
}
