<?php

namespace App\Events;

use Illuminate\Foundation\Events\Dispatchable;

/** Emitted after a valid `cert-revoke` AuthorityEvent is stored, so other layers can purge dependent artifacts; not broadcast. */
class CertRevoked
{
    use Dispatchable;

    public function __construct(public string $certId) {}
}
