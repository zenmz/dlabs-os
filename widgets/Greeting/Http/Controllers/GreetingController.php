<?php

namespace App\Widgets\Greeting\Http\Controllers;

use App\Http\Controllers\Controller;
use App\Models\Setting;
use App\Services\AiOneShotService;
use Illuminate\Support\Carbon;

class GreetingController extends Controller
{
    private const CACHE_KEY = 'greeting_daily_quip';

    public function quip()
    {
        $cached = Setting::where('key', self::CACHE_KEY)->value('value');
        if (is_array($cached) && ($cached['date'] ?? null) === $this->today() && ! empty($cached['text'])) {
            return response()->json(['quip' => $cached['text']]);
        }

        return response()->json(['quip' => null]);
    }

    public function refreshQuip(AiOneShotService $ai)
    {
        return response()->json(['quip' => $this->generate($ai)]);
    }

    // a failed generation is not cached so the next attempt retries
    private function generate(AiOneShotService $ai): ?string
    {
        $text = $ai->prompt($this->buildPrompt());

        if ($text === null) {
            return null;
        }

        Setting::updateOrCreate(
            ['key' => self::CACHE_KEY],
            ['value' => ['date' => $this->today(), 'text' => $text]]
        );

        return $text;
    }

    private function buildPrompt(): string
    {
        $name = trim((string) (Setting::where('key', 'user_display_name')->value('value') ?? '')) ?: 'Bos';
        $day = Carbon::now()->locale('id')->isoFormat('dddd, D MMMM YYYY');

        return "Gawéa SIJI pantun/parikan utawa guyonan receh cendhak (1-2 larik) kanggo nyemangati {$name} dina iki ({$day}). "
            .'PENTING banget soal basa: nganggo dialek AREK Jawa Timur-an (Suroboyo/Malang) sing kenthel lan cair, DUDU basa Jawa halus Solo/Jogja. '
            .'Nganggoa tembung/partikel khas arek koyo: rek, cak, arek, gak/gak usah, ojok, koen/kon, ambek, lapo, ndang, kate, gari, matoh, sip, sakjane, ta, seh. '
            .'AJA nganggo tembung halus/kraton koyo: ing, kang, ojo, sampun, badhe, monggo, dalem. '
            .'Nada-ne srawung/akrab lan lucu, TAPI ojok kasar lan ojok ono pisuhan (gak oleh: jancok, cok, asu, lsp). '
            .'Kudu original, ora garing, ora klise. '
            .'Wangsulan MUNG isi pantun/guyonan-e tok — tanpa tembung pambuka, tanpa tanda petik, tanpa emoji.';
    }

    private function today(): string
    {
        return Carbon::now()->toDateString();
    }
}
