<?php

namespace App\KeyVault;

use App\KeyVault\MachineId\MachineIdResolver;
use App\KeyVault\Support\KeyVaultPaths;
use App\Licensing\DomainSeparation;

/** Unlocks a role's key vault from a UI-supplied passphrase; shared so controllers do not each copy the signing-key gate. */
trait UnlocksRoleKey
{
    /** @return UnlockedKey|null null = envelope missing OR wrong passphrase (deliberately indistinguishable) */
    protected function unlockRoleKey(string $role, string $passphrase): ?UnlockedKey
    {
        $vault = new HotKeyVault(
            $role,
            DomainSeparation::NETWORK_ID,
            KeyVaultPaths::envelope($role),
            MachineIdResolver::detect(),
            new FailedAttemptTracker(KeyVaultPaths::attempts($role)),
        );

        if (! $vault->exists()) {
            return null;
        }

        try {
            return $vault->unlock($passphrase, time());
        } catch (EnvelopeDecryptionException) {
            return null;
        }
    }
}
