<?php

namespace DLabs\DWalletIssuerKit\Console\Commands;

use App\Console\Commands\Concerns\ResolvesFeedBootstrapMembers;
use App\Services\P2pService;
use DLabs\DWalletIssuerKit\IssuerContext;
use DLabs\DWalletIssuerKit\Transport\PoolSyncService;
use Illuminate\Console\Command;

/**
 * Terbitkan semua yang belum pernah terbit (directory lalu ledger), idempoten.
 *
 * Dipisah dari titik penerbitan supaya kegagalan jaringan tidak membatalkan
 * penerbitan yang sudah sah — lihat {@see PoolSyncService}.
 */
class WalletPublishCommand extends Command
{
    use ResolvesFeedBootstrapMembers;

    protected $signature = 'dwallet:publish {--peer=* : endpoint_id peer bootstrap eksplisit}';

    protected $description = 'Terbitkan event directory + block DWallet yang belum pernah disiarkan';

    public function handle(IssuerContext $issuer, P2pService $p2p): int
    {
        $peers = $this->resolveFeedBootstrapMembers($p2p, $this->option('peer'));

        $counts = $issuer->sync()->publishPending($peers, time());

        $this->info(sprintf(
            '%d membership, %d binding, %d block terbit.',
            $counts['memberships'], $counts['bindings'], $counts['blocks'],
        ));

        if ($counts['non_live_blocks'] > 0) {
            // Bukan galat, tapi juga bukan detail: block yang tak muat frame
            // siaran sampai lewat ALPN feed-sync, artinya antarannya bergantung
            // pada peer yang bisa didial — bukan pada siaran yang merambat.
            $this->warn(
                $counts['non_live_blocks'].' block melewati batas frame siaran gossip — '
                .'disebar lewat feed-sync (colek sentinel + tarik), jadi antarannya lebih lambat.'
            );
        }

        return self::SUCCESS;
    }
}
