<?php

namespace App\Http\Controllers\Workspace;

use App\Http\Controllers\Controller;
use App\Models\Setting;
use App\Support\DesktopIcons;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;

class DesktopIconsController extends Controller
{
    public function show(): JsonResponse
    {
        return response()->json([
            'items' => Setting::where('key', DesktopIcons::SETTING_KEY)->value('value') ?? [],
        ]);
    }

    public function update(Request $request): JsonResponse
    {
        // Tiap field didaftarkan eksplisit: validate() cuma mengembalikan key yang
        // punya rule, jadi field yang lupa didaftarkan hilang senyap tiap simpan.
        $validated = $request->validate([
            // `present`, bukan `required`: menghapus pintasan TERAKHIR mengirim
            // daftar kosong, dan `required` menolaknya — store menelan error simpan
            // tanpa toast, jadi ikon itu akan hidup lagi tiap reload.
            'items' => ['present', 'array'],
            'items.*.slug' => ['required', 'string', 'distinct'],
            'items.*.col' => ['required', 'integer', 'min:0'],
            'items.*.row' => ['required', 'integer', 'min:0'],
        ]);

        Setting::updateOrCreate(
            ['key' => DesktopIcons::SETTING_KEY],
            ['value' => $validated['items']]
        );

        return response()->json(['items' => $validated['items']]);
    }
}
