<?php

namespace App\Console\Commands;

use App\Licensing\Store\RootPolicyStore;
use App\Models\Setting;
use Illuminate\Console\Command;
use InvalidArgumentException;
use Throwable;

/** Seeds only public keys + threshold; called by entrypoint.sh on every boot, so it must exit 0 when there is nothing to seed. */
class LicenseRootPolicySeedCommand extends Command
{
    protected $signature = 'license:root-policy:seed
        {--file= : genesis JSON file; default config/licensing.root_policy (from env LICENSING_ROOT_KEYS)}
        {--force : overwrite the stored root policy}
        {--dry-run : validate and report, write nothing}';

    protected $description = 'Seed the genesis RootPolicy (public keys + threshold) into this installation';

    private const SETTING_KEY = 'licensing_root_policy';

    public function handle(RootPolicyStore $store): int
    {
        try {
            $genesis = $this->readGenesis();
        } catch (InvalidArgumentException $e) {
            // A present-but-broken genesis is a hard error; only "no genesis" is soft (see readGenesis()).
            $this->error($e->getMessage());

            return self::FAILURE;
        }

        if ($genesis === null) {
            $this->info('license:root-policy:seed — no genesis to seed, skipped.');

            return self::SUCCESS;
        }

        $tersimpan = Setting::where('key', self::SETTING_KEY)->exists();

        if ($tersimpan && ! $this->option('force')) {
            // Silent overwrite would let a reboot repoint the install to another root.
            $this->info('license:root-policy:seed — root policy already stored, skipped (use --force to overwrite).');

            return self::SUCCESS;
        }

        $this->line(sprintf(
            'Genesis: epoch %d, threshold %d, %d root keys.',
            $genesis['epoch'],
            $genesis['threshold'],
            count($genesis['root_keys']),
        ));

        foreach ($genesis['root_keys'] as $key) {
            $this->line("  · {$key['key_id']} {$key['pubkey']}");
        }

        if ($this->option('dry-run')) {
            $this->info('--dry-run: nothing written.');

            return self::SUCCESS;
        }

        try {
            $policy = $store->save(
                $genesis['root_keys'],
                $genesis['threshold'],
                $genesis['epoch'],
                $genesis['valid_from'],
                $genesis['valid_until'],
            );
        } catch (Throwable $e) {
            $this->error('Root policy rejected: '.$e->getMessage());

            return self::FAILURE;
        }

        $this->info("license:root-policy:seed — root policy epoch {$policy->epoch} seeded ({$policy->threshold}-of-".count($genesis['root_keys']).').');

        return self::SUCCESS;
    }

    /**
     * `null` = no genesis (not an error); exception = present but invalid.
     *
     * @return array{epoch: int, threshold: int, valid_from: int, valid_until: ?int, root_keys: array<int, array{key_id: string, pubkey: string}>}|null
     */
    private function readGenesis(): ?array
    {
        $berkas = (string) $this->option('file');

        if ($berkas !== '') {
            if (! is_file($berkas)) {
                throw new InvalidArgumentException("Genesis file not found: {$berkas}");
            }

            $isi = json_decode((string) file_get_contents($berkas), true);

            if (! is_array($isi)) {
                throw new InvalidArgumentException("Genesis file is not readable JSON: {$berkas}");
            }

            return $this->normalise($isi, $berkas);
        }

        $cfg = (array) config('licensing.root_policy');

        if ($cfg['root_keys'] === []) {
            return null;
        }

        return $this->normalise($cfg, 'config licensing.root_policy');
    }

    /**
     * @param  array<string, mixed>  $raw
     * @return array{epoch: int, threshold: int, valid_from: int, valid_until: ?int, root_keys: array<int, array{key_id: string, pubkey: string}>}
     */
    private function normalise(array $raw, string $sumber): array
    {
        $keys = $raw['root_keys'] ?? null;

        if (! is_array($keys) || $keys === []) {
            throw new InvalidArgumentException("Genesis from {$sumber} has no root_keys.");
        }

        $bersih = [];

        foreach ($keys as $i => $key) {
            if (! is_array($key) || ! isset($key['key_id'], $key['pubkey'])) {
                throw new InvalidArgumentException("root_keys[{$i}] must have key_id and pubkey.");
            }

            $pubkey = strtolower(trim((string) $key['pubkey']));

            // Catch bad pastes at seed time instead of later as "invalid cert".
            if (! preg_match('/^[0-9a-f]{64}$/', $pubkey)) {
                throw new InvalidArgumentException("root_keys[{$i}].pubkey must be 64 hex characters (ed25519), got: {$pubkey}");
            }

            $bersih[] = ['key_id' => (string) $key['key_id'], 'pubkey' => $pubkey];
        }

        $threshold = (int) ($raw['threshold'] ?? 0);

        if ($threshold < 1 || $threshold > count($bersih)) {
            throw new InvalidArgumentException("threshold ({$threshold}) must be between 1 and the root key count (".count($bersih).').');
        }

        return [
            'epoch' => (int) ($raw['epoch'] ?? 1),
            'threshold' => $threshold,
            'valid_from' => (int) ($raw['valid_from'] ?? 0),
            'valid_until' => isset($raw['valid_until']) && $raw['valid_until'] !== null ? (int) $raw['valid_until'] : null,
            'root_keys' => $bersih,
        ];
    }
}
