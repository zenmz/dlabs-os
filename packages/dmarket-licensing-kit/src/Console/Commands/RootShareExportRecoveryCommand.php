<?php

namespace DLabs\DMarketLicensingKit\Console\Commands;

use App\Licensing\DomainSeparation;
use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdResolver;
use DLabs\DMarketLicensingKit\KeyVault\RootShareEnvelope;
use DLabs\DMarketLicensingKit\KeyVault\Support\KeyVaultPaths;
use Illuminate\Console\Command;

/**
 * Buat backup fisik portable (Tier-2) dari root share Tier-1 yang sudah ada
 * (`key:root:generate-share`) — dijalankan kapan saja, tak menghalangi sign
 * rutin kalau belum sempat dijalankan.
 */
class RootShareExportRecoveryCommand extends Command
{
    protected $signature = 'key:root:export-recovery {holder : identitas pemegang share, sama argumen key:root:generate-share}';

    protected $description = 'Buka root share Tier-1 (device ini) & buat backup recovery Tier-2 portable, cetak recovery_secret sekali';

    public function handle(): int
    {
        $holder = $this->argument('holder');
        $path = KeyVaultPaths::rootShare($holder);
        $recoveryPath = KeyVaultPaths::rootShareRecovery($holder);
        $rootShare = new RootShareEnvelope(DomainSeparation::NETWORK_ID, $path, MachineIdResolver::detect());

        if (! $rootShare->exists()) {
            $this->error("Root share holder \"{$holder}\" tidak ditemukan di {$path} — jalankan key:root:generate-share dulu.");

            return self::FAILURE;
        }

        if (is_file($recoveryPath)) {
            $this->error("Recovery copy sudah ada di {$recoveryPath}.");

            return self::FAILURE;
        }

        $passphrase = $this->secret("Passphrase root share holder \"{$holder}\"");
        $recoverySecret = bin2hex(random_bytes(32));

        try {
            $rootShare->exportRecovery($passphrase, $recoverySecret, $recoveryPath, time());
        } catch (\Throwable $e) {
            $this->error("Gagal buat recovery copy: {$e->getMessage()}");

            return self::FAILURE;
        }

        $this->info("Recovery copy holder \"{$holder}\" berhasil dibuat di {$recoveryPath}.");
        $this->newLine();
        $this->warn('RECOVERY SECRET — tulis tangan, simpan fisik TERPISAH dari passphrase (jangan difoto/copy-paste ke device lain):');
        $this->line($recoverySecret);
        $this->newLine();
        $this->warn('Recovery secret TIDAK disimpan di disk mana pun oleh CLI ini. Recovery copy cuma bisa dibuka pakai passphrase asli + recovery secret ini — hilang bersamaan = recovery copy tak bisa dipulihkan (tapi sign rutin via Tier-1 tetap jalan normal).');

        return self::SUCCESS;
    }
}
