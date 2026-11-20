<?php

namespace App\Http\Controllers\Workspace;

use App\Http\Controllers\Controller;
use App\Models\Setting;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;

class SidebarWidthController extends Controller
{
    private const SETTING_KEY = 'sidebar_widths';

    public function show(): JsonResponse
    {
        return response()->json(['widths' => Setting::where('key', self::SETTING_KEY)->value('value') ?? []]);
    }

    public function update(Request $request): JsonResponse
    {
        // 160-520 px, same clamp as Sidebar.svelte; also enforced here against hand-edited values.
        $validated = $request->validate([
            'widths' => ['required', 'array'],
            'widths.*' => ['integer', 'min:160', 'max:520'],
        ]);

        Setting::updateOrCreate(
            ['key' => self::SETTING_KEY],
            ['value' => $validated['widths']]
        );

        return response()->json(['widths' => $validated['widths']]);
    }
}
