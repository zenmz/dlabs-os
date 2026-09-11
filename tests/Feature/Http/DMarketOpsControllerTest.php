<?php

namespace Tests\Feature\Http;

use App\Licensing\Capability;
use App\Licensing\Store\Models\StoredAuthorityEvent;
use App\Plugins\DMarketOps\Models\SigningRequest;
use App\Services\P2pService;
use DLabs\DMarketLicensingKit\KeyVault\Support\KeyVaultPaths;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Mockery;
use Tests\Feature\Licensing\Concerns\BuildsRootCeremonyFixtures;
use Tests\TestCase;

/**
 * Antrean signing-request DMarketOps: ajukan (fase 1) → terbitkan (fase 2).
 *
 * Cakupan ceremony plugin pendaftaran key full-atomic dipertahankan penuh di
 * sini, ditambah yang belum pernah teruji sebelumnya: cert release-signer,
 * penandaan `failed` saat ceremony gagal, dan pembersihan envelope per-tipe.
 *
 * Root share sungguhan digenerate ke storage_path() nyata per test (holder
 * unik), dibersihkan di tearDown.
 */
class DMarketOpsControllerTest extends TestCase
{
    use BuildsRootCeremonyFixtures;
    use RefreshDatabase;

    private const string BASE = '/api/plugins/dmarket-ops';

    private const string KEY_PASSPHRASE = 'passphrase-key-ops-uji-2026';

    /** @var string[] path envelope/attempts yang dibuat test, dibersihkan di tearDown */
    private array $vaultPaths = [];

    protected function setUp(): void
    {
        parent::setUp();

        // Override fallback config (bukan cuma Setting row) — mesin dev ini punya
        // root_keys NYATA di config/licensing.php, jadi RootPolicyStore::current()
        // perlu fallback KOSONG sampai test eksplisit memanggil activateRootPolicy().
        config([
            'licensing.allow_insecure_ui_bootstrap' => true,
            'licensing.root_policy.root_keys' => [],
        ]);

        $p2p = Mockery::mock(P2pService::class);
        $p2p->shouldReceive('feedSubscribe')->andReturn(['ok' => true]);
        $p2p->shouldReceive('feedAppend')->andReturn(['ok' => true, 'event_id' => 'x', 'seq' => 1]);
        $this->app->instance(P2pService::class, $p2p);
    }

    protected function tearDown(): void
    {
        foreach ($this->vaultPaths as $path) {
            @unlink($path);
        }
        $this->cleanupRootShares();

        parent::tearDown();
    }

    /** Catat path vault untuk cert_id ini supaya ikut dibersihkan. */
    private function trackVault(string $roleDir, string $certId): void
    {
        $this->vaultPaths[] = KeyVaultPaths::envelope("{$roleDir}/{$certId}");
        $this->vaultPaths[] = KeyVaultPaths::attempts("{$roleDir}/{$certId}");
    }

    private function opsPayload(string $certId): array
    {
        $this->trackVault('operational-signer', $certId);

        return [
            'cert_type' => 'operational-signer',
            'cert_id' => $certId,
            'not_before' => 0,
            'not_after' => 9999999999,
            'product_scope' => ['*'],
            'capabilities' => [Capability::LicenseIssue->value, Capability::LicenseRenew->value],
            'quota' => null,
            'passphrase' => self::KEY_PASSPHRASE,
        ];
    }

    private function resellerPayload(string $certId): array
    {
        $this->trackVault('reseller', $certId);

        return [
            'cert_type' => 'reseller',
            'cert_id' => $certId,
            'not_before' => 0,
            'not_after' => 9999999999,
            'product_scope' => ['*'],
            'allowed_kinds' => ['lifetime', 'subscription'],
            'base_quota' => 100,
            'reseller_agreement_hash' => str_repeat('ab', 32),
            'max_subscription_days' => 365,
            'passphrase' => self::KEY_PASSPHRASE,
        ];
    }

    private function releaseSignerPayload(string $certId): array
    {
        $this->trackVault('release-signer', $certId);

        return [
            'cert_type' => 'release-signer',
            'cert_id' => $certId,
            'not_before' => 0,
            'not_after' => 9999999999,
            'product_scope' => ['*'],
            'passphrase' => self::KEY_PASSPHRASE,
        ];
    }

    /** Ajukan lalu kembalikan request_id-nya. */
    private function ajukan(array $payload): string
    {
        return $this->postJson(self::BASE.'/requests', $payload)->assertCreated()->json('request_id');
    }

