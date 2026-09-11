<?php

namespace Tests\Feature\Marketplace;

use App\Events\P2pInboundEvent;
use App\Licensing\Canonical;
use App\Licensing\DomainSeparation;
use App\Listeners\ListingSearchMailboxListener;
use App\Marketplace\Listing\Listing;
use App\Marketplace\Search\SearchAnswer;
use App\Marketplace\Search\SearchLimits;
use App\Marketplace\Search\SearchQuery;
use App\Marketplace\Search\SearchRanker;
use App\Marketplace\Search\SearchService;
use App\Marketplace\Search\SearchTopic;
use App\Marketplace\Search\SearchWireCodec;
use App\Marketplace\Store\ListingStore;
use App\Marketplace\Store\MerchantSubscriptions;
use App\Marketplace\Store\Models\SearchQueryRecord;
use App\Marketplace\Store\Models\SearchResult;
use App\Marketplace\Store\Models\StoredListing;
use App\Marketplace\Store\SearchResultStore;
use App\Services\P2pService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Mockery;
use Tests\TestCase;

/**
 * Pencarian fan-out marketplace (M2) — penemuan penjual yang BELUM diikuti.
 *
 * Yang dikunci di sini bukan cuma "pencarian bisa jalan", melainkan tiga gerbang
 * yang menjaga jaringan: fan-out terbatas & anti-loop, kuota query masuk
 * (anti-amplifikasi), dan jawaban tak diminta tak pernah disimpan
 * (32-market-catalog-and-discovery.md §"Search fan-out").
 */
class ListingSearchTest extends TestCase
{
    use RefreshDatabase;

    private const string SELF = 'endpoint-saya';

    private const string PEER_A = 'endpoint-peer-a';

    private const string PEER_B = 'endpoint-peer-b';

    private const string SELLER = 'endpoint-penjual-jauh';

    /** @var array<int, array{recipient: string, type: string, id: string, payload: array}> */
    private array $sent = [];

    /** @var array<int, array{endpoint_id: string, trusted: bool}> */
    private array $contacts = [];

    private array $online = [];

    protected function setUp(): void
    {
        parent::setUp();

        $this->sent = [];
        $this->contacts = [
            ['endpoint_id' => self::PEER_A, 'trusted' => false, 'enc_pubkey' => str_repeat('11', 32)],
            ['endpoint_id' => self::PEER_B, 'trusted' => true, 'enc_pubkey' => str_repeat('22', 32)],
        ];
        $this->online = [self::PEER_A, self::PEER_B];

        $p2p = Mockery::mock(P2pService::class);
        $p2p->shouldReceive('endpointId')->andReturn(self::SELF);
        $p2p->shouldReceive('listContacts')->andReturnUsing(fn () => $this->contacts);
        $p2p->shouldReceive('onlinePeers')->andReturnUsing(fn () => $this->online);
        $p2p->shouldReceive('feedSubscribe')->andReturn(['ok' => true]);
        $p2p->shouldReceive('feedAppend')->andReturn(['ok' => true]);
        $p2p->shouldReceive('mailboxSend')->andReturnUsing(function ($recipient, $app, $type, $id, $payload) {
            $this->sent[] = compact('recipient', 'type', 'id', 'payload');
        });
        $this->app->instance(P2pService::class, $p2p);
    }

    // --- helper -------------------------------------------------------------

    private function seedHex(int $seed): string
    {
        return str_pad(dechex($seed), 64, '0', STR_PAD_LEFT);
    }

