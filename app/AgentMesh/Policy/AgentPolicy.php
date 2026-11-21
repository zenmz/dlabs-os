<?php

namespace App\AgentMesh\Policy;

use App\AgentMesh\Audit\AgentAuditLog;
use App\AgentMesh\Contracts\ContactBudget;
use App\AgentMesh\Contracts\FocusState;
use App\AgentMesh\ProjectRef;
use App\AgentMesh\RefusalReason;
use App\AgentMesh\Registry\AgentRegistry;
use App\AgentMesh\Roster\ProjectRoster;
use App\Services\P2pService;

/**
 * Decides every request from a peer on the answering node, from the verified sender and local state only.
 * The caller has already dropped malformed messages and unknown senders and run `preflight()`.
 */
class AgentPolicy
{
    public function __construct(
        private ProjectRoster $roster,
        private ContactOverrides $overrides,
        private PrivateProjects $private,
        private MeshRateLimits $limits,
        private PolicyGates $gates,
        private AgentRegistry $registry,
        private RepoBindings $repos,
        private AgentAuditLog $audit,
        private P2pService $p2p,
    ) {}

    public static function enabled(): bool
    {
        return (bool) config('agent_mesh.enabled', false);
    }

    /** An unreadable contact directory throws, so the frame is replayed instead of the sender being taken for a stranger. */
    public function isKnown(string $sender): bool
    {
        return in_array($sender, array_column($this->p2p->listContacts(includeStale: true), 'endpoint_id'), true);
    }

    /** First checks for any request, before anything is stored: a per-minute limit that also counts refusals, then deny. */
    public function preflight(string $sender): ?RefusalReason
    {
        if (! $this->limits->minute($sender)) {
            return RefusalReason::Rate;
        }

        return $this->overrides->isBlocked($sender) ? RefusalReason::Blocked : null;
    }

    /** After `preflight()`, the checks every request passes, `thread.ask` included: roster, then daily limits. */
    public function decideMember(PolicyRequest $request): ?RefusalReason
    {
        if (! $this->roster->isMember($request->sender, $request->project)) {
            return RefusalReason::NotMember;
        }

        return $this->limits->daily($request->sender, $request->kind) ? null : RefusalReason::Rate;
    }

    public function isMember(string $endpointId, ProjectRef $project): bool
    {
        return $this->roster->isMember($endpointId, $project);
    }

    public function decide(PolicyRequest $request): PolicyDecision
    {
        if (($reason = $this->decideMember($request)) !== null) {
            return PolicyDecision::refuse($reason);
        }

        if ($request->kind === 'assign') {
            return PolicyDecision::queue();
        }

        $capability = $this->registry->capability($request->capabilityId);
        $mode = $request->kind === 'ask' ? 'read' : 'action';
        if ($capability === null || $capability->ownerOnly || $capability->mode !== $mode) {
            return PolicyDecision::unavailable();
        }

        if (($reason = $this->standing($request, $mode)) !== null) {
            return PolicyDecision::refuse($reason);
        }

        $repoPath = null;
        if ($this->gates->isRepoScoped($request->capabilityId)) {
            $argRepo = $request->args['repo'] ?? null;
            $remote = $this->roster->repoOf($request->project);
            if ($mode === 'action' && array_key_exists('repo', $request->args)
                && (! is_string($argRepo) || $remote === null
                    || GitRemoteRepoResolver::normalize($argRepo) !== GitRemoteRepoResolver::normalize($remote))) {
                return PolicyDecision::refuse(RefusalReason::RepoMismatch);
            }
            $repoPath = $this->repos->bound($request->project);
            if ($repoPath === null) {
                return PolicyDecision::refuse(RefusalReason::RepoUnlinked);
            }
        }

        if (($reason = $this->gates->refuses($request)) !== null) {
            return PolicyDecision::refuse($reason);
        }
        if ($capability->model && $this->budgetExhausted()) {
            return PolicyDecision::refuse(RefusalReason::Budget);
        }

        return $mode === 'action' ? PolicyDecision::queue($repoPath) : PolicyDecision::allow($repoPath);
    }

    /** State that can change while a request waits; checked again at approval. */
    public function standing(PolicyRequest $request, string $mode): ?RefusalReason
    {
        if ($this->private->isPrivate($request->project) && $request->capabilityId !== 'core.presence') {
            return RefusalReason::Private;
        }
        if ($mode === 'read' && $request->capabilityId !== 'core.presence'
            && ! $this->gates->isFocusExempt($request->capabilityId) && $this->focus()->inFocus()) {
            return RefusalReason::Focus;
        }

        return null;
    }

    public function budgetExhausted(): bool
    {
        return (app()->bound(ContactBudget::class) ? app(ContactBudget::class) : Defaults::budget())->exhausted();
    }

    /**
     * Legacy `dagent/query` and `task_handover` carry no project_ref: with the mesh on, the sender must share at least
     * one project; with it off they pass exactly as before the mesh existed.
     */
    public function decideLegacy(string $sender): ?RefusalReason
    {
        if (! self::enabled()) {
            return null;
        }
        if (($reason = $this->preflight($sender)) !== null) {
            return $reason;
        }

        return $this->roster->sharedProjects($sender) === [] ? RefusalReason::NotMember : null;
    }

    /** Refusal rows go through the per-sender cap for dropped traffic, so a flooding contact cannot grow the log. */
    public function auditRefusal(array $entry): void
    {
        if ($this->limits->auditDrop((string) $entry['sender'])) {
            $this->audit->record($entry);
        }
    }

    private function focus(): FocusState
    {
        return app()->bound(FocusState::class) ? app(FocusState::class) : Defaults::focus();
    }
}
