<?php

namespace App\Http\Controllers\Workspace;

use App\Http\Controllers\Controller;
use App\Models\Setting;
use App\Support\WidgetLayout;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;

class WidgetLayoutController extends Controller
{
    private const SETTING_KEY = WidgetLayout::SETTING_KEY;

    public function show(): JsonResponse
    {
        return response()->json(['layout' => Setting::where('key', self::SETTING_KEY)->value('value') ?? []]);
    }

    public function update(Request $request): JsonResponse
    {
        // Fields are optional per entry; the frontend falls back to defaults per field.
        $validated = $request->validate([
            'layout' => ['required', 'array'],
            'layout.*.col' => ['sometimes', 'integer', 'min:0', 'max:23'],
            'layout.*.row' => ['sometimes', 'integer', 'min:0', 'max:13'],
            'layout.*.colSpan' => ['sometimes', 'integer', 'min:1', 'max:24'],
            'layout.*.rowSpan' => ['sometimes', 'integer', 'min:1', 'max:14'],
        ]);

        Setting::updateOrCreate(
            ['key' => self::SETTING_KEY],
            ['value' => $validated['layout']]
        );

        return response()->json(['layout' => $validated['layout']]);
    }
}
