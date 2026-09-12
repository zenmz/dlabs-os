<?php

namespace App\Plugins\DMarket\Catalog;

use App\Licensing\Canonical;

/** Topic well-known MarketStore forest (32-market-catalog-and-discovery.md) — TERPISAH dari LicenseTopic (forest lisensi/governance). */
final class CatalogTopic
{
    public const string APP = 'dmarket-catalog';

    public static function feedId(string $networkId): string
    {
        return Canonical::sha256Hex('dlabsos-dmarket-catalog-v1:'.$networkId);
    }
}
