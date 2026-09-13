<?php

namespace App\Support\Updater;

use App\Models\Setting;

/**
 * Saklar pembaruan otomatis. Dibaca segar dari `Setting` tiap panggil — pola sejajar
 * `McpToggleStore` — supaya mematikannya berlaku seketika, tanpa `octane:reload` dan
 * tanpa menunggu unit terjadwal berikutnya membaca konfigurasi lama.
 *
 * Yang digerbang HANYA jalur terjadwal. Penerapan manual (CLI polos, tombol di layar)
 * sengaja lewat begitu saja: saklar yang juga membungkam tombol "Terapkan" berarti tombol
 * yang tak melakukan apa pun tanpa mengatakan kenapa.
 */
class UpdatePolicy
{
    private const SETTING_KEY = 'updater_auto';

    /** Bawaan menyala: node tanpa orang di depannya harus tetap ikut mutakhir sendiri. */
    public function autoEnabled(): bool
    {
        $stored = Setting::query()->where('key', self::SETTING_KEY)->value('value');

        return (bool) ($stored['auto'] ?? true);
    }

    public function setAutoEnabled(bool $enabled): void
    {
        Setting::updateOrCreate(['key' => self::SETTING_KEY], ['value' => ['auto' => $enabled]]);
    }
}
