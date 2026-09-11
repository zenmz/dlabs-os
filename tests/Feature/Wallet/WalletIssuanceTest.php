<?php

namespace Tests\Feature\Wallet;

use App\Wallet\Cert\MembershipCert;
use App\Wallet\Holder\WalletRegistrationRequest;
use App\Wallet\KeyVault\WalletKeyBundle;
use App\Wallet\Store\Models\DirectoryEventRecord;
use App\Wallet\Store\Models\WalletAccountRecord;
use App\Wallet\Store\Models\WalletBindingRecord;
use DLabs\DWalletIssuerKit\Issuance\IssuanceRejected;
use DLabs\DWalletIssuerKit\Store\Models\IssuedTransaction;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\Feature\Wallet\Concerns\BuildsIssuanceScenario;
use Tests\TestCase;

/**
 * Validasi issuer (12-wallet-creation.md §6) diuji dari sisi penyerang: tiap
 * test menyusun registrasi yang seharusnya ditolak lalu menuntut **alasan
 * bernama** yang menolaknya.
 */
class WalletIssuanceTest extends TestCase
{
    use BuildsIssuanceScenario, RefreshDatabase;

    protected function setUp(): void
    {
        parent::setUp();
        $this->bootIssuance();
    }

    private function rejectionReason(callable $fn): string
    {
        try {
            $fn();
        } catch (IssuanceRejected $e) {
            return $e->reason;
        }

        $this->fail('registrasi seharusnya ditolak, tapi diterima');
    }

    public function test_registrasi_sah_menerbitkan_binding_account_dan_receipt(): void
    {
        $receipt = $this->registerHappyPath();

        $this->assertSame($this->bundle->accountId, $receipt->accountId);
        $this->assertDatabaseHas('dwallet_bindings', ['account_id' => $receipt->accountId, 'status' => 'active']);
        $this->assertDatabaseHas('dwallet_accounts', ['account_id' => $receipt->accountId, 'account_seq' => 0]);
        $this->assertDatabaseHas('dwallet_registration_journal', ['request_id' => 'walletreq_0001', 'status' => 'published']);

        $tx = IssuedTransaction::query()->where('subject_account_id', $receipt->accountId)->first();
        $this->assertNotNull($tx);
        $this->assertSame('account_open', $tx->action);
        $this->assertSame($receipt->accountOpenTxRef, $tx->tx_id);
    }

    public function test_directory_mencatat_binding_dan_account_terbuka(): void
    {
        $receipt = $this->registerHappyPath();

        $tipe = DirectoryEventRecord::query()->where('account_id', $receipt->accountId)->pluck('event_type')->all();

        $this->assertContains(DirectoryEventRecord::TYPE_BINDING_ISSUED, $tipe);
        $this->assertContains(DirectoryEventRecord::TYPE_ACCOUNT_OPENED, $tipe);
    }

    public function test_member_tidak_aktif_ditolak(): void
    {
        $lama = $this->views->memberships[$this->memberId];
        $this->views->memberships[$this->memberId] = new MembershipCert(
            memberId: $lama->memberId,
            poolId: $lama->poolId,
            memberIdentityPubkey: $lama->memberIdentityPubkey,
            memberProfileHash: $lama->memberProfileHash,
            endorsementRefs: $lama->endorsementRefs,
            validFrom: $lama->validFrom,
            status: MembershipCert::STATUS_SUSPENDED,
            issuerId: $lama->issuerId,
        );

        $this->assertSame(
            IssuanceRejected::MEMBER_NOT_ACTIVE,
            $this->rejectionReason(fn () => $this->registerHappyPath()),
        );
    }

    public function test_master_signature_dari_kunci_lain_ditolak(): void
    {
        $request = $this->request();
        [, $member] = $this->signatures($request);

        // Pubkey master itu publik — tanpa proof-of-possession, siapa pun bisa
        // mendaftarkan account atas master pubkey orang lain.
        $masterPalsu = $request->signWith(bin2hex(random_bytes(32)));

        $this->assertSame(
            IssuanceRejected::MASTER_PROOF_INVALID,
            $this->rejectionReason(fn () => $this->service()->register(
                $request, $masterPalsu, $member, $this->recoveryPolicy(), 'sig', ['a', 'b'], 1_767_400_200,
            )),
        );
    }

