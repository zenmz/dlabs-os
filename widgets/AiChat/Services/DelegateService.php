<?php

namespace App\Widgets\AiChat\Services;

use App\Models\Setting;

/**
 * Rumah flag "biarkan asistenku membalas DChat saat aku away" (AI-proxy HUMAN→AI).
 *
 * Dipisah dari `P2pService` (kernel core, buta-domain): delegate = semantik
 * DChat/AiChat, bukan urusan transport. Sumber kebenaran tetap Setting
 * `dchat_ai_delegate_enabled` (kompat dengan nilai lama), tapi aksesnya kini di domain
 * AiChat — dipakai `HandleDelegateProxyReply` (sisi penjawab) & di-expose lewat endpoint
 * core P2pController (kontrak FE `/api/.../p2p/delegate-config` tak berubah).
 */
class DelegateService
{
    private const KEY = 'dchat_ai_delegate_enabled';

    public function enabled(): bool
    {
        return (bool) (Setting::where('key', self::KEY)->value('value') ?? false);
    }

    public function setEnabled(bool $enabled): void
    {
        Setting::updateOrCreate(['key' => self::KEY], ['value' => $enabled]);
    }
}
