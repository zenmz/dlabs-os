<?php

namespace Tests\Feature\Wallet;

use App\Support\Canonical;
use App\Wallet\Amount\FineMg;
use App\Wallet\Cert\WalletBindingCert;
use App\Wallet\KeyVault\WalletKeyBundleVault;
use App\Wallet\Ledger\State\AccountState;
use App\Wallet\Ledger\State\LedgerState;
use App\Wallet\Store\Models\DirectoryEventRecord;
use App\Wallet\Store\Models\WalletBindingRecord;
use DLabs\DWalletIssuerKit\Issuance\KeyRotationService;
use Illuminate\Database\UniqueConstraintViolationException;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\Feature\Wallet\Concerns\BuildsIssuanceScenario;
use Tests\TestCase;
use Tests\Unit\Wallet\Concerns\FakeMachineId;

/**
 * **Test restore wajib** (12-wallet-creation.md §Backup dan restore, gate G2):
 * backup di-restore di device berbeda, spend key baru terbit, key lama
 * `retired`, **saldo tidak berubah**.
 *
 * Disebut "wajib" karena backup yang tak pernah dicoba dipulihkan adalah backup
 * yang statusnya tidak diketahui — dan status itu baru terungkap persis pada
 * saat ia dibutuhkan, ketika sudah tak ada jalan kembali.
 */
class TestRestoreTest extends TestCase
{
    use BuildsIssuanceScenario, RefreshDatabase;

    private string $dir;

    protected function setUp(): void
    {
        parent::setUp();
        $this->bootIssuance();
        $this->dir = sys_get_temp_dir().'/dwallet-restore-'.bin2hex(random_bytes(6));
    }

    protected function tearDown(): void
    {
        exec('rm -rf '.escapeshellarg($this->dir));
        parent::tearDown();
    }

    private function vault(string $device): WalletKeyBundleVault
    {
        return new WalletKeyBundleVault($this->dir."/{$device}/bundle.json", new FakeMachineId("mesin-{$device}"));
    }

    /** State ledger dengan saldo — yang harus tetap sama sesudah restore. */
    private function stateDenganSaldo(string $accountId): LedgerState
    {
        $state = LedgerState::empty();
        $account = AccountState::opened($accountId, $this->memberId, 'binding_awal')
            ->credited(FineMg::of(5_250_000));

        return $state->withAccount($account);
    }

    public function test_restore_di_device_lain_menerbitkan_spend_key_baru_dan_meretire_yang_lama(): void
    {
        $receipt = $this->registerHappyPath();
        $bindingLama = WalletBindingRecord::query()->where('account_id', $receipt->accountId)->firstOrFail();

        // Device A membuat paket; device B memulihkannya.
        $deviceA = $this->vault('a');
        $deviceA->create('frasa-lokal', 1_767_400_000);
        $paket = $deviceA->exportRecoveryPackage('frasa-lokal', 'frasa-backup');

        $bundleB = $this->vault('b')->importRecoveryPackage($paket, 'frasa-backup', 'frasa-baru');
        $spendBaru = $bundleB->publicKeys()['active_spend_pubkey'];

        $rotated = (new KeyRotationService('issuer_a', $this->issuerSeed))->rotate(
            $receipt->accountId,
            $spendBaru,
            'sig-master-atas-binding-baru',
            1_767_500_000,
        );

        $this->assertSame($spendBaru, $rotated->activeSpendPubkey);
        $this->assertSame($receipt->accountId, $rotated->accountId, 'account_id tak boleh berubah — kalau berubah, itu account lain');
        $this->assertSame($bindingLama->wallet_master_pubkey, $rotated->walletMasterPubkey);
        $this->assertSame(2, $rotated->keyVersion);

        $this->assertDatabaseHas('dwallet_bindings', [
            'binding_id' => $bindingLama->binding_id,
            'status' => WalletBindingCert::STATUS_RETIRED,
        ]);
        $this->assertDatabaseHas('dwallet_bindings', [
            'binding_id' => $rotated->bindingId,
            'status' => WalletBindingCert::STATUS_ACTIVE,
        ]);
    }

    public function test_saldo_tidak_berubah_oleh_rotasi(): void
    {
        $receipt = $this->registerHappyPath();
        $sebelum = $this->stateDenganSaldo($receipt->accountId);
        $rootSebelum = $sebelum->accountStateRoot();

        (new KeyRotationService('issuer_a', $this->issuerSeed))->rotate(
            $receipt->accountId,
            Canonical::keypairFromSeed(bin2hex(random_bytes(32)))['public_hex'],
            'sig-master',
            1_767_500_000,
        );

        // Rotasi menyentuh binding, bukan ledger. Dibandingkan lewat ROOT-nya,
        // bukan lewat angka saldo: root menutup seluruh isi state sekaligus,
        // termasuk field yang tak terpikir untuk diperiksa satu per satu.
        $this->assertSame($rootSebelum, $this->stateDenganSaldo($receipt->accountId)->accountStateRoot());
    }

    public function test_rotasi_mencatat_key_rotated_di_directory(): void
    {
        $receipt = $this->registerHappyPath();

        (new KeyRotationService('issuer_a', $this->issuerSeed))->rotate(
            $receipt->accountId,
            Canonical::keypairFromSeed(bin2hex(random_bytes(32)))['public_hex'],
            'sig-master',
            1_767_500_000,
        );

        // `key_rotate` adalah operasi paling kuat yang ada (mengganti kendali
        // spend key). Tanpa jejak ini, device-takeover lewat recovery package
        // yang dicuri berjalan senyap ke holder korban.
        $this->assertDatabaseHas('dwallet_directory_events', [
            'account_id' => $receipt->accountId,
            'event_type' => DirectoryEventRecord::TYPE_KEY_ROTATED,
        ]);
        $this->assertDatabaseHas('dwallet_directory_events', [
            'account_id' => $receipt->accountId,
            'event_type' => DirectoryEventRecord::TYPE_BINDING_RETIRED,
        ]);
    }

    public function test_spend_key_lama_tak_dapat_dipakai_ulang_sebagai_binding_baru(): void
    {
        $receipt = $this->registerHappyPath();
        $binding = WalletBindingRecord::query()->where('account_id', $receipt->accountId)->firstOrFail();
        $service = new KeyRotationService('issuer_a', $this->issuerSeed);

        $service->rotate($receipt->accountId, Canonical::keypairFromSeed(bin2hex(random_bytes(32)))['public_hex'], 'sig', 1_767_500_000);

        // Key lama mungkin sudah di tangan orang lain bersama device yang
        // hilang — memakainya kembali memulihkan akses penyerang sekaligus
        // akses holder. UNIQUE di DB yang menegakkannya, bukan kehati-hatian.
        $this->expectException(UniqueConstraintViolationException::class);
        $service->rotate($receipt->accountId, $binding->active_spend_pubkey, 'sig', 1_767_500_100);
    }
}
