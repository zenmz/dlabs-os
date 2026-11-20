<?php

namespace App\AgentMesh\Policy;

use App\AgentMesh\RefusalReason;
use RuntimeException;

/** A model answer that must not be retried (its budget ran out); with a reason the peer gets `denied` with it. */
class AnswerFailed extends RuntimeException
{
    public function __construct(string $message, public readonly ?RefusalReason $reason = null, public readonly float $cost = 0.0)
    {
        parent::__construct($message);
    }
}