    private function listing(string $listingId, string $title, string $seller = self::SELLER, int $seed = 55, bool $rusak = false): Listing
    {
        $unsigned = new Listing(
            networkId: DomainSeparation::NETWORK_ID,
            listingId: $listingId,
            sellerSignerPubkey: Canonical::keypairFromSeed($this->seedHex($seed))['public_hex'],
            sellerEndpointId: $seller,
            sellerEncryptionPubkey: str_repeat('ab', 32),
            title: $title,
            description: 'barang bekas layak pakai',
            category: 'rumah-tangga',
            currency: 'IDR',
            amountMinor: 35000,
            shippingRegions: ['jawa-barat'],
            shippingNote: null,
            media: [],
            stockHint: Listing::STOCK_AVAILABLE,
            status: Listing::STATUS_ACTIVE,
            listingVersion: 1,
            publishedAt: 1000,
        );

        return $rusak
            ? $unsigned->withSignature(str_repeat('00', 64))
            : $unsigned->withSignature($unsigned->signWith($this->seedHex($seed)));
    }

    private function simpanListingLokal(Listing $listing): void
    {
        $this->app->make(MerchantSubscriptions::class)->follow($listing->sellerEndpointId, null, 1000);
        StoredListing::fromListing($listing)->save();
    }

    private function service(): SearchService
    {
        return $this->app->make(SearchService::class);
    }

    private function terimaQuery(SearchQuery $query, int $now = 2000): void
    {
        $this->service()->handleQuery(SearchWireCodec::encodeQuery($query), $now);
    }

    /** @param  Listing[]  $listings */
    private function terimaJawaban(string $queryId, array $listings, string $answeredBy = self::SELLER, int $hop = 0, int $now = 2000): void
    {
        $this->service()->handleAnswer(
            SearchWireCodec::encodeAnswer(new SearchAnswer($queryId, $listings, $answeredBy, $hop)),
            $now
        );
    }

    private function queryMasuk(string $queryId, string $replyTo = self::PEER_A, int $ttl = 2, string $terms = 'sapu'): SearchQuery
    {
        return new SearchQuery($queryId, $terms, null, $ttl, 2000, $replyTo);
    }

    /** @return array<int, array{recipient: string, type: string, id: string, payload: array}> */
    private function sentOfType(string $type): array
    {
        return array_values(array_filter($this->sent, fn (array $m) => $m['type'] === $type));
    }

    // --- sisi peminta -------------------------------------------------------

    public function test_peer_online_didahulukan_tapi_bukan_syarat(): void
    {
        $this->online = [self::PEER_A]; // PEER_B tepercaya tapi tak terbaca online

        $dispatch = $this->service()->search('sapu ijuk', null, 2000);

        // Yang online lebih dulu…
        $this->assertSame(self::PEER_A, $dispatch->peers[0]);
        // …tapi yang offline TETAP ditanya. `online_peers` berasal dari keanggotaan
        // topic gossip, jadi node yang belum berlangganan feed siapa pun akan
        // terbaca kosong — kalau itu jadi syarat, pencarian jadi no-op senyap.
        $this->assertSame([self::PEER_A, self::PEER_B], $dispatch->peers);
    }

    public function test_pencarian_tetap_terkirim_walau_tak_ada_yang_terbaca_online(): void
    {
        $this->online = [];

        $dispatch = $this->service()->search('sapu', null, 2000);

        $this->assertCount(2, $dispatch->peers);
        $this->assertCount(2, $this->sentOfType(SearchTopic::MSG_QUERY));
    }

    public function test_fanout_dibatasi(): void
    {
        $this->contacts = [];
        $this->online = [];
        for ($i = 0; $i < SearchLimits::MAX_FANOUT + 5; $i++) {
            $this->contacts[] = ['endpoint_id' => "peer-{$i}", 'trusted' => false];
            $this->online[] = "peer-{$i}";
        }

        $dispatch = $this->service()->search('sapu', null, 2000);

        $this->assertCount(SearchLimits::MAX_FANOUT, $dispatch->peers);
    }

    public function test_jawaban_atas_query_yang_tak_pernah_diminta_tak_pernah_disimpan(): void
    {
        $this->terimaJawaban('query-yang-tak-pernah-ada', [$this->listing('l-1', 'Sapu ijuk')]);

        $this->assertSame(0, SearchResult::query()->count());
    }

