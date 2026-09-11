<?php

namespace App\Widgets\Greeting\Http\Controllers;

use App\Http\Controllers\Controller;
use App\Models\Setting;
use App\Services\AiOneShotService;
use Illuminate\Support\Carbon;

/**
 * Pantun harian widget greeting — di-generate AI (lewat core AiOneShotService,
 * bukan widget ai-chat langsung) lalu di-cache sehari di Setting `greeting_daily_quip`.
 * Bila AI mati/gagal → quip null; frontend menyembunyikan baris pantun (tak ada
 * daftar statis fallback). Personal: mengikuti `user_display_name` dari onboarding.
 */
class GreetingController extends Controller
{
    private const CACHE_KEY = 'greeting_daily_quip';

    /** Pantun hari ini — pakai cache bila sudah ada untuk tanggal ini, else generate sekali. */
    public function quip(AiOneShotService $ai)
    {
        $cached = Setting::where('key', self::CACHE_KEY)->value('value');
        if (is_array($cached) && ($cached['date'] ?? null) === $this->today() && ! empty($cached['text'])) {
            return response()->json(['quip' => $cached['text']]);
        }

        return response()->json(['quip' => $this->generate($ai)]);
    }

    /** Paksa generate pantun baru (tombol refresh), timpa cache hari ini. */
    public function refreshQuip(AiOneShotService $ai)
    {
        return response()->json(['quip' => $this->generate($ai)]);
    }

    /**
     * Generate via AI + cache. Null bila AI mati/gagal — TAK di-cache, biar percobaan
     * berikutnya coba lagi saat AI hidup.
     */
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
        $hari = Carbon::now()->locale('id')->isoFormat('dddd, D MMMM YYYY');

        return "Gawéa SIJI pantun/parikan utawa guyonan receh cendhak (1-2 larik) kanggo nyemangati {$name} dina iki ({$hari}). "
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
