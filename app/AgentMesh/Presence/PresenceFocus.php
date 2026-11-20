<?php

namespace App\AgentMesh\Presence;

use App\AgentMesh\Contracts\FocusState;

/** Focus is the manual `focus` status, or a calendar `focus` block when no manual status is active; `away` does not hide it. */
class PresenceFocus implements FocusState
{
    public function __construct(private PresenceService $presence) {}

    public function inFocus(): bool
    {
        $manual = $this->presence->manual();
        if ($manual !== null) {
            return $manual['status'] === 'focus';
        }

        return ($this->presence->calendarBlock()['state'] ?? null) === 'focus';
    }
}
