<?php

namespace App\Http\Controllers\Workspace;

use App\Events\WindowLayoutUpdated;
use App\Http\Controllers\Controller;
use App\Models\Setting;
use App\Support\WindowLayout;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;

class WindowLayoutController extends Controller
{
    private const SETTING_KEY = WindowLayout::SETTING_KEY;

    public function show(): JsonResponse
    {
        return response()->json(Setting::where('key', self::SETTING_KEY)->value('value') ?? ['windows' => []]);
    }

    public function update(Request $request): JsonResponse
    {
        // Full replace: the browser always holds the complete state of all open windows at commit.
        $validated = $request->validate([
            'windows' => ['present', 'array'],
            // windowUid is stable for a window's lifetime; never derive it from array position (keyed-each would reuse the wrong instance).
            'windows.*.windowUid' => ['required', 'string'],
            'windows.*.pluginSlug' => ['required', 'string'],
            'windows.*.instanceKey' => ['nullable', 'string'],
            'windows.*.title' => ['nullable', 'string'],
            'windows.*.x' => ['required', 'numeric'],
            'windows.*.y' => ['required', 'numeric'],
            'windows.*.width' => ['required', 'numeric'],
            'windows.*.height' => ['required', 'numeric'],
            'windows.*.zIndex' => ['required', 'integer'],
            'windows.*.minimized' => ['required', 'boolean'],
            'windows.*.mode' => ['nullable', 'string'],
            'windows.*.restore' => ['nullable', 'array'],
            'windows.*.args' => ['nullable', 'array'],
            // Must be listed: validate() drops undeclared keys silently.
            'windows.*.chrome' => ['nullable', 'array'],
            'windows.*.chrome.inspectorWidth' => ['nullable', 'numeric'],
            'windows.*.chrome.inspectorCollapsed' => ['nullable', 'boolean'],
            // activeSpace = windowUid of the active full-screen window (null = normal desktop).
            'activeSpace' => ['nullable', 'string'],
            'viewport' => ['nullable', 'array'],
            'viewport.width' => ['nullable', 'numeric'],
            'viewport.height' => ['nullable', 'numeric'],
            // Sender tab id, echoed in the broadcast so the sender can ignore its own event; not persisted.
            'originId' => ['nullable', 'string'],
        ]);

        $stored = collect($validated)->except('originId')->all();
        Setting::updateOrCreate(['key' => self::SETTING_KEY], ['value' => $stored]);

        WindowLayoutUpdated::dispatch($stored, $validated['originId'] ?? null);

        return response()->json($stored);
    }
}
