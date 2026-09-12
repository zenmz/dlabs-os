<?php

namespace App\Plugins\DMarket\Console\Commands;

use App\Console\Commands\Concerns\ResolvesFeedBootstrapMembers;
use App\Licensing\DomainSeparation;
use App\Plugins\DMarket\Catalog\CatalogIngestPipeline;
use App\Plugins\DMarket\Catalog\CatalogTopic;
use App\Plugins\DMarket\Catalog\CatalogWireCodec;
use App\Plugins\DMarket\Package\PackageIngestPipeline;
use App\Plugins\DMarket\Package\PackageRelease;
use App\Plugins\DMarket\Package\PackageWireCodec;
use App\Services\P2pService;
use Illuminate\Console\Command;

/**
 * Catch-up MarketStore forest (32-market-catalog-and-discovery.md) — mirror
 * persis `LicenseCatchUpCommand` tapi utk topic katalog. `feedSubscribe()`
 * WAJIB dipanggil dulu (bukan cuma di sisi publisher) — node buyer yang
 * belum pernah publish/append ke topic ini juga tak akan menerima
 * gossip apa pun sampai secara eksplisit subscribe (lihat docblock
 * `P2pService::feedSubscribe()`). Bukan jalur ingest terpisah, cuma pemicu
 * KEDUA ke pipeline yang sama dgn `CatalogFeedIngestListener` (dedupe
 * by-hash sudah ditangani ingest() masing-masing, aman dipanggil berulang/
 * tumpang tindih dgn SSE live).
 *
 * `members` bootstrap WAJIB diisi (kontak dikenal, atau `--peer` eksplisit) —
 * subscribe pertama dgn bootstrap kosong bikin node jadi "pulau" permanen di
 * topic ini (lihat docblock `ResolvesFeedBootstrapMembers`).
 *
 * **Ikut me-ingest PackageRelease/PackageWithdrawal.** Command ini WAJIB mengenali
 * amplop paket, bukan cuma amplop katalog, di feed yang sama — kalau tidak, node
 * yang sedang mati saat sebuah release diterbitkan tak punya cara apa pun
 * menyusulnya, dan yang lebih berbahaya: ia bisa melewatkan `PackageWithdrawal`,
 * sehingga release yang sudah ditarik penerbit tetap terlihat installable di situ.
 * Routing-nya sama persis dgn `CatalogFeedIngestListener`.
 */
class CatalogCatchUpCommand extends Command
{
    use ResolvesFeedBootstrapMembers;

    protected $signature = 'catalog:catch-up
        {--peer=* : endpoint_id peer bootstrap eksplisit (boleh diulang) — default: semua kontak dikenal}';

    protected $description = 'Subscribe + tarik event MarketStore forest yang belum ada di store lokal via inventory kernel feed()';

    public function handle(P2pService $p2p, CatalogIngestPipeline $pipeline, PackageIngestPipeline $packages): int
    {
        $feedId = CatalogTopic::feedId(DomainSeparation::NETWORK_ID);
        $members = $this->resolveFeedBootstrapMembers($p2p, $this->option('peer'));
        $p2p->feedSubscribe($feedId, $members);

        $inventory = $p2p->feedInventory($feedId);
        $now = time();

        $counts = ['valid' => 0, 'quarantined' => 0, 'duplicate' => 0, 'invalid' => 0];

        foreach ($inventory as $item) {
            $eventId = $item['event_id'] ?? null;
            if ($eventId === null) {
                continue;
            }

            $full = $p2p->feedGet($feedId, $eventId);
            $frame = is_array($full['payload'] ?? null) ? $full['payload'] : [];
            $decoded = CatalogWireCodec::decodeEnvelope($frame);

            if ($decoded !== null) {
                $result = is_array($decoded)
                    ? $pipeline->ingestOffer($decoded['offer'], $decoded['binding'], $now)
                    : $pipeline->ingestProduct($decoded, $now);
            } else {
                // Amplop paket lewat di feed katalog yang sama (PackageWireCodec
                // sengaja tak bikin topic kedua). Dulu jatuh ke `continue` — lihat
                // docblock kelas.
                $package = PackageWireCodec::decodeEnvelope($frame);

                if ($package === null) {
                    continue;
                }

                $result = $package instanceof PackageRelease
                    ? $packages->ingestRelease($package, $now)
                    : $packages->ingestWithdrawal($package, $now);
            }

            $counts[$result->outcome->value] = ($counts[$result->outcome->value] ?? 0) + 1;
        }

        $pipeline->reprocessQuarantine($now);
        $packages->reprocessQuarantine($now);

        $this->info(sprintf(
            'Catch-up katalog selesai: %d valid, %d quarantined, %d duplicate, %d invalid (dari %d inventory).',
            $counts['valid'], $counts['quarantined'], $counts['duplicate'], $counts['invalid'], count($inventory),
        ));

        return self::SUCCESS;
    }
}
