<?php

namespace Tests\Unit\DMarketLicensingKit\KeyVault;

use DLabs\DMarketLicensingKit\KeyVault\EnvelopeDecryptionException;
use DLabs\DMarketLicensingKit\KeyVault\FailedAttemptTracker;
use DLabs\DMarketLicensingKit\KeyVault\HotKeyVault;
use DLabs\DMarketLicensingKit\KeyVault\KeyEnvelope;
use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdAdapter;
use PHPUnit\Framework\TestCase;

/** Gate G5: rewrap mempertahankan pubkey; idle-lock; backoff percobaan gagal. */
class HotKeyVaultTest extends TestCase
{
    private string $tmpDir;

    protected function setUp(): void
    {
        parent::setUp();
        $this->tmpDir = sys_get_temp_dir().'/hotkeyvault-test-'.bin2hex(random_bytes(6));
        mkdir($this->tmpDir, 0700, true);
    }

    protected function tearDown(): void
    {
        array_map('unlink', glob($this->tmpDir.'/*') ?: []);
        @rmdir($this->tmpDir);
        parent::tearDown();
    }

    private function fakeMachine(string $id = 'fixed-machine-id'): MachineIdAdapter
    {
        return new class($id) implements MachineIdAdapter
        {
            public function __construct(private string $id) {}

            public function platformNamespace(): string
            {
                return 'test';
            }

            public function current(): string
            {
                return $this->id;
            }
        };
    }

    private function vault(string $machineId = 'fixed-machine-id'): HotKeyVault
    {
        return new HotKeyVault(
            KeyEnvelope::ROLE_OPERATIONAL_ADMIN, 'dlabsos-production-v1',
            $this->tmpDir.'/operational-admin.envelope.json',
            $this->fakeMachine($machineId),
            new FailedAttemptTracker($this->tmpDir.'/operational-admin.attempts.json'),
        );
    }

    public function test_generate_lalu_unlock_mengembalikan_pubkey_sama(): void
    {
        $vault = $this->vault();
        $envelope = $vault->generate('a passphrase that is long enough');

        $unlocked = $vault->unlock('a passphrase that is long enough', 1000);

        $this->assertSame($envelope->publicKeyHex, $unlocked->publicKeyHex);
    }

    public function test_generate_dua_kali_ditolak(): void
    {
        $vault = $this->vault();
        $vault->generate('a passphrase that is long enough');

        $this->expectException(\RuntimeException::class);
        $vault->generate('a passphrase that is long enough');
    }

    public function test_rewrap_mempertahankan_pubkey(): void
    {
        $vault = $this->vault();
        $envelope = $vault->generate('old passphrase long enough here');

        $rewrapped = $vault->rewrap('old passphrase long enough here', 'new passphrase long enough here', 2000);

        $this->assertSame($envelope->publicKeyHex, $rewrapped->publicKeyHex);
        $this->assertNotSame($envelope->cipher->ciphertextHex, $rewrapped->cipher->ciphertextHex);

        $unlocked = $vault->unlock('new passphrase long enough here', 3000);
        $this->assertSame($envelope->publicKeyHex, $unlocked->publicKeyHex);
    }

    public function test_unlock_dgn_passphrase_lama_gagal_setelah_rewrap(): void
    {
        $vault = $this->vault();
        $vault->generate('old passphrase long enough here');
        $vault->rewrap('old passphrase long enough here', 'new passphrase long enough here', 2000);

        $this->expectException(EnvelopeDecryptionException::class);
        $vault->unlock('old passphrase long enough here', 3000);
    }

    public function test_idle_lock_true_setelah_timeout_default_15_menit(): void
    {
        $vault = $this->vault();
        $vault->generate('a passphrase that is long enough');
        $unlocked = $vault->unlock('a passphrase that is long enough', 1000);

        $this->assertSame(1000, $unlocked->unlockedAt);
        $this->assertFalse(HotKeyVault::isIdleLocked(1000, 1000 + 899));
        $this->assertTrue(HotKeyVault::isIdleLocked(1000, 1000 + 900));
    }

    public function test_backoff_setelah_5_kegagalan_beruntun(): void
    {
        $vault = $this->vault();
        $vault->generate('correct passphrase long enough here');

        for ($i = 1; $i <= 5; $i++) {
            try {
                $vault->unlock('wrong passphrase attempt number', 1000 + $i);
            } catch (EnvelopeDecryptionException) {
                // diharapkan
            }
        }

        $this->expectException(\RuntimeException::class);
        $this->expectExceptionMessageMatches('/Terlalu banyak percobaan gagal/');
        $vault->unlock('correct passphrase long enough here', 1006);
    }

    public function test_backoff_reset_setelah_unlock_sukses(): void
    {
        $vault = $this->vault();
        $vault->generate('correct passphrase long enough here');

        for ($i = 1; $i <= 4; $i++) {
            try {
                $vault->unlock('wrong passphrase attempt number', 1000 + $i);
            } catch (EnvelopeDecryptionException) {
                // diharapkan, TAPI baru 4x — di bawah ambang backoff (5)
            }
        }

        // Percobaan ke-5 SUKSES -> counter reset, tidak kena backoff.
        $vault->unlock('correct passphrase long enough here', 1005);

        $unlocked = $vault->unlock('correct passphrase long enough here', 1006);
        $this->assertNotNull($unlocked);
    }

    public function test_machine_id_berbeda_gagal_unlock(): void
    {
        $vaultA = $this->vault('machine-A');
        $vaultA->generate('a passphrase that is long enough');

        $vaultB = new HotKeyVault(
            KeyEnvelope::ROLE_OPERATIONAL_ADMIN, 'dlabsos-production-v1',
            $this->tmpDir.'/operational-admin.envelope.json',
            $this->fakeMachine('machine-B'),
            new FailedAttemptTracker($this->tmpDir.'/operational-admin.attempts.json'),
        );

        $this->expectException(EnvelopeDecryptionException::class);
        $vaultB->unlock('a passphrase that is long enough', 1000);
    }
}
