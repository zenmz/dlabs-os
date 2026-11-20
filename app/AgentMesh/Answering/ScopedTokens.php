<?php

namespace App\AgentMesh\Answering;

use App\AgentMesh\ProjectRef;
use Illuminate\Support\Facades\Crypt;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Str;

/**
 * Bearer tokens for the per-call agent MCP server. One token per isolated session and scope, reused while valid
 * (sliding 30 minutes) so the model session keeps one MCP connection.
 */
class ScopedTokens
{
    public const TTL_MINUTES = 30;

    public function issue(string $sessionKey, ScopedCall $call): string
    {
        $row = DB::table('agent_scoped_tokens')
            ->where('session_key', $sessionKey)->where('capability', $call->capability)->where('sender', $call->sender)
            ->where('project_ref', json_encode($call->project->toArray()))->where('expires_at', '>', now())
            ->get()->first(fn ($r) => $r->repo_path === $call->repoPath && $r->thread_id === $call->threadId);
        if ($row !== null) {
            DB::table('agent_scoped_tokens')->where('token_hash', $row->token_hash)
                ->update(['expires_at' => now()->addMinutes(self::TTL_MINUTES), 'updated_at' => now()]);

            return Crypt::decryptString($row->token);
        }

        $token = Str::random(48);
        DB::table('agent_scoped_tokens')->insert([
            'token_hash' => hash('sha256', $token),
            'token' => Crypt::encryptString($token),
            'session_key' => $sessionKey,
            'capability' => $call->capability,
            'sender' => $call->sender,
            'project_ref' => json_encode($call->project->toArray()),
            'thread_id' => $call->threadId,
            'repo_path' => $call->repoPath,
            'expires_at' => now()->addMinutes(self::TTL_MINUTES),
            'created_at' => now(),
            'updated_at' => now(),
        ]);

        return $token;
    }

    public function resolve(string $token): ?ScopedCall
    {
        $row = DB::table('agent_scoped_tokens')->where('token_hash', hash('sha256', $token))->where('expires_at', '>', now())->first();
        $project = $row !== null ? ProjectRef::tryFrom(json_decode($row->project_ref, true)) : null;

        return $project === null ? null : new ScopedCall($row->capability, $row->sender, $project, $row->thread_id, $row->repo_path);
    }

    public function prune(): int
    {
        return DB::table('agent_scoped_tokens')->where('expires_at', '<', now())->delete();
    }
}
