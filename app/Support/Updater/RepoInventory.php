<?php

namespace App\Support\Updater;

/** Git clones composing this install: core plus each package folder with its own repo; a bundled install has no .git, so the list is empty. */
class RepoInventory
{
    /** @return array<string, string> name => absolute path */
    public function all(): array
    {
        $repos = [];

        if ($this->isRepo(base_path())) {
            $repos['core'] = base_path();
        }

        foreach ([['plugins', 'plugin'], ['widgets', 'widget']] as [$dir, $label]) {
            foreach (glob(base_path($dir.'/*'), GLOB_ONLYDIR) ?: [] as $path) {
                if ($this->isRepo($path)) {
                    $repos[$label.':'.basename($path)] = $path;
                }
            }
        }

        return $repos;
    }

    /** Submodules leave `.git` as a pointer FILE, not a directory; is_dir() would silently skip them. */
    private function isRepo(string $path): bool
    {
        return file_exists($path.'/.git');
    }
}
