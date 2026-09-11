<?php

namespace DLabs\DMarketLicensingKit\KeyVault\Support;

/**
 * Cert mana yang key-nya benar-benar dipegang mesin ini.
 *
 * Sumbernya file envelope di vault, bukan forest governance: forest tahu cert
 * apa saja yang PERNAH diterbitkan di jaringan, vault tahu mana yang bisa
 * ditandatangani DI SINI. Untuk memfilter inbox, yang kedua itulah yang benar —
 * dan pola `is_file(KeyVaultPaths::envelope(...))` memang sudah dipakai
 * `DMarketResellerController::status()` untuk pertanyaan yang sama.
 *
 * Tinggal di `KeyVault/Support/` (bukan `Order/`) karena maknanya sama sekali
 * tak spesifik order — panel mana pun yang perlu tahu "identitas apa yang bisa
 * saya pakai" memakai kelas yang sama.
 */
final class LocalCertOwnership
{
    /**
     * cert_id yang punya envelope di direktori role ini.
     *
     * @return string[]
     */
    public static function certIdsFor(string $roleDir): array
    {
        $files = glob(KeyVaultPaths::envelopeGlob($roleDir)) ?: [];

        return array_values(array_map(
            fn (string $path) => basename($path, '.envelope.json'),
            $files,
        ));
    }

    public static function owns(string $roleDir, string $certId): bool
    {
        return is_file(KeyVaultPaths::envelope("{$roleDir}/{$certId}"));
    }
}
