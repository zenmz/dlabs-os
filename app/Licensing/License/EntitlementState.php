<?php

namespace App\Licensing\License;

enum EntitlementState: string
{
    case Absent = 'absent';
    case Active = 'active';
    case Expired = 'expired';
    case Revoked = 'revoked';

    /** license-level-fork: competing successor tanpa revoke penentu — butuh audit admin. */
    case Quarantined = 'quarantined';
}
