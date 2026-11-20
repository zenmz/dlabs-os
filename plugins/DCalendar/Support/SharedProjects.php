<?php

namespace App\Plugins\DCalendar\Support;

/** Projects an event may be shared to; empty until core exposes ProjectMembership, so `shared` is refused. */
class SharedProjects
{
    /** @return list<array{provider:string, uid:string, creator:string, title:string}> */
    public function all(): array
    {
        return [];
    }

    public function contains(array $ref): bool
    {
        foreach ($this->all() as $p) {
            if ($p['provider'] === ($ref['provider'] ?? null) && $p['uid'] === ($ref['uid'] ?? null) && $p['creator'] === ($ref['creator'] ?? null)) {
                return true;
            }
        }

        return false;
    }
}
