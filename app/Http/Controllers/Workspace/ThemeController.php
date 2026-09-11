<?php

namespace App\Http\Controllers\Workspace;

use App\Http\Controllers\Controller;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Response;
use Illuminate\Support\Facades\File;

/**
 * Tema (skin) DLabsOS — sumbu kustom ORTOGONAL terhadap mode light/dark (lihat
 * DesktopPreferencesController::updateTheme). Tema = paket CSS murni di
 * resources/themes/{slug}/ yang cuma override token --dlabsos-*; di-inject RUNTIME
 * lewat <link> oleh skinStore.js (tanpa `npm run build`, beda dari plugin/widget
 * yang build-time). Controller ini men-scan daftar tema terpasang & menyajikan
 * file CSS-nya. Pack/install/uninstall lewat command theme:* (reuse PluginPackager).
 */
class ThemeController extends Controller
{
    private const SLUG_PATTERN = '/^[a-z0-9-]+$/';

    /** Daftar tema terpasang untuk switcher (DSystem → Tampilan). */
    public function index(): JsonResponse
    {
        $themes = [];

        foreach (glob(resource_path('themes/*/manifest.json')) as $manifestPath) {
            $data = json_decode(File::get($manifestPath), true) ?: [];
            $slug = $data['slug'] ?? basename(dirname($manifestPath));

            if (! preg_match(self::SLUG_PATTERN, $slug)) {
                continue;
            }

            $themes[] = [
                'slug' => $slug,
                'name' => $data['name'] ?? $slug,
                'description' => $data['description'] ?? '',
                'swatch' => array_values($data['swatch'] ?? []),
            ];
        }

        return response()->json(['themes' => $themes]);
    }

    /** Sajikan theme.css mentah untuk <link> yang di-inject skinStore.js. */
    public function css(string $slug): Response
    {
        abort_unless(preg_match(self::SLUG_PATTERN, $slug), 404);

        $path = resource_path("themes/{$slug}/theme.css");
        abort_unless(is_file($path), 404);

        return response(File::get($path), 200, [
            'Content-Type' => 'text/css; charset=utf-8',
        ]);
    }
}
