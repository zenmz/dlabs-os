<?php

namespace App\Http\Controllers\Workspace;

use App\Http\Controllers\Controller;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Http;

class UnsplashController extends Controller
{
    // Server-side proxy so UNSPLASH_ACCESS_KEY never reaches the browser.
    public function search(Request $request): JsonResponse
    {
        $key = config('services.unsplash.key');
        if (! $key) {
            return response()->json(['message' => 'UNSPLASH_ACCESS_KEY is not set in .env'], 503);
        }

        $data = $request->validate([
            'q' => ['required', 'string', 'min:1', 'max:100'],
            'page' => ['nullable', 'integer', 'min:1', 'max:50'],
        ]);

        $response = Http::withHeaders([
            'Authorization' => 'Client-ID '.$key,
            'Accept-Version' => 'v1',
        ])->get('https://api.unsplash.com/search/photos', [
            'query' => $data['q'],
            'page' => $data['page'] ?? 1,
            'per_page' => 18,
            'orientation' => 'landscape',
        ]);

        if (! $response->successful()) {
            return response()->json(['message' => 'Failed to fetch results from Unsplash'], 502);
        }

        $results = collect($response->json('results', []))->map(fn (array $photo) => [
            'id' => $photo['id'],
            'description' => $photo['description'] ?? $photo['alt_description'] ?? null,
            'thumb' => $photo['urls']['small'] ?? null,
            'full' => $photo['urls']['full'] ?? $photo['urls']['regular'] ?? null,
            'color' => $photo['color'] ?? '#e2e8f0',
            'photographer' => $photo['user']['name'] ?? 'Unknown',
            'photographer_url' => ($photo['user']['links']['html'] ?? null)
                ? $photo['user']['links']['html'].'?utm_source=server-test-desktop&utm_medium=referral'
                : null,
            'download_location' => $photo['links']['download_location'] ?? null,
        ])->values();

        return response()->json(['results' => $results]);
    }

    // Called once when a photo is actually used, per Unsplash API guidelines (usage tracking).
    public function trackDownload(Request $request): JsonResponse
    {
        $key = config('services.unsplash.key');
        if (! $key) {
            return response()->json(['message' => 'UNSPLASH_ACCESS_KEY is not set in .env'], 503);
        }

        $data = $request->validate([
            'download_location' => ['required', 'string', 'starts_with:https://api.unsplash.com/photos/'],
        ]);

        Http::withHeaders([
            'Authorization' => 'Client-ID '.$key,
            'Accept-Version' => 'v1',
        ])->get($data['download_location']);

        return response()->json(['ok' => true]);
    }
}
