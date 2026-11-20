<?php

namespace App\Mcp\Tools;

use App\Models\Setting;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;
use Laravel\Mcp\Server\Tools\Annotations\IsReadOnly;

/** READ. Saved desktop display preferences (background & theme), owned by core. */
#[IsReadOnly]
class DesktopGetPreferencesTool extends Tool
{
    protected string $name = 'desktop.get_preferences';

    protected string $description = 'Saved desktop display preferences: background (photo + photographer credit, null = default gradient) and theme (light/dark/auto). Use when the user asks what the current theme/background is.';

    public function handle(Request $request): Response
    {
        return Response::json([
            'background' => Setting::where('key', 'desktop_background')->value('value'),
            'theme' => Setting::where('key', 'desktop_theme')->value('value') ?? 'auto',
        ]);
    }
}
