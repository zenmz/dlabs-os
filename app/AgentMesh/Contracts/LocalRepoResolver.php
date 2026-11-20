<?php

namespace App\AgentMesh\Contracts;

interface LocalRepoResolver
{
    /** Absolute path of the local clone whose git remote matches `$remote`, or null. */
    public function localPathFor(string $remote): ?string;
}
