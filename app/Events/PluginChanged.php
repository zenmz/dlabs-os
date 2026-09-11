<?php

namespace App\Events;

use Illuminate\Foundation\Events\Dispatchable;

/**
 * Dipancarkan setelah rebuild plugin/widget selesai sukses (PluginLifecycle::rebuild) — jalur
 * CLI (plugin/widget:install/uninstall) maupun UI (RebuildAssetsJob). Core memancarkan; yang
 * menanggapi ada di paket masing-masing (mis. widget AiChat meng-invalidate sesi asisten agar
 * daftar tool MCP-nya refresh). Core tetap 0-dependency ke plugin.
 */
class PluginChanged
{
    use Dispatchable;

    public function __construct(public string $action = 'rebuild') {}
}
