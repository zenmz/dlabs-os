<?php

namespace App\Licensing\Store;

enum IngestOutcome: string
{
    case Valid = 'valid';
    case Quarantined = 'quarantined';
    case Duplicate = 'duplicate';
    case Invalid = 'invalid';
}
