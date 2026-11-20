<?php

namespace App\Events;

use Illuminate\Foundation\Events\Dispatchable;

/** Emitted after a valid AuthorityEvent is stored, so other layers can unlock artifacts waiting on it; not broadcast. */
class AuthorityEventStored
{
    use Dispatchable;

    public function __construct(public string $eventHash, public string $action) {}
}
