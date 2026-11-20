<?php

namespace App\Plugins\DMarket\Catalog;

use App\Licensing\Canonical;

/** Well-known MarketStore feed topic, separate from `LicenseTopic`. */
final class CatalogTopic
{
    public const string APP = 'dmarket-catalog';

    public static function feedId(string $networkId): string
    {
        return Canonical::sha256Hex('dlabsos-dmarket-catalog-v1:'.$networkId);
    }
}
