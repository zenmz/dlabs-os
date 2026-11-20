<?php

namespace App\AgentMesh\Answering;

use App\AgentMesh\Contracts\IsolatedAnswerer;
use App\AgentMesh\Policy\AnswererUnavailable;
use App\AgentMesh\Registry\AgentCall;
use App\AgentMesh\Threads\SessionKey;

/**
 * What a `model: true` capability handler calls to answer a peer: an isolated session keyed per (sender, project,
 * thread or capability), with only the capability's scoped tools reachable through a per-session token.
 */
class ModelAnswers
{
    public function __construct(private ScopedTokens $tokens) {}

    /**
     * @param  string  $scope  what the answer may cover, told to the session; the tools enforce it
     * @return array{text: string, sources?: list<string>, tools?: list<string>, cost?: float}
     *
     * @throws AnswererUnavailable
     */
    public function answer(AgentCall $call, string $scope): array
    {
        if (! app()->bound(IsolatedAnswerer::class) || $call->caller->peer === null || $call->caller->project === null) {
            throw new AnswererUnavailable('No isolated answerer is bound.');
        }

        $sessionKey = SessionKey::for($call->caller, $call->capability->id);
        $context = ['scope' => $scope, 'capability' => $call->capability->id];
        if ($call->capability->tools !== []) {
            $repo = $call->args['_repo_path'] ?? null;
            $context['mcp'] = [
                'url' => self::url(),
                'token' => $this->tokens->issue($sessionKey, new ScopedCall(
                    $call->capability->id, $call->caller->peer, $call->caller->project, $call->caller->threadId,
                    is_string($repo) ? $repo : null,
                )),
            ];
        }

        return app(IsolatedAnswerer::class)->answer($sessionKey, (string) $call->question, $context);
    }

    public static function url(): string
    {
        $dlabs = (string) config('services.aichatd.mcp_url', '');

        return $dlabs !== '' && str_ends_with($dlabs, '/mcp/dlabs')
            ? substr($dlabs, 0, -strlen('/mcp/dlabs')).'/mcp/agent'
            : url('/mcp/agent');
    }
}