    // ---------------------------------------------------------------
    // Gerbang
    // ---------------------------------------------------------------

    public function test_flag_off_issue_ditolak_403(): void
    {
        $rootKeys = $this->generateRootShares(['o1a', 'o1b', 'o1c']);
        $this->activateRootPolicy($rootKeys, 2);
        $requestId = $this->ajukan($this->opsPayload('#OSC-O1'));

        // Fase "ajukan" tak menyentuh root sama sekali, jadi gerbangnya memang
        // hanya di "terbitkan" — matikan SESUDAH mengajukan.
        config(['licensing.allow_insecure_ui_bootstrap' => false]);

        $this->postJson(self::BASE."/requests/{$requestId}/issue", ['root_signers' => $this->signers(['o1a', 'o1b'])])
            ->assertStatus(403);
    }

    public function test_root_belum_bootstrap_ditolak_409(): void
    {
        // Tak ada Setting row + fallback config root_keys=[] dari setUp() =
        // root policy kosong, persis kondisi "belum di-bootstrap".
        $requestId = $this->ajukan($this->opsPayload('#OSC-O2'));

        $this->postJson(self::BASE."/requests/{$requestId}/issue", ['root_signers' => $this->signers(['o2a'])])
            ->assertStatus(409);
    }

    public function test_request_tak_dikenal_404(): void
    {
        $this->postJson(self::BASE.'/requests/tak-ada/issue', ['root_signers' => $this->signers(['x'])])
            ->assertStatus(404);
    }

    public function test_request_non_pending_ditolak_409(): void
    {
        $rootKeys = $this->generateRootShares(['o3a', 'o3b', 'o3c']);
        $this->activateRootPolicy($rootKeys, 2);
        $requestId = $this->ajukan($this->opsPayload('#OSC-O3'));

        $this->postJson(self::BASE."/requests/{$requestId}/issue", ['root_signers' => $this->signers(['o3a', 'o3b'])])
            ->assertOk();

        $this->postJson(self::BASE."/requests/{$requestId}/issue", ['root_signers' => $this->signers(['o3a', 'o3b'])])
            ->assertStatus(409);
    }

    // ---------------------------------------------------------------
    // Happy path — tiga cert type
    // ---------------------------------------------------------------

    public function test_happy_path_operational_signer(): void
    {
        $rootKeys = $this->generateRootShares(['o4a', 'o4b', 'o4c']);
        $this->activateRootPolicy($rootKeys, 2);

        $requestId = $this->ajukan($this->opsPayload('#OSC-O4'));
        $res = $this->postJson(self::BASE."/requests/{$requestId}/issue", ['root_signers' => $this->signers(['o4a', 'o4b'])])
            ->assertOk()->json();

        $this->assertSame(SigningRequest::STATUS_ISSUED, $res['status']);
        $this->assertSame('#OSC-O4', $res['result']['cert_id']);
        $this->assertNotEmpty($res['result']['event_hash']);
        // Key digenerate saat ajukan, jadi tak ada seed mentah dikembalikan.
        $this->assertNull($res['result']['holder_secret_seed']);

        $this->assertTrue($this->certIssued('#OSC-O4'));
    }

    public function test_happy_path_reseller(): void
    {
        $rootKeys = $this->generateRootShares(['o5a', 'o5b', 'o5c']);
        $this->activateRootPolicy($rootKeys, 2);

        $requestId = $this->ajukan($this->resellerPayload('#RSL-O5'));
        $res = $this->postJson(self::BASE."/requests/{$requestId}/issue", ['root_signers' => $this->signers(['o5a', 'o5b'])])
            ->assertOk()->json();

        $this->assertSame('reseller', $res['result']['cert_type']);
        $this->assertTrue($this->certIssued('#RSL-O5'));

        // Field khusus reseller harus sampai utuh ke cert yang ditandatangani —
        // kalau `cert_fields` tak ikut ter-spread, cert-nya lahir tanpa kuota.
        $cert = $this->certPayload('#RSL-O5');
        $this->assertSame(100, $cert['base_quota']);
        $this->assertSame(['lifetime', 'subscription'], $cert['allowed_kinds']);
        $this->assertSame(365, $cert['max_subscription_days']);
        $this->assertArrayHasKey('reseller_pubkey', $cert);
    }

