<?php

namespace App\Mcp\Tools;

use App\Models\Setting;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;

/** Light sync action: sets the desktop theme; visible after the next browser reload/fetch. */
class DesktopSetThemeTool extends Tool
{
    protected string $name = 'desktop.set_theme';

    protected string $description = 'Set the desktop theme (light/dark/auto). Equivalent to choosing "Change Theme…" in the desktop context menu. The effect shows after the browser tab reloads.';

    public function schema(JsonSchema $schema): array
    {
        return [
            'theme' => $schema->string()->description('light, dark, or auto (follows the system preference).')->required(),
        ];
    }

    public function handle(Request $request): Response
    {
        $theme = trim((string) $request->get('theme'));

        if (! in_array($theme, ['light', 'dark', 'auto'], true)) {
            return Response::error("Invalid theme: '{$theme}'. Use light, dark, or auto.");
        }

        Setting::updateOrCreate(['key' => 'desktop_theme'], ['value' => $theme]);

        return Response::json(['ok' => true, 'theme' => $theme]);
    }
}
