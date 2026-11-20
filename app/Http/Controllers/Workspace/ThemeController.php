<?php

namespace App\Http\Controllers\Workspace;

use App\Http\Controllers\Controller;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Response;
use Illuminate\Support\Facades\File;

/** Installed themes (skins): pure CSS packs in resources/themes/{slug}/ injected at runtime by skinStore.js. */
class ThemeController extends Controller
{
    private const SLUG_PATTERN = '/^[a-z0-9-]+$/';

    /** Installed themes for the switcher. */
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

    /** Serves raw theme.css for the <link> injected by skinStore.js. */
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
