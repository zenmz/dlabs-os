<?php

namespace App\Support;

use App\Contracts\ProjectDomainResolver;
use App\Models\Project;

/** Default when the DWebEnv plugin is absent: a Project has no domain. Overridden by DWebEnvServiceProvider. */
class NullProjectDomainResolver implements ProjectDomainResolver
{
    public function rootDomainName(Project $project): ?string
    {
        return null;
    }
}
