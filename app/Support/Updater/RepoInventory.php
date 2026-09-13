<?php

namespace App\Support\Updater;

/**
 * Clone git yang menyusun instalasi ini: repo core, plus tiap folder paket yang punya
 * repo sendiri (ADR-013/044). Paket bawaan (`"protected": true`) tak punya repo sendiri
 * — mereka ikut lewat repo core, dan memang tak boleh muncul dua kali di sini.
 *
 * Instalasi hasil `core:bundle` tak punya `.git` sama sekali (artefaknya sengaja
 * membuangnya), jadi di mesin seperti itu daftar ini kosong dan pembaruan tak punya
 * pegangan — itu keadaan yang dinyatakan, bukan kegagalan.
 */
class RepoInventory
{
    /** @return array<string, string> nama => path absolut */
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

    /**
     * Submodule menaruh gitdir-nya di `.git/modules/` dan menyisakan `.git` berupa BERKAS
     * penunjuk, bukan direktori — `is_dir()` di sini membuat daftar diam-diam melewatkan
     * paket yang justru paling mungkin punya pembaruan.
     */
    private function isRepo(string $path): bool
    {
        return file_exists($path.'/.git');
    }
}
