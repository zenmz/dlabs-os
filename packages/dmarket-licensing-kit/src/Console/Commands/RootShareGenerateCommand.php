<?php

namespace DLabs\DMarketLicensingKit\Console\Commands;

use DLabs\DMarketLicensingKit\Console\Commands\Concerns\ValidatesPassphrase;
use App\Licensing\DomainSeparation;
use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdResolver;
use DLabs\DMarketLicensingKit\KeyVault\RootShareEnvelope;
use DLabs\DMarketLicensingKit\KeyVault\Support\KeyVaultPaths;
use Illuminate\Console\Command;

/**
 * Langkah 1-2 root ceremony (45-key-protection.md): tiap root holder generate
 * key di device offline masing-masing. Tier-1 murni (machine-bound ke device
 * ini) — tak perlu recovery_secret utk sign rutin. Jalankan
 * `key:root:export-recovery {holder}` terpisah kalau mau buat backup fisik
 * portable (Tier-2).
 */
class RootShareGenerateCommand extends Command
{
    use ValidatesPassphrase;

    protected $signature = 'key:root:generate-share {holder : identitas pemegang share, mis. A/B/C}';

    protected $description = 'Generate root share offline & cetak public key utk ditukar ke pemegang lain (langkah 1-2 root ceremony)';

    public function handle(): int
    {
        $holder = $this->argument('holder');
        $path = KeyVaultPaths::rootShare($holder);
        $rootShare = new RootShareEnvelope(DomainSeparation::NETWORK_ID, $path, MachineIdResolver::detect());

        if ($rootShare->exists()) {
            $this->error("Root share holder \"{$holder}\" sudah ada di {$path}.");

            return self::FAILURE;
        }

        $passphrase = $this->secret('Passphrase root share (min 14 karakter atau 5 kata diceware)');
        if (! $this->passphraseMeetsPolicy($passphrase)) {
            $this->error('Passphrase terlalu lemah — minimal 14 karakter atau 5 kata dipisah spasi.');

            return self::FAILURE;
        }
        if (! hash_equals($passphrase, $this->secret('Ulangi passphrase'))) {
            $this->error('Passphrase tidak cocok.');

            return self::FAILURE;
        }

        $envelope = $rootShare->generate($passphrase);

        $this->info("Root share holder \"{$holder}\" berhasil digenerate (machine-bound ke device ini).");
        $this->line("Public key (bagikan ke penyelenggara ceremony via file/QR): {$envelope->publicKeyHex}");
        $this->newLine();
        $this->comment('Disarankan: jalankan "key:root:export-recovery '.$holder.'" utk buat backup fisik portable (Tier-2) sebelum menjalankan share ini.');

        return self::SUCCESS;
    }
}
