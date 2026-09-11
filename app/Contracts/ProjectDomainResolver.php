<?php

namespace App\Contracts;

use App\Models\Project;

/**
 * Kontrak core untuk membaca "domain root" sebuah Project tanpa core perlu tahu
 * model domain milik plugin web-env (DWebEnv). Core mem-bind implementasi null
 * (Project tak berdomain) sebagai default; plugin DWebEnv menimpanya dengan
 * implementasi asli lewat container. Dengan begini core 0-dependency ke
 * App\Plugins\DWebEnv — kalau plugin dilepas, accessor $project->domain tetap
 * jalan (return null), tidak fatal.
 */
interface ProjectDomainResolver
{
    public function rootDomainName(Project $project): ?string;
}
