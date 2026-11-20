<?php

namespace App\AgentMesh\Presence;

use App\AgentMesh\Contracts\AvailabilitySource;
use App\Models\Setting;
use App\Services\P2pService;
use Carbon\CarbonImmutable;
use InvalidArgumentException;
use Throwable;

/**
 * Presence from core, no package needed. Precedence: away (screen locked or stale activity) > the owner's manual
 * status while it has not expired > the calendar's current block > online. `offline` is never produced here:
 * the asker computes it when a node does not answer.
 */
class PresenceService
{
    public const STATES = ['online', 'away', 'busy', 'focus'];

    private const KEY = 'agent_mesh_manual_status';

    public function __construct(private P2pService $p2p) {}

    public function current(): string
    {
        if ($this->p2p->isAway()) {
            return 'away';
        }
        if (($manual = $this->manual()) !== null) {
            return $manual['status'];
        }

        return $this->calendarBlock()['state'] ?? 'online';
    }

    /** @return array{status: string, until: ?string}|null */
    public function manual(): ?array
    {
        $value = (array) (Setting::where('key', self::KEY)->value('value') ?? []);
        $status = $value['status'] ?? null;
        $until = $value['until'] ?? null;
        if (! in_array($status, self::STATES, true)) {
            return null;
        }
        if ($until !== null) {
            try {
                if (! is_string($until) || CarbonImmutable::parse($until)->isPast()) {
                    return null;
                }
            } catch (Throwable) {
                return null;
            }
        }

        return ['status' => $status, 'until' => is_string($until) ? $until : null];
    }

    /** @throws InvalidArgumentException */
    public function setManual(string $status, ?CarbonImmutable $until = null): void
    {
        if (! in_array($status, self::STATES, true)) {
            throw new InvalidArgumentException("Unknown presence status {$status}.");
        }
        Setting::updateOrCreate(['key' => self::KEY], ['value' => ['status' => $status, 'until' => $until?->toIso8601String()]]);
    }

    public function clearManual(): void
    {
        Setting::where('key', self::KEY)->delete();
    }

    /** @return array{state: string, until: ?string}|null */
    public function calendarBlock(): ?array
    {
        if (! app()->bound(AvailabilitySource::class)) {
            return null;
        }
        try {
            $block = app(AvailabilitySource::class)->currentBlock();
        } catch (Throwable $e) {
            report($e);

            return null;
        }

        return is_array($block) && in_array($block['state'] ?? null, ['busy', 'focus'], true)
            ? ['state' => $block['state'], 'until' => is_string($block['until'] ?? null) ? $block['until'] : null]
            : null;
    }
}
