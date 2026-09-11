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
        // Batas 160-520 px = clamp yang sama dipakai Sidebar.svelte saat drag.
        // Ditegakkan juga di sini supaya nilai liar (hasil edit manual Setting
        // atau klien lain) tak bisa bikin sidebar melahap seluruh window.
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
