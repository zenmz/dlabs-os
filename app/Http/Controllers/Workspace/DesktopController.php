<?php

namespace App\Http\Controllers\Workspace;

use App\Http\Controllers\Controller;
use App\Models\Setting;
use App\Services\LockService;

class DesktopController extends Controller
{
    public function index(LockService $lock)
    {
        // Boot state di-inject inline ke shell (window.__DLABS_BOOT__) supaya
        // gerbang render lock/wizard tahu kondisi SEBELUM Svelte fetch apa pun —
        // menghindari flash desktop di belakang lock / kedip wizard.
        return view('workspace.index', [
            'boot' => [
                'onboarded' => Setting::where('key', 'onboarding_completed')->value('value') === true,
                'lockEnabled' => $lock->isEnabled(),
                'idleMinutes' => $lock->idleMinutes(),
                'pinLength' => $lock->isEnabled() ? $lock->pinLength() : 6,
                'displayName' => Setting::where('key', 'user_display_name')->value('value') ?? '',
                'locale' => app()->getLocale(),
            ],
        ]);
    }
}
