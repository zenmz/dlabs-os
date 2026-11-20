<?php

namespace App\Http\Controllers\Workspace;

use App\Http\Controllers\Controller;
use App\Licensing\Runtime\GateReadiness;
use App\Models\Setting;
use App\Services\LockService;

class DesktopController extends Controller
{
    public function index(LockService $lock, GateReadiness $gate)
    {
        $gate->snapshotToday();

        // Boot state is injected inline so the lock/wizard gate renders before any Svelte fetch (no desktop flash).
        return view('workspace.index', [
            'boot' => [
                'onboarded' => Setting::where('key', 'onboarding_completed')->value('value') === true,
                'lockEnabled' => $lock->isEnabled(),
                'idleMinutes' => $lock->idleMinutes(),
                'pinLength' => $lock->isEnabled() ? $lock->pinLength() : 6,
                'displayName' => Setting::where('key', 'user_display_name')->value('value') ?? '',
                'locale' => app()->getLocale(),
                'reverb' => $this->reverb(),
            ],
        ]);
    }

    /** Broadcast config sent at runtime, not baked into the bundle: core:bundle installs generate Reverb credentials on the user's machine. Only the public APP_KEY is sent; `null` = not configured. */
    private function reverb(): ?array
    {
        $key = (string) config('broadcasting.connections.reverb.key', '');

        if ($key === '') {
            return null;
        }

        $options = (array) config('broadcasting.connections.reverb.options', []);

        return [
            'key' => $key,
            'host' => $options['host'] ?? '127.0.0.1',
            'port' => (int) ($options['port'] ?? 8080),
            'scheme' => $options['scheme'] ?? 'http',
        ];
    }
}
