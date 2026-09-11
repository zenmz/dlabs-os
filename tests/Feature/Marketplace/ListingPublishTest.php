<?php

namespace Tests\Feature\Marketplace;

use App\Commerce\SigningKey;
use App\Events\P2pInboundEvent;
use App\Licensing\Canonical;
use App\Licensing\DomainSeparation;
use App\Listeners\ListingFeedIngestListener;
use App\Marketplace\Listing\Listing;
use App\Marketplace\Listing\ListingPublishService;
use App\Marketplace\Listing\ListingTopic;
use App\Marketplace\Listing\ListingWireCodec;
use App\Marketplace\Store\ListingStore;
use App\Marketplace\Store\MerchantSubscriptions;
use App\Marketplace\Store\Models\StoredListing;
use App\Services\P2pService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Mockery;
use RuntimeException;
use Tests\TestCase;

/**
 * Penerbitan listing + jalur masuknya di penerima (listener feed per-penjual).
 */
class ListingPublishTest extends TestCase
{
    use RefreshDatabase;

    private const string SELF_ENDPOINT = 'endpoint-saya';

    private const int MERCHANT_SEED = 91;

    private array $appended = [];

    protected function setUp(): void
    {
        parent::setUp();

        $this->appended = [];

        $p2p = Mockery::mock(P2pService::class);
        $p2p->shouldReceive('endpointId')->andReturn(self::SELF_ENDPOINT);
        $p2p->shouldReceive('listContacts')->andReturn([]);
        $p2p->shouldReceive('feedSubscribe')->andReturn(['ok' => true]);
        $p2p->shouldReceive('feedAppend')->andReturnUsing(function ($feedId, $app, $payload) {
            $this->appended[] = compact('feedId', 'app', 'payload');

            return ['ok' => true];
        });
        $this->app->instance(P2pService::class, $p2p);
    }

    private function merchantKey(int $seed = self::MERCHANT_SEED): SigningKey
    {
        $seedHex = str_pad(dechex($seed), 64, '0', STR_PAD_LEFT);

        return new class($seedHex) implements SigningKey
        {
            public function __construct(private readonly string $seedHex) {}

            public function sign(string $bytes): string
            {
                return Canonical::sign($bytes, $this->seedHex);
            }

            public function publicKey(): string
            {
                return Canonical::keypairFromSeed($this->seedHex)['public_hex'];
            }
        };
    }

    private function publish(string $listingId = 'listing-1', int $amount = 35000, ?SigningKey $key = null): Listing
    {
        return $this->app->make(ListingPublishService::class)->publish(
            listingId: $listingId,
            title: 'Sapu ijuk',
            description: 'gagang kayu',
            category: 'rumah-tangga',
            currency: 'IDR',
            amountMinor: $amount,
            shippingRegions: ['jawa-barat'],
            shippingNote: null,
            media: [],
            stockHint: Listing::STOCK_AVAILABLE,
            merchantKey: $key ?? $this->merchantKey(),
            now: 1000,
        );
    }

    public function test_publish_menandatangani_menyimpan_lokal_dan_menyebar_ke_feed_sendiri(): void
    {
        $listing = $this->publish();

        $this->assertSame(self::SELF_ENDPOINT, $listing->sellerEndpointId);
        $this->assertTrue($listing->signatureValidFor($listing->signature, $this->merchantKey()->publicKey()));

        // Dogfood: penerbit menyimpan hasilnya sendiri lewat verifier yang sama.
        $this->assertSame(1, StoredListing::query()->count());

        // Menyebar ke feed penjual (bukan feed global).
        $this->assertCount(1, $this->appended);
        $this->assertSame(ListingTopic::feedId(DomainSeparation::NETWORK_ID, self::SELF_ENDPOINT), $this->appended[0]['feedId']);
        $this->assertSame(ListingTopic::APP, $this->appended[0]['app']);
    }

