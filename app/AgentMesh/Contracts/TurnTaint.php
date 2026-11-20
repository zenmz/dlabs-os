<?php

namespace App\AgentMesh\Contracts;

/**
 * Whether the owner's current assistant conversation already holds text written by other members. While it does,
 * anything that sends to a peer needs the owner; tools that hand the model peer-written content mark it.
 */
interface TurnTaint
{
    public function tainted(): bool;

    public function markTainted(): void;
}
