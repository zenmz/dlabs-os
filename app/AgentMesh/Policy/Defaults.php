<?php

namespace App\AgentMesh\Policy;

use App\AgentMesh\Contracts\ContactBudget;
use App\AgentMesh\Contracts\FocusState;
use App\AgentMesh\Contracts\TurnTaint;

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

    /** The bound TurnTaint, or one that never reports peer content when no assistant is installed. */
    public static function taint(): TurnTaint
    {
        return app()->bound(TurnTaint::class) ? app(TurnTaint::class) : new class implements TurnTaint
        {
            public function tainted(): bool
            {
                return false;
            }

            public function markTainted(): void {}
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