    public function test_jawaban_yang_datang_setelah_jendela_lewat_ditolak(): void
    {
        $dispatch = $this->service()->search('sapu', null, 2000);

        $this->terimaJawaban($dispatch->queryId, [$this->listing('l-1', 'Sapu ijuk')], now: 2000 + SearchLimits::QUERY_WINDOW_SECS + 1);

        $this->assertSame(0, SearchResult::query()->count());
    }

    public function test_listing_bertanda_tangan_rusak_dibuang_sisanya_tetap_masuk(): void
    {
        $dispatch = $this->service()->search('sapu', null, 2000);

        $this->terimaJawaban($dispatch->queryId, [
            $this->listing('l-rusak', 'Sapu palsu', rusak: true),
            $this->listing('l-sah', 'Sapu ijuk'),
        ]);

        $this->assertSame(['l-sah'], SearchResult::query()->pluck('listing_id')->all());
    }

    public function test_jawaban_melebihi_kuota_dipotong_bukan_diterima_utuh(): void
    {
        $dispatch = $this->service()->search('sapu', null, 2000);

        $listings = [];
        for ($i = 0; $i < SearchLimits::MAX_LISTINGS_PER_ANSWER + 7; $i++) {
            $listings[] = $this->listing("l-{$i}", "Sapu nomor {$i}");
        }

        $this->terimaJawaban($dispatch->queryId, $listings);

        $this->assertSame(SearchLimits::MAX_LISTINGS_PER_ANSWER, SearchResult::query()->count());
    }

    public function test_hasil_pencarian_tak_masuk_store_listing_sebelum_penjualnya_diikuti(): void
    {
        $dispatch = $this->service()->search('sapu', null, 2000);
        $this->terimaJawaban($dispatch->queryId, [$this->listing('l-1', 'Sapu ijuk')]);

        // Ada di hasil pencarian…
        $this->assertSame(1, SearchResult::query()->count());
        // …tapi TIDAK di store: store berarti "penjual yang kupilih untuk kuikuti".
        $this->assertSame(0, StoredListing::query()->count());
        $this->assertSame([], $this->app->make(ListingStore::class)->active());
    }

    public function test_follow_mempromosikan_hasil_pencarian_lewat_pipeline_m1(): void
    {
        $dispatch = $this->service()->search('sapu', null, 2000);
        $this->terimaJawaban($dispatch->queryId, [$this->listing('l-1', 'Sapu ijuk')]);

        $this->app->make(MerchantSubscriptions::class)->follow(self::SELLER, null, 2100);
        $dipromosikan = $this->service()->promoteResultsFor(self::SELLER, 2100);

        $this->assertSame(1, $dipromosikan);
        $this->assertCount(1, $this->app->make(ListingStore::class)->active());
    }

    public function test_promosi_tanpa_follow_tetap_ditolak_gerbang_pipeline(): void
    {
        $dispatch = $this->service()->search('sapu', null, 2000);
        $this->terimaJawaban($dispatch->queryId, [$this->listing('l-1', 'Sapu ijuk')]);

        // Tak ada jalur masuk kedua ke store — promosi pun tunduk gerbang M1.
        $this->assertSame(0, $this->service()->promoteResultsFor(self::SELLER, 2100));
        $this->assertSame(0, StoredListing::query()->count());
    }

    public function test_query_kedaluwarsa_dan_hasilnya_dibuang_saat_pencarian_berikutnya(): void
    {
        $lama = $this->service()->search('sapu', null, 2000);
        $this->terimaJawaban($lama->queryId, [$this->listing('l-1', 'Sapu ijuk')]);

        $this->service()->search('baju', null, 2000 + SearchLimits::QUERY_WINDOW_SECS + 1);

        $this->assertNull(SearchQueryRecord::query()->find($lama->queryId));
        $this->assertSame(0, SearchResult::query()->where('query_id', $lama->queryId)->count());
    }

