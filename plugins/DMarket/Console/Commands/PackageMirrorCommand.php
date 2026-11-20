<?php

namespace App\Plugins\DMarket\Console\Commands;

use App\Plugins\DMarket\Package\MirrorDirectory;
use App\Plugins\DMarket\Package\PackageStore;
use App\Services\P2pService;
use Illuminate\Console\Command;

/** Toggle this node's mirror role and re-announce artifacts it really holds; mirrors grant no authority, receivers verify bytes. */
class PackageMirrorCommand extends Command
{
    protected $signature = 'package:mirror
        {state? : on|off — empty = show status only}';

    protected $description = 'Manage the artifact mirror role of this node';

    public function handle(MirrorDirectory $mirrors, PackageStore $packages, P2pService $p2p): int
    {
        $state = $this->argument('state');

        if ($state !== null) {
            if (! in_array($state, ['on', 'off'], true)) {
                $this->error('state must be `on` or `off`.');

                return self::FAILURE;
            }

            $mirrors->setEnabled($state === 'on');
        }

        if (! $mirrors->isEnabled()) {
            $this->info('Mirror: OFF — this node advertises no artifacts.');

            return self::SUCCESS;
        }

        // Ownership is checked: advertising without bytes wastes peers' pulls.
        $announced = 0;
        foreach ($packages->allVerifiedReleases() as $release) {
            if ($p2p->blobHas($release->artifactHash)) {
                $mirrors->advertise($release->artifactHash, $release->artifactSize);
                $announced++;
            }
        }

        $this->info("Mirror: ON — {$announced} artifacts announced.");

        return self::SUCCESS;
    }
}
