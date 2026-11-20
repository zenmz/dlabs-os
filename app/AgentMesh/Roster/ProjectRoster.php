<?php

namespace App\AgentMesh\Roster;

use App\AgentMesh\Events\RosterChanged;
use App\AgentMesh\Models\AgentRoster;
use App\AgentMesh\ProjectRef;
use App\Services\P2pService;
use Illuminate\Support\Facades\DB;
use InvalidArgumentException;
use Throwable;

/** Core-held membership per project; packages only publish it, AgentPolicy reads only this. */
class ProjectRoster
{
    public const APP = 'droster';

    public const TYPE = 'roster';

    public const MAX_MEMBERS = 500;

    public const TITLE_MAX = 255;

    public const REPO_HINT_MAX = 512;

    public const DISPLAY_NAME_MAX = 120;

    private const TRANSACTION_ATTEMPTS = 5;

    public function __construct(private P2pService $p2p) {}

    public function isMember(string $endpointId, ProjectRef $project): bool
    {
        $roster = $this->find($project);

        return $roster !== null && in_array($endpointId, $roster->memberIds(), true);
    }

    /** Projects this node and `$endpointId` both belong to. @return list<ProjectRef> */
    public function sharedProjects(string $endpointId): array
    {
        $self = $this->selfId();
        if ($self === '') {
            return [];
        }
        $shared = [];
        foreach (AgentRoster::query()->get() as $roster) {
            $ids = $roster->memberIds();
            if (in_array($endpointId, $ids, true) && in_array($self, $ids, true)) {
                $shared[] = $roster->projectRef();
            }
        }

        return $shared;
    }

    /** @return list<array{endpoint_id: string, display_name: string}> */
    public function membersOf(ProjectRef $project): array
    {
        return array_values((array) ($this->find($project)?->members ?? []));
    }

    public function repoOf(ProjectRef $project): ?string
    {
        $hint = $this->find($project)?->repo_hint;

        return $hint === null || $hint === '' ? null : $hint;
    }

    public function find(ProjectRef $project): ?AgentRoster
    {
        return AgentRoster::query()->find($project->key());
    }

    /**
     * Publish a new roster version from this node; only the project's creator may.
     * It goes to every member and to every endpoint this version removes.
     *
     * @param  list<array{endpoint_id: string, display_name?: string}>  $members
     * @return array{version: int, sent: list<string>, failed: list<string>}
     *
     * @throws InvalidArgumentException
     */
    public function publish(ProjectRef $project, string $title, ?string $repoHint, array $members): array
    {
        $self = $this->selfId();
        if ($self === '' || $self !== $project->creator) {
            throw new InvalidArgumentException('Only the project creator can publish its roster.');
        }

        $members = $this->normalizeMembers($members);
        if ($members === null) {
            throw new InvalidArgumentException('Roster members are malformed.');
        }
        $title = mb_substr($title, 0, self::TITLE_MAX);
        $repoHint = $repoHint === null ? null : mb_substr($repoHint, 0, self::REPO_HINT_MAX);

        [$version, $previous] = DB::transaction(function () use ($project, $title, $repoHint, $members) {
            $current = $this->find($project);
            $version = ($current?->version ?? 0) + 1;
            $previous = $current?->memberIds() ?? [];
            $this->store($project, $version, $title, $repoHint, $members);

            return [$version, $previous];
        }, self::TRANSACTION_ATTEMPTS);

        $now = array_column($members, 'endpoint_id');
        $recipients = array_values(array_diff(array_unique(array_merge($now, $previous)), [$self]));
        $payload = [
            'project_ref' => $project->toArray(),
            'version' => $version,
            'title' => $title,
            'repo_hint' => $repoHint,
            'members' => $members,
        ];

        $sent = [];
        $failed = [];
        foreach ($recipients as $recipient) {
            try {
                $this->p2p->mailboxSend($recipient, self::APP, self::TYPE, 'roster:'.$project->key().':'.$version, $payload);
                $sent[] = $recipient;
            } catch (Throwable) {
                $failed[] = $recipient;
            }
        }

        $this->dispatchChange($project, $previous, array_merge([$project->creator], $now));

        return ['version' => $version, 'sent' => $sent, 'failed' => $failed];
    }

    /**
     * Apply an inbound roster; the caller has already verified `sender` through the kernel.
     *
     * @return 'stored'|'not_creator'|'stale'|'malformed'
     */
    public function receive(string $sender, mixed $payload): string
    {
        if (! is_array($payload)) {
            return 'malformed';
        }
        $project = ProjectRef::tryFrom($payload['project_ref'] ?? null);
        $version = $payload['version'] ?? null;
        $members = $this->normalizeMembers($payload['members'] ?? null);
        $repoHint = $payload['repo_hint'] ?? null;
        $title = $payload['title'] ?? '';
        if ($project === null || ! is_int($version) || $version < 1 || $members === null
            || ($repoHint !== null && ! is_string($repoHint)) || ! is_string($title)
            || ! mb_check_encoding($title.($repoHint ?? ''), 'UTF-8')) {
            return 'malformed';
        }
        if ($sender !== $project->creator) {
            return 'not_creator';
        }

        $previous = DB::transaction(function () use ($project, $version, $title, $repoHint, $members) {
            $current = $this->find($project);
            if ($current !== null && $version <= $current->version) {
                return null;
            }
            $previous = $current?->memberIds() ?? [];
            $this->store($project, $version, mb_substr($title, 0, self::TITLE_MAX), $repoHint, $members);

            return $previous;
        }, self::TRANSACTION_ATTEMPTS);

        if ($previous === null) {
            return 'stale';
        }

        $this->dispatchChange($project, $previous, array_merge([$project->creator], array_column($members, 'endpoint_id')));

        return 'stored';
    }

    private function store(ProjectRef $project, int $version, string $title, ?string $repoHint, array $members): void
    {
        AgentRoster::query()->updateOrCreate(['project_key' => $project->key()], [
            'provider' => $project->provider,
            'uid' => $project->uid,
            'creator' => $project->creator,
            'version' => $version,
            'title' => $title,
            'repo_hint' => $repoHint === null ? null : mb_substr($repoHint, 0, self::REPO_HINT_MAX),
            'members' => $members,
        ]);
    }

    /** @return list<array{endpoint_id: string, display_name: string}>|null */
    private function normalizeMembers(mixed $members): ?array
    {
        if (! is_array($members) || ! array_is_list($members) || count($members) > self::MAX_MEMBERS) {
            return null;
        }

        $out = [];
        foreach ($members as $member) {
            $id = is_array($member) ? ($member['endpoint_id'] ?? null) : null;
            $name = is_array($member) ? ($member['display_name'] ?? '') : '';
            if (! is_string($id) || ! ProjectRef::isEndpointId($id)
                || ! is_string($name) || ! mb_check_encoding($name, 'UTF-8')) {
                return null;
            }
            $out[$id] = ['endpoint_id' => $id, 'display_name' => mb_substr($name, 0, self::DISPLAY_NAME_MAX)];
        }

        return array_values($out);
    }

    private function dispatchChange(ProjectRef $project, array $before, array $after): void
    {
        $after = array_values(array_unique($after));
        RosterChanged::dispatch($project, array_values(array_diff($after, $before)), array_values(array_diff($before, $after)));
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
