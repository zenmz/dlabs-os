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

    /** Announces to everyone when the registered cards differ from the last full announcement. */
    public function announceIfChanged(): bool
    {
        if (($this->state()['fingerprint'] ?? null) === $this->registry->fingerprint()) {
            return false;
        }

        $this->announceAll();

        return true;
    }

    /**
     * Announces to every peer; only a full announcement that reached everyone records the new state,
     * so tombstones for removed agents keep going out until then.
     *
     * @return list<string> recipients whose send failed
     */
    public function announceAll(): array
    {
        $failed = $this->announceTo($this->allPeers());
        if ($failed === []) {
            Setting::updateOrCreate(['key' => self::STATE_KEY], ['value' => [
                'fingerprint' => $this->registry->fingerprint(),
                'agents' => array_keys($this->registry->cards()),
            ]]);
        }

        return $failed;
    }

    /**
     * Sends the current cards, plus an empty card for each agent of the last full announcement that is gone.
     *
     * @param  list<string>  $recipients
     * @return list<string> recipients whose send failed
     */
    public function announceTo(array $recipients): array
    {
        $self = $this->selfId();
        $cards = array_map(fn ($card) => $card->announced(), array_values($this->registry->cards()));
        foreach (array_diff((array) ($this->state()['agents'] ?? []), array_column($cards, 'agent')) as $gone) {
            $cards[] = ['agent' => $gone, 'capabilities' => []];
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
