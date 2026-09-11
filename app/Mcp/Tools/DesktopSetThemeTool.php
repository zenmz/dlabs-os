<?php

namespace App\Mcp\Tools;

use App\Models\Setting;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;

/**
 * AKSI-RINGAN (sync). Ganti tema desktop — setara memilih "Ubah Tema…" di context menu
 * klik-kanan desktop. Efeknya baru terlihat di browser setelah reload/fetch berikutnya
 * (state tersimpan di backend, bukan push langsung ke tab yang sedang terbuka).
 */
class DesktopSetThemeTool extends Tool
{
    protected string $name = 'desktop.set_theme';

    protected string $description = 'Ganti tema desktop (light/dark/auto). Setara memilih "Ubah Tema…" di context menu klik-kanan desktop. Efek baru terlihat setelah tab browser di-reload.';

    public function schema(JsonSchema $schema): array
    {
        return [
            'theme' => $schema->string()->description('light, dark, atau auto (ikut preferensi sistem).')->required(),
        ];
    }

    public function handle(Request $request): Response
    {
        $theme = trim((string) $request->get('theme'));

        if (! in_array($theme, ['light', 'dark', 'auto'], true)) {
            return Response::error("Tema tidak valid: '{$theme}'. Pakai light, dark, atau auto.");
        }

        Setting::updateOrCreate(['key' => 'desktop_theme'], ['value' => $theme]);

        return Response::json(['ok' => true, 'theme' => $theme]);
    }
}
