<?php

namespace App\Plugins\DCalendar\Support;

use App\AgentMesh\Policy\PolicyGates;
use App\AgentMesh\Registry\AgentCall;
use App\AgentMesh\Registry\AgentCard;
use App\AgentMesh\Registry\AgentRegistry;
use App\AgentMesh\Registry\AgentResult;
use App\AgentMesh\Registry\Capability;
use App\Plugins\DCalendar\Models\Proposal;
use Carbon\CarbonImmutable;
use Illuminate\Support\Facades\Validator;

/** The `dcalendar` agent card: free/busy for project members (model-free) and meeting proposals that wait for the owner. */
class CalendarAgent
{
    public const AVAILABILITY = 'dcalendar.availability';

    public const PROPOSE_SLOT = 'dcalendar.propose_slot';

    public function __construct(private Availability $availability) {}

    public function register(AgentRegistry $registry, PolicyGates $gates): void
    {
        $registry->register(new AgentCard('dcalendar', 'DCalendar', [
            new Capability(self::AVAILABILITY, 'read', false, 'Free/busy blocks of the owner for a range (at most 31 days ahead); titles only for events shared to the asking project.', [
                'type' => 'object',
                'properties' => ['from' => ['type' => 'string', 'format' => 'date-time'], 'to' => ['type' => 'string', 'format' => 'date-time']],
            ], fn (AgentCall $call) => $this->availability($call)),
            new Capability(self::PROPOSE_SLOT, 'action', false, 'Propose up to 5 meeting slots; the owner picks one or declines.', [
                'type' => 'object',
                'required' => ['title', 'duration_minutes', 'candidates'],
                'properties' => [
                    'title' => ['type' => 'string'],
                    'duration_minutes' => ['type' => 'integer'],
                    'candidates' => ['type' => 'array', 'items' => ['type' => 'object', 'properties' => ['start' => ['type' => 'string'], 'end' => ['type' => 'string']]]],
                ],
            ], fn (AgentCall $call) => $this->proposeSlot($call)),
        ]));
        // free/busy is what a colleague needs most while the owner is heads-down, and it already shows the focus span
        $gates->focusExempt(self::AVAILABILITY);
    }

    private function availability(AgentCall $call): array
    {
        $data = $this->availability->answer($call->args['from'] ?? null, $call->args['to'] ?? null, $call->caller->project, CarbonImmutable::now());

        return ['text' => $this->availability->summary($data), 'data' => $data];
    }

    // Runs after core approval; the owner then picks a slot in the calendar, which completes the action.
    private function proposeSlot(AgentCall $call): AgentResult
    {
        if ($call->caller->isOwner() || $call->caller->project === null) {
            return new AgentResult('failed', $call->corrId, ['summary' => 'Meeting proposals come from project members.']);
        }
        $v = Validator::make($call->args, [
            'title' => ['required', 'string', 'max:255'],
            'duration_minutes' => ['required', 'integer', 'between:5,720'],
            'candidates' => ['required', 'array', 'min:1', 'max:5'],
            'candidates.*.start' => ['required', 'date'],
            'candidates.*.end' => ['required', 'date', 'after:candidates.*.start'],
        ]);
        if ($v->fails()) {
            return new AgentResult('failed', $call->corrId, ['summary' => 'The proposal is not valid: '.$v->errors()->first()]);
        }
        $data = $v->validated();
        $project = $call->caller->project;
        Proposal::firstOrCreate(['corr_id' => $call->corrId], [
            'sender' => $call->caller->peer,
            'project_provider' => $project->provider,
            'project_uid' => $project->uid,
            'project_creator' => $project->creator,
            'title' => $data['title'],
            'duration_minutes' => $data['duration_minutes'],
            'candidates' => array_map(fn ($c) => [
                'start' => CarbonImmutable::parse($c['start'])->utc()->format('Y-m-d\TH:i:s\Z'),
                'end' => CarbonImmutable::parse($c['end'])->utc()->format('Y-m-d\TH:i:s\Z'),
            ], $data['candidates']),
        ]);

        return AgentResult::pending($call->corrId);
    }
}
