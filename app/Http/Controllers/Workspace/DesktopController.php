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
        // Catat observasi kesiapan gerbang harian saat shell dimuat (idempoten 1x/hari).
        $gate->snapshotToday();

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
                'reverb' => $this->reverb(),
            ],
        ]);
    }

    /**
     * Konfigurasi broadcast untuk browser, dikirim saat RUNTIME — bukan lewat
     * `import.meta.env.VITE_REVERB_*`, yang dipanggang ke bundle saat `npm run build`.
     *
     * Bedanya menentukan di instalasi hasil `core:bundle`: asetnya dibangun di mesin
     * perakit, sementara kredensial Reverb digenerate di mesin pemakai saat pasang. Nilai
     * yang dipanggang tak akan pernah cocok dengan yang dipakai server, dan gejalanya bukan
     * galat melainkan sinkronisasi antar-tab yang diam-diam tak pernah nyambung.
     *
     * Hanya APP_KEY yang dikirim — ia memang publik. Secret tak pernah menyeberang.
     * `null` = broadcasting tak dikonfigurasi; `echo.js` sudah menangani itu dengan tidak
     * menginstansiasi Echo sama sekali.
     */
    private function reverb(): ?array
    {
        $key = (string) config('broadcasting.connections.reverb.key', '');

        if ($key === '') {
            return null;
        }

        $opsi = (array) config('broadcasting.connections.reverb.options', []);

        return [
            'key' => $key,
            'host' => $opsi['host'] ?? '127.0.0.1',
            'port' => (int) ($opsi['port'] ?? 8080),
            'scheme' => $opsi['scheme'] ?? 'http',
        ];
    }
}
