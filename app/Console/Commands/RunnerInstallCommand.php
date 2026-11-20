<?php

namespace App\Console\Commands;

use App\Support\Daemon\RunnerService;
use Illuminate\Console\Command;
use RuntimeException;

/** Paths derive from base_path(), so a bundled install in another folder never starts another install's drunnerd. */
class RunnerInstallCommand extends Command
{
    protected $signature = 'runner:install
        {--addr= : Runner HTTP address (default 127.0.0.1:3034)}
        {--label= : Service descriptor name. One default per machine — override ONLY for a deliberate second side-by-side install (e.g. bundle test), so it does not displace the runner holding production}
        {--uninstall : Detach the runner from the service manager and delete its descriptor}
        {--dry-run : Print the descriptor that would be written, do not touch the service manager}';

    protected $description = 'Install drunnerd into launchd/systemd/Task Scheduler for this installation';

    public function handle(): int
    {
        $runner = new RunnerService(
            $this->option('label') ?: RunnerService::DEFAULT_LABEL,
            $this->option('addr') ?: RunnerService::DEFAULT_ADDR,
        );

        try {
            return $this->option('uninstall')
                ? $this->uninstall($runner)
                : $this->install($runner);
        } catch (RuntimeException $e) {
            $this->error($e->getMessage());

            return self::FAILURE;
        }
    }

    private function install(RunnerService $runner): int
    {
        if (! is_file($runner->binaryPath())) {
            $this->error('Runner binary missing: '.$runner->binaryPath());
            $this->line('  Build it first: cd daemons/drunner && go build -o ../../storage/daemons/drunner/drunnerd .');

            return self::FAILURE;
        }

        if ($this->option('dry-run')) {
            $hasil = $runner->install(write: false);
            $this->line($runner->render());
            $this->info(($hasil['changed'] ? 'WOULD change' : 'already identical').': '.$hasil['path'].' (dry-run)');

            return self::SUCCESS;
        }

        $hasil = $runner->install();

        // No service manager (e.g. Linux container) is not a failure; print the full manual command instead of staying silent.
        if (! $runner->serviceManagerAvailable()) {
            $this->warn('No service manager on this machine — descriptor written, but the runner is NOT registered.');
            $this->line('  Descriptor: '.$hasil['path']);
            $this->line('  Run the runner yourself:');
            $this->line('    '.$runner->manualCommand());

            return self::SUCCESS;
        }

        $runner->bootstrap($hasil['changed']);

        $this->info('Runner installed: '.$hasil['path'].($hasil['changed'] ? ' (rewritten + restarted)' : ' (unchanged)'));

        return self::SUCCESS;
    }

    private function uninstall(RunnerService $runner): int
    {
        if ($this->option('dry-run')) {
            $this->info('Will be detached: '.$runner->unitPath().' (dry-run)');

            return self::SUCCESS;
        }

        $runner->remove();
        $this->info('Runner detached: '.$runner->unitPath());

        return self::SUCCESS;
    }
}
