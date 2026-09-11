<?php

namespace App\Mcp\Tools;

use App\Models\Setting;
use App\Support\WidgetLayout;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;

/**
 * AKSI-RINGAN (sync). Pindahkan satu widget desktop (rail/overlay) ke koordinat
 * grid tertentu — setara drag kartu/panel widget di desktop. Efeknya baru
 * terlihat di browser setelah reload/fetch berikutnya (state tersimpan di
 * backend, bukan push langsung ke tab yang sedang terbuka).
 */
class WidgetSetPositionTool extends Tool
{
    protected string $name = 'widget.set_position';

    protected string $description = 'Pindahkan satu widget desktop (rail/overlay) ke koordinat grid tertentu. key format "slug:id" (mis. "ai-chat:panel", "metrics:cpu") — pakai get_desktop_context untuk lihat key yang ada. Grid 24 kolom (0-23) x 14 baris (0-13). Efek baru terlihat setelah tab browser di-reload.';

    public function schema(JsonSchema $schema): array
    {
        return [
            'key' => $schema->string()->description('Identitas surface widget, format "slug:id".'),
            'col' => $schema->integer()->description('Kolom tujuan, 0-23.'),
            'row' => $schema->integer()->description('Baris tujuan, 0-13.'),
        ];
    }

    public function handle(Request $request): Response
    {
        $key = trim((string) $request->get('key'));
        $col = (int) $request->get('col');
        $row = (int) $request->get('row');

        if ($key === '') {
            return Response::error('Isi key widget, format "slug:id" (lihat get_desktop_context).');
        }

        if ($col < 0 || $col > 23 || $row < 0 || $row > 13) {
            return Response::error('col/row di luar batas grid (col 0-23, row 0-13).');
        }

        $setting = Setting::where('key', WidgetLayout::SETTING_KEY)->first();
        $layout = ($setting && is_array($setting->value)) ? $setting->value : [];

        // Merge (bukan replace) — supaya colSpan/rowSpan tersimpan dari resize
        // sebelumnya (widget.set_size) tidak ikut terhapus saat cuma posisinya
        // yang diubah.
        $layout[$key] = array_merge($layout[$key] ?? [], ['col' => $col, 'row' => $row]);

        Setting::updateOrCreate(['key' => WidgetLayout::SETTING_KEY], ['value' => $layout]);

        return Response::json(['ok' => true, 'layout' => $layout]);
    }
}
