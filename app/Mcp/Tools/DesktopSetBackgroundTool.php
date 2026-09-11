<?php

namespace App\Mcp\Tools;

use App\Models\Setting;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;

/**
 * AKSI-RINGAN (sync). Ganti/reset background desktop — setara memilih "Ubah Background…"
 * di context menu klik-kanan desktop. Efeknya baru terlihat di browser setelah
 * reload/fetch berikutnya (state tersimpan di backend, bukan push langsung ke tab
 * yang sedang terbuka).
 */
class DesktopSetBackgroundTool extends Tool
{
    protected string $name = 'desktop.set_background';

    protected string $description = 'Ganti background desktop ke URL foto tertentu, atau reset:true untuk kembali ke gradient default. Setara memilih "Ubah Background…" di context menu klik-kanan desktop. Efek baru terlihat setelah tab browser di-reload.';

    public function schema(JsonSchema $schema): array
    {
        return [
            'url' => $schema->string()->description('URL foto resolusi penuh. Wajib diisi kecuali reset:true.'),
            'photographer' => $schema->string()->description('Nama fotografer untuk kredit (opsional).'),
            'photographer_url' => $schema->string()->description('Link profil fotografer (opsional).'),
            'reset' => $schema->boolean()->description('Set true untuk mengabaikan url dan kembali ke gradient default.'),
        ];
    }

    public function handle(Request $request): Response
    {
        $reset = (bool) $request->get('reset');
        $url = trim((string) $request->get('url'));

        if (! $reset && $url === '') {
            return Response::error('Isi url foto, atau set reset:true untuk kembali ke default.');
        }

        $photo = $reset ? null : [
            'full' => $url,
            'photographer' => trim((string) $request->get('photographer')) ?: null,
            'photographer_url' => trim((string) $request->get('photographer_url')) ?: null,
            'download_location' => null,
        ];

        Setting::updateOrCreate(['key' => 'desktop_background'], ['value' => $photo]);

        return Response::json(['ok' => true, 'background' => $photo]);
    }
}
