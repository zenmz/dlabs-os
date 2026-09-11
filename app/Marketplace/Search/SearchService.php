<?php

namespace App\Marketplace\Search;

use App\Licensing\Store\IngestOutcome;
use App\Marketplace\Listing\Listing;
use App\Marketplace\Listing\ListingVerifier;
use App\Marketplace\Store\ListingIngestPipeline;
use App\Marketplace\Store\ListingStore;
use App\Marketplace\Store\Models\SearchQueryRecord;
use App\Marketplace\Store\SearchResultStore;
use App\Services\P2pService;
use Illuminate\Support\Facades\Log;
use RuntimeException;
use Throwable;

/**
 * Pencarian fan-out barang antar peer — jalan masuk untuk menemukan penjual yang
 * BELUM diikuti (32-market-catalog-and-discovery.md §"Search fan-out").
 *
 * ## Kenapa jawaban pulang lewat jalur yang sama (reverse-path)
 *
 * Mailbox kernel hanya bisa mengirim ke endpoint yang punya `enc_pubkey` di store
 * kontak (`daemons/p2p/src/mailbox.rs::send_mailbox`). Artinya peer 2-hop TIDAK BISA
 * menjawab langsung ke peminta asal — ia belum tentu mengenalnya. Jadi jawaban
 * dipulangkan bertingkat: A→B→C, C menjawab ke B, B meneruskan jawaban itu ke A.
 * Efek sampingnya justru diinginkan: endpoint A tak pernah dibuka ke C.
 *
 * Batas yang ikut lahir dari situ dan HARUS disadari: perelay bisa menyembunyikan
 * atau menyelipkan hasil. Yang tak bisa ia lakukan adalah mengarang isinya — tiap
 * listing self-signed dan diverifikasi ulang di tiap hop.
 *
 * ## Tiga gerbang yang tak boleh hilang
 *
 * 1. Query hanya dikirim ke kontak dikenal yang sedang online, maksimal MAX_FANOUT.
 * 2. Query masuk dibatasi per pengirim (anti-amplifikasi) dan di-dedupe (anti-loop).
 * 3. Jawaban hanya diterima kalau `query_id`-nya milik/dilewati node ini dan belum
 *    kedaluwarsa — jawaban yang tak diminta tak pernah disimpan.
 */
final class SearchService
{
    public function __construct(
        private readonly P2pService $p2p,
        private readonly ListingStore $listings,
        private readonly ListingVerifier $verifier,
        private readonly ListingMatcher $matcher,
        private readonly SearchResultStore $results,
        private readonly ListingIngestPipeline $pipeline,
    ) {}

    // --- sisi peminta -------------------------------------------------------

    public function search(string $terms, ?string $category, int $now): SearchDispatch
    {
        $terms = trim($terms);
        if ($terms === '') {
            throw new RuntimeException('Kata kunci pencarian kosong.');
        }

        $terms = mb_substr($terms, 0, SearchLimits::MAX_TERMS_LEN);
        $this->results->purgeExpired($now);

        $queryId = bin2hex(random_bytes(16));
        SearchQueryRecord::query()->create([
            'query_id' => $queryId,
            'origin' => null,
            'terms' => $terms,
            'category' => $category,
            'ttl' => SearchLimits::MAX_TTL,
            'received_at' => $now,
            'expires_at' => $now + SearchLimits::QUERY_WINDOW_SECS,
        ]);

        $query = new SearchQuery($queryId, $terms, $category, SearchLimits::MAX_TTL, $now, $this->selfEndpoint());

        return new SearchDispatch($queryId, $this->fanOut($query, exclude: null));
    }

    /**
     * Pindahkan hasil pencarian satu penjual ke store sungguhan lewat pipeline M1 —
     * dipanggil SESUDAH `merchant:follow`. Tanpa ini, pemakai yang baru mengikuti
     * penjual harus menunggu penjual itu menerbitkan versi baru sebelum barangnya
     * muncul, padahal objek yang sah sudah ada di tangan.
     *
     * Tetap lewat pipeline (bukan insert langsung) supaya gerbang & verifikasi yang
     * sama tetap berlaku — tak ada jalur masuk kedua ke store.
     */
    public function promoteResultsFor(string $sellerEndpointId, int $now): int
    {
        $promoted = 0;
        foreach ($this->results->forSeller($sellerEndpointId) as $row) {
            try {
                $listing = $row->toListing();
            } catch (Throwable) {
                continue;
            }

            if ($this->pipeline->ingest($listing, $now)->outcome === IngestOutcome::Valid) {
                $promoted++;
            }
        }

        return $promoted;
    }

