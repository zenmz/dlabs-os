<?php

namespace App\Widgets\AiChat\Http\Controllers;

use App\Http\Controllers\Controller;
use App\Services\AiConfigService;
use App\Widgets\AiChat\Services\AiChatService;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Cache;
use Illuminate\Validation\Rule;

class AiChatSettingsController extends Controller
{
    public function show(AiChatService $aiChat, AiConfigService $aiConfig)
    {
        return response()->json($this->payload($aiChat, $aiConfig));
    }

    public function update(Request $request, AiChatService $aiChat, AiConfigService $aiConfig)
    {
        $validated = $request->validate([
            'enabled' => ['required', 'boolean'],
            'rate_per_minute' => ['required', 'integer', 'min:0', 'max:600'],
            'daily_cost_cap' => ['required', 'numeric', 'min:0', 'max:1000'],
            'currency' => ['required', Rule::in(['usd', 'idr'])],
            'usd_to_idr_rate' => ['required', 'numeric', 'min:1'],
            'default_provider' => ['required', Rule::in(AiConfigService::PROVIDERS)],
            'default_model' => ['nullable', 'string', 'max:100'],
            'system_message' => ['nullable', 'string', 'max:4000'],
        ]);

        $aiChat->updateGuardConfig([
            'rate_per_minute' => $validated['rate_per_minute'],
            'daily_cost_cap' => $validated['daily_cost_cap'],
            'currency' => $validated['currency'],
            'usd_to_idr_rate' => $validated['usd_to_idr_rate'],
        ]);

        $provider = $validated['default_provider'];
        $currentAi = $aiConfig->get();
        $model = trim((string) ($validated['default_model'] ?? ''));

        $aiConfig->update([
            'enabled' => (bool) $validated['enabled'],
            'default_provider' => $provider,
            'system_message' => (string) ($validated['system_message'] ?? ''),
            'providers' => [
                $provider => [
                    'default_model' => $model !== '' ? $model : ($currentAi['providers'][$provider]['default_model'] ?? ''),
                    // Preservasi daftar model provider ini — AiConfigService::update()
                    // menimpa 'models' dengan apa pun yang dikirim di sini (lihat baris
                    // 34-37 di sana), jadi kirim balik nilai yang sudah ada supaya tidak kepotong.
                    'models' => $currentAi['providers'][$provider]['models'] ?? [],
                ],
            ],
        ]);

        return response()->json($this->payload($aiChat, $aiConfig));
    }

    private function payload(AiChatService $aiChat, AiConfigService $aiConfig): array
    {
        $guard = $aiChat->guardConfig();
        $ai = $aiConfig->get();

        // Status koneksi ke Claude Code lokal — ikut di setiap payload supaya UI bisa
        // bilang KENAPA chat tidak jalan (saklar mati, daemon mati, atau CLI tak ketemu)
        // alih-alih cuma menolak pesan.
        $status = $aiChat->connectionStatus();
        $providers = $aiConfig->providerStatus();

        return [
            'enabled' => (bool) ($ai['enabled'] ?? false),
            'connection' => [
                'daemon_running' => $status['daemon_running'],
                'claude_cli' => $status['claude_cli'],
                'claude_detected' => $status['claude_cli'] !== '' || $providers['claude']['available'],
                'auth' => $status['auth'],
                'active_sessions' => $status['active_sessions'],
            ],
            'rate_per_minute' => $guard['rate_per_minute'],
            'daily_cost_cap' => $guard['daily_cost_cap'],
            'currency' => $guard['currency'],
            'usd_to_idr_rate' => $guard['usd_to_idr_rate'],
            'spent_today' => (float) Cache::get(AiChatService::dailyCostCacheKey(), 0),
            'default_provider' => $ai['default_provider'] ?? 'claude',
            'system_message' => $ai['system_message'] ?? '',
            'providers' => [
                'claude' => [
                    'label' => 'Claude Code',
                    'models' => $ai['providers']['claude']['models'] ?? [],
                    'default_model' => $ai['providers']['claude']['default_model'] ?? '',
                    'available' => $providers['claude']['available'],
                    'binary' => $providers['claude']['binary'] ?? '',
                ],
                'codex' => [
                    'label' => 'Codex',
                    'models' => $ai['providers']['codex']['models'] ?? [],
                    'default_model' => $ai['providers']['codex']['default_model'] ?? '',
                    'available' => $providers['codex']['available'],
                    'binary' => $providers['codex']['binary'] ?? '',
                ],
            ],
        ];
    }
}
