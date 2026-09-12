<?php

namespace App\Plugins\DMarket\Package;

/**
 * Envelope wire release package — dikirim lewat feed topic yang SAMA dengan
 * katalog (`Catalog\CatalogTopic`), karena release adalah metadata MarketStore
 * (40-package-delivery.md "Metadata masuk MarketStore content-addressed"):
 * peer yang sudah subscribe katalog otomatis ikut menerima release tanpa
 * topic/subscription kedua. `kind` di sini SENGAJA tidak bertabrakan dengan
 * `CatalogWireCodec::KIND_*`, jadi kedua codec bisa hidup di satu feed.
 */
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
