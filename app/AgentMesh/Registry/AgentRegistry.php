<?php

namespace App\AgentMesh\Registry;

use App\AgentMesh\Policy\AnswererUnavailable;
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
     * Runs a capability on this node. The peer path calls this only after AgentPolicy allowed the request.
     * `AnswererUnavailable` propagates so the caller keeps the request queued instead of reporting it failed.
     *
     * @param  array<string, mixed>  $args
     */
    public function invoke(string $capabilityId, array $args, Caller $caller, ?string $corrId = null, ?string $question = null): AgentResult
    {
        $corrId ??= (string) Str::uuid();
        $capability = $this->capability($capabilityId);
        if ($capability === null) {
            return AgentResult::unavailable($corrId);
        }

        try {
            $out = ($capability->handler)(new AgentCall($capability, $args, $caller, $corrId, $question));
        } catch (AnswererUnavailable $e) {
            throw $e;
        } catch (Throwable $e) {
            report($e);

            return new AgentResult('failed', $corrId, ['summary' => 'The capability failed.']);
        }

        if ($out instanceof AgentResult) {
            return $out;
        }
        $done = $capability->mode === 'action' ? 'done' : 'answered';

        return new AgentResult($done, $corrId, is_array($out) ? $out : (is_string($out) ? ['text' => $out] : []));
    }
}
