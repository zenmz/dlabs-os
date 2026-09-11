<?php

namespace App\Http\Controllers\Workspace;

use App\Http\Controllers\Controller;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Http;

class UnsplashController extends Controller
{
    // Proxy server-side supaya UNSPLASH_ACCESS_KEY tidak pernah terkirim ke browser
    // (Unsplash API tidak CORS-friendly untuk search langsung dari client JS).
    public function search(Request $request): JsonResponse
    {
        $key = config('services.unsplash.key');
        if (! $key) {
            return response()->json(['message' => 'UNSPLASH_ACCESS_KEY belum diisi di .env'], 503);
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
            return response()->json(['message' => 'Gagal mengambil hasil dari Unsplash'], 502);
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

    // Dipanggil sekali saat user benar-benar memakai sebuah foto, sesuai Unsplash API
    // Guidelines (trigger GET ke download_location untuk tracking pemakaian).
    public function trackDownload(Request $request): JsonResponse
    {
        $key = config('services.unsplash.key');
        if (! $key) {
            return response()->json(['message' => 'UNSPLASH_ACCESS_KEY belum diisi di .env'], 503);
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
