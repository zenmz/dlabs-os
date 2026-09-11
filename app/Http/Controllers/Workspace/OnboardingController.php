<?php

namespace App\Http\Controllers\Workspace;

use App\Http\Controllers\Controller;
use App\Models\Setting;
use App\Services\LockService;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;

/**
 * Wizard "Welcome" first-run (ala macOS Setup Assistant). Menyimpan preferensi
 * awal (nama, PIN opsional) lalu menandai onboarding selesai. Tema & background
 * di-set frontend lewat endpoint prefs yang sudah ada (setTheme/setBackground),
 * jadi tak diduplikasi di sini. Idempotent — aman dipanggil ulang.
 */
class OnboardingController extends Controller
{
    public function complete(Request $request, LockService $lock): JsonResponse
    {
        $validated = $request->validate([
            'displayName' => ['nullable', 'string', 'max:60'],
            'workspaceName' => ['nullable', 'string', 'max:60'],
            'pin' => ['nullable', 'string', 'regex:/^\d{4,6}$/'],
        ]);

        if (! empty($validated['displayName'])) {
            Setting::updateOrCreate(['key' => 'user_display_name'], ['value' => $validated['displayName']]);
        }

        if (! empty($validated['workspaceName'])) {
            Setting::updateOrCreate(['key' => 'workspace_name'], ['value' => $validated['workspaceName']]);
        }

        if (! empty($validated['pin'])) {
            $lock->setPin($validated['pin']);
        }

        Setting::updateOrCreate(['key' => 'onboarding_completed'], ['value' => true]);

        return response()->json(['onboarded' => true]);
    }
}
