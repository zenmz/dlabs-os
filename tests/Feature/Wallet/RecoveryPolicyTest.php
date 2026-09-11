<?php

namespace Tests\Feature\Wallet;

use App\Wallet\Holder\RecoveryPolicy;
use App\Wallet\KeyVault\WalletKeyBundle;
use DLabs\DWalletIssuerKit\Issuance\IssuanceRejected;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\Feature\Wallet\Concerns\BuildsIssuanceScenario;
use Tests\TestCase;

/**
 * **Sebuah wallet tidak boleh aktif tanpa setidaknya satu jalur recovery yang
 * bisa dieksekusi** (32-wallet-mechanism.md).
 *
 * Ditolak **saat binding** dan bukan belakangan, karena setelah wallet aktif tak
 * ada lagi tempat yang wajar untuk menolaknya: yang tersisa cuma holder yang
 * suatu hari kehilangan akses dan menemukan bahwa jalur pemulihannya memang tak
 * pernah ada.
 */
class RecoveryPolicyTest extends TestCase
{
    use BuildsIssuanceScenario, RefreshDatabase;

    protected function setUp(): void
    {
        parent::setUp();
        $this->bootIssuance();
    }

    private function daftarDengan(RecoveryPolicy $policy): void
    {
        $request = $this->request();
        [$master, $member] = $this->signatures($request);

        $this->service()->register($request, $master, $member, $policy, 'sig', ['a', 'b'], 1_767_400_200);
    }

    public function test_tanpa_recovery_key_tapi_ada_guardian_quorum_diterima(): void
    {
        // Kontrol pembanding: kalau semua ditolak, test penolakan di bawah tak
        // membuktikan apa pun.
        $this->daftarDengan($this->recoveryPolicy(recoveryKeyEnrolled: false, guardianQuorum: 2, guardianCount: 3));

        $this->assertDatabaseHas('dwallet_bindings', ['account_id' => $this->bundle->accountId]);
    }

    public function test_tanpa_recovery_key_dan_tanpa_guardian_ditolak(): void
    {
        try {
            $this->daftarDengan($this->recoveryPolicy(recoveryKeyEnrolled: false, guardianQuorum: 0, guardianCount: 0));
            $this->fail('wallet tanpa satu pun jalur recovery seharusnya ditolak');
        } catch (IssuanceRejected $e) {
            $this->assertSame(IssuanceRejected::NO_EXECUTABLE_RECOVERY_PATH, $e->reason);
        }

        $this->assertDatabaseCount('dwallet_bindings', 0);
    }

    public function test_quorum_lebih_besar_dari_jumlah_guardian_ditolak(): void
    {
        // Bentuk paling berbahaya: jalurnya TERLIHAT terdaftar (ada guardian, ada
        // quorum) tapi tak akan pernah bisa dijalankan — dan itu baru ketahuan
        // saat holder benar-benar kehilangan akses.
        try {
            $this->daftarDengan($this->recoveryPolicy(recoveryKeyEnrolled: false, guardianQuorum: 5, guardianCount: 3));
            $this->fail('quorum yang tak mungkin dipenuhi seharusnya ditolak');
        } catch (IssuanceRejected $e) {
            $this->assertSame(IssuanceRejected::NO_EXECUTABLE_RECOVERY_PATH, $e->reason);
        }
    }

    public function test_policy_untuk_account_lain_ditolak(): void
    {
        $lain = WalletKeyBundle::generate(1_767_400_500);

        try {
            $this->daftarDengan($this->recoveryPolicy(accountId: $lain->accountId));
            $this->fail('policy milik account lain seharusnya ditolak');
        } catch (IssuanceRejected $e) {
            $this->assertSame(IssuanceRejected::RECOVERY_POLICY_MISMATCH, $e->reason);
        }
    }

    public function test_policy_tersimpan_beserta_versinya(): void
    {
        $this->daftarDengan($this->recoveryPolicy());

        $this->assertDatabaseHas('dwallet_recovery_policies', [
            'policy_id' => 'recoverypolicy_budi_v1',
            'account_id' => $this->bundle->accountId,
            'version' => 1,
            'guardian_quorum' => 2,
        ]);
    }
}