    // --- sisi penjawab / perelay --------------------------------------------

    public function handleQuery(array $payload, int $now): void
    {
        $query = SearchWireCodec::decodeQuery($payload);
        if ($query === null || trim($query->replyTo) === '' || trim($query->terms) === '') {
            return;
        }

        // Query sendiri yang kembali lewat jalur memutar — jangan jawab diri sendiri.
        if ($query->replyTo === $this->selfEndpoint()) {
            return;
        }

        // Anti-loop: `query_id` primary key, jadi salinan kedua berhenti di sini.
        if (SearchQueryRecord::query()->whereKey($query->queryId)->exists()) {
            return;
        }

        if ($this->inboundQuotaHabis($query->replyTo, $now)) {
            Log::warning('SearchService: kuota query masuk penuh, query diabaikan', ['from' => $query->replyTo]);

            return;
        }

        SearchQueryRecord::query()->create([
            'query_id' => $query->queryId,
            'origin' => $query->replyTo,
            'terms' => mb_substr($query->terms, 0, SearchLimits::MAX_TERMS_LEN),
            'category' => $query->category,
            'ttl' => min($query->ttl, SearchLimits::MAX_TTL),
            'received_at' => $now,
            'expires_at' => $now + SearchLimits::QUERY_WINDOW_SECS,
        ]);

        $this->jawabDariStoreLokal($query);

        // TTL 1 = hop terakhir. Meneruskan di sini persis yang membuat pencarian
        // membanjiri jaringan, jadi batasnya ditegakkan, bukan disarankan.
        if ($query->ttl > 1) {
            $this->fanOut($query->forwarded($this->selfEndpoint()), exclude: $query->replyTo);
        }
    }

    public function handleAnswer(array $payload, int $now): void
    {
        $answer = SearchWireCodec::decodeAnswer($payload);
        if ($answer === null) {
            return;
        }

        $record = SearchQueryRecord::query()->find($answer->queryId);
        if ($record === null || $record->expires_at < $now) {
            // Jawaban atas query yang tak pernah node ini minta/lewati, atau yang
            // sudah lewat jendelanya. TIDAK disimpan — ini gerbangnya.
            return;
        }

        if ($record->answers_count >= SearchLimits::MAX_ANSWERS_PER_QUERY) {
            return;
        }
        $record->increment('answers_count');

        // Verifikasi di TIAP hop, bukan cuma di ujung: sampah tak usah ikut
        // menghabiskan bandwidth orang lain.
        $listings = array_slice(
            array_filter($answer->listings, fn (Listing $l) => $this->verifier->verify($l)->valid),
            0,
            SearchLimits::MAX_LISTINGS_PER_ANSWER
        );

        if ($listings === []) {
            return;
        }

        if (! $record->isMine()) {
            $this->kirimJawaban($record->origin, $answer->withListings($listings)->relayed());

            return;
        }

        foreach ($listings as $listing) {
            $this->results->store($record, $listing, $answer->answeredBy, $answer->hop, $now);
        }
    }

    // --- internal -----------------------------------------------------------

    /**
     * Penjawab mencocokkan SELURUH listing aktif di store-nya — miliknya sendiri
     * maupun cache penjual yang ia ikuti. Justru itu yang membuat penemuan menembus
     * lebih jauh dari daftar kontak langsung; kalau tiap node hanya menjawab barang
     * sendiri, fan-out tak menambah apa pun dibanding mengikuti satu per satu.
     */
    private function jawabDariStoreLokal(SearchQuery $query): void
    {
        $matches = array_slice(
            $this->matcher->match($this->listings->active(), $query->terms, $query->category),
            0,
            SearchLimits::MAX_LISTINGS_PER_ANSWER
        );

        if ($matches === []) {
            return;
        }

        $this->kirimJawaban($query->replyTo, new SearchAnswer($query->queryId, $matches, $this->selfEndpoint()));
    }

