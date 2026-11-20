<?php

namespace App\AgentMesh\Http;

use App\AgentMesh\Presence\PresenceService;
use App\AgentMesh\Schedule\ScheduleSources;
use App\Support\ApiMessage;
use Carbon\CarbonImmutable;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Throwable;

/** The owner's presence (manual status) and the schedule-source reads for the calendar view. */
class PresenceController
{
    public function show(PresenceService $presence): JsonResponse
    {
        return response()->json(['presence' => $presence->current(), 'manual' => $presence->manual(), 'calendar' => $presence->calendarBlock()]);
    }

    public function update(Request $request, PresenceService $presence): JsonResponse
    {
        $status = $request->input('status');
        if ($status === null) {
            $presence->clearManual();

            return $this->show($presence);
        }
        $until = $request->input('until');
        try {
            $untilAt = is_string($until) && $until !== '' ? CarbonImmutable::parse($until) : null;
        } catch (Throwable) {
            return ApiMessage::error('agent_mesh.invalid_time');
        }
        if (! is_string($status) || ! in_array($status, PresenceService::STATES, true)) {
            return ApiMessage::error('agent_mesh.invalid_presence');
        }
        $presence->setManual($status, $untilAt);

        return $this->show($presence);
    }

    public function sources(ScheduleSources $sources): JsonResponse
    {
        return response()->json(['items' => $sources->list()]);
    }

    public function sourceItems(Request $request, ScheduleSources $sources, string $id): JsonResponse
    {
        $from = $request->query('from');
        $to = $request->query('to');
        if (! is_string($from) || ! is_string($to)) {
            return ApiMessage::error('agent_mesh.invalid_time');
        }

        return response()->json($sources->itemsFrom($id, $from, $to));
    }
}
