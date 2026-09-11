<?php

namespace App\Licensing\Cert;

/**
 * Pencocokan product_scope dipakai bersama OperationalSignerCert &
 * ResellerCert. Pola didukung: `*` (semua), exact match, atau prefix
 * wildcard `prefix:*` (mis. `plugin:*`, `widget:*`).
 */
final class ProductScope
{
    /** @param string[] $scope */
    public static function matches(array $scope, string $productId): bool
    {
        foreach ($scope as $pattern) {
            if ($pattern === '*' || $pattern === $productId) {
                return true;
            }

            if (str_ends_with($pattern, ':*') && str_starts_with($productId, substr($pattern, 0, -1))) {
                return true;
            }
        }

        return false;
    }
}
