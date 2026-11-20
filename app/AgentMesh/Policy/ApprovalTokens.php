<?php

namespace App\AgentMesh\Policy;

use Illuminate\Support\Facades\DB;
use Illuminate\Support\Str;

/** One-shot approval bound to (sender, corr_id, capability, sha256(args)); valid 24 hours. */
class ApprovalTokens
{
    public const TTL_HOURS = 24;

    public function issue(string $sender, string $corrId, string $capability, string $argsHash): string
    {
        $token = Str::random(48);
        DB::table('agent_approvals')->insert([
            'token' => hash('sha256', $token),
            'sender' => $sender,
            'corr_id' => $corrId,
            'capability' => $capability,
            'args_hash' => $argsHash,
            'expires_at' => now()->addHours(self::TTL_HOURS),
            'created_at' => now(),
            'updated_at' => now(),
        ]);

        return $token;
    }

    /** Marks the token used; true only for the first use of a valid token whose binding matches. */
    public function consume(string $token, string $sender, string $corrId, string $capability, string $argsHash): bool
    {
        return DB::table('agent_approvals')
            ->where('token', hash('sha256', $token))
            ->where('sender', $sender)
            ->where('corr_id', $corrId)
            ->where('capability', $capability)
            ->where('args_hash', $argsHash)
            ->whereNull('used_at')
            ->where('expires_at', '>', now())
            ->update(['used_at' => now(), 'updated_at' => now()]) === 1;
    }

    public function prune(): int
    {
        return DB::table('agent_approvals')->where('expires_at', '<', now()->subDays(7))->delete();
    }
}
