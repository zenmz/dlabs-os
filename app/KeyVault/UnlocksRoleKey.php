<?php

namespace App\KeyVault;

use App\KeyVault\MachineId\MachineIdResolver;
use App\KeyVault\Support\KeyVaultPaths;
use App\Licensing\DomainSeparation;

/**
 * Buka key vault peran tertentu dari passphrase yang dikirim UI.
 *
 * Dipakai lebih dari satu paket dan dua peran (`buyer` & `merchant`). Kalau tiap
 * controller menyalinnya, cepat atau lambat ada satu salinan yang menyimpang — dan
 * yang menyimpang di sini adalah pintu ke kunci penandatangan.
 */
trait UnlocksRoleKey
{
    /** @return UnlockedKey|null null = envelope belum ada ATAU passphrase salah (sengaja tak dibedakan ke pemanggil) */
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
