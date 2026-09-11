<?php

namespace App\Wallet\Ledger\Validation;

use App\Wallet\AccountId;
use App\Wallet\DomainSeparation;
use App\Wallet\Ledger\Action;
use App\Wallet\Ledger\CreditRole;
use App\Wallet\Ledger\LedgerFold;
use App\Wallet\Ledger\LedgerTransaction;
use App\Wallet\Ledger\PoolBlock;
use App\Wallet\Ledger\SettlementCommit;
use App\Wallet\Ledger\State\LedgerState;

/**
 * Validasi minimum node (30-asset-chain-schema.md §Validasi minimum node) —
 * lapisan yang **menghakimi** state yang dibangun {@see LedgerFold}.
 *
 * Pemisahannya sama dengan yang sudah terbukti di licensing: `LicenseFold`
 * hanya melipat event yang SUDAH dinyatakan valid, dan `ChainVerifier` yang
 * memeriksa signature/cert/kontinuitas. Bedanya satu, dan itu disengaja: di
 * sini hasil pemeriksaan **menyebut nomor aturannya**. Test yang cuma menuntut
 * "block ditolak" bisa hijau karena aturan yang sama sekali lain — dan tetap
 * hijau di hari aturan yang sebenarnya berhenti bekerja.
 *
 * Yang **belum** ditegakkan di fase ini: #2 (status signer pada epoch) dan #13
 * (leader/lease `IssuerQuorumCert`). Keduanya dilaporkan `NotEnforced` beserta
 * objek yang ditunggunya, bukan dilewati diam-diam — dan himpunannya dikunci
 * test (`NotEnforcedRulesTest`) supaya tidak bisa bertambah tanpa ada yang
 * memutuskannya.
 *
 * #14–#19 tidak muncul sama sekali: itu aturan pool ber-bond, suksesi, dan bond
 * settlement operator (F6/F9). "Belum waktunya" berbeda dari "belum ditegakkan
 * padahal seharusnya", dan mencampur keduanya membuat daftar celah kehilangan
 * artinya.
 */
final class NodeValidator
{
    public function __construct(
        private readonly TrustDirectoryView $directory,
        private readonly IntentRegistry $intents,
        private readonly ReserveView $reserve,
        private readonly PolicyView $policy,
    ) {}

    /**
     * @param  PoolBlock|null  $prev  block sebelumnya dalam epoch yang sama; null = klaim genesis
     * @param  LedgerState  $state  state SEBELUM block ini diterapkan
     */
    public function validateBlock(
        PoolBlock $block,
        ?PoolBlock $prev,
        LedgerState $state,
        string $issuerPubkey,
        string $issuerSignature,
    ): ValidationReport {
        return new ValidationReport([
            $this->rule01($block),
            RuleResult::notEnforced(
                Rule::SignerCertValid,
                'menunggu rantai cert issuer (IssuerCert/PoolGenesis) — F7',
            ),
            $this->rule03($block, $prev),
            $this->rule04($block, $issuerPubkey, $issuerSignature),
            $this->rule05($block),
            $this->rule06($block),
            $this->rule07($block),
            $this->rule08($block, $state),
            $this->rule09($block),
            $this->rule10($block),
            $this->rule11($block),
            $this->rule12($block, $state),
            RuleResult::notEnforced(
                Rule::IssuerLeaderLease,
                'menunggu IssuerQuorumCert (active_leader_id, lease_seq) — F6',
            ),
        ]);
    }

    private function rule01(PoolBlock $block): RuleResult
    {
        if ($block->schemaVersion !== DomainSeparation::SCHEMA_VERSION) {
            return RuleResult::fail(Rule::SchemaSupported, "schema_version block {$block->schemaVersion} tidak didukung");
        }

        foreach ($block->transactions as $tx) {
            if ($tx->schemaVersion !== DomainSeparation::SCHEMA_VERSION) {
                return RuleResult::fail(Rule::SchemaSupported, "schema_version transaksi {$tx->schemaVersion} tidak didukung");
            }
        }

        return RuleResult::pass(Rule::SchemaSupported);
    }

