<?php

namespace App\Mcp\Tools;

use App\Models\Setting;
use App\Support\WidgetLayout;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;

/** Light sync action: moves a desktop widget to a grid position; visible after the next browser reload/fetch. */
class WidgetSetPositionTool extends Tool
{
    protected string $name = 'widget.set_position';

    protected string $description = 'Moves one desktop widget (rail/overlay) to a given grid position. key format "slug:id" (e.g. "ai-chat:panel", "metrics:cpu"); use get_desktop_context to see existing keys. Grid is 24 columns (0-23) x 14 rows (0-13). The effect shows after the browser tab reloads.';

    public function schema(JsonSchema $schema): array
    {
        return [
            'key' => $schema->string()->description('Widget surface identity, format "slug:id".'),
            'col' => $schema->integer()->description('Target column, 0-23.'),
            'row' => $schema->integer()->description('Target row, 0-13.'),
        ];
    }

    public function handle(Request $request): Response
    {
        $key = trim((string) $request->get('key'));
        $col = (int) $request->get('col');
        $row = (int) $request->get('row');

        if ($key === '') {
            return Response::error('Provide the widget key, format "slug:id" (see get_desktop_context).');
        }

        if ($col < 0 || $col > 23 || $row < 0 || $row > 13) {
            return Response::error('col/row outside the grid bounds (col 0-23, row 0-13).');
        }

        $setting = Setting::where('key', WidgetLayout::SETTING_KEY)->first();
        $layout = ($setting && is_array($setting->value)) ? $setting->value : [];

        // Merge so colSpan/rowSpan from a previous resize are kept.
        $layout[$key] = array_merge($layout[$key] ?? [], ['col' => $col, 'row' => $row]);

        Setting::updateOrCreate(['key' => WidgetLayout::SETTING_KEY], ['value' => $layout]);

        return Response::json(['ok' => true, 'layout' => $layout]);
    }
}
