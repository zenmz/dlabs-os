<?php

namespace App\AgentMesh\Contracts;

use App\AgentMesh\Policy\AnswererUnavailable;

/** Answers a peer from an isolated model session; bound by the assistant package, absent until then. */
interface IsolatedAnswerer
{
    /**
     * @param  string  $sessionKey  one session per (sender, project_ref, thread_id) or (sender, project_ref, capability)
     * @param  array<string, mixed>  $context  scope description and anything the capability passes to its scoped tools
     * @return array{text: string, sources?: list<string>, tools?: list<string>, cost?: float}
     *
     * @throws AnswererUnavailable when the model daemon cannot answer now; the request waits and is retried
     */
    public function answer(string $sessionKey, string $question, array $context): array;
}