    private function rule03(PoolBlock $block, ?PoolBlock $prev): RuleResult
    {
        if ($prev === null) {
            return $block->isGenesis()
                ? RuleResult::pass(Rule::SequencePrevContinuous)
                : RuleResult::fail(Rule::SequencePrevContinuous, "tanpa pendahulu tapi sequence {$block->sequence}/prev bukan genesis");
        }

        if ($block->ledgerEpoch !== $prev->ledgerEpoch) {
            return RuleResult::fail(Rule::SequencePrevContinuous, 'epoch berpindah tanpa recovery/rotation certificate');
        }

        if ($block->sequence !== $prev->sequence + 1) {
            return RuleResult::fail(
                Rule::SequencePrevContinuous,
                'menunggu sequence '.($prev->sequence + 1).", dapat {$block->sequence}",
            );
        }

        // Rantai sesungguhnya ada di sini, bukan di angka sequence: sequence
        // yang berurutan tanpa prev_block_hash yang cocok berarti dua sejarah
        // berbeda yang kebetulan bernomor rapi.
        if ($block->prevBlockHash === null || ! hash_equals($prev->blockHash(), $block->prevBlockHash)) {
            return RuleResult::fail(Rule::SequencePrevContinuous, 'prev_block_hash tidak menunjuk block sebelumnya');
        }

        return RuleResult::pass(Rule::SequencePrevContinuous);
    }

    private function rule04(PoolBlock $block, string $issuerPubkey, string $issuerSignature): RuleResult
    {
        // Body wajib cocok komitmen header — kalau tidak, signature yang sah
        // menjamin header atas isi yang sudah ditukar.
        if (! $block->bodyMatchesRoot()) {
            return RuleResult::fail(Rule::BlockHashSignature, 'transactions_root tidak cocok isi block');
        }

        if (! $block->signatureValidFor($issuerSignature, $issuerPubkey)) {
            return RuleResult::fail(Rule::BlockHashSignature, 'signature issuer tidak valid atas header block');
        }

        return RuleResult::pass(Rule::BlockHashSignature);
    }

    /**
     * Aturan #5 — invariant #3. Ini satu-satunya hal yang berdiri antara desain
     * ini dan "issuer bisa memindahkan saldo siapa pun".
     */
    private function rule05(PoolBlock $block): RuleResult
    {
        foreach ($block->transactions as $tx) {
            // Action siklus hidup tidak diotorisasi `TransactionIntent` dan tak
            // mungkin diotorisasi olehnya — lihat `Action::authorizedByIntent()`.
            // Yang ditegakkan untuknya adalah syarat yang membuat kelonggaran
            // ini tidak bisa dipakai memindahkan nilai: nol debit, nol kredit.
            if (! $tx->action->authorizedByIntent()) {
                if ($tx->debits !== [] || $tx->credits !== []) {
                    return RuleResult::fail(
                        Rule::DebitAuthorized,
                        "aksi {$tx->action->value} tanpa intent membawa nilai — debit/kredit hanya sah lewat TransactionIntent",
                    );
                }

                continue;
            }

            $signed = $this->intents->resolve($tx->intentRef);

            if ($signed === null) {
                return RuleResult::fail(Rule::DebitAuthorized, "intent {$tx->intentRef} tidak dapat di-resolve");
            }

            $intent = $signed->intent;

            if ($intent->accountId !== $tx->subjectAccountId) {
                return RuleResult::fail(
                    Rule::DebitAuthorized,
                    "intent {$tx->intentRef} milik account {$intent->accountId}, dipakai untuk {$tx->subjectAccountId}",
                );
            }

            if ($intent->action !== $tx->action->value) {
                return RuleResult::fail(
                    Rule::DebitAuthorized,
                    "intent {$tx->intentRef} mengotorisasi `{$intent->action}`, transaksinya `{$tx->action->value}`",
                );
            }

            // `valid_until` adalah deadline PRE-COMMIT: ia membatasi kapan
            // issuer boleh menerima intent, bukan membatalkan transaksi yang
            // sudah commit (invariant #4).
            if ($intent->expiredAt($tx->acceptedAt)) {
                return RuleResult::fail(Rule::DebitAuthorized, "intent {$tx->intentRef} sudah lewat valid_until saat diterima");
            }

            $binding = $this->directory->bindingFor($tx->subjectBindingRef, $block->sequence);

            if ($binding === null) {
                return RuleResult::fail(Rule::DebitAuthorized, "binding {$tx->subjectBindingRef} tidak dapat di-resolve");
            }

            // Pubkey yang dipakai memverifikasi datang dari BINDING, bukan dari
            // intent. Intent yang menyebut pubkey-nya sendiri lalu diverifikasi
            // dengan pubkey itu akan selalu lolos, siapa pun penandatangannya —
            // termasuk issuer.
            if (! hash_equals($binding->activeSpendPubkey, $intent->holderSpendPubkey)) {
                return RuleResult::fail(
                    Rule::DebitAuthorized,
                    "intent {$tx->intentRef} menyebut spend key yang bukan spend key aktif binding",
                );
            }

            if (! $signed->signedByHolderOf($binding)) {
                return RuleResult::fail(Rule::DebitAuthorized, "signature holder atas intent {$tx->intentRef} tidak valid");
            }
        }

        return RuleResult::pass(Rule::DebitAuthorized);
    }

