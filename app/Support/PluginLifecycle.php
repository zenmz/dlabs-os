<?php

namespace App\Support;

use App\Events\PluginChanged;
use Illuminate\Support\Facades\Process;

/** Applies changes after plugin/widget install/uninstall (vite build, autoload, migrate, daemon sync, reload); generic, shared by the UI job and the CLI. */
class PluginLifecycle
{
    /**
     * Rebuild steps in order; `optional` steps do not fail the run (e.g. octane:reload with no worker).
     *
     * @return array<int, array{label: string, cmd: string, optional?: bool}>
     */
    public function steps(): array
    {
        return [
            // --no-scripts then discover as its own step: composer derives `@php` from PHP_BINARY, which is empty under `frankenphp php-cli`.
            ['label' => 'Composer autoload', 'cmd' => 'composer dump-autoload -o --no-scripts'],
            ['label' => 'Composer package discovery', 'cmd' => 'php artisan package:discover'],
            ['label' => 'Build frontend (npm run build)', 'cmd' => 'npm run build'],
            ['label' => 'Database migrations', 'cmd' => 'php artisan migrate --force'],
            ['label' => 'Sync daemons (launchd)', 'cmd' => 'php artisan daemon:sync', 'optional' => true],
            // p2p:listen booted before the new package registered its mailbox listener, so its frames would be drained and ACKed unhandled.
            ['label' => 'Reload p2p:listen', 'cmd' => 'php artisan p2p:listen-reload', 'optional' => true],
            ['label' => 'Reload server (octane)', 'cmd' => 'php artisan octane:reload', 'optional' => true],
        ];
    }

    public function stepCount(): int
    {
        return count($this->steps());
    }

    /**
     * Run all steps, reporting progress via callback ($state = running|done|failed).
     *
     * @param  (callable(string $state, string $label, int $index, int $total, ?string $log): void)|null  $report
     * @return array{ok: bool, failedStep?: string, log?: string}
     */
    public function rebuild(?callable $report = null): array
    {
        $path = $this->buildPath();
        $steps = $this->steps();
        $total = count($steps);

        foreach ($steps as $i => $step) {
            $report && $report('running', $step['label'], $i + 1, $total, null);

            $result = Process::path(base_path())
                ->env(['PATH' => $path])
                ->timeout((int) config('dsystem.rebuild_timeout', 600))
                ->run($step['cmd']);

            if (! $result->successful() && empty($step['optional'])) {
                $log = trim($result->errorOutput() ?: $result->output());
                $report && $report('failed', $step['label'], $i + 1, $total, $log);

                return ['ok' => false, 'failedStep' => $step['label'], 'log' => $log];
            }
        }

        $report && $report('done', 'Done', $total, $total, null);

        // Let interested packages react (e.g. AiChat refreshes its MCP tool list); core does not know who listens.
        PluginChanged::dispatch();

        return ['ok' => true];
    }

    /** PATH for Process: node/nvm (absent from launchd PATH), homebrew, php@8.5, then the system PATH; `dsystem.node_bin` overrides node. */
    public function buildPath(): string
    {
        $nodeBin = config('dsystem.node_bin');

        if (! $nodeBin) {
            $home = $_SERVER['HOME'] ?? getenv('HOME') ?: '';
            $candidates = $home ? glob($home.'/.nvm/versions/node/*/bin') : [];
            $nodeBin = $candidates ? end($candidates) : null; // newest (glob is sorted)
        }

        // runtime/ goes first when present: it marks a core:bundle install, whose shims replace system tools.
        $runtime = base_path('runtime');
        $awalan = is_dir($runtime) ? $runtime : null;

        if (PHP_OS_FAMILY === 'Windows') {
            return implode(PATH_SEPARATOR, array_filter([
                $awalan,
                $nodeBin,
                getenv('PATH') ?: '',
            ]));
        }

        $osCandidates = PHP_OS_FAMILY === 'Linux'
            ? ['/home/linuxbrew/.linuxbrew/bin']
            : ['/opt/homebrew/bin', '/opt/homebrew/opt/php@8.5/bin'];

        return implode(PATH_SEPARATOR, array_filter([
            $awalan,
            $nodeBin,
            ...$osCandidates,
            getenv('PATH') ?: '/usr/bin:/bin:/usr/sbin:/sbin',
        ]));
    }
}
