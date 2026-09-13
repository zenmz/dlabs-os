<?php

namespace App\Console\Commands;

use App\Licensing\Store\RootPolicyStore;
use App\Models\Setting;
use Illuminate\Console\Command;
use InvalidArgumentException;
use Throwable;

/**
 * Tanamkan RootPolicy genesis ke instalasi ini — jalur resmi supaya node baru bisa
 * memverifikasi cert apa pun.
 *
 * Tanpa root policy, `root_keys` kosong dan ingest event root-authored fail-closed:
 * node sehat, tapi tak satu pun cert bisa diverifikasi, jadi tak satu pun lisensi
 * bisa mendarat. Yang ditanam hanya PUBLIC key + threshold — private key root tak
 * pernah menyentuh jalur ini, dan tak pernah masuk proses server (ceremony-nya
 * offline, `governance:root:sign-share` di terminal tiap pemegang share).
 *
 * Dipanggil `entrypoint.sh` tiap boot container, jadi ia WAJIB exit 0 saat tak ada
 * yang perlu ditanam — instalasi tanpa genesis harus tetap boot.
 */
class LicenseRootPolicySeedCommand extends Command
{
    protected $signature = 'license:root-policy:seed
        {--file= : berkas JSON genesis; default config/licensing.root_policy (dari env LICENSING_ROOT_KEYS)}
        {--force : timpa root policy yang sudah tersimpan}
        {--dry-run : periksa & laporkan, jangan tulis apa pun}';

    protected $description = 'Tanamkan RootPolicy genesis (public key + threshold) ke instalasi ini';

    private const SETTING_KEY = 'licensing_root_policy';

    public function handle(RootPolicyStore $store): int
    {
        try {
            $genesis = $this->readGenesis();
        } catch (InvalidArgumentException $e) {
            // Genesis yang ADA tapi rusak adalah galat keras. Yang lunak hanya
            // "tak ada genesis" — dan itu dibedakan di readGenesis(), bukan di sini.
            $this->error($e->getMessage());

            return self::FAILURE;
        }

        if ($genesis === null) {
            $this->info('license:root-policy:seed — tak ada genesis untuk ditanam, dilewati.');

            return self::SUCCESS;
        }

        $tersimpan = Setting::where('key', self::SETTING_KEY)->exists();

        if ($tersimpan && ! $this->option('force')) {
            // Menimpa diam-diam berarti sebuah instalasi bisa dialihkan ke root lain
            // hanya dengan boot ulang. Kalau memang mau, sebutkan --force.
            $this->info('license:root-policy:seed — root policy sudah tersimpan, dilewati (pakai --force untuk menimpa).');

            return self::SUCCESS;
        }

        $this->line(sprintf(
            'Genesis: epoch %d, threshold %d, %d root key.',
            $genesis['epoch'],
            $genesis['threshold'],
            count($genesis['root_keys']),
        ));

        foreach ($genesis['root_keys'] as $key) {
            $this->line("  · {$key['key_id']} {$key['pubkey']}");
        }

        if ($this->option('dry-run')) {
            $this->info('--dry-run: tak ada yang ditulis.');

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
            $this->error('Root policy ditolak: '.$e->getMessage());

            return self::FAILURE;
        }

        $this->info("license:root-policy:seed — root policy epoch {$policy->epoch} ditanam ({$policy->threshold}-of-".count($genesis['root_keys']).').');

        return self::SUCCESS;
    }

    /**
     * `null` = memang tak ada genesis (bukan galat). Exception = ada tapi tak sah.
     *
     * @return array{epoch: int, threshold: int, valid_from: int, valid_until: ?int, root_keys: array<int, array{key_id: string, pubkey: string}>}|null
     */
    private function readGenesis(): ?array
    {
        $berkas = (string) $this->option('file');

        if ($berkas !== '') {
            if (! is_file($berkas)) {
                throw new InvalidArgumentException("Berkas genesis tak ditemukan: {$berkas}");
            }

            $isi = json_decode((string) file_get_contents($berkas), true);

            if (! is_array($isi)) {
                throw new InvalidArgumentException("Berkas genesis bukan JSON yang terbaca: {$berkas}");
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
            throw new InvalidArgumentException("Genesis dari {$sumber} tak punya root_keys.");
        }

        $bersih = [];

        foreach ($keys as $i => $key) {
            if (! is_array($key) || ! isset($key['key_id'], $key['pubkey'])) {
                throw new InvalidArgumentException("root_keys[{$i}] wajib punya key_id dan pubkey.");
            }

            $pubkey = strtolower(trim((string) $key['pubkey']));

            // Pubkey yang panjangnya salah tak akan pernah memverifikasi apa pun, dan
            // gagalnya muncul jauh kemudian sebagai "cert tak valid" — diperiksa di sini
            // supaya salah tempel ketahuan saat menanam, bukan saat dipakai.
            if (! preg_match('/^[0-9a-f]{64}$/', $pubkey)) {
                throw new InvalidArgumentException("root_keys[{$i}].pubkey wajib 64 karakter heksadesimal (ed25519), dapat: {$pubkey}");
            }

            $bersih[] = ['key_id' => (string) $key['key_id'], 'pubkey' => $pubkey];
        }

        $threshold = (int) ($raw['threshold'] ?? 0);

        if ($threshold < 1 || $threshold > count($bersih)) {
            throw new InvalidArgumentException("threshold ({$threshold}) wajib antara 1 dan jumlah root key (".count($bersih).').');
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
