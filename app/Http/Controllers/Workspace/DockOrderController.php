<?php

namespace App\Http\Controllers\Workspace;

use App\Http\Controllers\Controller;
use App\Models\Setting;
use App\Support\DockOrder;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Validation\Rule;

class DockOrderController extends Controller
{
    public function show(): JsonResponse
    {
        return response()->json([
            'order' => Setting::where('key', DockOrder::SETTING_KEY)->value('value') ?? [],
            'hidden' => Setting::where('key', DockOrder::HIDDEN_KEY)->value('value') ?? [],
        ]);
    }

    public function update(Request $request): JsonResponse
    {
        // Keduanya `sometimes`: reorder mengirim `order` saja, cabut/pasang mengirim
        // `hidden` saja. Yang tak dikirim TIDAK ditulis — kalau tidak, satu jalur
        // akan mengosongkan nilai milik jalur lain.
        $validated = $request->validate([
            'order' => ['sometimes', 'array'],
            'order.*' => ['string', 'distinct'],
            'hidden' => ['sometimes', 'array'],
            'hidden.*' => ['string', 'distinct', Rule::notIn(DockOrder::PINNED_SLUGS)],
        ]);

        foreach ([DockOrder::SETTING_KEY => 'order', DockOrder::HIDDEN_KEY => 'hidden'] as $key => $field) {
            if (array_key_exists($field, $validated)) {
                Setting::updateOrCreate(['key' => $key], ['value' => $validated[$field]]);
            }
        }

        return $this->show();
    }
}
