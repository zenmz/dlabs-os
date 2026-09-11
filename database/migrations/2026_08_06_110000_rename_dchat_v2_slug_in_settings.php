<?php

use App\Events\WindowLayoutUpdated;
use App\Models\Setting;
use Illuminate\Database\Migrations\Migration;

/**
 * Plugin chat P2P `dchat-v2` dipromosikan jadi `dchat` (plugin lama dihapus).
 * Slug lama masih tersimpan di dua Setting yang menyimpan slug
 * sebagai DATA, bukan kode:
 *
 *  - `window_layout` — window yang terbuka saat sesi terakhir. Entri yatim bikin
 *    kernel gagal memuat window ("Plugin "dchat-v2" tidak ditemukan"), dan kalau
 *    window itu sedang minimized malah melempar TypeError (lihat Window.svelte).
 *  - `dock_order` — urutan ikon dock.
 *
 * Slug di-RENAME (bukan dibuang seperti WindowLayout::remove saat uninstall):
 * pluginnya tidak hilang, cuma ganti nama — window & posisi dock user layak
 * dipertahankan apa adanya.
 */
return new class extends Migration
{
    private const OLD = 'dchat-v2';

    private const NEW = 'dchat';

    public function up(): void
    {
        $this->renameInWindowLayout();
        $this->renameInDockOrder();
    }

    /**
     * Tidak bisa dibalik secara bermakna: plugin `dchat-v2` sudah tak ada di
     * repo, jadi mengembalikan slug lama hanya akan membuat window yatim lagi.
     */
    public function down(): void {}

    private function renameInWindowLayout(): void
    {
        $setting = Setting::where('key', 'window_layout')->first();

        if (! $setting || ! is_array($setting->value) || empty($setting->value['windows'])) {
            return;
        }

        $value = $setting->value;
        $before = $value['windows'];

        $value['windows'] = array_map(function ($w) {
            if (($w['pluginSlug'] ?? null) === self::OLD) {
                $w['pluginSlug'] = self::NEW;
                // Judul window ikut tersimpan sebagai data — window utama plugin
                // memakai nama manifest ("DChat v2"); window turunan seperti
                // "Peer Map" punya judul sendiri, jangan disentuh.
                if (($w['title'] ?? null) === 'DChat v2') {
                    $w['title'] = 'DChat';
                }
            }

            return $w;
        }, $before);

        if ($value['windows'] === $before) {
            return;
        }

        $setting->value = $value;
        $setting->save();

        // Tab yang sedang terbuka ikut rehydrate — tanpa ini window rusaknya
        // baru hilang setelah reload manual.
        WindowLayoutUpdated::dispatch($setting->value, null);
    }

    private function renameInDockOrder(): void
    {
        $setting = Setting::where('key', 'dock_order')->first();

        if (! $setting || ! is_array($setting->value)) {
            return;
        }

        $before = $setting->value;

        // Rename lalu buang duplikat: instalasi yang sempat memasang KEDUA plugin
        // punya `dchat` dan `dchat-v2` sekaligus — sesudah rename keduanya jadi
        // slug yang sama, dan urutan pertama yang menang.
        $after = array_values(array_unique(array_map(
            fn ($slug) => $slug === self::OLD ? self::NEW : $slug,
            $before,
        )));

        if ($after === $before) {
            return;
        }

        $setting->value = $after;
        $setting->save();
    }
};
