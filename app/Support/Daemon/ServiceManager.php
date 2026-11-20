<?php

namespace App\Support\Daemon;

/** Per-OS bridge between a daemon (slug + exec plan) and the OS service manager; DaemonManager owns discover/build/sync. */
interface ServiceManager
{
    /** Service descriptor location for a slug (plist, unit file or task name). */
    public function unitPath(string $slug): string;

    /**
     * Renders (and writes, when $tulis) the descriptor from the plan {program, cwd, env} of DaemonManager::rencana().
     *
     * @param  array{program: list<string>, cwd: string, env: array<string, string>}  $rencana
     * @return array{path: string, changed: bool}
     */
    public function install(string $slug, array $rencana, bool $tulis = true): array;

    /** Idempotent load; restarts only when $changed, since sync() calls this blanket on every install/uninstall. */
    public function bootstrap(string $slug, bool $changed = false): void;

    public function remove(string $slug): void;

    public function isLoaded(string $slug): bool;

    public function installedSlugs(): array;
}
