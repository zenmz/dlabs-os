<?php

namespace App\Plugins\DCalendar\Http\Controllers;

use App\Http\Controllers\Controller;
use App\Plugins\DCalendar\Support\ReminderScheduler;
use Carbon\CarbonImmutable;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;

class ReminderController extends Controller
{
    public function __construct(private ReminderScheduler $scheduler) {}

    public function upcoming(Request $request): JsonResponse
    {
        $data = $request->validate(['horizon' => ['sometimes', 'integer', 'between:1,2880']]);

        $now = CarbonImmutable::now();

        return response()->json([
            'server_now' => $now->utc()->format('Y-m-d\TH:i:s.v\Z'),
            'reminders' => $this->scheduler->upcoming($now, (int) ($data['horizon'] ?? 1440)),
        ]);
    }

    public function missed(): JsonResponse
    {
        return response()->json(['reminders' => $this->scheduler->missed(CarbonImmutable::now())]);
    }

    public function claim(Request $request): JsonResponse
    {
        $data = $request->validate($this->itemRules(''));

        $now = CarbonImmutable::now();

        return response()->json([
            ...$this->scheduler->claim((int) $data['event_id'], $data['occurrence_start'], (int) $data['offset_minutes'], $now),
            'server_now' => $now->utc()->format('Y-m-d\TH:i:s.v\Z'),
        ]);
    }

    public function dismiss(Request $request): JsonResponse
    {
        $data = $request->validate(['items' => ['required', 'array', 'max:200'], ...$this->itemRules('items.*.')]);

        return response()->json(['dismissed' => $this->scheduler->dismiss($data['items'], CarbonImmutable::now())]);
    }

    private function itemRules(string $prefix): array
    {
        return [
            $prefix.'event_id' => ['required', 'integer'],
            $prefix.'occurrence_start' => ['required', 'string', 'max:32'],
            $prefix.'offset_minutes' => ['required', 'integer', 'between:-1440,40320'],
        ];
    }
}