    private function rule06(PoolBlock $block): RuleResult
    {
        foreach ($block->transactions as $tx) {
            $membership = $this->directory->membershipFor($tx->subjectMemberId, $block->sequence);

            if ($membership === null || ! $membership->canTransact()) {
                return RuleResult::fail(Rule::MemberBindingActive, "member {$tx->subjectMemberId} tidak aktif pada sequence {$block->sequence}");
            }

            $binding = $this->directory->bindingFor($tx->subjectBindingRef, $block->sequence);

            if ($binding === null || ! $binding->canTransact()) {
                return RuleResult::fail(Rule::MemberBindingActive, "binding {$tx->subjectBindingRef} tidak aktif pada sequence {$block->sequence}");
            }

            if ($binding->memberId !== $tx->subjectMemberId || $binding->accountId !== $tx->subjectAccountId) {
                return RuleResult::fail(Rule::MemberBindingActive, "binding {$tx->subjectBindingRef} bukan milik member/account yang diklaim");
            }

            // `account_id = sha256(domain || master pubkey)` dicek SELAMANYA,
            // bukan cuma saat pembuatan — tidak ada jalur (rotasi, recovery,
            // warisan) yang membuat sebuah account_id menunjuk master pubkey
            // lain.
            if (! $binding->accountIdConsistent() || ! AccountId::matches($tx->subjectAccountId, $binding->walletMasterPubkey)) {
                return RuleResult::fail(Rule::MemberBindingActive, "account_id {$tx->subjectAccountId} bukan turunan master pubkey binding-nya");
            }
        }

        return RuleResult::pass(Rule::MemberBindingActive);
    }

    private function rule07(PoolBlock $block): RuleResult
    {
        foreach ($block->transactions as $tx) {
            foreach ($tx->credits as $credit) {
                $binding = $this->directory->bindingForAccount($credit->accountId, $block->sequence);

                if ($binding === null || ! $binding->canTransact()) {
                    return RuleResult::fail(Rule::RecipientResolvable, "account penerima {$credit->accountId} tak punya binding aktif");
                }

                $membership = $this->directory->membershipFor($binding->memberId, $block->sequence);

                if ($membership === null) {
                    return RuleResult::fail(Rule::RecipientResolvable, "binding {$binding->bindingId} menunjuk member yang tak dikenal");
                }

                // Berlaku untuk SETIAP baris credit, termasuk baris fee. Kalau
                // baris fee dikecualikan, account fee jadi tujuan yang tak
                // pernah diperiksa siapa pemiliknya.
                if ($binding->memberId !== $credit->memberId) {
                    return RuleResult::fail(
                        Rule::RecipientResolvable,
                        "credit ke {$credit->accountId} mengklaim member {$credit->memberId}, binding-nya milik {$binding->memberId}",
                    );
                }
            }
        }

        return RuleResult::pass(Rule::RecipientResolvable);
    }

