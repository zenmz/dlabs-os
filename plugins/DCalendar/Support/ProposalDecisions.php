<?php

namespace App\Plugins\DCalendar\Support;

use App\AgentMesh\Inbound\ApprovalQueue;
use App\AgentMesh\Models\AgentInbound;
use App\AgentMesh\RefusalReason;
use App\AgentMesh\Registry\AgentResult;
use App\AgentMesh\Roster\ProjectRoster;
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

    /** Candidates with a flag for clashes with the owner's busy/focus events. */
    public function withConflicts(Proposal $p): array
    {
        return array_map(function ($c) {
            $clash = collect($this->expander->between(CarbonImmutable::parse($c['start']), CarbonImmutable::parse($c['end'])))
                ->contains(fn ($o) => in_array($o['show_as'], ['busy', 'focus'], true));

            return $c + ['conflict' => $clash];
        }, $p->candidates);
    }

    // `running` is the moment between approval and the handler returning pending; `completing` is core sending the answer
    public const LIVE_STATES = ['running', 'running_async', 'completing'];

    /** False once core no longer runs the action: its inbound row is gone or in a terminal state. */
    public function isLive(Proposal $p): bool
    {
        if (! class_exists(AgentInbound::class)) {
            return false;
        }

        return AgentInbound::query()->where('sender', $p->sender)->where('corr_id', $p->corr_id)->whereIn('state', self::LIVE_STATES)->exists();
    }

    /** Closes pending proposals core has stopped running, so the list never offers one that cannot be answered. */
    public function sweep(): void
    {
        // a proposal stored a moment ago may not have its inbound row settled yet
        foreach (Proposal::where('status', 'pending')->where('created_at', '<', now()->subMinute())->get() as $p) {
            if (! $this->isLive($p)) {
                $p->update(['status' => 'expired']);
            }
        }
    }

    public function accept(Proposal $p, int $index, bool $share): ?Event
    {
        $candidate = $p->candidates[$index] ?? null;
        if ($candidate === null) {
            throw ValidationException::withMessages(['index' => __('dcalendar::errors.proposal_closed')]);
        }
        $ref = $p->projectRef();

        try {
            return DB::transaction(function () use ($p, $candidate, $share, $ref) {
                $this->claim($p, 'accepting');

                // a member removed since proposing gets a refusal, not a meeting
                if (! app(ProjectRoster::class)->isMember($p->sender, $ref)) {
                    $p->update(['status' => 'rejected']);
                    $this->complete($p, new AgentResult('rejected', $p->corr_id, ['summary' => 'The proposer is no longer a project member.'], RefusalReason::NotMember));

                    return null;
                }

                $shared = $share && $this->projects->contains($ref->toArray());
                $event = $this->writer->create([
                    'title' => $p->title, 'notes' => null, 'location' => null, 'all_day' => false,
                    'tzid' => $this->preferences->zone(), 'show_as' => 'busy', 'rrule' => null,
                    'starts_at' => CarbonImmutable::parse($candidate['start']), 'ends_at' => CarbonImmutable::parse($candidate['end']),
                    'start_date' => null, 'end_date' => null,
                    'visibility' => $shared ? 'shared' : 'private',
                    'project_provider' => $shared ? $ref->provider : null,
                    'project_uid' => $shared ? $ref->uid : null,
                    'project_creator' => $shared ? $ref->creator : null,
                ], null, $this->preferences->get()['reminders']['timed']);
                $p->update(['status' => 'accepted', 'event_id' => $event->id, 'chosen_start' => $candidate['start']]);
                $this->complete($p, new AgentResult('done', $p->corr_id, [
                    'summary' => 'Accepted: '.$candidate['start'].' to '.$candidate['end'].' (UTC).',
                    'artifacts' => ['start' => $candidate['start'], 'end' => $candidate['end']],
                ]));

                return $event;
            });
        } catch (DomainException) {
            $this->expire($p);
        }
    }

    public function reject(Proposal $p): void
    {
        try {
            DB::transaction(function () use ($p) {
                $this->claim($p, 'rejecting');
                $p->update(['status' => 'rejected']);
                $this->complete($p, new AgentResult('rejected', $p->corr_id, ['summary' => 'Declined by the owner.'], RefusalReason::OwnerRejected));
            });
        } catch (DomainException) {
            $this->expire($p);
        }
    }

    // Only one decision wins: the row moves out of `pending` atomically, and a second click finds nothing to claim.
    private function claim(Proposal $p, string $state): void
    {
        if (Proposal::whereKey($p->id)->where('status', 'pending')->update(['status' => $state]) !== 1) {
            throw ValidationException::withMessages(['proposal' => __('dcalendar::errors.proposal_closed')]);
        }
    }

    // Last statement of the transaction: a refused completion (core already expired the action) rolls everything back.
    private function complete(Proposal $p, AgentResult $result): void
    {
        if (! app(ApprovalQueue::class)->complete($p->sender, $p->corr_id, CalendarAgent::PROPOSE_SLOT, $result)) {
            throw new DomainException('expired');
        }
    }

    private function expire(Proposal $p): never
    {
        Proposal::whereKey($p->id)->whereIn('status', ['pending', 'accepting', 'rejecting'])->update(['status' => 'expired']);
        throw ValidationException::withMessages(['proposal' => __('dcalendar::errors.proposal_expired')]);
    }
}
