<?php

namespace Tests\Unit\Wallet\Concerns;

use App\Wallet\AccountId;
use App\Wallet\Amount\FineMg;
use App\Wallet\Cert\MembershipCert;
use App\Wallet\Cert\WalletBindingCert;
use App\Wallet\Ledger\Action;
use App\Wallet\Ledger\Credit;
use App\Wallet\Ledger\Debit;
use App\Wallet\Ledger\LedgerTransaction;
use App\Wallet\Ledger\PoolBlock;
use App\Wallet\Ledger\SettlementCommit;
use App\Wallet\Ledger\TransactionIntent;
use App\Wallet\Ledger\Validation\NodeValidator;
use App\Wallet\Ledger\Validation\SignedIntent;
use App\Wallet\Reserve\MintAuthorization;
use App\Wallet\Reserve\ReserveAllocation;

/**
 * Satu pool berisi beberapa holder dengan kunci ed25519 sungguhan, binding yang
 * `account_id`-nya benar-benar diturunkan dari master pubkey-nya, dan intent
 * yang benar-benar ditandatangani spend key-nya.
 *
 * Kuncinya sungguhan dan bukan string palsu karena yang diuji di sini adalah
 * aturan #5: intent yang "ada" tapi tak pernah ditandatangani siapa pun harus
 * ditolak, dan itu cuma bisa dibuktikan kalau tanda tangannya nyata.
 */
trait BuildsValidationScenario
{
    use GeneratesTestKeys;

    protected InMemoryViews $views;

    protected string $policyHash = 'b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2';

    /** @var array<string, array{account_id: string, member_id: string, binding_ref: string, spend_seed: string}> */
    protected array $holders = [];

    private int $intentCounter = 0;

    /**
     * Mengosongkan penomoran intent antar-putaran property test, supaya tiap
     * benih mulai dari keadaan yang sama — kalau tidak, benih kedua mewarisi
     * registry benih pertama dan yang diuji jadi urutan gabungan yang tak
     * pernah bisa direproduksi sendirian.
     */
    protected function intentCounterReset(): void
    {
        $this->intentCounter = 0;
    }

    protected function bootScenario(): void
    {
        $this->views = new InMemoryViews;
        $this->views->policies[$this->policyHash] = SettlementCommit::MODE_ASSET_CREDIT;

        $this->holder('budi', 300);
        $this->holder('rani', 310);
        $this->holder('dlabs', 320);
    }

    /** @return array{account_id: string, member_id: string, binding_ref: string, spend_seed: string} */
    protected function holder(string $name, ?int $seedBase = null): array
    {
        if (isset($this->holders[$name])) {
            return $this->holders[$name];
        }

        $master = $this->keypair($seedBase)['public_hex'];
        $accountId = AccountId::derive($master);
        $memberId = "member_{$name}";
        $bindingRef = "binding_{$name}";

        $this->views->memberships[$memberId] = new MembershipCert(
            memberId: $memberId,
            poolId: 'pool_koperasi_a',
            memberIdentityPubkey: $this->keypair($seedBase + 1)['public_hex'],
            memberProfileHash: str_repeat('a1', 32),
            endorsementRefs: ['endorsement_1', 'endorsement_2'],
            validFrom: 1_767_312_000,
            status: MembershipCert::STATUS_ACTIVE,
            issuerId: 'issuer_a',
        );

        $this->views->bindings[$bindingRef] = new WalletBindingCert(
            bindingId: $bindingRef,
            poolId: 'pool_koperasi_a',
            memberId: $memberId,
            accountId: $accountId,
            walletMasterPubkey: $master,
            activeSpendPubkey: $this->keypair($seedBase + 2)['public_hex'],
            transportEndpointIds: ["endpoint_{$name}"],
            walletLabel: ucfirst($name),
            keyVersion: 1,
            recoveryPolicyRef: "recoverypolicy_{$name}",
            status: WalletBindingCert::STATUS_ACTIVE,
        );

        return $this->holders[$name] = [
            'account_id' => $accountId,
            'member_id' => $memberId,
            'binding_ref' => $bindingRef,
            'spend_seed' => $this->seed($seedBase + 2),
        ];
    }

