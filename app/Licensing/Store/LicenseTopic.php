<?php

namespace App\Licensing\Store;

use App\Licensing\Canonical;

/** Well-known topic of the LicenseChain forest. */
final class LicenseTopic
{
    public const string APP = 'dmarket-license';

    /** Used by issuer (DMarketIssuance) and receiver (DMarket); the receiver is on every node, hence it lives in core. */
    public const string MSG_BUNDLE = 'license-bundle';

    public static function feedId(string $networkId): string
    {
        return Canonical::sha256Hex('dlabsos-license-forest-v1:'.$networkId);
    }
}
