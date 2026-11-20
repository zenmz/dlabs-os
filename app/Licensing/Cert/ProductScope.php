<?php

namespace App\Licensing\Cert;

/** Product scope matching shared by operational and reseller certs: `*`, exact match, or `prefix:*`. */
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