    /** Tipe ini tak pernah punya test HTTP sebelumnya. */
    public function test_happy_path_release_signer(): void
    {
        $rootKeys = $this->generateRootShares(['o6a', 'o6b', 'o6c']);
        $this->activateRootPolicy($rootKeys, 2);

        $requestId = $this->ajukan($this->releaseSignerPayload('#REL-O6'));
        $res = $this->postJson(self::BASE."/requests/{$requestId}/issue", ['root_signers' => $this->signers(['o6a', 'o6b'])])
            ->assertOk()->json();

        $this->assertSame('release-signer', $res['result']['cert_type']);
        $this->assertTrue($this->certIssued('#REL-O6'));
        $this->assertArrayHasKey('holder_pubkey', $this->certPayload('#REL-O6'));
    }

    // ---------------------------------------------------------------
    // Kegagalan ceremony
    // ---------------------------------------------------------------

    /**
     * cert_id yang sudah terbit tak boleh diajukan lagi. Gerbang pertamanya
     * antrean (status `issued` ikut dihitung bentrok), jadi permintaan kedua
     * ditolak sebelum root sempat diminta menandatangani apa pun — dua lapis
     * dengan cek cert aktif di `CertIssuanceCeremony`, bukan gantung ke satu.
     */
    public function test_cert_id_yang_sudah_terbit_tak_bisa_diajukan_lagi_409(): void
    {
        $rootKeys = $this->generateRootShares(['o7a', 'o7b', 'o7c']);
        $this->activateRootPolicy($rootKeys, 2);

        $first = $this->ajukan($this->opsPayload('#OSC-O7'));
        $this->postJson(self::BASE."/requests/{$first}/issue", ['root_signers' => $this->signers(['o7a', 'o7b'])])->assertOk();

        $this->postJson(self::BASE.'/requests', $this->opsPayload('#OSC-O7'))->assertStatus(409);
    }

    /**
     * Lapis kedua: cert aktif di ledger menolak walau antreannya bersih —
     * kondisi nyata setelah request lama dibatalkan atau di-restore dari mesin
     * lain. Ini yang dulu dijaga `RootKeyRegistrationControllerTest`.
     */
    public function test_cert_id_sudah_dipakai_cert_aktif_ditolak_ceremony_409(): void
    {
        $rootKeys = $this->generateRootShares(['o7d', 'o7e', 'o7f']);
        $this->activateRootPolicy($rootKeys, 2);

        $first = $this->ajukan($this->opsPayload('#OSC-O7B'));
        $this->postJson(self::BASE."/requests/{$first}/issue", ['root_signers' => $this->signers(['o7d', 'o7e'])])->assertOk();

        // Kosongkan antrean supaya gerbang pertama tak ikut bicara — yang tersisa
        // hanya cek cert aktif di dalam ceremony.
        SigningRequest::query()->where('cert_id', '#OSC-O7B')->delete();

        // Mode holder_pubkey: envelope key untuk cert_id ini sudah ada dari
        // pengajuan pertama, dan `generate()` menolak menimpanya.
        $ulang = $this->opsPayload('#OSC-O7B');
        unset($ulang['passphrase']);
        $ulang['holder_pubkey'] = str_repeat('cd', 32);
        $again = $this->ajukan($ulang);
        $this->postJson(self::BASE."/requests/{$again}/issue", ['root_signers' => $this->signers(['o7d', 'o7e'])])
            ->assertStatus(409);
    }

    /**
     * Jalur gagal MENULIS STATE (status=failed + error_message) dan sebelumnya
     * tak terkunci apa pun — persis jenis kode yang diam-diam berubah perilaku.
     */
    public function test_passphrase_root_salah_menandai_request_failed_422(): void
    {
        $rootKeys = $this->generateRootShares(['o8a', 'o8b', 'o8c']);
        $this->activateRootPolicy($rootKeys, 2);
        $requestId = $this->ajukan($this->opsPayload('#OSC-O8'));

        $signers = $this->signers(['o8a', 'o8b']);
        $signers[0]['passphrase'] = 'passphrase-salah-total-2026';

        $this->postJson(self::BASE."/requests/{$requestId}/issue", ['root_signers' => $signers])
            ->assertStatus(422);

        $row = SigningRequest::query()->where('request_id', $requestId)->first();
        $this->assertSame(SigningRequest::STATUS_FAILED, $row->status);
        $this->assertNotEmpty($row->error_message);
        $this->assertFalse($this->certIssued('#OSC-O8'));
    }

    public function test_holder_kurang_dari_threshold_ditolak_422(): void
    {
        $rootKeys = $this->generateRootShares(['o9a', 'o9b', 'o9c']);
        $this->activateRootPolicy($rootKeys, 2);
        $requestId = $this->ajukan($this->opsPayload('#OSC-O9'));

        $this->postJson(self::BASE."/requests/{$requestId}/issue", ['root_signers' => $this->signers(['o9a'])])
            ->assertStatus(422);
    }

