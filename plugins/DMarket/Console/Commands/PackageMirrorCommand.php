<?php

namespace App\Plugins\DMarket\Console\Commands;

use App\Plugins\DMarket\Package\MirrorDirectory;
use App\Plugins\DMarket\Package\PackageStore;
use App\Services\P2pService;
use Illuminate\Console\Command;

/**
 * Nyalakan/matikan peran mirror node ini + umumkan ulang artifact yang benar-benar
 * dimiliki (40-package-delivery.md §"Mirror dan availability").
 *
 * Mirror itu sukarela dan tidak memberi kewenangan apa pun: yang diiklankan hanya
 * `(artifact_hash, size)`, dan penerima tetap memverifikasi byte terhadap
 * `PackageRelease` penerbit. Peer yang berbohong paling banter membuang satu
 * percobaan tarik.
 */
class PackageMirrorCommand extends Command
{
    protected $signature = 'package:mirror
        {state? : on|off — kosong = tampilkan status saja}';

    protected $description = 'Kelola peran mirror artifact node ini';

    public function handle(MirrorDirectory $mirrors, PackageStore $packages, P2pService $p2p): int
    {
        $state = $this->argument('state');

        if ($state !== null) {
            if (! in_array($state, ['on', 'off'], true)) {
                $this->error('state harus `on` atau `off`.');

                return self::FAILURE;
            }

            $mirrors->setEnabled($state === 'on');
        }

        if (! $mirrors->isEnabled()) {
            $this->info('Mirror: MATI — node ini tak mengiklankan artifact apa pun.');

            return self::SUCCESS;
        }

        // Umumkan ulang yang benar-benar ada byte-nya. Iklan tanpa byte = peer lain
        // membuang waktu menarik ke sini, jadi kepemilikan diperiksa, bukan diasumsikan.
        $announced = 0;
        foreach ($packages->allVerifiedReleases() as $release) {
            if ($p2p->blobHas($release->artifactHash)) {
                $mirrors->advertise($release->artifactHash, $release->artifactSize);
                $announced++;
            }
        }

        $this->info("Mirror: HIDUP — {$announced} artifact diumumkan.");

        return self::SUCCESS;
    }
}
