<?php

namespace App\Plugins\DMarket\Http\Controllers\Concerns;

use App\Licensing\DomainSeparation;
use DLabs\DMarketLicensingKit\KeyVault\EnvelopeDecryptionException;
use DLabs\DMarketLicensingKit\KeyVault\FailedAttemptTracker;
use DLabs\DMarketLicensingKit\KeyVault\HotKeyVault;
use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdResolver;
use DLabs\DMarketLicensingKit\KeyVault\Support\KeyVaultPaths;
use DLabs\DMarketLicensingKit\KeyVault\UnlockedKey;

/**
 * Buka key vault peran tertentu dari passphrase yang dikirim UI.
 *
 * Diekstrak dari `DMarketBuyerController` saat bagian Barang lahir: gerbang
 * passphrase sekarang dipakai empat controller dan dua peran (`buyer` &
 * `merchant`). Kalau tiap controller menyalinnya, cepat atau lambat ada satu
 * salinan yang menyimpang — dan yang menyimpang di sini adalah pintu ke kunci
 * penandatangan.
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