    private function rule08(PoolBlock $block, LedgerState $state): RuleResult
    {
        $expected = [];

        foreach ($block->transactions as $tx) {
            $account = $state->account($tx->subjectAccountId);
            $current = $expected[$tx->subjectAccountId]
                ?? ($account?->accountSeq ?? null);

            if ($tx->action === Action::AccountOpen) {
                if ($tx->accountSeq !== 0) {
                    return RuleResult::fail(Rule::AccountSeqContinuous, "account_open {$tx->subjectAccountId} ber-account_seq {$tx->accountSeq}, wajib 0");
                }
            } else {
                if ($current === null) {
                    return RuleResult::fail(Rule::AccountSeqContinuous, "account {$tx->subjectAccountId} belum dibuka");
                }

                if ($tx->accountSeq !== $current + 1) {
                    return RuleResult::fail(
                        Rule::AccountSeqContinuous,
                        "account {$tx->subjectAccountId} menunggu seq ".($current + 1).", dapat {$tx->accountSeq}",
                    );
                }
            }

            $expected[$tx->subjectAccountId] = $tx->accountSeq;

            // Kontinuitas `account_seq` di atas berlaku untuk SEMUA action —
            // termasuk yang tak ber-intent. Yang di bawah ini (cocokkan cermin
            // dengan intent) hanya berlaku bagi yang memang punya intent.
            if (! $tx->action->authorizedByIntent()) {
                continue;
            }

            // Cermin di transaksi WAJIB cocok intent yang dirujuk. Tanpa cek
            // ini, cermin cuma salinan yang ditulis issuer sendiri — dan
            // seluruh gunanya (urutan per-account yang tak bisa ditegakkan
            // tanpa membuka intent) hilang.
            $signed = $this->intents->resolve($tx->intentRef);

            if ($signed === null) {
                return RuleResult::fail(Rule::AccountSeqContinuous, "intent {$tx->intentRef} tidak dapat di-resolve");
            }

            $intent = $signed->intent;
            $mismatch = match (true) {
                $intent->accountSeq !== $tx->accountSeq => 'account_seq',
                $intent->accountId !== $tx->subjectAccountId => 'account_id',
                $intent->memberId !== $tx->subjectMemberId => 'member_id',
                $intent->walletBindingRef !== $tx->subjectBindingRef => 'wallet_binding_ref',
                default => null,
            };

            if ($mismatch !== null) {
                return RuleResult::fail(Rule::AccountSeqContinuous, "cermin `{$mismatch}` transaksi tidak cocok intent {$tx->intentRef}");
            }
        }

        return RuleResult::pass(Rule::AccountSeqContinuous);
    }

    private function rule09(PoolBlock $block): RuleResult
    {
        foreach ($block->transactions as $tx) {
            if (! $tx->shapeValidForAction()) {
                return RuleResult::fail(Rule::DebitEqualsCredit, "bentuk debit/credit tidak sah utk action `{$tx->action->value}`");
            }
        }

        return RuleResult::pass(Rule::DebitEqualsCredit);
    }

    private function rule10(PoolBlock $block): RuleResult
    {
        foreach ($block->transactions as $tx) {
            if ($tx->action === Action::Mint) {
                $failure = $this->checkMintReserveEffect($tx);

                if ($failure !== null) {
                    return $failure;
                }

                continue;
            }

            if ($tx->action === Action::RedemptionCommit) {
                $allocationId = $tx->reserveEffect['allocation_id'] ?? null;
                $allocation = is_string($allocationId) ? $this->reserve->allocation($allocationId) : null;

                if ($allocation === null) {
                    return RuleResult::fail(Rule::ReserveEffectValid, 'redemption_commit tanpa allocation yang dapat di-resolve');
                }

                // Liability yang diturunkan tidak boleh melebihi yang pernah
                // diterbitkan di atas allocation itu — kalau boleh, redemption
                // menciptakan ruang mint yang tak pernah ada backing-nya.
                if (! $allocation->issuedLiability->atLeast($tx->totalDebits())) {
                    return RuleResult::fail(
                        Rule::ReserveEffectValid,
                        "redemption_commit menurunkan liability melebihi issued_liability allocation {$allocation->allocationId}",
                    );
                }
            }
        }

        return RuleResult::pass(Rule::ReserveEffectValid);
    }

