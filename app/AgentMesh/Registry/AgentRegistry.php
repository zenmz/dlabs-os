<?php

namespace App\AgentMesh\Registry;

use App\AgentMesh\Events\AgentResultReceived;
use App\AgentMesh\Policy\AnswererUnavailable;
use App\AgentMesh\Policy\AnswerFailed;
use App\AgentMesh\RefusalReason;
use Illuminate\Support\Carbon;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Str;
use InvalidArgumentException;
use Throwable;

/** Agent cards registered by packages in their provider `boot()`; a singleton that fills once per Octane worker. */
class AgentRegistry
{
    /** @var array<string, AgentCard> */
    private array $cards = [];

    /** @var array<string, Capability> */
    private array $capabilities = [];

    public function register(AgentCard $card): void
    {
        foreach ($card->capabilities as $capability) {
            $owner = $this->capabilities[$capability->id] ?? null;
            if ($owner !== null && $owner->agent() !== $card->agent) {
                throw new InvalidArgumentException("Capability {$capability->id} is already registered.");
            }
        }

        foreach ($this->cards[$card->agent]->capabilities ?? [] as $old) {
            unset($this->capabilities[$old->id]);
        }
        $this->cards[$card->agent] = $card;
        foreach ($card->capabilities as $capability) {
            $this->capabilities[$capability->id] = $capability;
        }
    }

    /** @return array<string, AgentCard> */
    public function cards(): array
    {
        ksort($this->cards);

        return $this->cards;
    }

    public function capability(string $id): ?Capability
    {
        return $this->capabilities[$id] ?? null;
    }

    /** Stable over what peers see (ids, modes, model flags); changes whenever an announcement is due. */
    public function fingerprint(): string
    {
        return hash('sha256', json_encode(array_map(fn (AgentCard $c) => $c->announced(), array_values($this->cards()))));
    }

    /**
     * Finishes an owner-side `invoke()` that returned `pending`: claims the call once and emits `AgentResultReceived`
     * after the surrounding transaction commits (at once outside one). Packages call this when their job ends and
     * never dispatch the event themselves; false when the `corr_id` is not an open local call.
     */
    public function complete(string $corrId, string $capability, AgentResult $result): bool
    {
        if (! $result->isFinal()) {
            return false;
        }
        $claimed = DB::table('agent_local_calls')->where('corr_id', $corrId)->where('capability', $capability)->whereNull('completed_at')
            ->update(['completed_at' => now(), 'updated_at' => now()]);
        if ($claimed !== 1) {
            return false;
        }

        DB::afterCommit(function () use ($corrId, $result) {
            try {
                AgentResultReceived::dispatch($corrId, $result->status, $result->reason?->value, $result->result ?? [], 'local');
            } catch (Throwable $e) {
                report($e);
            }
        });

        return true;
    }

    /** Ends owner-side calls pending past their capability's async limit as `failed` / `expired`; called by the sweeper. */
    public function expireLocal(): int
    {
        $count = 0;
        foreach (DB::table('agent_local_calls')->whereNull('completed_at')->where('created_at', '<', now()->subMinute())->get(['corr_id', 'capability', 'created_at']) as $call) {
            $minutes = $this->capability($call->capability)?->asyncMinutes() ?? Capability::defaultAsyncMinutes();
            if (Carbon::parse($call->created_at)->gte(now()->subMinutes($minutes))) {
                continue;
            }
            $count += $this->complete($call->corr_id, $call->capability, new AgentResult('failed', $call->corr_id, ['summary' => 'The action expired.'], RefusalReason::Expired)) ? 1 : 0;
        }

        return $count;
    }

    /**
     * Runs a capability on this node. The peer path calls this only after AgentPolicy allowed the request.
     * `AnswererUnavailable` propagates so the caller keeps the request queued instead of reporting it failed.
     *
     * @param  array<string, mixed>  $args
     */
    public function invoke(string $capabilityId, array $args, Caller $caller, ?string $corrId = null, ?string $question = null): AgentResult
    {
        if ($corrId !== null && $caller->isOwner() && DB::table('agent_local_calls')->where('corr_id', $corrId)->exists()) {
            throw new InvalidArgumentException('That corr_id was already used for a local call.');
        }
        $corrId ??= (string) Str::uuid();
        $capability = $this->capability($capabilityId);
        if ($capability === null || ($capability->ownerOnly && ! $caller->isOwner())) {
            return AgentResult::unavailable($corrId);
        }

        try {
            $out = ($capability->handler)(new AgentCall($capability, $args, $caller, $corrId, $question));
        } catch (AnswererUnavailable $e) {
            throw $e;
        } catch (AnswerFailed $e) {
            return new AgentResult($e->reason !== null ? 'denied' : 'failed', $corrId, ['summary' => 'The answer could not be completed.', 'final' => true, 'cost' => $e->cost], $e->reason);
        } catch (Throwable $e) {
            report($e);

            return new AgentResult('failed', $corrId, ['summary' => 'The capability failed.']);
        }

        if ($out instanceof AgentResult) {
            $out = $out->corrId === $corrId ? $out : new AgentResult($out->status, $corrId, $out->result, $out->reason);
            if ($out->status === 'pending' && $capability->mode === 'read') {
                return new AgentResult('failed', $corrId, ['summary' => 'A read capability cannot answer later.']);
            }
            if ($out->status === 'pending' && $caller->isOwner()) {
                DB::table('agent_local_calls')->insertOrIgnore([
                    'corr_id' => $corrId, 'capability' => $capabilityId, 'created_at' => now(), 'updated_at' => now(),
                ]);
            }

            return $out;
        }
        $done = $capability->mode === 'action' ? 'done' : 'answered';

        return new AgentResult($done, $corrId, is_array($out) ? $out : (is_string($out) ? ['text' => $out] : []));
    }
}
