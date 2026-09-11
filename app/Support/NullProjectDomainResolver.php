<?php

namespace App\Support;

use App\Contracts\ProjectDomainResolver;
use App\Models\Project;

/**
 * Default saat plugin web-env (DWebEnv) tidak terpasang — Project dianggap tak
 * punya domain. Di-bind di AppServiceProvider, ditimpa DWebEnvServiceProvider
 * kalau plugin ada.
 */
class NullProjectDomainResolver implements ProjectDomainResolver
{
    public function rootDomainName(Project $project): ?string
    {
        return null;
    }
}
