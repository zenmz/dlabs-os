<?php

namespace Tests\Feature\Marketplace;

use App\Licensing\Canonical;
use App\Licensing\DomainSeparation;
use App\Licensing\Store\IngestOutcome;
use App\Marketplace\Listing\Listing;
use App\Marketplace\Listing\ListingLimits;
use App\Marketplace\Store\ListingIngestPipeline;
use App\Marketplace\Store\ListingStore;
use App\Marketplace\Store\MerchantSubscriptions;
use App\Marketplace\Store\Models\StoredListing;
use App\Services\P2pService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Mockery;
use Tests\TestCase;

/**
 * Ingest listing marketplace — self-signed, tanpa rantai cert, dengan gerbang
 * "hanya penjual yang diikuti" sebagai kendali banjir
 * (52-marketplace/00-listing-and-seller.md).
 */
class ListingIngestTest extends TestCase
{
    use RefreshDatabase;

    private const string SELLER = 'seller-endpoint-1';

    private const int SELLER_SEED = 77;

    protected function setUp(): void
    {
        parent::setUp();

        $p2p = Mockery::mock(P2pService::class);
        $p2p->shouldReceive('feedSubscribe')->andReturn(['ok' => true]);
        $p2p->shouldReceive('feedAppend')->andReturn(['ok' => true]);
        $this->app->instance(P2pService::class, $p2p);
    }

    private function seedHex(int $seed): string
    {
        return str_pad(dechex($seed), 64, '0', STR_PAD_LEFT);
    }

    private function pubkey(int $seed): string
    {
        return Canonical::keypairFromSeed($this->seedHex($seed))['public_hex'];
    }

    private function listing(array $overrides = []): Listing
    {
        $seed = $overrides['seed'] ?? self::SELLER_SEED;
        unset($overrides['seed']);

        $unsigned = new Listing(
            networkId: $overrides['network_id'] ?? DomainSeparation::NETWORK_ID,
            listingId: $overrides['listing_id'] ?? 'listing-1',
            sellerSignerPubkey: $overrides['seller_signer_pubkey'] ?? $this->pubkey($seed),
            sellerEndpointId: $overrides['seller_endpoint_id'] ?? self::SELLER,
            sellerEncryptionPubkey: str_repeat('ab', 32),
            title: $overrides['title'] ?? 'Sapu ijuk kualitas bagus',
            description: $overrides['description'] ?? 'Sapu ijuk asli, gagang kayu.',
            category: 'rumah-tangga',
            currency: 'IDR',
            amountMinor: $overrides['amount_minor'] ?? 35000,
            shippingRegions: ['jawa-barat'],
            shippingNote: 'ongkir dihitung saat order',
            media: $overrides['media'] ?? [['blob_sha256' => str_repeat('cd', 32), 'size' => 2048, 'mime' => 'image/jpeg']],
            stockHint: $overrides['stock_hint'] ?? Listing::STOCK_AVAILABLE,
            status: $overrides['status'] ?? Listing::STATUS_ACTIVE,
            listingVersion: $overrides['listing_version'] ?? 1,
            publishedAt: 1000,
        );

        if (($overrides['signature'] ?? null) === 'rusak') {
            return $unsigned->withSignature(str_repeat('00', 64));
        }

        return $unsigned->withSignature($unsigned->signWith($this->seedHex($seed)));
    }

    private function follow(string $endpointId = self::SELLER): void
    {
        $this->app->make(MerchantSubscriptions::class)->follow($endpointId, null, 1000);
    }

    private function pipeline(): ListingIngestPipeline
    {
        return $this->app->make(ListingIngestPipeline::class);
    }

    public function test_listing_penjual_yang_diikuti_tersimpan(): void
    {
        $this->follow();

        $result = $this->pipeline()->ingest($this->listing(), 1000);

        $this->assertSame(IngestOutcome::Valid, $result->outcome, $result->reason ?? '');
        $this->assertSame(1, StoredListing::query()->count());
    }

    public function test_listing_dari_penjual_yang_tak_diikuti_tak_pernah_disimpan(): void
    {
        // TIDAK follow — inilah gerbang anti-banjir: objeknya sah secara kriptografis,
        // tapi tak pernah diminta node ini.
        $result = $this->pipeline()->ingest($this->listing(), 1000);

        $this->assertSame(IngestOutcome::Invalid, $result->outcome);
        $this->assertStringContainsString('tidak diikuti', $result->reason);
        $this->assertSame(0, StoredListing::query()->count());
    }

