<?php

namespace Tests\Unit\Wallet\KeyVault;

use App\Wallet\AccountId;
use App\Wallet\KeyVault\BundleCodec;
use App\Wallet\KeyVault\BundlePurpose;
use App\Wallet\KeyVault\SealedBundle;
use App\Wallet\KeyVault\WalletKeyBundle;
use App\Wallet\KeyVault\WalletKeyBundleVault;
use PHPUnit\Framework\TestCase;
use RuntimeException;
use Tests\Unit\Wallet\Concerns\FakeMachineId;

class WalletKeyBundleVaultTest extends TestCase
{
    private string $dir;

    protected function setUp(): void
    {
        parent::setUp();
        $this->dir = sys_get_temp_dir().'/dwallet-vault-'.bin2hex(random_bytes(6));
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

    public function test_bundle_dibuat_dan_dibuka_kembali_dengan_passphrase_yang_sama(): void
    {
        $vault = $this->vault('a');
        $dibuat = $vault->create('frasa-lokal', 1_767_400_000);

        $this->assertTrue($vault->exists());
        $this->assertSame($dibuat->masterSeedHex, $vault->unlock('frasa-lokal')->masterSeedHex);
        $this->assertSame($dibuat->accountId, AccountId::derive($dibuat->publicKeys()['wallet_master_pubkey']));
    }

    public function test_passphrase_salah_ditolak(): void
    {
        $vault = $this->vault('a');
        $vault->create('frasa-lokal', 1_767_400_000);

        $this->expectException(RuntimeException::class);
        $vault->unlock('frasa-lain');
    }

    public function test_envelope_lokal_tak_dapat_dibuka_di_device_lain(): void
    {
        $vault = $this->vault('a');
        $vault->create('frasa-lokal', 1_767_400_000);

        // Berkasnya benar-benar disalin — bukan dibiarkan tak ada, yang akan
        // membuat test ini "lulus" karena file not found dan tak membuktikan
        // apa pun tentang machine binding.
        $sumber = $this->dir.'/a/bundle.json';
        $tujuan = $this->dir.'/b/bundle.json';
        mkdir(dirname($tujuan), 0700, true);
        copy($sumber, $tujuan);
        $this->assertFileExists($tujuan);
        $this->assertSame(file_get_contents($sumber), file_get_contents($tujuan));

        $this->expectException(RuntimeException::class);
        $this->vault('b')->unlock('frasa-lokal');
    }

    public function test_recovery_package_dapat_dibuka_di_device_lain(): void
    {
        $deviceA = $this->vault('a');
        $asli = $deviceA->create('frasa-lokal', 1_767_400_000);

        $paket = $deviceA->exportRecoveryPackage('frasa-lokal', 'frasa-backup');
        $dipulihkan = $this->vault('b')->importRecoveryPackage($paket, 'frasa-backup', 'frasa-lokal-baru');

        // Inilah yang membedakan backup yang berguna dari backup yang cuma ada:
        // ia dibuka di device BERBEDA, keadaan yang justru satu-satunya alasan
        // backup dibuat.
        $this->assertSame($asli->accountId, $dipulihkan->accountId);
        $this->assertSame($asli->masterSeedHex, $dipulihkan->masterSeedHex);
    }

    public function test_recovery_package_tidak_pernah_memuat_spend_key(): void
    {
        $deviceA = $this->vault('a');
        $asli = $deviceA->create('frasa-lokal', 1_767_400_000);
        $paket = $deviceA->exportRecoveryPackage('frasa-lokal', 'frasa-backup');

        $dibuka = BundleCodec::open(SealedBundle::fromJson($paket), 'frasa-backup');

        $this->assertNull($dibuka->spendSeedHex, 'recovery package tak boleh membawa spend key');
        $this->assertStringNotContainsString((string) $asli->spendSeedHex, $paket);
        $this->assertStringNotContainsString($asli->masterSeedHex, $paket, 'master key wajib terenkripsi, bukan plaintext');
    }

    public function test_restore_menerbitkan_spend_key_baru_dan_menaikkan_key_version(): void
    {
        $deviceA = $this->vault('a');
        $asli = $deviceA->create('frasa-lokal', 1_767_400_000);
        $paket = $deviceA->exportRecoveryPackage('frasa-lokal', 'frasa-backup');

        $dipulihkan = $this->vault('b')->importRecoveryPackage($paket, 'frasa-backup', 'frasa-lokal-baru');

        // Spend key lama mungkin sudah ada di tangan orang lain bersama device
        // yang hilang — memakainya kembali berarti memulihkan akses penyerang
        // sekaligus akses holder.
        $this->assertNotSame($asli->spendSeedHex, $dipulihkan->spendSeedHex);
        $this->assertSame($asli->keyVersion + 1, $dipulihkan->keyVersion);
    }

    public function test_envelope_lokal_tak_dapat_diimpor_sebagai_recovery_package(): void
    {
        $deviceA = $this->vault('a');
        $deviceA->create('frasa-lokal', 1_767_400_000);
        $envelopeLokal = file_get_contents($this->dir.'/a/bundle.json');

        $this->expectExceptionMessage('bukan recovery package');
        $this->vault('b')->importRecoveryPackage($envelopeLokal, 'frasa-lokal', 'baru');
    }

    public function test_purpose_ikut_derivasi_sehingga_passphrase_sama_tak_saling_membuka(): void
    {
        $bundle = WalletKeyBundle::generate(1_767_400_000);
        $mesin = new FakeMachineId('mesin-a');

        $lokal = BundleCodec::seal($bundle, 'frasa-sama', BundlePurpose::LocalAtRest, $mesin);

        // Envelope lokal dibaca sebagai recovery package (purpose dipalsukan di
        // metadata) harus GAGAL: purpose ikut ke derivasi wrapping key DAN ke
        // AAD, jadi labelnya tak bisa sekadar diedit.
        $dipalsukan = new SealedBundle(
            $lokal->formatVersion,
            BundlePurpose::RecoveryPackage,
            $lokal->accountId,
            $lokal->walletMasterPubkey,
            $lokal->machineBound,
            $lokal->kdf,
            $lokal->nonceHex,
            $lokal->ciphertextHex,
        );

        $this->expectException(RuntimeException::class);
        BundleCodec::open($dipalsukan, 'frasa-sama');
    }

    public function test_create_kedua_ditolak_karena_itu_account_lain(): void
    {
        $vault = $this->vault('a');
        $vault->create('frasa-lokal', 1_767_400_000);

        // `account_id` diturunkan dari master key, jadi create ulang = account
        // baru yang diam-diam menggantikan yang lama, bersama saldonya.
        $this->expectExceptionMessage('create ulang = account lain');
        $vault->create('frasa-lokal', 1_767_400_100);
    }

    public function test_rotasi_tak_mengubah_account_maupun_master_key(): void
    {
        $vault = $this->vault('a');
        $asli = $vault->create('frasa-lokal', 1_767_400_000);
        $rotated = $vault->rotateSpendKey('frasa-lokal');

        $this->assertSame($asli->accountId, $rotated->accountId);
        $this->assertSame($asli->masterSeedHex, $rotated->masterSeedHex);
        $this->assertNotSame($asli->spendSeedHex, $rotated->spendSeedHex);
        $this->assertSame($asli->spendSeedHex, $asli->spendSeedHex);
    }

    public function test_bundle_menolak_account_id_yang_bukan_turunan_master_pubkey(): void
    {
        $this->expectExceptionMessage('bukan turunan master pubkey');
        new WalletKeyBundle(
            accountId: str_repeat('ab', 32),
            masterSeedHex: bin2hex(random_bytes(32)),
            spendSeedHex: bin2hex(random_bytes(32)),
            recoverySeedHex: null,
            keyVersion: 1,
            createdAt: 1_767_400_000,
        );
    }
}
