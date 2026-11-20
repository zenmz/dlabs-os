<?php

namespace App\Mcp\Tools;

use App\AgentMesh\Policy\Defaults;
use App\Models\Setting;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;

/** Light sync action: sets or resets the desktop background; visible after the next browser reload/fetch. */
class DesktopSetBackgroundTool extends Tool
{
    protected string $name = 'desktop.set_background';

    protected string $description = 'Set the desktop background to a given photo URL, or reset:true to return to the default gradient. Equivalent to choosing "Change Background…" in the desktop context menu. The effect shows after the browser tab reloads.';

    public function schema(JsonSchema $schema): array
    {
        return [
            'url' => $schema->string()->description('Full-resolution photo URL. Required unless reset:true.'),
            'photographer' => $schema->string()->description('Photographer name for credit (optional).'),
            'photographer_url' => $schema->string()->description('Photographer profile link (optional).'),
            'reset' => $schema->boolean()->description('Set true to ignore url and return to the default gradient.'),
        ];
    }

    public function handle(Request $request): Response
    {
        $reset = (bool) $request->get('reset');
        $url = trim((string) $request->get('url'));

        if (! $reset && $url === '') {
            return Response::error('Provide a photo url, or set reset:true to return to the default.');
        }
        if (Defaults::taint()->tainted()) {
            return Response::error('This chat already contains data from other people, so it cannot change the desktop. The owner can pick a background from the desktop menu.');
        }
        // the desktop loads this URL on every page view, so only the wallpaper provider's image hosts (or this server) may serve it
        if (! $reset && ! self::allowedImageUrl($url)) {
            return Response::error('The background must be an Unsplash photo (images.unsplash.com) or an image on this server.');
        }
        $photographerUrl = trim((string) $request->get('photographer_url'));
        if ($photographerUrl !== '' && ! preg_match('#^https://(www\.)?unsplash\.com/#', $photographerUrl)) {
            $photographerUrl = '';
        }

        $photo = $reset ? null : [
            'full' => $url,
            'photographer' => trim((string) $request->get('photographer')) ?: null,
            'photographer_url' => $photographerUrl ?: null,
            'download_location' => null,
        ];

        Setting::updateOrCreate(['key' => 'desktop_background'], ['value' => $photo]);

        return Response::json(['ok' => true, 'background' => $photo]);
    }

    public const IMAGE_HOSTS = ['images.unsplash.com', 'plus.unsplash.com'];

    public static function allowedImageUrl(string $url): bool
    {
        if (str_starts_with($url, '/') && ! str_starts_with($url, '//')) {
            return true;
        }
        $parts = parse_url($url);

        return is_array($parts) && ($parts['scheme'] ?? '') === 'https' && in_array($parts['host'] ?? '', self::IMAGE_HOSTS, true)
            && ! isset($parts['user']) && ! isset($parts['port']);
    }
}
