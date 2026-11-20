<?php

namespace App\Licensing\License;

/** Default vault for nodes that store no private payloads; fails safe, since renew/migrate become unreadable and licenses appear to expire early. */
final class NoPayloadVault implements PayloadVault
{
    public function payloadsFor(string $licenseId): array
    {
        return [];
    }

    public function licenseIdForCommitment(string $commitment): ?string
    {
        return null;
    }
}
