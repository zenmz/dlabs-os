<?php

namespace DLabs\DMarketLicensingKit\Console\Commands;

use DLabs\DMarketLicensingKit\Console\Commands\Concerns\ValidatesPassphrase;
use App\Licensing\DomainSeparation;
use DLabs\DMarketLicensingKit\KeyVault\EnvelopeDecryptionException;
use DLabs\DMarketLicensingKit\KeyVault\FailedAttemptTracker;
use DLabs\DMarketLicensingKit\KeyVault\HotKeyVault;
use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdResolver;
use DLabs\DMarketLicensingKit\KeyVault\Support\KeyVaultPaths;
use Illuminate\Console\Command;

class KeyRewrapCommand extends Command
{
    use ValidatesPassphrase;

    protected $signature = 'key:rewrap {role}';

    protected $description = 'Ganti passphrase hot-key — public key TETAP sama, hanya wrapping key yang berubah';

    public function handle(): int
    {
        $role = $this->argument('role');
        $vault = new HotKeyVault(
            $role, DomainSeparation::NETWORK_ID, KeyVaultPaths::envelope($role),
            MachineIdResolver::detect(), new FailedAttemptTracker(KeyVaultPaths::attempts($role)),
        );

        if (! $vault->exists()) {
            $this->error("Envelope role \"{$role}\" tidak ditemukan.");

            return self::FAILURE;
        }

        $oldPassphrase = $this->secret('Passphrase lama');
        $newPassphrase = $this->secret('Passphrase baru (min 14 karakter atau 5 kata diceware)');

        if (! $this->passphraseMeetsPolicy($newPassphrase)) {
            $this->error('Passphrase baru terlalu lemah — minimal 14 karakter atau 5 kata dipisah spasi.');

            return self::FAILURE;
        }

        if (! hash_equals($newPassphrase, $this->secret('Ulangi passphrase baru'))) {
            $this->error('Passphrase baru tidak cocok.');

            return self::FAILURE;
        }

        try {
            $envelope = $vault->rewrap($oldPassphrase, $newPassphrase, time());
        } catch (EnvelopeDecryptionException $e) {
            $this->error($e->getMessage());

            return self::FAILURE;
        }

        $this->info("Rewrap berhasil. Public key tetap: {$envelope->publicKeyHex}");

        return self::SUCCESS;
    }
}