    // ---------------------------------------------------------------
    // Validasi & antrean
    // ---------------------------------------------------------------

    public function test_ajukan_reseller_tanpa_allowed_kinds_ditolak_422(): void
    {
        $payload = $this->resellerPayload('#RSL-O10');
        unset($payload['allowed_kinds']);

        $this->postJson(self::BASE.'/requests', $payload)
            ->assertStatus(422)->assertJsonValidationErrors(['allowed_kinds']);
    }

    public function test_cert_id_yang_sudah_antre_ditolak_409(): void
    {
        $this->ajukan($this->opsPayload('#OSC-O11'));

        $this->postJson(self::BASE.'/requests', $this->opsPayload('#OSC-O11'))
            ->assertStatus(409);
    }

    public function test_ajukan_mode_holder_pubkey_tidak_menyentuh_vault(): void
    {
        $pubkey = str_repeat('ab', 32);
        $payload = $this->opsPayload('#OSC-O12');
        unset($payload['passphrase']);
        $payload['holder_pubkey'] = $pubkey;

        $res = $this->postJson(self::BASE.'/requests', $payload)->assertCreated()->json();

        $this->assertSame($pubkey, $res['holder_pubkey']);
        $this->assertFileDoesNotExist(KeyVaultPaths::envelope('operational-signer/#OSC-O12'));
    }

    public function test_ajukan_tanpa_passphrase_maupun_pubkey_ditolak_422(): void
    {
        $payload = $this->opsPayload('#OSC-O13');
        unset($payload['passphrase']);

        $this->postJson(self::BASE.'/requests', $payload)
            ->assertStatus(422)->assertJsonValidationErrors(['passphrase', 'holder_pubkey']);
    }

    /**
     * Dulu `destroy()` meng-hardcode path `operational-signer/` — membatalkan
     * request reseller akan menghapus envelope cert operational yang kebetulan
     * senama, dan meninggalkan envelope reseller yatim.
     */
    public function test_batal_menghapus_envelope_di_path_tipe_yang_benar(): void
    {
        $certId = 'BENTROK-O14';
        $this->ajukan($this->opsPayload($certId));
        $opsEnvelope = KeyVaultPaths::envelope("operational-signer/{$certId}");
        $this->assertFileExists($opsEnvelope);

        // cert_id sama tapi tipe berbeda: antrean menolak (satu cert_id satu
        // request hidup), jadi buat envelope reseller-nya lewat request kedua
        // setelah yang pertama dibatalkan.
        $requestId = SigningRequest::query()->where('cert_id', $certId)->value('request_id');
        $this->deleteJson(self::BASE."/requests/{$requestId}")->assertOk();
        $this->assertFileDoesNotExist($opsEnvelope);

        $resellerRequestId = $this->ajukan($this->resellerPayload($certId));
        $resellerEnvelope = KeyVaultPaths::envelope("reseller/{$certId}");
        $this->assertFileExists($resellerEnvelope);

        // Bikin ulang envelope ops supaya bisa dibuktikan TAK ikut terhapus.
        copy($resellerEnvelope, $opsEnvelope);

        $this->deleteJson(self::BASE."/requests/{$resellerRequestId}")->assertOk();

        $this->assertFileDoesNotExist($resellerEnvelope);
        $this->assertFileExists($opsEnvelope);
    }

    public function test_status_membocorkan_daftar_cert_type_dan_kind(): void
    {
        $this->getJson(self::BASE.'/status')
            ->assertOk()
            ->assertJsonPath('cert_types', ['operational-signer', 'reseller', 'release-signer'])
            ->assertJsonPath('license_kinds', ['lifetime', 'subscription']);
    }

    // ---------------------------------------------------------------

    private function certIssued(string $certId): bool
    {
        return StoredAuthorityEvent::query()
            ->where('action', 'cert-issue')
            ->where('status', 'valid')
            ->get()
            ->contains(fn ($row) => ($row->payload['cert']['cert_id'] ?? null) === $certId);
    }

    private function certPayload(string $certId): array
    {
        return StoredAuthorityEvent::query()
            ->where('action', 'cert-issue')
            ->where('status', 'valid')
            ->get()
            ->first(fn ($row) => ($row->payload['cert']['cert_id'] ?? null) === $certId)
            ->payload['cert'];
    }
}
