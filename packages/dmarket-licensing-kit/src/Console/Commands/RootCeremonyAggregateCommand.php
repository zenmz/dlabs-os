<?php

namespace DLabs\DMarketLicensingKit\Console\Commands;

use App\Licensing\Canonical;
use DLabs\DMarketLicensingKit\KeyVault\RootCeremonyAggregator;
use Illuminate\Console\Command;

/**
 * Langkah 5-7 root ceremony (45-key-protection.md): gabungkan signature
 * independen (dikumpulkan manual dari tiap holder) jadi `root_signatures`
 * siap dipasang ke RootPolicy/cert Fase 0. TIDAK PERNAH menyentuh private
 * key — input hanya {key_id,signature} + daftar pubkey yang sah.
 *
 * Format $file (JSON):
 *   {
 *     "signing_bytes_hex": "...",
 *     "threshold": 2,
 *     "root_keys": [{"key_id":"A","pubkey":"..."}, ...],
 *     "signatures": [{"key_id":"A","signature":"..."}, ...]
 *   }
 */
class RootCeremonyAggregateCommand extends Command
{
    protected $signature = 'key:root:aggregate {file : path JSON berisi signing_bytes_hex, threshold, root_keys, signatures} {--output= : path output JSON root_signatures}';

    protected $description = 'Gabungkan signature root independen jadi root_signatures (tanpa menyentuh private key)';

    public function handle(): int
    {
        $file = $this->argument('file');

        if (! is_file($file)) {
            $this->error("File tidak ditemukan: {$file}");

            return self::FAILURE;
        }

        $data = json_decode(file_get_contents($file), true);

        if (! is_array($data) || ! isset($data['signing_bytes_hex'], $data['root_keys'], $data['signatures'])) {
            $this->error('Format file tidak valid — wajib ada signing_bytes_hex, root_keys, signatures.');

            return self::FAILURE;
        }

        $signingBytes = Canonical::hexDecode($data['signing_bytes_hex']);
        $aggregated = RootCeremonyAggregator::aggregate($data['signatures'], $data['root_keys'], $signingBytes);

        $threshold = $data['threshold'] ?? null;
        $this->info(sprintf('Signature valid & unik: %d dari %d root key terdaftar.', count($aggregated), count($data['root_keys'])));

        if ($threshold !== null) {
            $passed = count($aggregated) >= $threshold;
            $passed ? $this->info("Threshold {$threshold} TERPENUHI.") : $this->error("Threshold {$threshold} BELUM terpenuhi.");
        }

        $output = $this->option('output') ?: 'php://stdout';
        file_put_contents($output, json_encode(['root_signatures' => $aggregated], JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES).PHP_EOL);

        if ($output !== 'php://stdout') {
            $this->line("root_signatures ditulis ke: {$output}");
        }

        return self::SUCCESS;
    }
}
