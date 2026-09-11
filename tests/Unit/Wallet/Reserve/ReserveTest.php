<?php

namespace Tests\Unit\Wallet\Reserve;

use App\Wallet\Amount\FineMg;
use App\Wallet\Reserve\CustodyStatus;
use App\Wallet\Reserve\MintAuthorization;
use App\Wallet\Reserve\ReserveAllocation;
use App\Wallet\Reserve\ReserveLotAttestation;
use PHPUnit\Framework\TestCase;

/**
 * Struktur reserve: lot fisik, allocation, dan otorisasi mint. Yang diuji di
 * sini persamaan-persamaan yang menjaga tak ada kewajiban yang terbit tanpa
 * logam di baliknya.
 */
class ReserveTest extends TestCase
{
    private function allocation(int $allocated, int $issued, int $lock = 0, string $status = ReserveAllocation::STATUS_ACTIVE): ReserveAllocation
    {
        return new ReserveAllocation(
            allocationId: 'allocation_a_17',
            lotId: 'lot_001',
            issuerId: 'issuer_a',
            assetSpecId: 'assetspec_gold_995_v1',
            allocated: FineMg::of($allocated),
            issuedLiability: FineMg::of($issued),
            activeLock: FineMg::of($lock),
            status: $status,
            sequence: 12,
            signatures: ['allocation_authority' => 'authority_1', 'custodian' => 'custodian_1'],
        );
    }

    public function test_remaining_adalah_allocated_dikurangi_liability_dan_lock(): void
    {
        $this->assertSame(3_000, $this->allocation(10_000, 6_000, 1_000)->remaining()->toInt());
    }

    public function test_liability_adalah_kebutuhan_saat_ini_bukan_counter_kumulatif(): void
    {
        // Redemption menurunkan `issued_liability`, dan ruang mint harus kembali
        // bersamanya. Kalau liability diperlakukan kumulatif, remainder cuma
        // mengecil seumur hidup allocation dan pool berhenti bisa mencetak
        // walau logamnya masih utuh di vault.
        $sesudahMint = $this->allocation(10_000, 8_000);
        $sesudahRedemption = $this->allocation(10_000, 3_000);

        $this->assertSame(2_000, $sesudahMint->remaining()->toInt());
        $this->assertSame(7_000, $sesudahRedemption->remaining()->toInt());
    }

    public function test_can_mint_menolak_yang_melebihi_sisa(): void
    {
        $allocation = $this->allocation(10_000, 6_000, 1_000);

        $this->assertTrue($allocation->canMint(FineMg::of(3_000)));
        $this->assertFalse($allocation->canMint(FineMg::of(3_001)));
    }

    public function test_allocation_tak_active_tidak_bisa_di_mint(): void
    {
        $this->assertFalse(
            $this->allocation(10_000, 0, 0, ReserveAllocation::STATUS_SUSPENDED)->canMint(FineMg::of(1)),
        );
    }

    public function test_backing_holds_menangkap_liability_melebihi_alokasi(): void
    {
        $this->assertTrue($this->allocation(10_000, 9_000, 1_000)->backingHolds());
        $this->assertFalse($this->allocation(10_000, 9_500, 1_000)->backingHolds());
    }

    public function test_lot_bonded_bukan_eligible_reserve(): void
    {
        // Penegak mekanis invariant #2: lot yang menopang QuorumBond bukan
        // backing liability holder. Tanpa nilai enum tersendiri, satu lot
        // menopang dua klaim sekaligus.
        $this->assertTrue(CustodyStatus::Eligible->countsAsEligibleReserve());
        $this->assertFalse(CustodyStatus::Bonded->countsAsEligibleReserve());

        foreach (CustodyStatus::cases() as $status) {
            if ($status !== CustodyStatus::Eligible) {
                $this->assertFalse($status->eligibleForRedemption(), "{$status->value} tak boleh dipilih untuk fulfillment redemption");
            }
        }
    }

    public function test_fine_mass_harus_konsisten_dengan_gross_dan_fineness(): void
    {
        $lot = fn (int $fine) => new ReserveLotAttestation(
            lotId: 'lot_001',
            assetSpecId: 'assetspec_gold_995_v1',
            barOrPackageSerials: ['SN-0001'],
            grossMass: FineMg::of(1_000_000),
            finenessPpm: 995_000,
            fineMilligram: FineMg::of($fine),
            assayMethod: 'fire_assay',
            assayReportHash: str_repeat('c3', 32),
            assayerCertRef: 'assayercert_lab_1',
            custodianId: 'custodian_1',
            vaultLocationRef: 'vault_utama',
            custodyStatus: CustodyStatus::Eligible,
            receivedAt: 1_767_225_600,
            signatures: ['assayer' => 'a1', 'custodian' => 'c1', 'allocation_authority' => 'aa1'],
        );

        $this->assertTrue($lot(995_000)->fineMassConsistent());
        // Diklaim lebih banyak dari yang bisa dibuktikan assay.
        $this->assertFalse($lot(995_001)->fineMassConsistent());
    }