    // --- sisi penjawab / perelay --------------------------------------------

    public function test_query_masuk_dijawab_dari_store_lokal_dan_diteruskan(): void
    {
        $this->simpanListingLokal($this->listing('l-1', 'Sapu ijuk gagang kayu'));

        $this->terimaQuery($this->queryMasuk('q-1', replyTo: self::PEER_A, ttl: 2));

        $jawaban = $this->sentOfType(SearchTopic::MSG_ANSWER);
        $this->assertCount(1, $jawaban);
        $this->assertSame(self::PEER_A, $jawaban[0]['recipient']);

        // Diteruskan ke kontak online LAIN, bukan balik ke pengirimnya.
        $diteruskan = $this->sentOfType(SearchTopic::MSG_QUERY);
        $this->assertCount(1, $diteruskan);
        $this->assertSame(self::PEER_B, $diteruskan[0]['recipient']);
        // replyTo ditulis ulang jadi diri sendiri — inilah reverse-path.
        $this->assertSame(self::SELF, $diteruskan[0]['payload']['query']['reply_to']);
        $this->assertSame(1, $diteruskan[0]['payload']['query']['ttl']);
    }

    public function test_ttl_satu_tidak_diteruskan_lagi(): void
    {
        $this->simpanListingLokal($this->listing('l-1', 'Sapu ijuk'));

        $this->terimaQuery($this->queryMasuk('q-1', ttl: 1));

        $this->assertCount(1, $this->sentOfType(SearchTopic::MSG_ANSWER));
        $this->assertCount(0, $this->sentOfType(SearchTopic::MSG_QUERY));
    }

    public function test_query_sama_datang_dua_kali_tak_diteruskan_dua_kali(): void
    {
        $this->simpanListingLokal($this->listing('l-1', 'Sapu ijuk'));

        $this->terimaQuery($this->queryMasuk('q-1'));
        $this->terimaQuery($this->queryMasuk('q-1', replyTo: self::PEER_B)); // jalur memutar

        $this->assertCount(1, $this->sentOfType(SearchTopic::MSG_QUERY));
        $this->assertCount(1, $this->sentOfType(SearchTopic::MSG_ANSWER));
    }

    public function test_kuota_query_masuk_per_pengirim_memotong(): void
    {
        $this->simpanListingLokal($this->listing('l-1', 'Sapu ijuk'));

        for ($i = 0; $i < SearchLimits::INBOUND_QUERIES_PER_SENDER + 3; $i++) {
            $this->terimaQuery($this->queryMasuk("q-{$i}"));
        }

        $this->assertSame(
            SearchLimits::INBOUND_QUERIES_PER_SENDER,
            SearchQueryRecord::query()->where('origin', self::PEER_A)->count()
        );
    }

    public function test_jawaban_untuk_query_yang_diteruskan_dipulangkan_ke_peminta_asal(): void
    {
        $this->terimaQuery($this->queryMasuk('q-1', replyTo: self::PEER_A, ttl: 2));
        $this->sent = [];

        $listing = $this->listing('l-1', 'Sapu ijuk');
        $this->terimaJawaban('q-1', [$listing], answeredBy: self::PEER_B);

        $jawaban = $this->sentOfType(SearchTopic::MSG_ANSWER);
        $this->assertCount(1, $jawaban);
        $this->assertSame(self::PEER_A, $jawaban[0]['recipient']);
        // Penjawab ASLI dipertahankan, hop naik — id pesan tetap unik per penjawab.
        $this->assertSame(self::PEER_B, $jawaban[0]['payload']['answer']['answered_by']);
        $this->assertSame(1, $jawaban[0]['payload']['answer']['hop']);
        // Perelay tak menyimpan apa pun untuk dirinya sendiri.
        $this->assertSame(0, SearchResult::query()->count());
    }

