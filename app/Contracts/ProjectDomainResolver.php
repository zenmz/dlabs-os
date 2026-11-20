<?php

namespace App\Contracts;

use App\Models\Project;

/** Lets core read a Project's domain root without depending on the DWebEnv model; the default binding returns null. */
interface ProjectDomainResolver
{
    public function rootDomainName(Project $project): ?string;
}
