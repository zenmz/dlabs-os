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

    // entrypoint.sh runs this at every container boot under `set -e`, so "no genesis" must exit 0.
    public function test_without_genesis_exits_successfully_and_writes_nothing(): void
    {
        $this->artisan('license:root-policy:seed')
            ->expectsOutputToContain('no genesis to seed')
            ->assertSuccessful();

        $this->assertFalse(Setting::where('key', 'licensing_root_policy')->exists());
    }

    public function test_seeds_genesis_from_file(): void
    {
        $this->artisan('license:root-policy:seed', ['--file' => $this->tulisGenesis($this->genesisSah())])
            ->assertSuccessful();

        $policy = app(RootPolicyStore::class)->current();

        $this->assertSame(3, $policy->epoch);
        $this->assertSame(2, $policy->threshold);
        $this->assertCount(2, $policy->rootKeys);
        $this->assertSame(self::A, $policy->rootKeys[0]['pubkey']);
    }

    public function test_genesis_from_config_used_when_no_file(): void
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

    // Silent overwrite would let a reboot redirect an install to a DIFFERENT root.
    public function test_does_not_overwrite_stored_policy(): void
    {
        app(RootPolicyStore::class)->save([['key_id' => 'lama', 'pubkey' => self::B]], 1, 9);

        $this->artisan('license:root-policy:seed', ['--file' => $this->tulisGenesis($this->genesisSah())])
            ->expectsOutputToContain('already stored, skipped')
            ->assertSuccessful();

        $this->assertSame(9, app(RootPolicyStore::class)->current()->epoch);
    }

    public function test_force_overwrites_stored_policy(): void
    {
        app(RootPolicyStore::class)->save([['key_id' => 'lama', 'pubkey' => self::B]], 1, 9);

        $this->artisan('license:root-policy:seed', [
            '--file' => $this->tulisGenesis($this->genesisSah()),
            '--force' => true,
        ])->assertSuccessful();

        $this->assertSame(3, app(RootPolicyStore::class)->current()->epoch);
    }

    public function test_dry_run_writes_nothing(): void
    {
        $this->artisan('license:root-policy:seed', [
            '--file' => $this->tulisGenesis($this->genesisSah()),
            '--dry-run' => true,
        ])->assertSuccessful();

        $this->assertFalse(Setting::where('key', 'licensing_root_policy')->exists());
    }

    // A wrong-length pubkey never verifies anything and would only surface later as "invalid cert".
    public function test_pubkey_that_is_not_64_hex_is_rejected(): void
    {
        $genesis = $this->genesisSah();
        $genesis['root_keys'][1]['pubkey'] = 'terlalu-pendek';

        $this->artisan('license:root-policy:seed', ['--file' => $this->tulisGenesis($genesis)])
            ->assertFailed();

        $this->assertFalse(Setting::where('key', 'licensing_root_policy')->exists());
    }

    public function test_threshold_out_of_range_is_rejected(): void
    {
        $genesis = $this->genesisSah();
        $genesis['threshold'] = 5;

        $this->artisan('license:root-policy:seed', ['--file' => $this->tulisGenesis($genesis)])
            ->assertFailed();

        $this->assertFalse(Setting::where('key', 'licensing_root_policy')->exists());
    }

    public function test_duplicate_pubkey_is_rejected(): void
    {
        $genesis = $this->genesisSah();
        $genesis['root_keys'][1]['pubkey'] = self::A;

        $this->artisan('license:root-policy:seed', ['--file' => $this->tulisGenesis($genesis)])
            ->assertFailed();

        $this->assertFalse(Setting::where('key', 'licensing_root_policy')->exists());
    }

    public function test_missing_genesis_file_is_a_hard_error(): void
    {
        $this->artisan('license:root-policy:seed', ['--file' => '/tmp/tak-ada-genesis-'.uniqid().'.json'])
            ->assertFailed();
    }
}
