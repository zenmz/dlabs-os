<?php

namespace App\Widgets\AiChat\Services;

use App\AgentMesh\Mesh\AgentMeshClient;
use App\AgentMesh\Policy\AnswererUnavailable;
use App\AgentMesh\ProjectRef;
use App\AgentMesh\RefusalReason;
use App\AgentMesh\Registry\AgentRegistry;
use App\AgentMesh\Registry\AgentResult;
use App\AgentMesh\Registry\Caller;
use App\AgentMesh\Roster\ProjectRoster;
use App\AgentMesh\Threads\AgentThreads;
use App\Services\AiConfigService;
use App\Widgets\AiChat\Models\AgentConfirmation;
use Illuminate\Support\Facades\DB;
use InvalidArgumentException;
use Throwable;

/**
 * Owner confirmation for actions the assistant proposes (local invoke or a peer action request). The model can only
 * propose; the owner's approve in the panel runs it, so a peer text can never trigger an action by itself.
 */
class AgentConfirmations
{
    public const TTL_HOURS = 24;

    public const ARGS_MAX_BYTES = 16384;

    /** A `running` row older than one model turn can take (plus margin) was left by a crash. */
    public static function runningStaleSeconds(): int
    {
        return max(15 * 60, (int) (app(AiConfigService::class)->get()['timeout'] ?? 600) + 300);
    }

    /** `action`; once the chat holds peer data also `read_question` (a read toward a peer, or a local read with arguments), `thread_ask`, and `thread_open`. */
    public const KINDS = ['action', 'read_question', 'thread_ask', 'thread_open'];

    public function __construct(private AgentRegistry $registry, private AgentMeshClient $mesh, private ProjectRoster $roster) {}

    /**
     * @param  array<string, mixed>  $args
     *
     * @throws InvalidArgumentException when the arguments exceed ARGS_MAX_BYTES as JSON
     */
    public function propose(?string $peer, string $capability, ?ProjectRef $project, array $args, string $summary, string $kind = 'action', ?string $question = null, ?string $threadId = null): AgentConfirmation
    {
        if (strlen((string) json_encode($args)) > self::ARGS_MAX_BYTES || ($question !== null && strlen($question) > self::ARGS_MAX_BYTES)) {
            throw new InvalidArgumentException('The arguments or question are too large to show the owner.');
        }
        if (! in_array($kind, self::KINDS, true)) {
            throw new InvalidArgumentException('Unknown confirmation kind.');
        }

        return AgentConfirmation::create([
            'kind' => $kind,
            'question' => $question,
            'thread_id' => $threadId,
            'target' => $peer === null ? 'local' : 'peer',
            'peer' => $peer,
            'capability' => $capability,
            'project_ref' => $project?->toArray(),
            'args' => $args,
            'summary' => mb_substr(trim($summary) !== '' ? trim($summary) : $capability, 0, 500),
            'status' => 'pending',
        ]);
    }

    /** @return list<AgentConfirmation> */
    public function pending(): array
    {
        $this->expire();

        return AgentConfirmation::query()->where('status', 'pending')->orderBy('created_at')->get()->all();
    }

    public function approve(string $id): ?AgentConfirmation
    {
        $this->expire();
        $row = $this->claim($id, 'running');
        if ($row === null) {
            return null;
        }

        if ($row->target === 'peer' && ! $this->roster->isMember((string) $row->peer, ProjectRef::fromArray($row->project_ref))) {
            $row->update(['status' => 'expired', 'result' => ['status' => 'rejected', 'reason' => RefusalReason::NotMember->value]]);

            return $row;
        }

        try {
            $result = $this->run($row);
        } catch (AnswererUnavailable) {
            // the owner already said yes; the proposal waits for the next approve instead of being lost
            $row->update(['status' => 'pending', 'decided_at' => null, 'result' => ['status' => 'unavailable', 'summary' => 'The model daemon is down; approve again when it is back.']]);

            return $row;
        } catch (Throwable $e) {
            report($e);
            $row->update(['status' => 'failed', 'result' => ['status' => 'failed', 'summary' => 'The action could not be started.']]);

            return $row;
        }
        $row->update(['status' => 'sent', 'corr_id' => $result->corrId, 'result' => $this->resultArray($result)]);

        return $row;
    }

    /** Sends exactly what the owner saw: stored capability, arguments, and question. */
    private function run(AgentConfirmation $row): AgentResult
    {
        $project = $row->project_ref !== null ? ProjectRef::fromArray($row->project_ref) : null;

        if ($row->kind === 'thread_open') {
            // the roster may have changed since the proposal; only current members are invited
            $shown = (array) ($row->args['participants'] ?? []);
            $current = array_values(array_filter($shown, function ($p) use ($project) {
                $endpoint = is_string($p) ? substr($p, (int) strrpos($p, '@') + 1) : '';

                return $endpoint === $project->creator || $this->roster->isMember($endpoint, $project);
            }));
            if ($current === []) {
                return new AgentResult('rejected', (string) $row->id, ['summary' => 'No participant is still a member of the project.'], RefusalReason::NotMember);
            }
            $thread = app(AgentThreads::class)->open($project, $current, (string) $row->question, (array) ($row->args['caps'] ?? []));

            return new AgentResult('done', $thread->thread_id, ['summary' => 'Thread opened.', 'data' => [
                'id' => $thread->id, 'thread_id' => $thread->thread_id, 'dropped' => array_values(array_diff($shown, $current)),
            ]]);
        }

        return match (true) {
            $row->kind === 'thread_ask' => app(AgentThreads::class)->ask((string) $row->thread_id, (string) $row->peer, $row->capability, (string) $row->question, $row->args),
            $row->target === 'local' => $this->registry->invoke($row->capability, $row->args, Caller::owner(), null, $row->question),
            $row->kind === 'read_question' => $this->mesh->ask((string) $row->peer, $row->capability, $project, (string) $row->question, $row->args),
            default => $this->mesh->requestAction((string) $row->peer, $row->capability, $project, $row->args),
        };
    }

    public function reject(string $id): ?AgentConfirmation
    {
        return $this->claim($id, 'rejected');
    }

    private function claim(string $id, string $status): ?AgentConfirmation
    {
        $claimed = DB::table('ai_chat_agent_confirmations')->where('id', $id)->where('status', 'pending')
            ->update(['status' => $status, 'decided_at' => now(), 'updated_at' => now()]);

        return $claimed === 1 ? AgentConfirmation::query()->find($id) : null;
    }

    private function expire(): void
    {
        DB::table('ai_chat_agent_confirmations')->where('status', 'pending')->where('created_at', '<', now()->subHours(self::TTL_HOURS))
            ->update(['status' => 'expired', 'updated_at' => now()]);
        DB::table('ai_chat_agent_confirmations')->where('status', 'running')->where('updated_at', '<', now()->subSeconds(self::runningStaleSeconds()))
            ->update(['status' => 'failed', 'updated_at' => now()]);
    }

    /** @return array<string, mixed> */
    private function resultArray(AgentResult $result): array
    {
        return array_filter(['status' => $result->status, 'reason' => $result->reason?->value, 'result' => $result->result], fn ($v) => $v !== null);
    }
}