    private function kirimJawaban(string $to, SearchAnswer $answer): void
    {
        try {
            $this->p2p->mailboxSend(
                $to,
                SearchTopic::APP,
                SearchTopic::MSG_ANSWER,
                SearchTopic::answerMessageId($answer->queryId, $answer->answeredBy),
                SearchWireCodec::encodeAnswer($answer),
            );
        } catch (Throwable $e) {
            Log::warning('SearchService: jawaban gagal terkirim', ['to' => $to, 'error' => $e->getMessage()]);
        }
    }

    /**
     * @return string[] peer yang benar-benar dikirimi
     */
    private function fanOut(SearchQuery $query, ?string $exclude): array
    {
        $terkirim = [];

        foreach ($this->targets($exclude) as $peer) {
            try {
                $this->p2p->mailboxSend(
                    $peer,
                    SearchTopic::APP,
                    SearchTopic::MSG_QUERY,
                    SearchTopic::queryMessageId($query->queryId),
                    SearchWireCodec::encodeQuery($query),
                );
                $terkirim[] = $peer;
            } catch (Throwable $e) {
                // Satu peer tak terjangkau bukan alasan membatalkan pencarian.
                Log::warning('SearchService: query gagal terkirim ke peer', ['peer' => $peer, 'error' => $e->getMessage()]);
            }
        }

        return $terkirim;
    }

    /**
     * Sasaran query = kontak DIKENAL, diurutkan **online dulu, lalu tepercaya**, dan
     * dipotong di MAX_FANOUT.
     *
     * Kontak dikenal wajib karena mailbox kernel butuh `enc_pubkey` peer — tanpa itu
     * pengiriman pasti gagal. Sebaliknya `online_peers` dipakai sebagai PRIORITAS,
     * bukan syarat: nilainya berasal dari keanggotaan topic gossip, jadi node yang
     * kontaknya terjangkau tapi tak berbagi topic apa pun akan terbaca "kosong".
     * Uji jalur nyata M2 kena persis itu — kalau online jadi syarat, pencarian
     * berubah jadi no-op senyap di node yang belum berlangganan feed siapa pun.
     *
     * Peer yang ternyata mati tak merugikan: jawabannya sekadar tak datang, dan
     * jawaban yang telat lewat relay mailbox tetap ditolak gerbang jendela query.
     *
     * @return string[]
     */
    private function targets(?string $exclude): array
    {
        try {
            $contacts = $this->p2p->listContacts();
        } catch (Throwable $e) {
            Log::warning('SearchService: daftar kontak tak terbaca', ['error' => $e->getMessage()]);

            return [];
        }

        try {
            $online = $this->p2p->onlinePeers();
        } catch (Throwable) {
            $online = [];
        }

        $self = $this->selfEndpoint();
        $kandidat = array_values(array_filter(
            $contacts,
            fn (array $c) => ($c['endpoint_id'] ?? '') !== ''
                && ($c['endpoint_id'] ?? '') !== $exclude
                && ($c['endpoint_id'] ?? '') !== $self
        ));

        usort($kandidat, function (array $a, array $b) use ($online) {
            $onlineA = (int) in_array($a['endpoint_id'], $online, true);
            $onlineB = (int) in_array($b['endpoint_id'], $online, true);

            return [$onlineB, (int) ($b['trusted'] ?? false)] <=> [$onlineA, (int) ($a['trusted'] ?? false)];
        });

        return array_slice(array_map(fn (array $c) => (string) $c['endpoint_id'], $kandidat), 0, SearchLimits::MAX_FANOUT);
    }

    private function inboundQuotaHabis(string $from, int $now): bool
    {
        return SearchQueryRecord::query()
            ->where('origin', $from)
            ->where('received_at', '>=', $now - SearchLimits::INBOUND_WINDOW_SECS)
            ->count() >= SearchLimits::INBOUND_QUERIES_PER_SENDER;
    }

    private function selfEndpoint(): string
    {
        try {
            return $this->p2p->endpointId();
        } catch (Throwable) {
            return '';
        }
    }
}
