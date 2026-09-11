<?php

namespace App\Support;

use Illuminate\Support\Facades\Http;
use RuntimeException;

/**
 * Satu tempat yang tahu cara bertanya kepada drunnerd (daemons/drunner/).
 *
 * KENAPA PHP PERLU BERTANYA. `drunnerd ambil-alih <slug>` membongkar plist
 * launchd milik slug itu lalu menjalankannya sendiri. Sesudah itu,
 * DaemonManager yang tetap merender plist untuk slug yang sama akan menyalakan
 * SALINAN KEDUA daemon yang sudah hidup — dua metricsd berebut port 3030, dua
 * aichatd berebut socket yang sama. Tak ada satu pun galat yang muncul dari
 * situ; yang terlihat cuma daemon yang berperilaku aneh.
 *
 * Karena itu runner yang jadi sumber kebenaran soal "siapa memegang apa", dan
 * PHP membacanya lewat API alih-alih menebak dari ada/tidaknya plist.
 */
class Runner
{
    /** Token dibangkitkan runner (0600); Laravel yang membacanya. */
    public static function token(): ?string
    {
        $path = (string) config('services.drunner.token_path') ?: storage_path('daemons/drunner/token');

        return is_file($path) ? trim((string) file_get_contents($path)) : null;
    }

    /**
     * Apakah runner pernah terpasang di mesin ini.
     *
     * Dibedakan dari "runner sedang jalan" karena keduanya menuntut sikap yang
     * berbeda: mesin tanpa runner sama sekali (instalasi baru, CI, Docker)
     * memang harus dilayani launchd seperti sebelumnya, sedangkan runner yang
     * terpasang tapi diam berarti kita TIDAK TAHU siapa memegang apa.
     */
    public static function terpasang(): bool
    {
        return (string) self::token() !== '';
    }

    public static function base(): string
    {
        return rtrim((string) config('services.drunner.url', 'http://127.0.0.1:3034'), '/');
    }

    /**
     * Suruh runner membaca ulang manifest, supaya paket yang baru dipasang
     * dikenalnya sebelum ada yang menyimpulkan siapa memegang apa.
     *
     * @throws RuntimeException kalau runner terpasang tapi tak menjawab
     */
    public static function reload(): void
    {
        try {
            $res = Http::withHeaders(['X-Drunner-Token' => (string) self::token()])
                ->timeout((int) config('services.drunner.timeout', 5))
                ->post(self::base().'/reload');
        } catch (\Throwable $e) {
            throw new RuntimeException('drunnerd tak menjawab di '.self::base().': '.$e->getMessage());
        }
        if (! $res->successful()) {
            throw new RuntimeException('drunnerd menjawab '.$res->status().' untuk /reload');
        }
    }

    /**
     * Slug yang sedang dipegang runner => true.
     *
     * @return array<string, bool>
     *
     * @throws RuntimeException kalau runner terpasang tapi tak menjawab
     */
    public static function dikelola(): array
    {
        try {
            $res = Http::withHeaders(['X-Drunner-Token' => (string) self::token()])
                ->timeout((int) config('services.drunner.timeout', 5))
                ->get(self::base().'/units');
        } catch (\Throwable $e) {
            throw new RuntimeException('drunnerd tak menjawab di '.self::base().': '.$e->getMessage());
        }

        if (! $res->successful()) {
            throw new RuntimeException('drunnerd menjawab '.$res->status().' untuk /units');
        }

        $peta = [];
        foreach ((array) $res->json('unit', []) as $u) {
            if (is_array($u) && isset($u['slug']) && ! empty($u['dikelola'])) {
                $peta[$u['slug']] = true;
            }
        }

        return $peta;
    }
}
