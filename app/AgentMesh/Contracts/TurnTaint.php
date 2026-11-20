<?php

namespace App\AgentMesh\Contracts;

/**
 * Whether the owner's current assistant conversation already holds text written by other members. While it does,
 * anything that sends to a peer needs the owner; tools that hand the model peer-written content mark it.
 */
interface TurnTaint
{
    /** For sends toward peers: true when the conversation holds member text, and also when it cannot be told apart (fail closed). */
    public function tainted(): bool;

    /** Whether the caller is an assistant conversation this node tracks; other clients keep their full tool set. */
    public function tracked(): bool;

    public function markTainted(): void;
}
