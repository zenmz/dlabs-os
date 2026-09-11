<?php

namespace App\Http\Controllers\Workspace;

use App\Events\WindowLayoutUpdated;
use App\Http\Controllers\Controller;
use App\Models\Setting;
use App\Support\WindowLayout;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;

class WindowLayoutController extends Controller
{
    private const SETTING_KEY = WindowLayout::SETTING_KEY;

    public function show(): JsonResponse
    {
        return response()->json(Setting::where('key', self::SETTING_KEY)->value('value') ?? ['windows' => []]);
    }

    public function update(Request $request): JsonResponse
    {
        // Full replace (bukan merge partial seperti widget_layout) — browser
        // selalu punya state lengkap semua window terbuka saat commit, jadi
        // aman menimpa seluruhnya sekali jalan.
        $validated = $request->validate([
            'windows' => ['present', 'array'],
            // windowUid = identitas window yang stabil sepanjang hidupnya (dibuat sekali
            // di client saat window dibuka, crypto.randomUUID()) — TIDAK BOLEH direkonstruksi
            // dari posisi array di client maupun di sini. Skema lama (id = indeks array saat
            // hydrate) menyebabkan Svelte keyed-each salah reuse instance window saat urutan
            // array berubah antar tab, sehingga slot window bisa menampilkan plugin yang salah.
            'windows.*.windowUid' => ['required', 'string'],
            'windows.*.pluginSlug' => ['required', 'string'],
            'windows.*.instanceKey' => ['nullable', 'string'],
            'windows.*.title' => ['nullable', 'string'],
            'windows.*.x' => ['required', 'numeric'],
            'windows.*.y' => ['required', 'numeric'],
            'windows.*.width' => ['required', 'numeric'],
            'windows.*.height' => ['required', 'numeric'],
            'windows.*.zIndex' => ['required', 'integer'],
            'windows.*.minimized' => ['required', 'boolean'],
            'windows.*.mode' => ['nullable', 'string'],
            'windows.*.restore' => ['nullable', 'array'],
            'windows.*.args' => ['nullable', 'array'],
            // Geometri chrome window (lebar & status lipat panel inspector kanan).
            // WAJIB terdaftar di sini: validate() hanya mengembalikan key yang
            // dideklarasikan, jadi field tak terdaftar dibuang DIAM-DIAM — state-nya
            // akan hilang tiap reload tanpa satu pun error yang terlihat.
            'windows.*.chrome' => ['nullable', 'array'],
            'windows.*.chrome.inspectorWidth' => ['nullable', 'numeric'],
            'windows.*.chrome.inspectorCollapsed' => ['nullable', 'boolean'],
            // activeSpace = windowUid window full-screen aktif (null = desktop biasa) —
            // bukan lagi indeks array.
            'activeSpace' => ['nullable', 'string'],
            'viewport' => ['nullable', 'array'],
            'viewport.width' => ['nullable', 'numeric'],
            'viewport.height' => ['nullable', 'numeric'],
            // Identitas tab pengirim — dipantulkan mentah di event broadcast supaya tab
            // pengirim bisa mengabaikan gemanya sendiri (state sudah di-apply optimistic
            // secara lokal). Tidak disimpan ke Setting (lihat Arr::except di bawah).
            'originId' => ['nullable', 'string'],
        ]);

        $stored = collect($validated)->except('originId')->all();
        Setting::updateOrCreate(['key' => self::SETTING_KEY], ['value' => $stored]);

        WindowLayoutUpdated::dispatch($stored, $validated['originId'] ?? null);

        return response()->json($stored);
    }
}
