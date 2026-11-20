<?php

namespace App\AgentMesh\Mesh;

use App\AgentMesh\Models\AgentRoster;
use App\AgentMesh\Registry\AgentRegistry;
use App\Models\Setting;
use App\Services\P2pService;
use Illuminate\Support\Str;
use Throwable;

/** Sends this node's cards (ids, modes, model flags; no data) to every member of every shared project. */
class AgentCardAnnouncer
{
    private const STATE_KEY = 'agent_mesh_announced_cards';

    public function __construct(
        private AgentRegistry $registry,
        private P2pService $p2p,
    ) {}

    public const RETRY_MINUTES = 10;

    /**
     * Announces to everyone when the registered cards changed; otherwise retries only the peers a previous
     * announcement could not reach, at most every 10 minutes.
     */
    public function announceIfChanged(): bool
    {
        $state = $this->state();
        if (($state['fingerprint'] ?? null) !== $this->registry->fingerprint()) {
            $this->announceAll();

            return true;
        }
        $pending = (array) ($state['pending'] ?? []);
        if ($pending === [] || now()->timestamp < (int) ($state['retry_after'] ?? 0)) {
            return false;
        }
        $this->record(array_values(array_intersect($pending, $this->allPeers())) === [] ? [] : $this->announceTo(array_values(array_intersect($pending, $this->allPeers()))));

        return true;
    }

    /**
     * Announces to every peer and records the new fingerprint with the peers it did not reach; tombstones for
     * removed agents keep going out until every peer received them.
     *
     * @return list<string> recipients whose send failed
     */
    public function announceAll(): array
    {
        $state = $this->state();
        $current = array_keys($this->registry->cards());
        $tombstones = array_values(array_unique(array_diff(
            array_merge((array) ($state['tombstones'] ?? []), (array) ($state['agents'] ?? [])),
            $current,
        )));
        Setting::updateOrCreate(['key' => self::STATE_KEY], ['value' => array_merge($state, [
            'fingerprint' => $this->registry->fingerprint(),
            'agents' => $current,
            'tombstones' => $tombstones,
        ])]);

        $failed = $this->announceTo($this->allPeers());
        $this->record($failed);

        return $failed;
    }

    /**
     * Sends the current cards, plus an empty card for each removed agent not yet delivered everywhere.
     *
     * @param  list<string>  $recipients
     * @return list<string> recipients whose send failed
     */
    public function announceTo(array $recipients): array
    {
        $self = $this->selfId();
        $cards = array_map(fn ($card) => $card->announced(), array_values($this->registry->cards()));
        $state = $this->state();
        $gone = array_merge((array) ($state['tombstones'] ?? []), array_diff((array) ($state['agents'] ?? []), array_column($cards, 'agent')));
        foreach (array_values(array_unique(array_diff($gone, array_column($cards, 'agent')))) as $agent) {
            $cards[] = ['agent' => $agent, 'capabilities' => []];
        }

        $failed = [];
        foreach (array_values(array_unique($recipients)) as $recipient) {
            if ($recipient === $self || $recipient === '') {
                continue;
            }
            foreach ($cards as $card) {
                try {
                    $this->p2p->mailboxSend($recipient, AgentMessages::APP, AgentMessages::CARD, 'card:'.$card['agent'].':'.Str::ulid(), $card);
                } catch (Throwable) {
                    $failed[] = $recipient;
                    break;
                }
            }
        }

        return array_values(array_unique($failed));
    }

    /** @param  list<string>  $failed */
    private function record(array $failed): void
    {
        $state = $this->state();
        Setting::updateOrCreate(['key' => self::STATE_KEY], ['value' => array_merge($state, [
            'pending' => $failed,
            'retry_after' => $failed === [] ? 0 : now()->addMinutes(self::RETRY_MINUTES)->timestamp,
            'tombstones' => $failed === [] ? [] : (array) ($state['tombstones'] ?? []),
        ])]);
    }

    /** @return list<string> */
    public function allPeers(): array
    {
        $self = $this->selfId();
        if ($self === '') {
            return [];
        }

        $peers = [];
        foreach (AgentRoster::query()->get() as $roster) {
            $ids = $roster->memberIds();
            if (in_array($self, $ids, true)) {
                array_push($peers, ...$ids);
            }
        }

        return array_values(array_diff(array_unique($peers), [$self]));
    }

    private function state(): array
    {
        return (array) (Setting::where('key', self::STATE_KEY)->value('value') ?? []);
    }

    private function selfId(): string
    {
        try {
            return $this->p2p->endpointId();
        } catch (Throwable) {
            return '';
        }
    }
}
