<?php

namespace App\KeyVault\Support;

/** Which certs have their key held by this machine, based on vault envelope files rather than the governance forest. */
final class LocalCertOwnership
{
    /** @return string[] cert_ids that have an envelope in this role directory */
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
