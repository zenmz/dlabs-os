<?php

namespace App\Console\Commands;

use App\Marketplace\Listing\ListingPublishService;
use DLabs\DMarketLicensingKit\Console\Commands\Concerns\UnlocksKey;
use DLabs\DMarketLicensingKit\KeyVault\KeyEnvelope;
use Illuminate\Console\Command;
use Throwable;

/**
 * Tarik listing dari peredaran. Bukan penghapusan: yang diterbitkan adalah objek
 * BARU berstatus `retired` — peer lain tak punya cara mengetahui sesuatu "hilang",
 * mereka hanya bisa menerima pernyataan baru yang ditandatangani.
 */
class ListingRetireCommand extends Command
{
    use UnlocksKey;

    protected $signature = 'listing:retire {listing-id : listing_id yang mau ditarik}';

    protected $description = 'Tarik listing (terbitkan versi baru berstatus retired)';

    public function handle(ListingPublishService $publisher): int
    {
        try {
            $key = $this->unlockRoleKey(KeyEnvelope::ROLE_MERCHANT, time());
        } catch (Throwable) {
            return self::FAILURE;
        }

        try {
            $listing = $publisher->retire((string) $this->argument('listing-id'), $key, time());
        } catch (Throwable $e) {
            $this->error($e->getMessage());

            return self::FAILURE;
        }

        $this->info("Listing ditarik: {$listing->listingId} v{$listing->listingVersion} (status {$listing->status})");
        $this->line('Versi lama TETAP tersimpan — riwayat klaim penjual tak dihapus.');

        return self::SUCCESS;
    }
}
