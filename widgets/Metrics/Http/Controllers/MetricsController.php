<?php

namespace App\Widgets\Metrics\Http\Controllers;

use App\Http\Controllers\Controller;

class MetricsController extends Controller
{
    public function info()
    {
        return response()->json([
            'daemon_base' => rtrim((string) config('metrics.daemon_base_public'), '/'),
        ]);
    }
}
