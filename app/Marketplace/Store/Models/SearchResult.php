<?php

namespace App\Marketplace\Store\Models;

use App\Marketplace\Listing\Listing;
use Illuminate\Database\Eloquent\Model;

/**
 * Baris `dmarket_search_results` — proyeksi listing hasil pencarian yang bisa
 * dikueri, objek utuhnya tetap di `payload_json` supaya bisa direkonstruksi persis
 * (hash & signature tetap cocok) saat dipromosikan ke store sungguhan.
 */
class SearchResult extends Model
{
    protected $table = 'dmarket_search_results';

    protected $guarded = [];

    protected function casts(): array
    {
        return ['payload_json' => 'array'];
    }

    public static function fromListing(Listing $listing, string $queryId, string $answeredBy, int $hop, int $now): self
    {
        return new self([
            'query_id' => $queryId,
            'content_hash' => $listing->contentHash(),
            'listing_id' => $listing->listingId,
            'seller_endpoint_id' => $listing->sellerEndpointId,
            'title' => $listing->title,
            'category' => $listing->category,
            'currency' => $listing->currency,
            'amount_minor' => $listing->amountMinor,
            'stock_hint' => $listing->stockHint,
            'answered_by' => $answeredBy,
            'hop' => $hop,
            'payload_json' => $listing->toArray(),
            'received_at' => $now,
        ]);
    }

    public function toListing(): Listing
    {
        return Listing::fromArray($this->payload_json);
    }
}
