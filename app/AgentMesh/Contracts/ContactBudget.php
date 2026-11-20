<?php

namespace App\AgentMesh\Contracts;

/** The node's daily budget for answering peers, separate from the owner's own usage. */
interface ContactBudget
{
    public function exhausted(): bool;
}
