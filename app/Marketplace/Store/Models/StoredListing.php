<?php

namespace App\Marketplace\Store\Models;

use App\Marketplace\Listing\Listing;
use Illuminate\Database\Eloquent\Model;

/**
 * Baris `dmarket_listings` — proyeksi `Listing` yang bisa dikueri, dengan objek
 * utuhnya tetap tersimpan di `payload_json` supaya bisa direkonstruksi persis
 * (hash & signature tetap cocok setelah bolak-balik DB).
 */
class StoredListing extends Model
{
    public const string VERIFY_VALID = 'valid';

    protected $table = 'dmarket_listings';

    protected $primaryKey = 'content_hash';

    public $incrementing = false;

    protected $keyType = 'string';

    protected $guarded = [];

    protected function casts(): array
    {
        return ['payload_json' => 'array'];
    }

    public static function fromListing(Listing $listing, string $verifyStatus = self::VERIFY_VALID): self
    {
        return new self([
            'content_hash' => $listing->contentHash(),
            'schema_version' => $listing->schemaVersion,
            'network_id' => $listing->networkId,
            'listing_id' => $listing->listingId,
            'seller_signer_pubkey' => $listing->sellerSignerPubkey,
            'seller_endpoint_id' => $listing->sellerEndpointId,
            'title' => $listing->title,
            'category' => $listing->category,
            'currency' => $listing->currency,
            'amount_minor' => $listing->amountMinor,
            'stock_hint' => $listing->stockHint,
            'status' => $listing->status,
            'listing_version' => $listing->listingVersion,
            'published_at' => $listing->publishedAt,
            'signature' => $listing->signature,
            'payload_json' => $listing->toArray(),
            'verify_status' => $verifyStatus,
        ]);
    }

    public function toListing(): Listing
    {
        return Listing::fromArray($this->payload_json);
    }
}