    public function test_penerbit_otomatis_mengikuti_dirinya_sendiri(): void
    {
        $this->publish();

        // Tanpa ini, gerbang "hanya penjual yang diikuti" akan menolak barang
        // yang node ini jual sendiri.
        $this->assertTrue($this->app->make(MerchantSubscriptions::class)->isFollowing(self::SELF_ENDPOINT));
    }

    public function test_publish_ulang_id_sama_menaikkan_versi(): void
    {
        $this->publish('listing-1', 35000);
        $kedua = $this->publish('listing-1', 40000);

        $this->assertSame(2, $kedua->listingVersion);
        $this->assertSame(40000, $this->app->make(ListingStore::class)->byId('listing-1')->amountMinor);
    }

    public function test_retire_menerbitkan_versi_baru_bukan_menghapus(): void
    {
        $this->publish('listing-1');

        $retired = $this->app->make(ListingPublishService::class)->retire('listing-1', $this->merchantKey(), 1100);

        $this->assertSame(Listing::STATUS_RETIRED, $retired->status);
        $this->assertSame(2, $retired->listingVersion);
        $this->assertSame(2, StoredListing::query()->where('listing_id', 'listing-1')->count());
        $this->assertSame([], $this->app->make(ListingStore::class)->active());
    }

    public function test_retire_oleh_key_lain_ditolak(): void
    {
        $this->publish('listing-1');

        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/hanya penerbitnya/');
        $this->app->make(ListingPublishService::class)->retire('listing-1', $this->merchantKey(92), 1100);
    }

    // -----------------------------------------------------------------
    // Sisi penerima
    // -----------------------------------------------------------------

    private function frameFor(Listing $listing, ?string $feedId = null): P2pInboundEvent
    {
        return new P2pInboundEvent([
            'type' => 'feed',
            'app' => ListingTopic::APP,
            'feed_id' => $feedId ?? ListingTopic::feedId(DomainSeparation::NETWORK_ID, $listing->sellerEndpointId),
            'payload' => base64_encode(json_encode(ListingWireCodec::encode($listing))),
        ]);
    }

    public function test_listener_menyimpan_listing_dari_feed_penjual_yang_diikuti(): void
    {
        $listing = $this->publish();
        StoredListing::query()->delete(); // seolah node lain yang menerima

        $this->app->make(ListingFeedIngestListener::class)->handle($this->frameFor($listing));

        $this->assertSame(1, StoredListing::query()->count());
    }

    public function test_listener_mengabaikan_feed_yang_tak_diikuti(): void
    {
        $listing = $this->publish();
        StoredListing::query()->delete();
        $this->app->make(MerchantSubscriptions::class)->unfollow(self::SELF_ENDPOINT);

        $this->app->make(ListingFeedIngestListener::class)->handle($this->frameFor($listing));

        $this->assertSame(0, StoredListing::query()->count());
    }

    public function test_listener_mengabaikan_frame_app_lain(): void
    {
        $listing = $this->publish();
        StoredListing::query()->delete();

        $this->app->make(ListingFeedIngestListener::class)->handle(new P2pInboundEvent([
            'type' => 'feed',
            'app' => 'dmarket-catalog',
            'feed_id' => ListingTopic::feedId(DomainSeparation::NETWORK_ID, self::SELF_ENDPOINT),
            'payload' => base64_encode(json_encode(ListingWireCodec::encode($listing))),
        ]));

        $this->assertSame(0, StoredListing::query()->count());
    }

    public function test_listener_tak_meledak_pada_payload_rusak(): void
    {
        $this->publish();

        $this->app->make(ListingFeedIngestListener::class)->handle(new P2pInboundEvent([
            'type' => 'feed',
            'app' => ListingTopic::APP,
            'feed_id' => ListingTopic::feedId(DomainSeparation::NETWORK_ID, self::SELF_ENDPOINT),
            'payload' => base64_encode('{bukan json valid'),
        ]));

        $this->assertTrue(true); // tak melempar = satu frame rusak tak menjatuhkan SSE
    }
}
