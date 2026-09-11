<?php

namespace DLabs\DMarketLicensingKit\Console\Commands;

use DLabs\DMarketLicensingKit\Console\Commands\Concerns\ValidatesPassphrase;
use App\Licensing\DomainSeparation;
use DLabs\DMarketLicensingKit\KeyVault\FailedAttemptTracker;
use DLabs\DMarketLicensingKit\KeyVault\HotKeyVault;
use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdResolver;
use DLabs\DMarketLicensingKit\KeyVault\Support\AtomicFile;
use DLabs\DMarketLicensingKit\KeyVault\Support\KeyVaultPaths;
use Illuminate\Console\Command;

/**
 * Drill kehilangan device / kompromi key (gate G5 "operational device loss
 * -> key/cert rotation drill"). CLI ini HANYA menyiapkan keypair baru —
 * penerbitan OperationalSignerCert/ResellerCert baru untuk pubkey baru,
 * dan revoke cert lama, tetap aksi manual root/admin terpisah (lintas
 * aktor, bukan satu perintah).
 */
class KeyRotateCommand extends Command
{
    use ValidatesPassphrase;

    protected $signature = 'key:rotate {role}';

    protected $description = 'Arsipkan key lama & generate keypair baru utk role yang sama (device loss/compromise)';

    public function handle(): int
    {
        $role = $this->argument('role');
        $envelopePath = KeyVaultPaths::envelope($role);

        if (! is_file($envelopePath)) {
            $this->error("Envelope role \"{$role}\" tidak ditemukan — pakai `key:issue`, bukan rotate.");

            return self::FAILURE;
        }

        $oldRaw = AtomicFile::read($envelopePath);
        $timestamp = time();
        $backupPath = KeyVaultPaths::backup($role, $timestamp);
        AtomicFile::write($backupPath, $oldRaw);
        unlink($envelopePath);

        $passphrase = $this->secret('Passphrase key baru (min 14 karakter atau 5 kata diceware)');
        if (! $this->passphraseMeetsPolicy($passphrase)) {
            $this->error('Passphrase terlalu lemah — minimal 14 karakter atau 5 kata dipisah spasi.');

            return self::FAILURE;
        }

        $vault = new HotKeyVault(
            $role, DomainSeparation::NETWORK_ID, $envelopePath,
            MachineIdResolver::detect(), new FailedAttemptTracker(KeyVaultPaths::attempts($role)),
        );
        $envelope = $vault->generate($passphrase);

        $this->info("Key role \"{$role}\" dirotasi. Envelope lama diarsipkan ke: {$backupPath}");
        $this->line("Public key BARU: {$envelope->publicKeyHex}");
        $this->warn('Langkah manual berikutnya (di luar CLI ini): root/operational admin terbitkan cert baru untuk pubkey ini, lalu revoke cert lama.');

        return self::SUCCESS;
    }
}
