<?php

namespace DLabs\DMarketLicensingKit\Console\Commands;

use DLabs\DMarketLicensingKit\KeyVault\KeyEnvelope;
use DLabs\DMarketLicensingKit\KeyVault\Support\AtomicFile;
use DLabs\DMarketLicensingKit\KeyVault\Support\KeyVaultPaths;
use Illuminate\Console\Command;
use Throwable;

class KeyRestoreCommand extends Command
{
    protected $signature = 'key:restore {role} {file : Path file backup envelope} {--force : Timpa envelope existing kalau ada}';

    protected $description = 'Restore envelope dari file backup (validasi struktur JSON dulu sebelum dipasang)';

    public function handle(): int
    {
        $role = $this->argument('role');
        $file = $this->argument('file');
        $envelopePath = KeyVaultPaths::envelope($role);

        if (! is_file($file)) {
            $this->error("File backup tidak ditemukan: {$file}");

            return self::FAILURE;
        }

        if (is_file($envelopePath) && ! $this->option('force')) {
            $this->error("Envelope role \"{$role}\" sudah ada. Pakai --force utk menimpa (pastikan sudah backup yang lama kalau perlu).");

            return self::FAILURE;
        }

        $raw = file_get_contents($file);

        try {
            $envelope = KeyEnvelope::fromJson($raw);
        } catch (Throwable $e) {
            $this->error("File backup bukan envelope valid: {$e->getMessage()}");

            return self::FAILURE;
        }

        if ($envelope->keyRole !== $role) {
            $this->error("Backup ini utk role \"{$envelope->keyRole}\", bukan \"{$role}\".");

            return self::FAILURE;
        }

        AtomicFile::write($envelopePath, $raw);

        $this->info("Envelope role \"{$role}\" berhasil di-restore. Public key: {$envelope->publicKeyHex}");
        $this->warn('Jalankan `key:unlock '.$role.'` utk memverifikasi passphrase & machine binding masih valid.');

        return self::SUCCESS;
    }
}
