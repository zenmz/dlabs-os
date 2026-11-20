<?php

namespace Tests\Feature;

use Tests\TestCase;

/** Guards the i18n catalogs: valid JSON, non-`en` locales with exactly the same key set as `en.json`, and `manifest.i18n.available` only naming locales whose files exist. */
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

    public function test_package_catalog_is_valid_flat_json(): void
    {
        foreach ($this->catalogDirs() as $dir) {
            foreach (glob("{$dir}/*.json") as $file) {
                $raw = file_get_contents($file);
                $decoded = json_decode($raw, true);

                $this->assertSame(
                    JSON_ERROR_NONE,
                    json_last_error(),
                    "{$file} is not valid JSON: ".json_last_error_msg(),
                );

                $this->assertIsArray(
                    $decoded,
                    "{$file} must be a JSON object (flat dot-key catalog).",
                );

                foreach ($decoded as $key => $value) {
                    $this->assertIsString(
                        $key,
                        "{$file}: catalog keys must be strings, found a non-string key.",
                    );
                    $this->assertIsNotArray(
                        $value,
                        "{$file}: key \"{$key}\" is an object/array: the catalog must be flat dot-key "
                        .'(the format.js resolver looks up keys verbatim, with no path traversal).',
                    );
                }
            }
        }
    }

    public function test_non_en_locale_matches_en_exactly(): void
    {
        // guard assertion so the test is not risky while a package has only one locale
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
                "{$dir} has locale ".implode(', ', $codes).' but no en.json; '
                .'en is the kernel fallback locale (see lib/i18n/index.js FALLBACK_LOCALE) and is required.',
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
                    basename($file)." in {$dir} has keys missing from en.json: ".implode(', ', $extra)
                    .'. These keys never render when the UI falls back to en, so en.json must be a superset.',
                );

                $this->assertEmpty(
                    $missing,
                    basename($file)." in {$dir} has not translated keys: ".implode(', ', $missing)
                    .'. A package that adds this locale must be complete; missing keys '
                    .'silently fall back to en unnoticed.',
                );
            }
        }
    }

    public function test_kernel_lang_other_locales_match_en_exactly(): void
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
                basename($file).' has keys missing from kernel en.json: '.implode(', ', $extra),
            );

            $this->assertEmpty(
                $missing,
                basename($file).' has not translated keys: '.implode(', ', $missing)
                .'. The kernel shell catalog must be complete for every locale claimed as available.',
            );
        }
    }

    public function test_kernel_lang_en_json_is_valid_without_empty_values(): void
    {
        $file = base_path('resources/js/kernel/lang/en.json');
        $this->assertFileExists($file, 'The kernel catalog resources/js/kernel/lang/en.json must exist.');

        $decoded = json_decode(file_get_contents($file), true);

        $this->assertSame(JSON_ERROR_NONE, json_last_error(), "{$file} is not valid JSON: ".json_last_error_msg());
        $this->assertIsArray($decoded, "{$file} must be a JSON object.");

        foreach ($decoded as $key => $value) {
            $this->assertNotSame(
                '',
                $value,
                "{$file}: key \"{$key}\" has an empty string value: remove the key or fill in the translation.",
            );
        }
    }

    public function test_manifest_i18n_available_only_names_locales_with_files(): void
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
                    basename(dirname($manifestFile))." declares manifest.i18n.available containing \"{$code}\" "
                    ."but {$langDir}/{$code}.json does not exist.",
                );
            }
        }
    }
}
