<?php

namespace DLabs\DMarketLicensingKit\Console\Commands;

use App\Licensing\DomainSeparation;
use DLabs\DMarketLicensingKit\KeyVault\EnvelopeDecryptionException;
use DLabs\DMarketLicensingKit\KeyVault\FailedAttemptTracker;
use DLabs\DMarketLicensingKit\KeyVault\HotKeyVault;
use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdResolver;
use DLabs\DMarketLicensingKit\KeyVault\Support\KeyVaultPaths;
use Illuminate\Console\Command;

/** Gate G5: "UI wajib test-unlock sebelum operator jualan" — private key dibuka lalu langsung dibuang, tak ada yang dicetak. */
class KeyUnlockCommand extends Command
{
    protected $signature = 'key:unlock {role}';

    protected $description = 'Test-unlock hot-key (verifikasi passphrase benar tanpa memakai key-nya)';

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

        $passphrase = $this->secret('Passphrase');

        try {
            $unlocked = $vault->unlock($passphrase, time());
        } catch (EnvelopeDecryptionException $e) {
            $this->error($e->getMessage());

            return self::FAILURE;
        }

        $this->info("Unlock berhasil. Public key: {$unlocked->publicKeyHex}");

        return self::SUCCESS;
    }
}
