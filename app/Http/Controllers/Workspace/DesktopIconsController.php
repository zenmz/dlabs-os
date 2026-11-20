<?php

namespace App\Http\Controllers\Workspace;

use App\Http\Controllers\Controller;
use App\Models\Setting;
use App\Support\DesktopIcons;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;

class DesktopIconsController extends Controller
{
    public function show(): JsonResponse
    {
        return response()->json([
            'items' => Setting::where('key', DesktopIcons::SETTING_KEY)->value('value') ?? [],
        ]);
    }

    public function update(Request $request): JsonResponse
    {
        // Every field must be listed: validate() drops keys without a rule.
        $validated = $request->validate([
            // `present`, not `required`: removing the last shortcut sends an empty list.
            'items' => ['present', 'array'],
            'items.*.slug' => ['required', 'string', 'distinct'],
            'items.*.col' => ['required', 'integer', 'min:0'],
            'items.*.row' => ['required', 'integer', 'min:0'],
        ]);

        Setting::updateOrCreate(
            ['key' => DesktopIcons::SETTING_KEY],
            ['value' => $validated['items']]
        );

        return response()->json(['items' => $validated['items']]);
    }
}
