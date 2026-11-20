<?php

namespace App\Mcp\Tools;

use App\Models\Setting;
use App\Support\WidgetLayout;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;

/** Light sync action: resizes an overlay widget; the backend does not know the manifest, consistent with widget.set_position. */
class WidgetSetSizeTool extends Tool
{
    protected string $name = 'widget.set_size';

    protected string $description = 'Resizes (colSpan/rowSpan) an overlay desktop widget (ai-chat, greeting), equivalent to resizing via the UI handle. key format "slug:id" (e.g. "ai-chat:panel"); use get_desktop_context to see existing keys and positions (col/row stay unchanged, only the size). Grid is 24 columns x 14 rows. The effect shows after the browser tab reloads.';

    public function schema(JsonSchema $schema): array
    {
        return [
            'key' => $schema->string()->description('Widget surface identity, format "slug:id".'),
            'colSpan' => $schema->integer()->description('Width in grid cells, 1-24.'),
            'rowSpan' => $schema->integer()->description('Height in grid cells, 1-14.'),
        ];
    }

    public function handle(Request $request): Response
    {
        $key = trim((string) $request->get('key'));
        $colSpan = (int) $request->get('colSpan');
        $rowSpan = (int) $request->get('rowSpan');

        if ($key === '') {
            return Response::error('Provide the widget key, format "slug:id" (see get_desktop_context).');
        }

        if ($colSpan < 1 || $colSpan > 24 || $rowSpan < 1 || $rowSpan > 14) {
            return Response::error('colSpan/rowSpan outside the grid bounds (colSpan 1-24, rowSpan 1-14).');
        }

        $setting = Setting::where('key', WidgetLayout::SETTING_KEY)->first();
        $layout = ($setting && is_array($setting->value)) ? $setting->value : [];

        // col/row may be absent; the frontend falls back to per-field defaults.
        $layout[$key] = array_merge($layout[$key] ?? [], ['colSpan' => $colSpan, 'rowSpan' => $rowSpan]);

        Setting::updateOrCreate(['key' => WidgetLayout::SETTING_KEY], ['value' => $layout]);

        return Response::json(['ok' => true, 'layout' => $layout]);
    }
}
