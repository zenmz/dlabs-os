<?php

namespace App\Mcp\Tools;

use App\Models\Setting;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;

/**
 * READ. Preferensi tampilan desktop tersimpan (background & tema) — dimiliki CORE
 * (bukan plugin/widget), sama seperti Desktop.svelte sendiri adalah kernel.
 */
class DesktopGetPreferencesTool extends Tool
{
    protected string $name = 'desktop.get_preferences';

    protected string $description = 'Preferensi tampilan desktop tersimpan: background (foto + kredit fotografer, null = default gradient) dan tema (light/dark/auto). Pakai saat user tanya "tema/background sekarang apa".';

    public function handle(Request $request): Response
    {
        return Response::json([
            'background' => Setting::where('key', 'desktop_background')->value('value'),
            'theme' => Setting::where('key', 'desktop_theme')->value('value') ?? 'auto',
        ]);
    }
}