    private function checkMintReserveEffect(LedgerTransaction $tx): ?RuleResult
    {
        $allocationId = $tx->reserveEffect['allocation_id'] ?? null;
        $mintAuthId = $tx->reserveEffect['mint_authorization_id'] ?? null;

        if (! is_string($allocationId) || ! is_string($mintAuthId)) {
            return RuleResult::fail(Rule::ReserveEffectValid, 'mint tanpa allocation_id/mint_authorization_id di reserve_effect');
        }

        $allocation = $this->reserve->allocation($allocationId);

        if ($allocation === null || ! $allocation->isActive()) {
            return RuleResult::fail(Rule::ReserveEffectValid, "allocation {$allocationId} tidak dapat di-resolve atau tidak active");
        }

        $auth = $this->reserve->mintAuthorization($mintAuthId);

        if ($auth === null) {
            return RuleResult::fail(Rule::ReserveEffectValid, "mint authorization {$mintAuthId} tidak dapat di-resolve");
        }

        // Otorisasi wajib untuk allocation INI. Tanpa cek ini, satu otorisasi
        // yang sah bisa dipakai menguras allocation mana pun milik issuer lain.
        if (! $auth->authorizes($allocation)) {
            return RuleResult::fail(Rule::ReserveEffectValid, "mint authorization {$mintAuthId} bukan untuk allocation {$allocationId}");
        }

        if (! $auth->creditsMatchLiability()) {
            return RuleResult::fail(Rule::ReserveEffectValid, "mint authorization {$mintAuthId}: metal credit tidak sama dengan kenaikan liability");
        }

        $minted = $tx->totalCredits();

        if (! $auth->liabilityIncrease->equals($minted)) {
            return RuleResult::fail(
                Rule::ReserveEffectValid,
                "mint {$minted} tidak sama dengan liability_increase {$auth->liabilityIncrease} di otorisasinya",
            );
        }

        // Inti aturan #10: `remaining()`, bukan `allocated`. Memakai `allocated`
        // berarti allocation yang sama bisa di-mint berulang kali sampai
        // liability berlipat di atas logam yang sama.
        if (! $allocation->canMint($minted)) {
            return RuleResult::fail(
                Rule::ReserveEffectValid,
                "mint {$minted} melebihi sisa allocation {$allocationId} ({$allocation->remaining()})",
            );
        }

        return null;
    }

    private function rule11(PoolBlock $block): RuleResult
    {
        foreach ($block->transactions as $tx) {
            if (! $this->policy->available($tx->policyBundleHash)) {
                return RuleResult::fail(Rule::PolicyAndFeeChannel, "policy bundle {$tx->policyBundleHash} tidak tersedia");
            }

            $mode = $this->policy->settlementModeFor($tx->policyBundleHash);

            if ($mode === null) {
                return RuleResult::fail(Rule::PolicyAndFeeChannel, "settlement_mode tidak diketahui utk policy {$tx->policyBundleHash}");
            }

            $hasNetworkFeeCredit = false;

            foreach ($tx->credits as $credit) {
                if ($credit->role === CreditRole::AssetNetworkFee) {
                    $hasNetworkFeeCredit = true;
                    break;
                }
            }

            $hasFiatFee = $tx->fiatFeeRefs !== [];

            // EXACTLY-ONE. Versi awal aturan #11 cuma menuntut "yang hadir cocok
            // policy", dan itu membuka double-charge: fee DLabs yang sama
            // ditagih sebagai gram DAN sebagai fiat.
            $ok = match ($mode) {
                SettlementCommit::MODE_ASSET_CREDIT => ! $hasFiatFee,
                SettlementCommit::MODE_FIAT_ISSUER_BATCH, SettlementCommit::MODE_FIAT_DIRECT => ! $hasNetworkFeeCredit,
                default => false,
            };

            if (! $ok) {
                return RuleResult::fail(Rule::PolicyAndFeeChannel, "kanal fee tidak eksklusif utk mode `{$mode}`");
            }
        }

        return RuleResult::pass(Rule::PolicyAndFeeChannel);
    }

    private function rule12(PoolBlock $block, LedgerState $state): RuleResult
    {
        $seenIntents = [];
        $seenTxIds = [];

        foreach ($block->transactions as $tx) {
            $txId = $tx->txId();

            // Duplikat DI DALAM block harus ikut tertangkap: state hanya tahu
            // yang sudah diterapkan, sedangkan block yang memuat transaksi
            // kembar belum pernah menyentuh state sama sekali.
            if ($state->hasSeenIntent($tx->intentRef) || isset($seenIntents[$tx->intentRef])) {
                return RuleResult::fail(Rule::NoDuplicateIds, "intent_id {$tx->intentRef} sudah pernah dipakai");
            }

            if ($state->hasSeenTx($txId) || isset($seenTxIds[$txId])) {
                return RuleResult::fail(Rule::NoDuplicateIds, "tx_id {$txId} duplikat");
            }

            $seenIntents[$tx->intentRef] = true;
            $seenTxIds[$txId] = true;
        }

        return RuleResult::pass(Rule::NoDuplicateIds);
    }
}
