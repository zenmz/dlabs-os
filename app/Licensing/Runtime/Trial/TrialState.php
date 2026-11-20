<?php

namespace App\Licensing\Runtime\Trial;

enum TrialState: string
{
    /** No trial exists for this product (or it offers none). */
    case None = 'none';

    case Active = 'trial';

    case Expired = 'trial-expired';

    /** MAC mismatch: row copied from another machine or edited; fail-closed. */
    case Tampered = 'trial-tampered';

    /** Machine identity unreadable, so the MAC cannot be checked; fail-closed but accuses no one. */
    case Unverifiable = 'trial-tak-terverifikasi';

    public function allowsAccess(): bool
    {
        return $this === self::Active;
    }
}
