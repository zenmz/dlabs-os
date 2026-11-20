<?php

namespace App\Plugins\DMarket\Package;

/** Shares the catalog feed topic (`Catalog\CatalogTopic`); `kind` values must not collide with `CatalogWireCodec::KIND_*`. */
final class PackageWireCodec
{
    public const string KIND_RELEASE = 'package-release';

    public const string KIND_WITHDRAWAL = 'package-withdrawal';

    public static function encodeRelease(PackageRelease $release): array
    {
        return [
            'kind' => self::KIND_RELEASE,
            'data' => $release->toArray(),
        ];
    }

    public static function encodeWithdrawal(PackageWithdrawal $withdrawal): array
    {
        return [
            'kind' => self::KIND_WITHDRAWAL,
            'data' => $withdrawal->toArray(),
        ];
    }

    public static function decodeEnvelope(array $frame): PackageRelease|PackageWithdrawal|null
    {
        $data = $frame['data'] ?? null;
        if (! is_array($data)) {
            return null;
        }

        return match ($frame['kind'] ?? null) {
            self::KIND_RELEASE => PackageRelease::fromArray($data),
            self::KIND_WITHDRAWAL => PackageWithdrawal::fromArray($data),
            default => null,
        };
    }
}
