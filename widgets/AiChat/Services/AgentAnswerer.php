<?php

namespace App\Widgets\AiChat\Services;

use App\AgentMesh\Contracts\IsolatedAnswerer;

/** Core agent mesh asks this widget for model answers to peers; everything runs in the isolated daemon route. */
class AgentAnswerer implements IsolatedAnswerer
{
    public function __construct(private AiChatService $aiChat) {}

    public function answer(string $sessionKey, string $question, array $context): array
    {
        $out = $this->aiChat->answerAgent($sessionKey, $question, $context);

        return ['text' => $out['text'], 'cost' => $out['cost']];
    }
}
