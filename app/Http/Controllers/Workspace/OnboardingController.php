<?php

namespace App\Http\Controllers\Workspace;

use App\Http\Controllers\Controller;
use App\Models\Setting;
use App\Services\LockService;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;

/** First-run Welcome wizard: stores initial preferences (name, optional PIN) and marks onboarding done; idempotent. */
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
