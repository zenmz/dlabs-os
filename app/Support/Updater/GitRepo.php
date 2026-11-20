<?php

namespace App\Support\Updater;

use Illuminate\Support\Facades\Process;

/** The one place that asks git about a clone, so every git command used by updates reads in one file. */
class GitRepo
{
    public function __construct(public readonly string $path) {}

    /** Retry once: many parallel fetches make the server refuse some SSH connections, which looks like a dead remote. */
    public function fetch(int $timeout = 120): bool
    {
        foreach ([0, 1] as $percobaan) {
            if ($percobaan > 0) {
                sleep(1);
            }

            if (Process::path($this->path)->timeout($timeout)->run(['git', 'fetch', '--prune'])->successful()) {
                return true;
            }
        }

        return false;
    }

    public function head(): ?string
    {
        return $this->output(['git', 'rev-parse', 'HEAD']);
    }

    /** Current branch, or null when HEAD is detached. */
    public function branch(): ?string
    {
        $branch = $this->output(['git', 'symbolic-ref', '--quiet', '--short', 'HEAD']);

        return $branch !== null && $branch !== '' ? $branch : null;
    }

    /** Upstream tracking-branch commit, or null when the branch tracks nothing. */
    public function upstream(): ?string
    {
        return $this->output(['git', 'rev-parse', '@{u}']);
    }

    /** Commits behind upstream. */
    public function behind(): int
    {
        $count = $this->output(['git', 'rev-list', '--count', 'HEAD..@{u}']);

        return $count !== null ? (int) $count : 0;
    }

    /** Whether HEAD is an ancestor of upstream: the only state safe to pull automatically; diverged history needs a human. */
    public function fastForwardable(): bool
    {
        return Process::path($this->path)
            ->run(['git', 'merge-base', '--is-ancestor', 'HEAD', '@{u}'])
            ->successful();
    }

    public function fastForward(): bool
    {
        return Process::path($this->path)->timeout(120)->run(['git', 'merge', '--ff-only', '@{u}'])->successful();
    }

    /** @return string[] `abbrev-hash subject` lines for commits not yet here. */
    public function incoming(int $limit = 10): array
    {
        $log = $this->output(['git', 'log', '--oneline', '--max-count='.$limit, 'HEAD..@{u}']);

        return $log === null || $log === '' ? [] : explode("\n", $log);
    }

    private function output(array $command): ?string
    {
        $result = Process::path($this->path)->run($command);

        return $result->successful() ? trim($result->output()) : null;
    }
}