    public function test_member_signature_dari_kunci_lain_ditolak(): void
    {
        $request = $this->request();
        [$master] = $this->signatures($request);
        $memberPalsu = $request->signWith(bin2hex(random_bytes(32)));

        $this->assertSame(
            IssuanceRejected::MEMBER_PROOF_INVALID,
            $this->rejectionReason(fn () => $this->service()->register(
                $request, $master, $memberPalsu, $this->recoveryPolicy(), 'sig', ['a', 'b'], 1_767_400_200,
            )),
        );
    }

    public function test_account_id_yang_bukan_turunan_master_pubkey_ditolak(): void
    {
        $request = new WalletRegistrationRequest(
            requestId: 'walletreq_palsu',
            poolId: $this->poolId,
            memberId: $this->memberId,
            accountId: str_repeat('ab', 32),
            walletMasterPubkey: $this->bundle->publicKeys()['wallet_master_pubkey'],
            activeSpendPubkey: $this->bundle->publicKeys()['active_spend_pubkey'],
            recoveryPolicyRef: 'recoverypolicy_budi_v1',
            transportEndpointIds: [],
            walletLabel: 'Palsu',
            createdAt: 1_767_400_100,
        );

        $this->assertSame(
            IssuanceRejected::ACCOUNT_ID_MISMATCH,
            $this->rejectionReason(fn () => $this->service()->register(
                $request,
                $request->signWith($this->bundle->masterSeedHex),
                $request->signWith($this->memberIdentitySeed),
                $this->recoveryPolicy(),
                'sig', ['a', 'b'], 1_767_400_200,
            )),
        );
    }

    public function test_spend_key_yang_sudah_dipakai_account_lain_ditolak(): void
    {
        $this->registerHappyPath();

        // Bundle baru (account lain) tapi memakai spend key yang sama.
        $lain = WalletKeyBundle::generate(1_767_400_300);
        $keys = $lain->publicKeys();

        $request = new WalletRegistrationRequest(
            requestId: 'walletreq_0002',
            poolId: $this->poolId,
            memberId: $this->memberId,
            accountId: $lain->accountId,
            walletMasterPubkey: $keys['wallet_master_pubkey'],
            activeSpendPubkey: $this->bundle->publicKeys()['active_spend_pubkey'],
            recoveryPolicyRef: 'recoverypolicy_budi_v1',
            transportEndpointIds: [],
            walletLabel: 'Kedua',
            createdAt: 1_767_400_300,
        );

        $this->assertSame(
            IssuanceRejected::SPEND_KEY_IN_USE,
            $this->rejectionReason(fn () => $this->service()->register(
                $request,
                $request->signWith($lain->masterSeedHex),
                $request->signWith($this->memberIdentitySeed),
                $this->recoveryPolicy(accountId: $lain->accountId),
                'sig', ['a', 'b'], 1_767_400_400,
            )),
        );
    }

    public function test_endorsement_kurang_ditolak(): void
    {
        $request = $this->request();
        [$master, $member] = $this->signatures($request);

        $this->assertSame(
            IssuanceRejected::ENDORSEMENT_INSUFFICIENT,
            $this->rejectionReason(fn () => $this->service()->register(
                $request, $master, $member, $this->recoveryPolicy(), 'sig', ['endorsement_rani'], 1_767_400_200,
            )),
        );
    }

    public function test_binding_menyimpan_hanya_public_key(): void
    {
        $receipt = $this->registerHappyPath();
        $binding = WalletBindingRecord::query()->where('account_id', $receipt->accountId)->firstOrFail();

        $baris = json_encode($binding->toArray());

        foreach ([$this->bundle->masterSeedHex, $this->bundle->spendSeedHex, $this->bundle->recoverySeedHex] as $seed) {
            $this->assertStringNotContainsString((string) $seed, $baris);
        }
    }

    public function test_account_terdaftar_dengan_saldo_nol(): void
    {
        $receipt = $this->registerHappyPath();
        $account = WalletAccountRecord::query()->findOrFail($receipt->accountId);

        $this->assertSame(0, $account->total_credits_fine_mg);
        $this->assertSame(0, $account->total_debits_fine_mg);
        $this->assertSame(0, $account->active_locks_fine_mg);
    }
}