    public function test_bukti_fisik_yang_tak_bisa_diverifikasi_dianggap_hilang(): void
    {
        $lot = new ReserveLotAttestation(
            lotId: 'lot_001',
            assetSpecId: 'assetspec_gold_995_v1',
            barOrPackageSerials: ['SN-0001'],
            grossMass: FineMg::of(1_000_000),
            finenessPpm: 995_000,
            fineMilligram: FineMg::of(995_000),
            assayMethod: 'fire_assay',
            assayReportHash: str_repeat('c3', 32),
            assayerCertRef: 'assayercert_lab_1',
            custodianId: 'custodian_1',
            vaultLocationRef: 'vault_utama',
            custodyStatus: CustodyStatus::Eligible,
            receivedAt: 1_767_225_600,
            signatures: ['assayer' => 'a1', 'custodian' => 'c1', 'allocation_authority' => 'aa1'],
        );

        $this->assertTrue($lot->evidenceResolvable(str_repeat('c3', 32)));
        $this->assertFalse($lot->evidenceResolvable(null), 'dokumen tak ditemukan = bukti hilang, bukan diasumsikan valid');
        $this->assertFalse($lot->evidenceResolvable(str_repeat('d4', 32)));
    }

    public function test_mint_authorization_hanya_mengotorisasi_allocation_yang_ditunjuknya(): void
    {
        $auth = new MintAuthorization(
            mintAuthorizationId: 'mintauth_1',
            allocationId: 'allocation_a_17',
            issuerId: 'issuer_a',
            assetSpecId: 'assetspec_gold_995_v1',
            liabilityIncrease: FineMg::of(1_000),
            metalCredits: [['account_id' => 'acct_budi', 'role' => 'recipient', 'fine_mg' => FineMg::of(1_000)]],
            policyBundleHash: str_repeat('b2', 32),
            signatures: ['allocation_authority' => 'authority_1', 'issuer' => 'issuer_a'],
        );

        $this->assertTrue($auth->authorizes($this->allocation(10_000, 0)));

        $milikIssuerLain = new ReserveAllocation(
            allocationId: 'allocation_a_17',
            lotId: 'lot_001',
            issuerId: 'issuer_b',
            assetSpecId: 'assetspec_gold_995_v1',
            allocated: FineMg::of(10_000),
            issuedLiability: FineMg::zero(),
            activeLock: FineMg::zero(),
            status: ReserveAllocation::STATUS_ACTIVE,
            sequence: 12,
            signatures: ['allocation_authority' => 'authority_1', 'custodian' => 'custodian_1'],
        );

        $this->assertFalse($auth->authorizes($milikIssuerLain), 'otorisasi tak boleh berlaku utk allocation issuer lain');
    }

    public function test_seluruh_metal_credit_termasuk_fee_harus_sama_dengan_kenaikan_liability(): void
    {
        $auth = fn (int $liability) => new MintAuthorization(
            mintAuthorizationId: 'mintauth_1',
            allocationId: 'allocation_a_17',
            issuerId: 'issuer_a',
            assetSpecId: 'assetspec_gold_995_v1',
            liabilityIncrease: FineMg::of($liability),
            metalCredits: [
                ['account_id' => 'acct_budi', 'role' => 'recipient', 'fine_mg' => FineMg::of(9_990)],
                ['account_id' => 'acct_dlabs', 'role' => 'asset_network_fee', 'fine_mg' => FineMg::of(10)],
            ],
            policyBundleHash: str_repeat('b2', 32),
            signatures: ['allocation_authority' => 'authority_1', 'issuer' => 'issuer_a'],
        );

        $this->assertTrue($auth(10_000)->creditsMatchLiability());

        // Fee dikecualikan dari kenaikan liability: tiap mint menerbitkan
        // kewajiban lebih kecil dari logam yang beredar, dan selisihnya
        // menumpuk diam-diam sebagai supply tanpa backing.
        $this->assertFalse($auth(9_990)->creditsMatchLiability());
    }
}
