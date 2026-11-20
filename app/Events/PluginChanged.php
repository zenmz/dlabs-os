<?php

namespace App\Events;

use Illuminate\Foundation\Events\Dispatchable;

/** Emitted after a successful plugin/widget rebuild; the core has no dependency on its listeners. */
class PluginChanged
{
    use Dispatchable;

    public function __construct(public string $action = 'rebuild') {}
}
