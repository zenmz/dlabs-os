<?php

namespace App\Http\Controllers\Workspace;

use App\Http\Controllers\Controller;
use App\Models\Setting;
use App\Support\ApiMessage;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;

/** Persists desktop background and theme in Setting, the cross-session source of truth (localStorage is only an instant cache). */
class DesktopPreferencesController extends Controller
{
    private const BACKGROUND_KEY = 'desktop_background';

    private const THEME_KEY = 'desktop_theme';

    private const SKIN_KEY = 'desktop_skin';

    private const LOCALE_KEY = 'locale';

    // Hard list; locale is not an installable thing, unlike skins which are validated against installed dirs.
    private const SUPPORTED_LOCALES = ['en', 'id'];

    public function showBackground(): JsonResponse
    {
        return response()->json(['background' => Setting::where('key', self::BACKGROUND_KEY)->value('value')]);
    }

    public function updateBackground(Request $request): JsonResponse
    {
        $validated = $request->validate([
            'reset' => ['sometimes', 'boolean'],
            'full' => ['required_without:reset', 'string'],
            'photographer' => ['sometimes', 'nullable', 'string'],
            'photographer_url' => ['sometimes', 'nullable', 'string'],
            'download_location' => ['sometimes', 'nullable', 'string'],
        ]);

        $photo = ($validated['reset'] ?? false) ? null : [
            'full' => $validated['full'],
            'photographer' => $validated['photographer'] ?? null,
            'photographer_url' => $validated['photographer_url'] ?? null,
            'download_location' => $validated['download_location'] ?? null,
        ];

        Setting::updateOrCreate(['key' => self::BACKGROUND_KEY], ['value' => $photo]);

        return response()->json(['background' => $photo]);
    }

    public function showTheme(): JsonResponse
    {
        return response()->json(['theme' => Setting::where('key', self::THEME_KEY)->value('value') ?? 'auto']);
    }

    public function updateTheme(Request $request): JsonResponse
    {
        $validated = $request->validate([
            'theme' => ['required', 'string', 'in:light,dark,auto'],
        ]);

        Setting::updateOrCreate(['key' => self::THEME_KEY], ['value' => $validated['theme']]);

        return response()->json(['theme' => $validated['theme']]);
    }

    /** Skin is orthogonal to the light/dark mode; 'default' = no skin, otherwise it must exist in resources/themes/{slug}. */
    public function showSkin(): JsonResponse
    {
        return response()->json(['skin' => Setting::where('key', self::SKIN_KEY)->value('value') ?? 'default']);
    }

    public function updateSkin(Request $request): JsonResponse
    {
        $validated = $request->validate([
            'skin' => ['required', 'string', 'max:64', 'regex:/^[a-z0-9-]+$/'],
        ]);
        $slug = $validated['skin'];

        if ($slug !== 'default' && ! is_dir(resource_path("themes/{$slug}"))) {
            return response()->json(['message' => "Theme '{$slug}' is not installed."], 422);
        }

        Setting::updateOrCreate(['key' => self::SKIN_KEY], ['value' => $slug]);

        return response()->json(['skin' => $slug]);
    }

    public function showLocale(): JsonResponse
    {
        return response()->json(['locale' => Setting::where('key', self::LOCALE_KEY)->value('value') ?? config('app.locale')]);
    }

    public function updateLocale(Request $request): JsonResponse
    {
        $locale = (string) $request->input('locale');

        if (! in_array($locale, self::SUPPORTED_LOCALES, true)) {
            return ApiMessage::error('desktop.locale_unsupported', ['locale' => $locale]);
        }

        Setting::updateOrCreate(['key' => self::LOCALE_KEY], ['value' => $locale]);

        return response()->json(['locale' => $locale]);
    }
}
