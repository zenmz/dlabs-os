<?php

namespace App\Plugins\DCalendar\Support;

use App\AgentMesh\Inbound\ApprovalQueue;
use App\AgentMesh\RefusalReason;
use App\AgentMesh\Registry\AgentResult;
use App\Plugins\DCalendar\Models\Event;
use App\Plugins\DCalendar\Models\Proposal;
use Carbon\CarbonImmutable;
use DomainException;
use Illuminate\Support\Facades\DB;
use Illuminate\Validation\ValidationException;

/** The owner's answer to a meeting proposal; the peer hears back only the chosen slot, never the calendar. */
class ProposalDecisions
{
    public function __construct(
        private EventWriter $writer,
        private SharedProjects $projects,
        private Preferences $preferences,
        private OccurrenceExpander $expander,
    ) {}

    // resolved on use: listing proposals works even where core has not switched the agent mesh on
    private function queue(): ApprovalQueue
    {
        return app(ApprovalQueue::class);
    }

    /** Candidates with a flag for clashes with the owner's busy/focus events. */
    public function withConflicts(Proposal $p): array
    {
        return array_map(function ($c) {
            $clash = collect($this->expander->between(CarbonImmutable::parse($c['start']), CarbonImmutable::parse($c['end'])))
                ->contains(fn ($o) => in_array($o['show_as'], ['busy', 'focus'], true));

            return $c + ['conflict' => $clash];
        }, $p->candidates);
    }

    public function accept(Proposal $p, int $index, bool $share): Event
    {
        $candidate = $p->candidates[$index] ?? null;
        if ($p->status !== 'pending' || $candidate === null) {
            throw ValidationException::withMessages(['proposal' => __('dcalendar::errors.proposal_closed')]);
        }
        $ref = $p->projectRef()->toArray();
        $shared = $share && $this->projects->contains($ref);

        try {
            return DB::transaction(function () use ($p, $candidate, $shared, $ref) {
                $event = $this->writer->create([
                    'title' => $p->title, 'notes' => null, 'location' => null, 'all_day' => false,
                    'tzid' => $this->preferences->zone(), 'show_as' => 'busy', 'rrule' => null,
                    'starts_at' => CarbonImmutable::parse($candidate['start']), 'ends_at' => CarbonImmutable::parse($candidate['end']),
                    'start_date' => null, 'end_date' => null,
                    'visibility' => $shared ? 'shared' : 'private',
                    'project_provider' => $shared ? $ref['provider'] : null,
                    'project_uid' => $shared ? $ref['uid'] : null,
                    'project_creator' => $shared ? $ref['creator'] : null,
                ], null, $this->preferences->get()['reminders']['timed']);
                $done = new AgentResult('done', $p->corr_id, [
                    'summary' => 'Accepted: '.$candidate['start'].' to '.$candidate['end'].' (UTC).',
                    'artifacts' => ['start' => $candidate['start'], 'end' => $candidate['end']],
                ]);
                // no answer could be sent (core already expired the action): the throw rolls the event back
                if (! $this->queue()->complete($p->sender, $p->corr_id, CalendarAgent::PROPOSE_SLOT, $done)) {
                    throw new DomainException('expired');
                }
                $p->update(['status' => 'accepted', 'event_id' => $event->id, 'chosen_start' => $candidate['start']]);

                return $event;
            });
        } catch (DomainException) {
            $this->expire($p);
        }
    }

    public function reject(Proposal $p): void
    {
        if ($p->status !== 'pending') {
            throw ValidationException::withMessages(['proposal' => __('dcalendar::errors.proposal_closed')]);
        }
        $rejected = new AgentResult('rejected', $p->corr_id, ['summary' => 'Declined by the owner.'], RefusalReason::OwnerRejected);
        if (! $this->queue()->complete($p->sender, $p->corr_id, CalendarAgent::PROPOSE_SLOT, $rejected)) {
            $this->expire($p);
        }
        $p->update(['status' => 'rejected']);
    }

    // Core may have timed the action out already; then nothing reaches the peer and the proposal closes as expired.
    private function expire(Proposal $p): never
    {
        $p->update(['status' => 'expired']);
        throw ValidationException::withMessages(['proposal' => __('dcalendar::errors.proposal_expired')]);
    }
}
