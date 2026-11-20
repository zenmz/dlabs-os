<?php

namespace App\AgentMesh\Contracts;

/** The calendar block running now; bound by the built-in calendar package. */
interface AvailabilitySource
{
    /** @return array{state: 'busy'|'focus', until: ?string}|null `until` is an ISO-8601 time */
    public function currentBlock(): ?array;
}
