<?php

namespace DLabs\DMarketLicensingKit\Console\Commands;

use DLabs\DMarketLicensingKit\KeyVault\Support\AtomicFile;
use DLabs\DMarketLicensingKit\KeyVault\Support\KeyVaultPaths;
use Illuminate\Console\Command;

/**
 * Salinan envelope machine-bound (45-key-protection.md) — copy file INI
 * TIDAK bisa langsung dibuka di mesin lain by design (machine-id mengikat
 * derivasi wrapping key). Berguna utk backup disk/recovery di MESIN YANG
 * SAMA, bukan device-loss recovery (itu `key:rotate`).
 */
class KeyBackupCommand extends Command
{
    protected $signature = 'key:backup {role} {--output= : Path tujuan, default storage/licensing/backups/}';

    protected $description = 'Export salinan envelope (ciphertext, machine-bound) ke lokasi backup';

    public function handle(): int
    {
        $role = $this->argument('role');
        $envelopePath = KeyVaultPaths::envelope($role);

        if (! is_file($envelopePath)) {
            $this->error("Envelope role \"{$role}\" tidak ditemukan.");

            return self::FAILURE;
        }

        $output = $this->option('output') ?: KeyVaultPaths::backup($role, time());
        AtomicFile::write($output, AtomicFile::read($envelopePath));

        $this->info("Backup envelope role \"{$role}\" tersimpan di: {$output}");
        $this->warn('Ini salinan CIPHERTEXT machine-bound — hanya bisa dibuka lagi di mesin yang sama dgn passphrase yang sama.');

        return self::SUCCESS;
    }
}
