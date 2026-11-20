<?php

namespace App\Mcp\Tools;

use App\Models\Setting;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;

/** Light sync action: sets or resets the desktop background; visible after the next browser reload/fetch. */
class DesktopSetBackgroundTool extends Tool
{
    protected string $name = 'desktop.set_background';

    protected string $description = 'Set the desktop background to a given photo URL, or reset:true to return to the default gradient. Equivalent to choosing "Change Background…" in the desktop context menu. The effect shows after the browser tab reloads.';

    public function schema(JsonSchema $schema): array
    {
        return [
            'url' => $schema->string()->description('Full-resolution photo URL. Required unless reset:true.'),
            'photographer' => $schema->string()->description('Photographer name for credit (optional).'),
            'photographer_url' => $schema->string()->description('Photographer profile link (optional).'),
            'reset' => $schema->boolean()->description('Set true to ignore url and return to the default gradient.'),
        ];
    }

    public function handle(Request $request): Response
    {
        $reset = (bool) $request->get('reset');
        $url = trim((string) $request->get('url'));

        if (! $reset && $url === '') {
            return Response::error('Provide a photo url, or set reset:true to return to the default.');
        }

        $photo = $reset ? null : [
            'full' => $url,
            'photographer' => trim((string) $request->get('photographer')) ?: null,
            'photographer_url' => trim((string) $request->get('photographer_url')) ?: null,
            'download_location' => null,
        ];

        Setting::updateOrCreate(['key' => 'desktop_background'], ['value' => $photo]);

        return Response::json(['ok' => true, 'background' => $photo]);
    }
}
