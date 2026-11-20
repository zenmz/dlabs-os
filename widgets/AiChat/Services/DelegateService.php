<?php

namespace App\Widgets\AiChat\Services;

use App\Models\Setting;

/** Flag "let my assistant reply to DChat while I'm away"; kept out of P2pService, which is domain-blind. */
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
