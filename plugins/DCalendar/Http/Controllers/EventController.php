<?php

namespace App\Plugins\DCalendar\Http\Controllers;

use App\Http\Controllers\Controller;
use App\Plugins\DCalendar\Models\Event;
use App\Plugins\DCalendar\Support\EventInput;
use App\Plugins\DCalendar\Support\EventWriter;
use App\Plugins\DCalendar\Support\OccurrenceExpander;
use App\Plugins\DCalendar\Support\Preferences;
use App\Plugins\DCalendar\Support\SharedProjects;
use App\Support\ApiMessage;
use Carbon\CarbonImmutable;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;

class EventController extends Controller
{
    public const MAX_RANGE_DAYS = 400;

    public function __construct(
        private OccurrenceExpander $expander,
        private EventWriter $writer,
        private SharedProjects $projects,
        private Preferences $preferences,
    ) {}

    public function index(Request $request): JsonResponse
    {
        $data = $request->validate([
            'from' => ['required', 'date'],
            'to' => ['required', 'date', 'after:from'],
        ]);
        $from = CarbonImmutable::parse($data['from'])->utc();
        $to = CarbonImmutable::parse($data['to'])->utc();
        if ($from->diffInDays($to) > self::MAX_RANGE_DAYS) {
            return ApiMessage::error('dcalendar::errors.range_too_long', ['days' => self::MAX_RANGE_DAYS]);
        }

        return response()->json(['occurrences' => $this->expander->between($from, $to)]);
    }

    public function store(Request $request): JsonResponse
    {
        $input = EventInput::validate($request->all(), $this->projects);
        $defaults = $this->preferences->get()['reminders'][$input['attributes']['all_day'] ? 'all_day' : 'timed'];
        $event = $this->writer->create($input['attributes'], $input['reminders'], $defaults);

        return response()->json(['event' => ['id' => $event->id, 'uuid' => $event->uuid]], 201);
    }

    public function update(Request $request, Event $event): JsonResponse
    {
        [$scope, $originalStart] = $this->scope($request);
        $input = EventInput::validate($request->except(['scope', 'original_start']), $this->projects);
        $saved = $this->writer->update($event, $input['attributes'], $input['reminders'], $scope, $originalStart);

        return response()->json(['event' => ['id' => $saved->id, 'uuid' => $saved->uuid]]);
    }

    public function destroy(Request $request, Event $event): JsonResponse
    {
        [$scope, $originalStart] = $this->scope($request);
        $this->writer->delete($event, $scope, $originalStart);

        return response()->json(['ok' => true]);
    }

    public function projects(): JsonResponse
    {
        return response()->json(['projects' => $this->projects->all()]);
    }

    /** @return array{0:string, 1:?string} */
    private function scope(Request $request): array
    {
        $data = $request->validate([
            'scope' => ['sometimes', 'in:'.implode(',', EventWriter::SCOPES)],
            'original_start' => ['nullable', 'string', 'max:32'],
        ]);

        return [$data['scope'] ?? 'all', $data['original_start'] ?? null];
    }
}