    public function test_signature_rusak_ditolak(): void
    {
        $this->follow();

        $result = $this->pipeline()->ingest($this->listing(['signature' => 'rusak']), 1000);

        $this->assertSame(IngestOutcome::Invalid, $result->outcome);
        $this->assertStringContainsString('Signature', $result->reason);
        $this->assertSame(0, StoredListing::query()->count());
    }

    public function test_signature_key_lain_ditolak(): void
    {
        $this->follow();

        // Ditandatangani key 78 tapi mengaku pubkey milik key 77.
        $listing = $this->listing(['seed' => 78, 'seller_signer_pubkey' => $this->pubkey(self::SELLER_SEED)]);

        $this->assertSame(IngestOutcome::Invalid, $this->pipeline()->ingest($listing, 1000)->outcome);
    }

    public function test_media_dengan_hash_bukan_sha256_ditolak(): void
    {
        $this->follow();

        $result = $this->pipeline()->ingest($this->listing([
            'media' => [['blob_sha256' => 'bukan-hash', 'size' => 100, 'mime' => 'image/png']],
        ]), 1000);

        $this->assertSame(IngestOutcome::Invalid, $result->outcome);
        $this->assertStringContainsString('blob_sha256', $result->reason);
    }

    public function test_media_non_gambar_ditolak(): void
    {
        $this->follow();

        $result = $this->pipeline()->ingest($this->listing([
            'media' => [['blob_sha256' => str_repeat('cd', 32), 'size' => 100, 'mime' => 'application/pdf']],
        ]), 1000);

        $this->assertStringContainsString('image/', (string) $result->reason);
    }

    public function test_judul_kosong_dan_terlalu_panjang_ditolak(): void
    {
        $this->follow();

        $this->assertSame(IngestOutcome::Invalid, $this->pipeline()->ingest($this->listing(['title' => '   ']), 1000)->outcome);
        $this->assertSame(IngestOutcome::Invalid, $this->pipeline()->ingest($this->listing([
            'listing_id' => 'listing-panjang',
            'title' => str_repeat('a', ListingLimits::MAX_TITLE + 1),
        ]), 1000)->outcome);
    }

    public function test_ingest_dua_kali_objek_sama_jadi_duplicate(): void
    {
        $this->follow();
        $listing = $this->listing();

        $this->pipeline()->ingest($listing, 1000);
        $result = $this->pipeline()->ingest($listing, 1000);

        $this->assertSame(IngestOutcome::Duplicate, $result->outcome);
        $this->assertSame(1, StoredListing::query()->count());
    }

    public function test_versi_lebih_tinggi_menang_tanpa_menghapus_baris_lama(): void
    {
        $this->follow();
        $store = $this->app->make(ListingStore::class);

        $this->pipeline()->ingest($this->listing(['amount_minor' => 35000]), 1000);
        $this->pipeline()->ingest($this->listing(['amount_minor' => 40000, 'listing_version' => 2]), 1100);

        $this->assertSame(40000, $store->byId('listing-1')->amountMinor);
        // Riwayat harga TETAP ada — penting saat sengketa.
        $this->assertSame(2, StoredListing::query()->where('listing_id', 'listing-1')->count());
    }

    public function test_retired_berhenti_muncul_di_daftar_aktif(): void
    {
        $this->follow();
        $store = $this->app->make(ListingStore::class);

        $this->pipeline()->ingest($this->listing(), 1000);
        $this->assertCount(1, $store->active());

        $this->pipeline()->ingest($this->listing([
            'listing_version' => 2,
            'status' => Listing::STATUS_RETIRED,
            'stock_hint' => Listing::STOCK_OUT,
        ]), 1100);

        $this->assertSame([], $store->active());
        // Tapi objeknya masih bisa dibaca lewat id — retired ≠ dihapus.
        $this->assertNotNull($store->byId('listing-1'));
        $this->assertNull($store->activeById('listing-1'));
    }

    public function test_berhenti_mengikuti_bisa_membuang_cache_tanpa_menghapus_objek_penerbit(): void
    {
        $this->follow();
        $this->pipeline()->ingest($this->listing(), 1000);

        $subscriptions = $this->app->make(MerchantSubscriptions::class);
        $subscriptions->unfollow(self::SELLER);
        $dibuang = $this->app->make(ListingStore::class)->forgetSeller(self::SELLER);

        $this->assertSame(1, $dibuang);
        $this->assertFalse($subscriptions->isFollowing(self::SELLER));
        $this->assertSame(0, StoredListing::query()->count());
    }
}
