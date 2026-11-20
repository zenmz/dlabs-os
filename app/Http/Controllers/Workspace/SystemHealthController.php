<?php

namespace App\Http\Controllers\Workspace;

use App\Http\Controllers\Controller;
use App\Services\System\DaemonHealthService;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Throwable;

/** REST API for drunnerd daemon health and host metrics. */
class SystemHealthController extends Controller
{
    public function __construct(
        private DaemonHealthService $healthService,
    ) {}

    public function daemons(): JsonResponse
    {
        $status = $this->healthService->getDaemonsStatus();

        return response()->json($status);
    }

    public function daemon(string $slug): JsonResponse
    {
        $unit = $this->healthService->getDaemonDetail($slug);
        if ($unit === null) {
            return response()->json(['error' => "Daemon unit '{$slug}' not found"], 404);
        }

        return response()->json($unit);
    }

    public function logs(Request $request, string $slug): JsonResponse
    {
        $tail = max(10, min(1000, $request->integer('tail', 200)));

        try {
            $lines = $this->healthService->getDaemonLogs($slug, $tail);

            return response()->json([
                'slug' => $slug,
                'tail' => $tail,
                'lines' => $lines,
            ]);
        } catch (Throwable $e) {
            return response()->json(['error' => $e->getMessage()], 400);
        }
    }

    public function action(Request $request, string $slug): JsonResponse
    {
        $action = (string) $request->input('action', 'restart');
        $reason = $request->input('reason');

        try {
            $result = $this->healthService->executeAction(
                slug: $slug,
                action: $action,
                reason: is_string($reason) ? $reason : null,
                actorType: 'user',
                actorName: 'Desktop User',
            );

            return response()->json([
                'ok' => true,
                'message' => "Action '{$action}' sent to daemon '{$slug}'",
                'result' => $result,
            ]);
        } catch (Throwable $e) {
            return response()->json(['ok' => false, 'error' => $e->getMessage()], 400);
        }
    }

    public function metrics(): JsonResponse
    {
        $metrics = $this->healthService->getSystemMetrics();

        return response()->json($metrics);
    }
}