    /**
     * Transaksi lengkap dengan intent yang SUDAH terdaftar dan ditandatangani
     * spend key holdernya.
     *
     * @param  list<Debit>  $debits
     * @param  list<Credit>  $credits
     * @param  array<string, mixed>|null  $reserveEffect
     */
    protected function authorizedTx(
        Action $action,
        string $holderName,
        int $accountSeq,
        array $debits = [],
        array $credits = [],
        ?array $reserveEffect = null,
        ?string $signWithSeed = null,
        ?int $validUntil = null,
    ): LedgerTransaction {
        $holder = $this->holders[$holderName];
        $this->intentCounter++;
        $intentId = 'intent_'.str_pad((string) $this->intentCounter, 5, '0', STR_PAD_LEFT);
        $acceptedAt = 1_767_400_000 + $this->intentCounter;

        $intent = new TransactionIntent(
            intentId: $intentId,
            action: $action->value,
            memberId: $holder['member_id'],
            accountId: $holder['account_id'],
            walletBindingRef: $holder['binding_ref'],
            accountSeq: $accountSeq,
            issuerId: 'issuer_a',
            assetSpecId: 'assetspec_gold_995_v1',
            validUntil: $validUntil ?? ($acceptedAt + 3_600),
            expectedLedgerCheckpoint: 'poolcheckpoint_412',
            policyBundleHash: $this->policyHash,
            payloadBody: [],
            holderSpendPubkey: $this->views->bindings[$holder['binding_ref']]->activeSpendPubkey,
            pluginIntegrityRef: 'manifest_dwallet_1.0.0',
        );

        $this->views->intents[$intentId] = new SignedIntent(
            $intent,
            $intent->signWith($signWithSeed ?? $holder['spend_seed']),
        );

        return new LedgerTransaction(
            intentRef: $intentId,
            action: $action,
            subjectAccountId: $holder['account_id'],
            subjectMemberId: $holder['member_id'],
            subjectBindingRef: $holder['binding_ref'],
            accountSeq: $accountSeq,
            debits: $debits,
            credits: $credits,
            policyBundleHash: $this->policyHash,
            acceptedAt: $acceptedAt,
            issuerSequence: 1_000 + $this->intentCounter,
            reserveEffect: $reserveEffect,
        );
    }

    protected function allocation(string $id, int $allocated, int $issuedLiability = 0, int $activeLock = 0): ReserveAllocation
    {
        return $this->views->allocations[$id] = new ReserveAllocation(
            allocationId: $id,
            lotId: 'lot_001',
            issuerId: 'issuer_a',
            assetSpecId: 'assetspec_gold_995_v1',
            allocated: FineMg::of($allocated),
            issuedLiability: FineMg::of($issuedLiability),
            activeLock: FineMg::of($activeLock),
            status: ReserveAllocation::STATUS_ACTIVE,
            sequence: 12,
            signatures: ['allocation_authority' => 'authority_1', 'custodian' => 'custodian_1'],
        );
    }

    /** @param  list<array{account_id: string, role: string, fine_mg: FineMg}>  $credits */
    protected function mintAuthorization(string $id, string $allocationId, int $liabilityIncrease, array $credits): MintAuthorization
    {
        return $this->views->mintAuthorizations[$id] = new MintAuthorization(
            mintAuthorizationId: $id,
            allocationId: $allocationId,
            issuerId: 'issuer_a',
            assetSpecId: 'assetspec_gold_995_v1',
            liabilityIncrease: FineMg::of($liabilityIncrease),
            metalCredits: $credits,
            policyBundleHash: $this->policyHash,
            signatures: ['allocation_authority' => 'authority_1', 'issuer' => 'issuer_a'],
        );
    }

    /** @param  list<LedgerTransaction>  $transactions */
    protected function signedBlock(int $sequence, array $transactions, ?PoolBlock $prev = null): array
    {
        $block = PoolBlock::of(
            issuerId: 'issuer_a',
            assetSpecId: 'assetspec_gold_995_v1',
            ledgerEpoch: 1,
            sequence: $sequence,
            prevBlockHash: $prev?->blockHash(),
            createdAt: 1_767_398_000 + $sequence,
            trustDirectoryCheckpointRef: 'tdcheckpoint_88',
            policyBundleHash: $this->policyHash,
            transactions: $transactions,
        );

        return [$block, $block->signWith($this->issuerSeed())];
    }

    protected function issuerSeed(): string
    {
        return $this->seed(400);
    }

    protected function issuerPubkey(): string
    {
        return $this->keypair(400)['public_hex'];
    }

    protected function validator(): NodeValidator
    {
        return new NodeValidator($this->views, $this->views, $this->views, $this->views);
    }
}
