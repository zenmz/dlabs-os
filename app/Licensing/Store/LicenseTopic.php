<?php

namespace App\Licensing\Store;

use App\Licensing\Canonical;

/** Topic well-known LicenseChain forest (22-license-replication-and-verification.md). */
final class LicenseTopic
{
    public const string APP = 'dmarket-license';

    public static function feedId(string $networkId): string
    {
        return Canonical::sha256Hex('dlabsos-license-forest-v1:'.$networkId);
    }
}
