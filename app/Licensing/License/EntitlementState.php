<?php

namespace App\Licensing\License;

enum EntitlementState: string
{
    case Absent = 'absent';
    case Active = 'active';
    case Expired = 'expired';
    case Revoked = 'revoked';

    /** Competing successor without a deciding revoke; needs admin audit. */
    case Quarantined = 'quarantined';
}
