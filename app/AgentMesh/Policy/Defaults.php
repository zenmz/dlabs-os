<?php

namespace App\AgentMesh\Policy;

use App\AgentMesh\Contracts\ContactBudget;
use App\AgentMesh\Contracts\FocusState;

/** Fallbacks used until a package binds the real implementation. */
final class Defaults
{
    public static function budget(): ContactBudget
    {
        return new class implements ContactBudget
        {
            public function exhausted(): bool
            {
                return false;
            }
        };
    }

    public static function focus(): FocusState
    {
        return new class implements FocusState
        {
            public function inFocus(): bool
            {
                return false;
            }
        };
    }
}
