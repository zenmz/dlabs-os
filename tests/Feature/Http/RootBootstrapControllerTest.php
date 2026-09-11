<?php

namespace Tests\Feature\Http;

use App\Models\Setting;
use DLabs\DMarketLicensingKit\KeyVault\Support\KeyVaultPaths;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

/**
 * RootBootstrapController — PROTOTIPE bootstrap root policy lewat UI (sengaja
 * insecure, lihat komentar controller). Root policy tersimpan di DB (Setting
 * key `licensing_root_policy`, lihat App\Licensing\Store\RootPolicyStore) —
 * TIDAK PERNAH config/licensing.php asli. Root share yang digenerate (file
 * sungguhan di storage/licensing/root-shares/) dibersihkan di tearDown
 * supaya tak mengotori storage host atau bikin test run berikutnya kena
 * guard "share sudah ada".
 */
class RootBootstrapControllerTest extends TestCase
{
    use RefreshDatabase;

    private array $holderIds = [];

    protected function setUp(): void
    {
        parent::setUp();

        // Override fallback config (bukan cuma Setting row) — mesin dev ini
        // punya root_keys NYATA terisi di config/licensing.php (root policy
        // aktif produksi lokal), jadi RootPolicyStore::current() perlu
        // fallback KOSONG supaya test "belum bootstrap" benar-benar mulai
        // dari state kosong, bukan ikut root policy asli mesin ini.
        config([
            'licensing.allow_insecure_ui_bootstrap' => true,
            'licensing.root_policy.root_keys' => [],
        ]);
    }

    protected function tearDown(): void
    {
        foreach ($this->holderIds as $holderId) {
            @unlink(KeyVaultPaths::rootShare($holderId));
        }

        parent::tearDown();
    }

    private function holders(array $ids): array
    {
        $this->holderIds = array_merge($this->holderIds, $ids);

        return array_map(fn (string $id) => ['key_id' => $id, 'passphrase' => "bootstrap-test-holder-{$id}-2026"], $ids);
    }

    public function test_flag_off_ditolak_403(): void
    {
        config(['licensing.allow_insecure_ui_bootstrap' => false]);

        $this->postJson('/api/plugins/dmarket-governance/root/bootstrap', [
            'holders' => $this->holders(['T1A', 'T1B']),
            'threshold' => 2,
        ])->assertStatus(403);
    }

    public function test_sudah_bootstrap_ditolak_409(): void
    {
        Setting::updateOrCreate(['key' => 'licensing_root_policy'], ['value' => [
            'epoch' => 1,
            'threshold' => 2,
            'valid_from' => 0,
            'valid_until' => null,
            'root_keys' => [['key_id' => 'X', 'pubkey' => str_repeat('aa', 32)]],
        ]]);

        $this->postJson('/api/plugins/dmarket-governance/root/bootstrap', [
            'holders' => $this->holders(['T2A', 'T2B']),
            'threshold' => 2,
        ])->assertStatus(409);
    }

    public function test_happy_path_3_holder_threshold_2(): void
    {
        $res = $this->postJson('/api/plugins/dmarket-governance/root/bootstrap', [
            'holders' => $this->holders(['T3A', 'T3B', 'T3C']),
            'threshold' => 2,
        ])->assertCreated()->json();

        $this->assertCount(3, $res['holders']);
        $this->assertSame(2, $res['threshold']);

        foreach ($res['holders'] as $holder) {
            $this->assertArrayNotHasKey('recovery_secret', $holder);
            $this->assertFileExists(KeyVaultPaths::rootShare($holder['key_id']));
        }

        $stored = Setting::where('key', 'licensing_root_policy')->value('value');
        $this->assertSame(2, $stored['threshold']);
        $storedKeyIds = array_column($stored['root_keys'], 'key_id');
        $this->assertEqualsCanonicalizing(['T3A', 'T3B', 'T3C'], $storedKeyIds);
    }

    public function test_passphrase_lemah_ditolak_422(): void
    {
        $this->postJson('/api/plugins/dmarket-governance/root/bootstrap', [
            'holders' => [
                ['key_id' => 'T4A', 'passphrase' => 'pendek'],
                ['key_id' => 'T4B', 'passphrase' => 'bootstrap-test-holder-T4B-2026'],
            ],
            'threshold' => 2,
        ])->assertStatus(422);

        $this->holderIds = ['T4A', 'T4B'];
    }

    public function test_threshold_melebihi_jumlah_holder_ditolak_422(): void
    {
        $this->postJson('/api/plugins/dmarket-governance/root/bootstrap', [
            'holders' => $this->holders(['T5A', 'T5B']),
            'threshold' => 3,
        ])->assertStatus(422);
    }

    public function test_status_melaporkan_bootstrapped_dan_flag(): void
    {
        $res = $this->getJson('/api/plugins/dmarket-governance/root/bootstrap')->assertOk()->json();

        $this->assertFalse($res['bootstrapped']);
        $this->assertTrue($res['insecure_mode_enabled']);
    }
}
