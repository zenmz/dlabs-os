<?php

namespace App\Support\Updater;

use App\Models\Setting;
use App\Support\PackageRepoGuard;
use Illuminate\Support\Facades\Process;

/** Node update via git: fetch, then fast-forward only; repos with unsaved work or diverged history are skipped and reported, never forced. */
class Updater
{
    public const SETTING_KEY = 'updater_last_run';

    /** How many `git fetch` run concurrently; see fetchAll(). */
    private const FETCH_SERENTAK = 6;

    public const STATE_CURRENT = 'current';

    public const STATE_BEHIND = 'behind';

    public const STATE_UPDATED = 'updated';

    public const STATE_SKIPPED = 'skipped';

    public function __construct(private readonly RepoInventory $inventory) {}

    /**
     * Inspect without changing anything; `$fetch = false` answers from refs already on disk (no network), which the screen uses on open.
     * `state` uses machine vocabulary (current/behind/skipped/updated); screen text comes from i18n.
     *
     * @return array<int, array{name: string, path: string, state: string, behind: int, reason: ?string, incoming: string[], fetched: bool}>
     */
    public function check(?string $only = null, bool $fetch = true): array
    {
        $repos = $this->inventory->all();

        if ($only !== null) {
            $repos = array_intersect_key($repos, [$only => null]);
        }

        $gagalFetch = $fetch ? $this->fetchAll($repos) : [];
        $report = [];

        foreach ($repos as $name => $path) {
            $report[] = $this->inspect($name, new GitRepo($path), $fetch && ! in_array($name, $gagalFetch, true), $fetch);
        }

        return $report;
    }

    /**
     * State of ONE repo, so the screen can request rows individually.
     *
     * @return array<string, mixed>|null null = no repo by that name in this install
     */
    public function checkOne(string $name, bool $fetch = true): ?array
    {
        $path = $this->inventory->all()[$name] ?? null;

        if ($path === null) {
            return null;
        }

        $repo = new GitRepo($path);
        $fetched = $fetch ? $repo->fetch() : false;

        return $this->inspect($name, $repo, $fetched, $fetch);
    }

    /**
     * Repo list without touching git, so the screen can draw rows first.
     *
     * @return array<int, array{name: string, path: string}>
     */
    public function repos(): array
    {
        return array_map(
            fn (string $name, string $path) => ['name' => $name, 'path' => $path],
            array_keys($this->inventory->all()),
            array_values($this->inventory->all()),
        );
    }

    /**
     * Fetch all repos CONCURRENTLY; sequentially, twenty-odd repos over SSH take over a minute.
     *
     * @param  array<string, string>  $repos
     * @return string[] names of repos whose fetch failed
     */
    private function fetchAll(array $repos): array
    {
        $gagal = [];

        // Batches of six: the git server refuses some simultaneous SSH connections, which read as a dead remote.
        foreach (array_chunk($repos, self::FETCH_SERENTAK, preserve_keys: true) as $gelombang) {
            $hasil = Process::concurrently(function ($pool) use ($gelombang) {
                foreach ($gelombang as $path) {
                    $pool->path($path)->timeout(60)->command(['git', 'fetch', '--prune']);
                }
            });

            foreach (array_keys($gelombang) as $i => $name) {
                if (! $hasil[$i]->successful()) {
                    $gagal[] = $name;
                }
            }
        }

        return $gagal;
    }

    /**
     * Apply what can be applied; core goes LAST because this process runs core code and lazily autoloaded classes would come from a half-moved tree.
     *
     * @return array{repos: array<int, array<string, mixed>>, changed: string[], rebuild: ?array}
     */
    public function apply(?string $only = null, bool $dryRun = false, bool $rebuild = true): array
    {
        $repos = [];
        $changed = [];

        foreach ($this->urutkanCoreTerakhir($this->check($only)) as $status) {
            if ($status['state'] !== self::STATE_BEHIND || $dryRun) {
                $repos[] = $status;

                continue;
            }

            $repo = new GitRepo($status['path']);

            if ($repo->fastForward()) {
                $status['state'] = self::STATE_UPDATED;
                $changed[] = $status['name'];
            } else {
                $status['state'] = self::STATE_SKIPPED;
                $status['reason'] = 'git merge --ff-only failed';
            }

            $repos[] = $status;
        }

        $hasil = [
            'repos' => $repos,
            'changed' => $changed,
            'rebuild' => $changed !== [] && $rebuild && ! $dryRun ? $this->rebuild() : null,
        ];

        if (! $dryRun) {
            Setting::updateOrCreate(['key' => self::SETTING_KEY], ['value' => [
                'at' => now()->toIso8601String(),
                ...$hasil,
            ]]);
        }

        return $hasil;
    }

    /** Last run's result, shown without running anything again. */
    public function lastRun(): ?array
    {
        $value = Setting::query()->where('key', self::SETTING_KEY)->value('value');

        return is_array($value) ? $value : null;
    }

    /**
     * Rebuild runs as a NEW process: a code tree that just moved must not be continued by the process that loaded the old one.
     *
     * @return array{ok: bool, output: string}
     */
    private function rebuild(): array
    {
        $result = Process::path(base_path())
            ->timeout((int) config('dsystem.rebuild_timeout', 600))
            ->run('php artisan update:rebuild');

        return [
            'ok' => $result->successful(),
            'output' => trim($result->errorOutput() ?: $result->output()),
        ];
    }

    /** @return array{name: string, path: string, state: string, behind: int, reason: ?string, incoming: string[], fetched: bool} */
    private function inspect(string $name, GitRepo $repo, bool $fetched, bool $fetchDicoba): array
    {
        $status = [
            'name' => $name,
            'path' => $repo->path,
            'state' => self::STATE_CURRENT,
            'behind' => 0,
            'reason' => null,
            'incoming' => [],
            'fetched' => $fetched,
        ];

        $lewati = fn (string $reason) => [...$status, 'state' => self::STATE_SKIPPED, 'reason' => $reason];

        if ($fetchDicoba && ! $fetched) {
            return $lewati('repo unreachable (git fetch failed)');
        }

        if ($repo->branch() === null) {
            return $lewati('HEAD is not on any branch');
        }

        if ($repo->upstream() === null) {
            return $lewati('branch tracks no remote');
        }

        $behind = $repo->behind();

        if ($behind === 0) {
            return $status;
        }

        // Same guard as `plugin:uninstall`: protects work not copied anywhere else.
        if ($pending = PackageRepoGuard::pendingWork($repo->path)) {
            return $lewati($pending);
        }

        if (! $repo->fastForwardable()) {
            return $lewati('history diverged: cannot fast-forward');
        }

        return [...$status, 'state' => self::STATE_BEHIND, 'behind' => $behind, 'incoming' => $repo->incoming()];
    }

    /** @param array<int, array<string, mixed>> $repos */
    private function urutkanCoreTerakhir(array $repos): array
    {
        usort($repos, fn ($a, $b) => ($a['name'] === 'core' ? 1 : 0) <=> ($b['name'] === 'core' ? 1 : 0));

        return $repos;
    }
}
