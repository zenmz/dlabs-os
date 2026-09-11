<?php

namespace App\Mcp\Tools;

use App\Models\Setting;
use App\Support\WidgetLayout;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;

/**
 * AKSI-RINGAN (sync). Ubah ukuran (colSpan/rowSpan) satu widget desktop overlay
 * (ai-chat, greeting) — setara resize lewat handle di WidgetHost.svelte. Kartu
 * rail metrics tidak punya handle resize di UI, tapi tool ini tidak membatasi
 * itu (backend tak tahu manifest, konsisten dgn widget.set_position). Efeknya
 * baru terlihat di browser setelah reload/fetch berikutnya.
 */
class WidgetSetSizeTool extends Tool
{
    protected string $name = 'widget.set_size';

    protected string $description = 'Ubah ukuran (colSpan/rowSpan) widget desktop overlay (ai-chat, greeting) — setara resize lewat handle di UI. key format "slug:id" (mis. "ai-chat:panel") — pakai get_desktop_context untuk lihat key & posisi yang ada (posisi col/row tidak berubah, cuma ukurannya). Grid 24 kolom x 14 baris. Efek baru terlihat setelah tab browser di-reload.';

    public function schema(JsonSchema $schema): array
    {
        return [
            'key' => $schema->string()->description('Identitas surface widget, format "slug:id".'),
            'colSpan' => $schema->integer()->description('Lebar dalam sel grid, 1-24.'),
            'rowSpan' => $schema->integer()->description('Tinggi dalam sel grid, 1-14.'),
        ];
    }

    public function handle(Request $request): Response
    {
        $key = trim((string) $request->get('key'));
        $colSpan = (int) $request->get('colSpan');
        $rowSpan = (int) $request->get('rowSpan');

        if ($key === '') {
            return Response::error('Isi key widget, format "slug:id" (lihat get_desktop_context).');
        }

        if ($colSpan < 1 || $colSpan > 24 || $rowSpan < 1 || $rowSpan > 14) {
            return Response::error('colSpan/rowSpan di luar batas grid (colSpan 1-24, rowSpan 1-14).');
        }

        $setting = Setting::where('key', WidgetLayout::SETTING_KEY)->first();
        $layout = ($setting && is_array($setting->value)) ? $setting->value : [];

        // col/row boleh belum ada (widget yang belum pernah di-drag) — frontend
        // (layoutFor di widgetLayoutStore.js) jatuh ke posisi default per-field
        // kalau tidak ditemukan, jadi entry parsial di sini aman.
        $layout[$key] = array_merge($layout[$key] ?? [], ['colSpan' => $colSpan, 'rowSpan' => $rowSpan]);

        Setting::updateOrCreate(['key' => WidgetLayout::SETTING_KEY], ['value' => $layout]);

        return Response::json(['ok' => true, 'layout' => $layout]);
    }
}
