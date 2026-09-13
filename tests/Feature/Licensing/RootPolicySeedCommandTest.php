<?php

namespace Tests\Feature\Licensing;

use App\Licensing\Store\RootPolicyStore;
use App\Models\Setting;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class RootPolicySeedCommandTest extends TestCase
{
    use RefreshDatabase;

    private const A = 'aa11bb22cc33dd44ee55ff66007788990011223344556677889900aabbccddee';

    private const B = 'bb11bb22cc33dd44ee55ff66007788990011223344556677889900aabbccddee';

    private string $berkas = '';

    protected function tearDown(): void
    {
        if ($this->berkas !== '' && is_file($this->berkas)) {
            unlink($this->berkas);
        }

        parent::tearDown();
    }

    /** @param array<string, mixed> $genesis */
    private function tulisGenesis(array $genesis): string
    {
        $this->berkas = tempnam(sys_get_temp_dir(), 'genesis-').'.json';
        file_put_contents($this->berkas, json_encode($genesis));

        return $this->berkas;
    }

    private function genesisSah(): array
    {
        return [
            'epoch' => 3,
            'threshold' => 2,
            'valid_from' => 1700000000,
            'valid_until' => null,
            'root_keys' => [
                ['key_id' => 'root-a', 'pubkey' => self::A],
                ['key_id' => 'root-b', 'pubkey' => self::B],
            ],
        ];
    }

    /**
     * Dipanggil `entrypoint.sh` tiap boot container di bawah `set -e`, jadi
     * "tak ada genesis" WAJIB exit 0 — instalasi tanpa genesis harus tetap boot.
     */
    public function test_tanpa_genesis_keluar_sukses_dan_tak_menulis_apa_pun(): void
    {
        $this->artisan('license:root-policy:seed')
            ->expectsOutputToContain('tak ada genesis untuk ditanam')
            ->assertSuccessful();

        $this->assertFalse(Setting::where('key', 'licensing_root_policy')->exists());
    }

    public function test_menanam_genesis_dari_berkas(): void
    {
        $this->artisan('license:root-policy:seed', ['--file' => $this->tulisGenesis($this->genesisSah())])
            ->assertSuccessful();

        $policy = app(RootPolicyStore::class)->current();

        $this->assertSame(3, $policy->epoch);
        $this->assertSame(2, $policy->threshold);
        $this->assertCount(2, $policy->rootKeys);
        $this->assertSame(self::A, $policy->rootKeys[0]['pubkey']);
    }

    public function test_genesis_dari_config_dipakai_saat_tanpa_berkas(): void
    {
        config(['licensing.root_policy' => [
            'epoch' => 1,
            'threshold' => 1,
            'valid_from' => 0,
            'valid_until' => null,
            'root_keys' => [['key_id' => 'root-env', 'pubkey' => self::A]],
        ]]);

        $this->artisan('license:root-policy:seed')->assertSuccessful();

        $this->assertSame('root-env', app(RootPolicyStore::class)->current()->rootKeys[0]['key_id']);
    }

    /**
     * Menimpa diam-diam berarti sebuah instalasi bisa dialihkan ke root LAIN hanya
     * dengan boot ulang container.
     */
    public function test_tidak_menimpa_policy_yang_sudah_tersimpan(): void
    {
        app(RootPolicyStore::class)->save([['key_id' => 'lama', 'pubkey' => self::B]], 1, 9);

        $this->artisan('license:root-policy:seed', ['--file' => $this->tulisGenesis($this->genesisSah())])
            ->expectsOutputToContain('sudah tersimpan, dilewati')
            ->assertSuccessful();

        $this->assertSame(9, app(RootPolicyStore::class)->current()->epoch);
    }

    public function test_force_menimpa_policy_yang_sudah_tersimpan(): void
    {
        app(RootPolicyStore::class)->save([['key_id' => 'lama', 'pubkey' => self::B]], 1, 9);

        $this->artisan('license:root-policy:seed', [
            '--file' => $this->tulisGenesis($this->genesisSah()),
            '--force' => true,
        ])->assertSuccessful();

        $this->assertSame(3, app(RootPolicyStore::class)->current()->epoch);
    }

    public function test_dry_run_tak_menulis_apa_pun(): void
    {
        $this->artisan('license:root-policy:seed', [
            '--file' => $this->tulisGenesis($this->genesisSah()),
            '--dry-run' => true,
        ])->assertSuccessful();

        $this->assertFalse(Setting::where('key', 'licensing_root_policy')->exists());
    }

    /**
     * Pubkey salah panjang tak akan pernah memverifikasi apa pun, dan gagalnya
     * muncul jauh kemudian sebagai "cert tak valid" — bukan sebagai salah tempel.
     */
    public function test_pubkey_yang_bukan_64_hex_ditolak(): void
    {
        $genesis = $this->genesisSah();
        $genesis['root_keys'][1]['pubkey'] = 'terlalu-pendek';

        $this->artisan('license:root-policy:seed', ['--file' => $this->tulisGenesis($genesis)])
            ->assertFailed();

        $this->assertFalse(Setting::where('key', 'licensing_root_policy')->exists());
    }

    public function test_threshold_di_luar_rentang_ditolak(): void
    {
        $genesis = $this->genesisSah();
        $genesis['threshold'] = 5;

        $this->artisan('license:root-policy:seed', ['--file' => $this->tulisGenesis($genesis)])
            ->assertFailed();

        $this->assertFalse(Setting::where('key', 'licensing_root_policy')->exists());
    }

    public function test_pubkey_duplikat_ditolak(): void
    {
        $genesis = $this->genesisSah();
        $genesis['root_keys'][1]['pubkey'] = self::A;

        $this->artisan('license:root-policy:seed', ['--file' => $this->tulisGenesis($genesis)])
            ->assertFailed();

        $this->assertFalse(Setting::where('key', 'licensing_root_policy')->exists());
    }

    public function test_berkas_genesis_yang_tak_ada_adalah_galat_keras(): void
    {
        $this->artisan('license:root-policy:seed', ['--file' => '/tmp/tak-ada-genesis-'.uniqid().'.json'])
            ->assertFailed();
    }
}
