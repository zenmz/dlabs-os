<?php

namespace Tests\Unit\DMarketLicensingKit\KeyVault;

use App\Licensing\Canonical;
use App\Licensing\Cert\RootPolicy;
use DLabs\DMarketLicensingKit\KeyVault\EnvelopeDecryptionException;
use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdAdapter;
use DLabs\DMarketLicensingKit\KeyVault\RootCeremonyAggregator;
use DLabs\DMarketLicensingKit\KeyVault\RootShareEnvelope;
use PHPUnit\Framework\TestCase;

/** Gate G5: root 2-of-3 ceremony (Tier-1 machine-bound) + backup/restore Tier-2 (recovery). */
class RootCeremonyTest extends TestCase
{
    private string $tmpDir;

    protected function setUp(): void
    {
        parent::setUp();
        $this->tmpDir = sys_get_temp_dir().'/root-ceremony-test-'.bin2hex(random_bytes(6));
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

    public function test_root_share_generate_open_roundtrip(): void
    {
        $share = new RootShareEnvelope('dlabsos-production-v1', $this->tmpDir.'/A.envelope.json', $this->fakeMachine());
        $envelope = $share->generate('passphrase holder A long enough');

        $unlocked = $share->open('passphrase holder A long enough', 5000);

        $this->assertSame($envelope->publicKeyHex, $unlocked->publicKeyHex);
    }

    public function test_root_share_gagal_dibuka_dengan_passphrase_salah(): void
    {
        $share = new RootShareEnvelope('dlabsos-production-v1', $this->tmpDir.'/A.envelope.json', $this->fakeMachine());
        $share->generate('passphrase holder A long enough');

        $this->expectException(EnvelopeDecryptionException::class);
        $share->open('passphrase salah', 5000);
    }

    public function test_root_share_gagal_dibuka_dari_machine_id_berbeda(): void
    {
        $share = new RootShareEnvelope('dlabsos-production-v1', $this->tmpDir.'/A.envelope.json', $this->fakeMachine('machine-1'));
        $share->generate('passphrase holder A long enough');

        $restored = new RootShareEnvelope('dlabsos-production-v1', $this->tmpDir.'/A.envelope.json', $this->fakeMachine('machine-2'));
        $this->expectException(EnvelopeDecryptionException::class);
        $restored->open('passphrase holder A long enough', 5000);
    }

    public function test_root_share_recovery_export_import_roundtrip(): void
    {
        // Tier-2: backup portable via recovery_secret, TIDAK machine-bound —
        // bisa dipulihkan jadi envelope Tier-1 baru di device lain.
        $original = new RootShareEnvelope('dlabsos-production-v1', $this->tmpDir.'/A.envelope.json', $this->fakeMachine('machine-1'));
        $envelope = $original->generate('passphrase holder A long enough');

        $recoveryPath = $this->tmpDir.'/A.recovery.json';
        $original->exportRecovery('passphrase holder A long enough', 'recovery-secret-A', $recoveryPath, 5000);

        $primaryPath = $this->tmpDir.'/A-new-device.envelope.json';
        $restoredEnvelope = RootShareEnvelope::importFromRecovery(
            recoveryPath: $recoveryPath,
            originalPassphrase: 'passphrase holder A long enough',
            recoverySecret: 'recovery-secret-A',
            newPassphrase: 'passphrase baru holder A long enough',
            machineIdAdapter: $this->fakeMachine('machine-2'),
            networkId: 'dlabsos-production-v1',
            primaryPath: $primaryPath,
        );

        $this->assertSame($envelope->publicKeyHex, $restoredEnvelope->publicKeyHex);

        $restored = new RootShareEnvelope('dlabsos-production-v1', $primaryPath, $this->fakeMachine('machine-2'));
        $unlocked = $restored->open('passphrase baru holder A long enough', 6000);
        $this->assertSame($envelope->publicKeyHex, $unlocked->publicKeyHex);
    }

    public function test_root_share_recovery_gagal_dengan_recovery_secret_salah(): void
    {
        $original = new RootShareEnvelope('dlabsos-production-v1', $this->tmpDir.'/A.envelope.json', $this->fakeMachine());
        $original->generate('passphrase holder A long enough');

        $recoveryPath = $this->tmpDir.'/A.recovery.json';
        $original->exportRecovery('passphrase holder A long enough', 'recovery-secret-A', $recoveryPath, 5000);

        $this->expectException(EnvelopeDecryptionException::class);
        RootShareEnvelope::importFromRecovery(
            recoveryPath: $recoveryPath,
            originalPassphrase: 'passphrase holder A long enough',
            recoverySecret: 'recovery-secret-salah',
            newPassphrase: 'passphrase baru',
            machineIdAdapter: $this->fakeMachine('machine-2'),
            networkId: 'dlabsos-production-v1',
            primaryPath: $this->tmpDir.'/A-new-device.envelope.json',
        );
    }

    public function test_ceremony_2_dari_3_lulus_threshold(): void
    {
        $shares = [];
        $rootKeys = [];
        foreach (['A', 'B', 'C'] as $holder) {
            $share = new RootShareEnvelope('dlabsos-production-v1', $this->tmpDir."/{$holder}.envelope.json", $this->fakeMachine());
            $envelope = $share->generate("passphrase holder {$holder} long enough");
            $shares[$holder] = $share;
            $rootKeys[] = ['key_id' => $holder, 'pubkey' => $envelope->publicKeyHex];
        }

        $policy = new RootPolicy('dlabsos-production-v1', 1, $rootKeys, threshold: 2, validFrom: 1000, validUntil: null);
        $signingBytes = $policy->signingBytes();

        $sigA = $shares['A']->open('passphrase holder A long enough', 5000)->sign($signingBytes);
        $sigB = $shares['B']->open('passphrase holder B long enough', 5000)->sign($signingBytes);

        $aggregated = RootCeremonyAggregator::aggregate(
            [['key_id' => 'A', 'signature' => $sigA], ['key_id' => 'B', 'signature' => $sigB]],
            $rootKeys,
            $signingBytes,
        );

        $this->assertCount(2, $aggregated);
        $this->assertTrue($policy->verifyThresholdSignatures($aggregated, $signingBytes));
    }

    public function test_ceremony_1_dari_3_gagal_threshold(): void
    {
        $shareA = new RootShareEnvelope('dlabsos-production-v1', $this->tmpDir.'/A.envelope.json', $this->fakeMachine());
        $envelopeA = $shareA->generate('passphrase holder A long enough');

        $pubB = bin2hex(random_bytes(32));
        $pubC = bin2hex(random_bytes(32));
        $rootKeys = [
            ['key_id' => 'A', 'pubkey' => $envelopeA->publicKeyHex],
            ['key_id' => 'B', 'pubkey' => $pubB],
            ['key_id' => 'C', 'pubkey' => $pubC],
        ];

        $policy = new RootPolicy('dlabsos-production-v1', 1, $rootKeys, threshold: 2, validFrom: 1000, validUntil: null);
        $signingBytes = $policy->signingBytes();

        $sigA = $shareA->open('passphrase holder A long enough', 5000)->sign($signingBytes);

        $aggregated = RootCeremonyAggregator::aggregate(
            [['key_id' => 'A', 'signature' => $sigA]],
            $rootKeys,
            $signingBytes,
        );

        $this->assertCount(1, $aggregated);
        $this->assertFalse($policy->verifyThresholdSignatures($aggregated, $signingBytes));
    }

    public function test_aggregator_mengabaikan_field_ekstra_di_luar_key_id_dan_signature(): void
    {
        // Kontrak struktural: aggregator HANYA baca {key_id,signature} dari tiap entry —
        // buktikan field ekstra siluman (mis. "private_key") tak mempengaruhi hasil sama
        // sekali (bukan dibaca, bukan bikin gagal) — hanya key_id+signature yang relevan.
        $seedHex = bin2hex(random_bytes(32));
        $keypair = Canonical::keypairFromSeed($seedHex);
        $signingBytes = 'arbitrary-payload-bytes';
        $signature = Canonical::sign($signingBytes, $seedHex);

        $entryWithExtraField = [
            'key_id' => 'A',
            'signature' => $signature,
            'private_key' => 'FIELD-INI-TAK-BOLEH-DIBACA-SAMA-SEKALI',
        ];

        $aggregated = RootCeremonyAggregator::aggregate(
            [$entryWithExtraField],
            [['key_id' => 'A', 'pubkey' => $keypair['public_hex']]],
            $signingBytes,
        );

        $this->assertSame([['key_id' => 'A', 'signature' => $signature]], $aggregated);
    }
}
