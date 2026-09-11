<?php

namespace Tests\Feature\Console;

use App\Licensing\Capability;
use App\Licensing\Cert\OperationalSignerCert;
use App\Models\Setting;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\Feature\Licensing\Concerns\BuildsLicenseFixtures;
use Tests\TestCase;

/**
 * governance:cert:aggregate-struct — langkah 2 (setelah sign-struct
 * dijalankan tiap holder, offline). Non-interaktif, jadi diuji langsung
 * lewat Artisan (beda dari sign-struct yang minta passphrase/recovery
 * secret via prompt).
 */
class GovernanceCertAggregateStructCommandTest extends TestCase
{
    use BuildsLicenseFixtures;
    use RefreshDatabase;

    private const int ROOT_EPOCH = 1;

    private const array ROOT_SEEDS = [1, 2, 3];

    private string $payloadFile;

    private string $signaturesFile;

    private string $outFile;

    protected function setUp(): void
    {
        parent::setUp();

        // Command inject RootPolicyStore (konkret, DB-backed) langsung — seed
        // Setting row supaya ->current() balikin fixture ini.
        $policy = $this->rootPolicy(self::ROOT_EPOCH, self::ROOT_SEEDS, threshold: 2);
        Setting::updateOrCreate(['key' => 'licensing_root_policy'], ['value' => [
            'epoch' => self::ROOT_EPOCH,
            'root_keys' => $policy->rootKeys,
            'threshold' => $policy->threshold,
            'valid_from' => $policy->validFrom,
            'valid_until' => $policy->validUntil,
        ]]);

        $this->payloadFile = sys_get_temp_dir().'/test-cert-fields-'.uniqid().'.json';
        $this->signaturesFile = sys_get_temp_dir().'/test-cert-signatures-'.uniqid().'.json';
        $this->outFile = sys_get_temp_dir().'/test-cert-out-'.uniqid().'.json';
    }

    protected function tearDown(): void
    {
        foreach ([$this->payloadFile, $this->signaturesFile, $this->outFile] as $f) {
            @unlink($f);
        }

        parent::tearDown();
    }

    private function fields(): array
    {
        return [
            'network_id' => 'dlabsos-production-v1',
            'schema_version' => 1,
            'cert_id' => '#OSC-TEST-01',
            'holder_pubkey' => $this->keypair(10)['public_hex'],
            // Nilai kanonik `App\Licensing\Capability`. Fixture lama memakai
            // 'issue'/'renew' — dan lolos, karena jalur CLI ini dulu tak
            // memvalidasi apa pun sampai cert ikut ditandatangani root.
            'capabilities' => [Capability::LicenseIssue->value, Capability::LicenseRenew->value],
            'product_scope' => ['*'],
            'quota' => null,
            'not_before' => 1000,
            'not_after' => 999999999,
            'root_epoch' => self::ROOT_EPOCH,
        ];
    }

    private function signingBytesFor(array $fields): string
    {
        return (new OperationalSignerCert(
            $fields['network_id'], $fields['cert_id'], $fields['holder_pubkey'],
            $fields['capabilities'], $fields['product_scope'], $fields['quota'],
            $fields['not_before'], $fields['not_after'], $fields['root_epoch'], [],
            $fields['schema_version'],
        ))->signingBytes();
    }

    public function test_threshold_terpenuhi_hasilkan_payload_cert_issue(): void
    {
        $fields = $this->fields();
        file_put_contents($this->payloadFile, json_encode($fields));

        $signingBytes = $this->signingBytesFor($fields);
        file_put_contents($this->signaturesFile, json_encode($this->rootSign([1, 2], $signingBytes)));

        $this->artisan('governance:cert:aggregate-struct', [
            'cert-type' => 'operational-signer',
            '--payload-file' => $this->payloadFile,
            '--signatures-file' => $this->signaturesFile,
            '--out' => $this->outFile,
        ])->assertSuccessful();

        $this->assertFileExists($this->outFile);
        $result = json_decode(file_get_contents($this->outFile), true);

        $this->assertSame('operational-signer', $result['cert_type']);
        $this->assertSame('#OSC-TEST-01', $result['cert']['cert_id']);
        $this->assertCount(2, $result['cert']['root_signatures']);
        $this->assertEqualsCanonicalizing(['r1', 'r2'], array_column($result['cert']['root_signatures'], 'key_id'));
    }

    public function test_threshold_kurang_gagal_tanpa_menulis_out(): void
    {
        $fields = $this->fields();
        file_put_contents($this->payloadFile, json_encode($fields));

        $signingBytes = $this->signingBytesFor($fields);
        file_put_contents($this->signaturesFile, json_encode($this->rootSign([1], $signingBytes)));

        $this->artisan('governance:cert:aggregate-struct', [
            'cert-type' => 'operational-signer',
            '--payload-file' => $this->payloadFile,
            '--signatures-file' => $this->signaturesFile,
            '--out' => $this->outFile,
        ])->assertFailed();

        $this->assertFileDoesNotExist($this->outFile);
    }

    public function test_cert_type_tak_dikenal_ditolak(): void
    {
        file_put_contents($this->payloadFile, json_encode($this->fields()));
        file_put_contents($this->signaturesFile, json_encode([]));

        $this->artisan('governance:cert:aggregate-struct', [
            'cert-type' => 'bukan-tipe-valid',
            '--payload-file' => $this->payloadFile,
            '--signatures-file' => $this->signaturesFile,
        ])->assertFailed();
    }
}
