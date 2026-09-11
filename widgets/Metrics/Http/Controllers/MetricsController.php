<?php

namespace App\Widgets\Metrics\Http\Controllers;

use App\Http\Controllers\Controller;

/**
 * API kecil widget Metrics (/api/metrics/*). Data metrik nyata (snapshot/history/stream)
 * TIDAK lewat sini — browser bicara LANGSUNG ke daemon metricsd (SSE). Controller ini
 * cuma mengabarkan alamat daemon yang benar-benar dijangkau browser (base publik), agar
 * di Docker multi-peer frontend tak salah alamat (port host per-peer ≠ 127.0.0.1:3030 di
 * dalam container). Pola sama dgn P2pController::info().
 */
class MetricsController extends Controller
{
    /** Base daemon metricsd untuk browser → metricsStore tahu ke mana fetch/SSE. */
    public function info()
    {
        return response()->json([
            'daemon_base' => rtrim((string) config('metrics.daemon_base_public'), '/'),
        ]);
    }
}