    public function test_query_yang_reply_to_nya_diri_sendiri_diabaikan(): void
    {
        $this->simpanListingLokal($this->listing('l-1', 'Sapu ijuk'));

        $this->terimaQuery($this->queryMasuk('q-1', replyTo: self::SELF));

        $this->assertSame([], $this->sent);
        $this->assertNull(SearchQueryRecord::query()->find('q-1'));
    }

    public function test_query_tanpa_kecocokan_tak_dijawab_tapi_tetap_diteruskan(): void
    {
        $this->simpanListingLokal($this->listing('l-1', 'Baju batik'));

        $this->terimaQuery($this->queryMasuk('q-1', terms: 'sapu ijuk'));

        $this->assertCount(0, $this->sentOfType(SearchTopic::MSG_ANSWER));
        $this->assertCount(1, $this->sentOfType(SearchTopic::MSG_QUERY));
    }

    // --- listener -----------------------------------------------------------

    public function test_listener_mengabaikan_app_lain_dan_payload_rusak(): void
    {
        $listener = $this->app->make(ListingSearchMailboxListener::class);

        $listener->handle(new P2pInboundEvent([
            'type' => 'mailbox',
            'app' => 'dmarket-order',
            'msg_type' => SearchTopic::MSG_QUERY,
            'payload' => json_encode(SearchWireCodec::encodeQuery($this->queryMasuk('q-1'))),
        ]));

        $listener->handle(new P2pInboundEvent([
            'type' => 'mailbox',
            'app' => SearchTopic::APP,
            'msg_type' => SearchTopic::MSG_QUERY,
            'payload' => '{bukan json valid',
        ]));

        $this->assertSame(0, SearchQueryRecord::query()->count());
        $this->assertSame([], $this->sent);
    }

    public function test_listener_memproses_query_marketplace(): void
    {
        $this->simpanListingLokal($this->listing('l-1', 'Sapu ijuk'));

        $this->app->make(ListingSearchMailboxListener::class)->handle(new P2pInboundEvent([
            'type' => 'mailbox',
            'app' => SearchTopic::APP,
            'msg_type' => SearchTopic::MSG_QUERY,
            'payload' => json_encode(SearchWireCodec::encodeQuery($this->queryMasuk('q-1'))),
        ]));

        $this->assertCount(1, $this->sentOfType(SearchTopic::MSG_ANSWER));
    }

    // --- peringkat ----------------------------------------------------------

    public function test_hasil_diurutkan_berbobot_kepercayaan_bukan_relevansi_murni(): void
    {
        $dispatch = $this->service()->search('sapu', null, 2000);

        // Judul sama persis — yang membedakan cuma SIAPA yang menjawab.
        $this->terimaJawaban($dispatch->queryId, [$this->listing('l-asing', 'Sapu', 'penjual-asing', 61)], answeredBy: 'peer-tak-dikenal', hop: 1);
        $this->terimaJawaban($dispatch->queryId, [$this->listing('l-dekat', 'Sapu', 'penjual-dekat', 62)], answeredBy: self::PEER_B);

        $ranked = $this->app->make(SearchRanker::class)
            ->rank($this->app->make(SearchResultStore::class)->forQuery($dispatch->queryId), 'sapu');

        $this->assertSame('l-dekat', $ranked[0]->listing->listingId);
        $this->assertStringContainsString('tepercaya', $ranked[0]->reason);
        $this->assertGreaterThan($ranked[1]->score, $ranked[0]->score);
    }

    public function test_listing_yang_sama_dari_dua_jalur_hanya_tersimpan_sekali(): void
    {
        $dispatch = $this->service()->search('sapu', null, 2000);
        $listing = $this->listing('l-1', 'Sapu ijuk');

        $this->terimaJawaban($dispatch->queryId, [$listing], answeredBy: self::PEER_A);
        $this->terimaJawaban($dispatch->queryId, [$listing], answeredBy: self::PEER_B);

        $this->assertSame(1, SearchResult::query()->count());
    }
}
