<?php

namespace App\Console\Commands;

use App\Services\P2pService;
use Illuminate\Console\Command;

class P2pMailboxCompactCommand extends Command
{
    protected $signature = 'p2p:mailbox-compact
                            {--dry-run : Compute the cleanup without deleting physical files}
                            {--max-age-hours=72 : Maximum age in hours of held messages before they are pruned}';

    protected $description = 'Compact and clean expired or stale store-and-forward mailbox messages on disk';

    public function handle(P2pService $p2p): int
    {
        $dryRun = (bool) $this->option('dry-run');
        $maxAgeHours = (int) $this->option('max-age-hours');

        $this->info($dryRun
            ? "Analyzing mailbox compaction (dry-run, max-age: {$maxAgeHours} hours)..."
            : "Running mailbox queue compaction (max-age: {$maxAgeHours} hours)..."
        );

        $result = $p2p->mailboxCompact($maxAgeHours, $dryRun);

        $this->table(
            ['Metric', 'Value'],
            [
                ['Mode', $result['dry_run'] ? 'Dry-Run (Simulation)' : 'Live Execution'],
                ['Files Pruned', (string) $result['files_removed']],
                ['Space Freed', $result['bytes_freed_formatted']],
                ['Remaining Outbox Queue', (string) $result['remaining_outbox']],
                ['Remaining Inbox Queue', (string) $result['remaining_inbox']],
            ]
        );

        if (! $dryRun && $result['files_removed'] > 0) {
            $this->info("Compaction succeeded: {$result['files_removed']} files removed ({$result['bytes_freed_formatted']} freed).");
        } else {
            $this->line('Mailbox queue is in optimal condition.');
        }

        return self::SUCCESS;
    }
}
