<?php

namespace Tests\Feature;

use Tests\TestCase;

/**
 * Penjaga katalog i18n (lihat docs/00-reference/50-workspace/90-i18n.md): katalog
 * `frontend/lang/*.json` tiap paket harus JSON valid, locale non-`en` harus punya
 * key set PERSIS SAMA dengan `en.json` (bukan cuma subset) — begitu sebuah paket
 * memilih menambah locale kedua, key yang hilang di salah satu sisi adalah utang
 * terjemahan nyata, bukan "belum sempat" (fallback resolver di format.js membuatnya
 * diam-diam jatuh ke `en` tanpa error). `manifest.i18n.available` (kalau field itu
 * dipakai paket) tak boleh menjanjikan locale yang filenya tak ada. Hanya paket yang
 * SUDAH punya `frontend/lang/` yang diuji — paket lain belum ikut i18n dan itu bukan
 * pelanggaran (lihat CLAUDE.md).
 */
class I18nCatalogTest extends TestCase
{
    private function catalogDirs(): array
    {
        return array_filter(
            array_merge(
                glob(base_path('plugins/*/frontend/lang'), GLOB_ONLYDIR) ?: [],
                glob(base_path('widgets/*/frontend/lang'), GLOB_ONLYDIR) ?: [],
            ),
        );
    }

    public function test_katalog_paket_json_valid_dan_flat(): void
    {
        foreach ($this->catalogDirs() as $dir) {
            foreach (glob("{$dir}/*.json") as $file) {
                $raw = file_get_contents($file);
                $decoded = json_decode($raw, true);

                $this->assertSame(
                    JSON_ERROR_NONE,
                    json_last_error(),
                    "{$file} bukan JSON valid: ".json_last_error_msg(),
                );

                $this->assertIsArray(
                    $decoded,
                    "{$file} harus berupa objek JSON (katalog flat dot-key).",
                );

                foreach ($decoded as $key => $value) {
                    $this->assertIsString(
                        $key,
                        "{$file}: key katalog harus string, ditemukan key non-string.",
                    );
                    $this->assertIsNotArray(
                        $value,
                        "{$file}: key \"{$key}\" bernilai objek/array — katalog wajib flat dot-key "
                        .'(resolver di format.js mencari key persis apa adanya, tanpa traversal path).',
                    );
                }
            }
        }
    }

    public function test_locale_non_en_sama_persis_dengan_en(): void
    {
        // Assertion penjaga supaya test ini tak "risky" saat baru satu locale per
        // paket ada — logiknya tetap jalan begitu locale kedua muncul.
        $this->assertIsArray($this->catalogDirs());

        foreach ($this->catalogDirs() as $dir) {
            $files = glob("{$dir}/*.json");
            $codes = array_map(fn ($f) => basename($f, '.json'), $files);

            if (count($codes) <= 1) {
                continue;
            }

            $enFile = "{$dir}/en.json";
            $this->assertFileExists(
                $enFile,
                "{$dir} punya locale ".implode(', ', $codes)." tapi tak punya en.json — "
                .'en adalah fallback locale kernel (lihat lib/i18n/index.js FALLBACK_LOCALE), wajib ada.',
            );

            $enKeys = array_keys(json_decode(file_get_contents($enFile), true) ?? []);

            foreach ($files as $file) {
                if (basename($file) === 'en.json') {
                    continue;
                }

                $keys = array_keys(json_decode(file_get_contents($file), true) ?? []);
                $extra = array_diff($keys, $enKeys);
                $missing = array_diff($enKeys, $keys);

                $this->assertEmpty(
                    $extra,
                    basename($file)." di {$dir} punya key yang tak ada di en.json: ".implode(', ', $extra)
                    .'. Key ini tak akan pernah ter-render bila UI fallback ke en, jadi en.json wajib jadi superset.',
                );

                $this->assertEmpty(
                    $missing,
                    basename($file)." di {$dir} belum menerjemahkan key: ".implode(', ', $missing)
                    .'. Paket yang sudah memilih menambah locale ini wajib lengkap — key yang bolong '
                    .'diam-diam jatuh ke en tanpa ada yang sadar.',
                );
            }
        }
    }

    public function test_kernel_lang_locale_lain_sama_persis_dengan_en(): void
    {
        $dir = base_path('resources/js/kernel/lang');
        $files = glob("{$dir}/*.json") ?: [];
        $enFile = "{$dir}/en.json";
        $enKeys = array_keys(json_decode(file_get_contents($enFile), true) ?? []);

        foreach ($files as $file) {
            if (basename($file) === 'en.json') {
                continue;
            }

            $keys = array_keys(json_decode(file_get_contents($file), true) ?? []);
            $extra = array_diff($keys, $enKeys);
            $missing = array_diff($enKeys, $keys);

            $this->assertEmpty(
                $extra,
                basename($file).' punya key yang tak ada di kernel en.json: '.implode(', ', $extra),
            );

            $this->assertEmpty(
                $missing,
                basename($file).' belum menerjemahkan key: '.implode(', ', $missing)
                .'. Katalog kernel shell wajib lengkap untuk tiap locale yang diklaim tersedia.',
            );
        }
    }

    public function test_kernel_lang_en_json_valid_tanpa_value_kosong(): void
    {
        $file = base_path('resources/js/kernel/lang/en.json');
        $this->assertFileExists($file, 'Katalog kernel resources/js/kernel/lang/en.json wajib ada.');

        $decoded = json_decode(file_get_contents($file), true);

        $this->assertSame(JSON_ERROR_NONE, json_last_error(), "{$file} bukan JSON valid: ".json_last_error_msg());
        $this->assertIsArray($decoded, "{$file} harus berupa objek JSON.");

        foreach ($decoded as $key => $value) {
            $this->assertNotSame(
                '',
                $value,
                "{$file}: key \"{$key}\" bernilai string kosong — hapus key-nya atau isi terjemahannya.",
            );
        }
    }

    public function test_manifest_i18n_available_hanya_menyebut_locale_yang_filenya_ada(): void
    {
        $manifests = array_merge(
            glob(base_path('plugins/*/manifest.json')) ?: [],
            glob(base_path('widgets/*/manifest.json')) ?: [],
        );

        foreach ($manifests as $manifestFile) {
            $manifest = json_decode(file_get_contents($manifestFile), true);
            $available = $manifest['i18n']['available'] ?? null;

            if (! is_array($available)) {
                continue;
            }

            $langDir = dirname($manifestFile).'/frontend/lang';

            foreach ($available as $code) {
                $this->assertFileExists(
                    "{$langDir}/{$code}.json",
                    basename(dirname($manifestFile))." mendeklarasikan manifest.i18n.available berisi \"{$code}\" "
                    ."tapi {$langDir}/{$code}.json tak ada.",
                );
            }
        }
    }
}
