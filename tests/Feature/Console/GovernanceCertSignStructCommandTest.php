<?php

namespace Tests\Feature\Console;

use App\Licensing\Canonical;
use App\Licensing\Capability;
use App\Licensing\Cert\OperationalSignerCert;
use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdResolver;
use DLabs\DMarketLicensingKit\KeyVault\RootShareEnvelope;
use DLabs\DMarketLicensingKit\KeyVault\Support\KeyVaultPaths;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\Feature\Licensing\Concerns\BuildsLicenseFixtures;
use Tests\TestCase;

/**
 * governance:cert:sign-struct — buka root share holder & tandatangani
 * struct cert (BEDA dari governance:root:sign-share yang menandatangani
 * AuthorityEvent). Root share dibuat sungguhan di storage_path() real
 * (holder unik per test) — pola sama RootBootstrapControllerTest, cleanup
 * di tearDown.
 */
class GovernanceCertSignStructCommandTest extends TestCase
{
    use BuildsLicenseFixtures;
    use RefreshDatabase;

    private string $holder;

    private string $payloadFile;

    private string $passphrase = 'test-sign-struct-passphrase-2026';

    private string $pubkeyHex;

    protected function setUp(): void
    {
        parent::setUp();

        $this->holder = 'sign-struct-test-'.uniqid();
        $this->payloadFile = sys_get_temp_dir().'/test-cert-fields-'.uniqid().'.json';

        $path = KeyVaultPaths::rootShare($this->holder);
        $share = new RootShareEnvelope('dlabsos-production-v1', $path, MachineIdResolver::detect());
        $envelope = $share->generate($this->passphrase);
        $this->pubkeyHex = $envelope->publicKeyHex;
    }

    protected function tearDown(): void
    {
        @unlink($this->payloadFile);
        @unlink(KeyVaultPaths::rootShare($this->holder));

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
            'root_epoch' => 1,
        ];
    }

    public function test_happy_path_cetak_signature_valid(): void
    {
        $fields = $this->fields();
        file_put_contents($this->payloadFile, json_encode($fields));

        $struct = new OperationalSignerCert(
            $fields['network_id'], $fields['cert_id'], $fields['holder_pubkey'],
            $fields['capabilities'], $fields['product_scope'], $fields['quota'],
            $fields['not_before'], $fields['not_after'], $fields['root_epoch'], [],
            $fields['schema_version'],
        );

        // Ed25519 deterministik — buka envelope yang sama di test utk dapat
        // signature YANG SEHARUSNYA dicetak command, lalu cek muncul di
        // output (expectsOutputToContain — Mockery buffer PendingCommand tak
        // bisa dibaca ulang lewat Artisan::output(), lihat dokumentasi
        // Illuminate\Testing\PendingCommand::mockConsoleOutput()). SENGAJA
        // cuma satu expectsOutputToContain (signature — cukup unik/spesifik,
        // 128 hex char): pasang expectsOutputToContain($holder) SEKALIGUS
        // bikin flaky-false-negative — Mockery merutekan tiap panggilan
        // doWrite ke ekspektasi substring PERTAMA yang match & terdaftar
        // lebih dulu, jadi baris JSON (yang memuat ISI holder & signature
        // bersamaan) "dicuri" ekspektasi holder, ekspektasi signature tak
        // pernah ditandai terpenuhi walau sungguhan ada di output.
        $share = new RootShareEnvelope('dlabsos-production-v1', KeyVaultPaths::rootShare($this->holder), MachineIdResolver::detect());
        $unlocked = $share->open($this->passphrase, time());
        $expectedSignature = $unlocked->sign($struct->signingBytes());

        $this->assertTrue(Canonical::verify($struct->signingBytes(), $expectedSignature, $this->pubkeyHex));

        $this->artisan('governance:cert:sign-struct', [
            'cert-type' => 'operational-signer',
            'holder' => $this->holder,
            '--payload-file' => $this->payloadFile,
        ])
            ->expectsQuestion("Passphrase root share holder \"{$this->holder}\"", $this->passphrase)
            ->expectsOutputToContain($expectedSignature)
            ->assertSuccessful();
    }

    public function test_holder_tak_ada_ditolak(): void
    {
        file_put_contents($this->payloadFile, json_encode($this->fields()));

        $this->artisan('governance:cert:sign-struct', [
            'cert-type' => 'operational-signer',
            'holder' => 'holder-tak-pernah-ada-'.uniqid(),
            '--payload-file' => $this->payloadFile,
        ])->assertFailed();
    }

    public function test_field_wajib_hilang_ditolak(): void
    {
        file_put_contents($this->payloadFile, json_encode(['cert_id' => '#OSC-TEST-02']));

        $this->artisan('governance:cert:sign-struct', [
            'cert-type' => 'operational-signer',
            'holder' => $this->holder,
            '--payload-file' => $this->payloadFile,
        ])->assertFailed();
    }

    public function test_cert_type_tak_dikenal_ditolak(): void
    {
        file_put_contents($this->payloadFile, json_encode($this->fields()));

        $this->artisan('governance:cert:sign-struct', [
            'cert-type' => 'bukan-tipe-valid',
            'holder' => $this->holder,
            '--payload-file' => $this->payloadFile,
        ])->assertFailed();
    }
}
