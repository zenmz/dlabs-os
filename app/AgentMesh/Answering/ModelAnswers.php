<?php

namespace App\AgentMesh\Answering;

use App\AgentMesh\Contracts\IsolatedAnswerer;
use App\AgentMesh\Policy\AnswererUnavailable;
use App\AgentMesh\Registry\AgentCall;
use App\AgentMesh\Threads\SessionKey;
use RuntimeException;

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

        $sessionKey = SessionKey::for($call->caller, $call->capability->id, $call->capability->tools !== []);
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

    /** Loopback URL of /mcp/agent next to /mcp/dlabs; a config error rather than a guess, since aichatd refuses non-loopback URLs. */
    public static function url(): string
    {
        $parts = parse_url((string) config('services.aichatd.mcp_url', ''));
        if (! is_array($parts) || ($parts['scheme'] ?? '') !== 'http' || ! in_array($parts['host'] ?? '', ['127.0.0.1', 'localhost', '[::1]'], true)) {
            throw new RuntimeException('services.aichatd.mcp_url must be a loopback http URL for scoped agent tools.');
        }

        return 'http://'.$parts['host'].(isset($parts['port']) ? ':'.$parts['port'] : '').'/mcp/agent';
    }
}
