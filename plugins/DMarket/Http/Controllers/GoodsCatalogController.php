<?php

namespace App\Plugins\DMarket\Http\Controllers;

use App\Http\Controllers\Controller;
use App\Marketplace\Listing\Listing;
use App\Marketplace\Listing\ListingPublishService;
use App\Marketplace\Reputation\ReputationScorer;
use App\Marketplace\Search\RankedResult;
use App\Marketplace\Search\SearchLimits;
use App\Marketplace\Search\SearchRanker;
use App\Marketplace\Search\SearchService;
use App\Marketplace\Store\ListingStore;
use App\Marketplace\Store\MerchantSubscriptions;
use App\Marketplace\Store\Models\SearchQueryRecord;
use App\Marketplace\Store\SearchResultStore;
use App\Plugins\DMarket\Http\Controllers\Concerns\UnlocksRoleKey;
use App\Services\P2pService;
use DLabs\DMarketLicensingKit\KeyVault\KeyEnvelope;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Support\Str;
use Throwable;

/**
 * Bagian **Barang** DMarket — katalog, lapak sendiri, langganan penjual, dan
 * pencarian fan-out (M1 & M2).
 *
 * Sama seperti sisi lisensi: controller ini cuma glue HTTP — nol logic domain.
 * Yang ditambahkan cuma dua hal yang memang urusan tampilan: menempelkan **skor
 * reputasi penjual** ke tiap listing (supaya UI tak perlu N request), dan
 * mengembalikan peringatan wajib pencarian sebagai data, bukan menyerahkannya ke
 * ingatan penulis komponen.
 */
class GoodsCatalogController extends Controller
{
    use UnlocksRoleKey;

    public function __construct(
        private readonly ListingStore $listings,
        private readonly MerchantSubscriptions $subscriptions,
        private readonly SearchService $search,
        private readonly SearchResultStore $results,
        private readonly SearchRanker $ranker,
        private readonly ReputationScorer $reputation,
        private readonly P2pService $p2p,
    ) {}

    /** Listing aktif yang tersimpan — yaitu milik penjual yang diikuti (termasuk diri sendiri). */
    public function listings(Request $request): JsonResponse
    {
        $seller = $request->query('seller');
        $listings = $seller ? $this->listings->bySeller((string) $seller) : $this->listings->active();

        return response()->json([
            'self_endpoint_id' => $this->selfEndpoint(),
            'listings' => array_map(fn (Listing $l) => $this->presentListing($l), $listings),
            'following' => $this->subscriptions->following(),
        ]);
    }

    public function publish(Request $request, ListingPublishService $publisher): JsonResponse
    {
        $data = $request->validate([
            'title' => 'required|string|max:150',
            'description' => 'nullable|string|max:4000',
            'category' => 'required|string|max:64',
            'currency' => 'required|string|max:8',
            'amount_minor' => 'required|integer|min:0',
            'shipping_regions' => 'array|max:32',
            'shipping_regions.*' => 'string|max:64',
            'shipping_note' => 'nullable|string|max:500',
            'stock_hint' => 'required|in:available,limited,out',
            'listing_id' => 'nullable|string|max:120',
            'passphrase' => 'required|string|min:14',
        ]);

        $key = $this->unlockRoleKey(KeyEnvelope::ROLE_MERCHANT, $data['passphrase']);
        if ($key === null) {
            return response()->json(['message' => 'Key merchant belum siap atau passphrase salah.'], 422);
        }

        try {
            $listing = $publisher->publish(
                listingId: $data['listing_id'] ?? (string) Str::uuid(),
                title: $data['title'],
                description: $data['description'] ?? '',
                category: $data['category'],
                currency: $data['currency'],
                amountMinor: $data['amount_minor'],
                shippingRegions: array_values($data['shipping_regions'] ?? []),
                shippingNote: $data['shipping_note'] ?? null,
                media: [],
                stockHint: $data['stock_hint'],
                merchantKey: $key,
                now: time(),
            );
        } catch (Throwable $e) {
            return response()->json(['message' => $e->getMessage()], 422);
        }

        return response()->json($this->presentListing($listing), 201);
    }

    public function retire(Request $request, string $listingId, ListingPublishService $publisher): JsonResponse
    {
        $data = $request->validate(['passphrase' => 'required|string|min:14']);

        $key = $this->unlockRoleKey(KeyEnvelope::ROLE_MERCHANT, $data['passphrase']);
        if ($key === null) {
            return response()->json(['message' => 'Key merchant belum siap atau passphrase salah.'], 422);
        }

        try {
            $listing = $publisher->retire($listingId, $key, time());
        } catch (Throwable $e) {
            return response()->json(['message' => $e->getMessage()], 422);
        }

        return response()->json($this->presentListing($listing));
    }

    public function follow(Request $request): JsonResponse
    {
        $data = $request->validate([
            'endpoint_id' => 'required|string|max:120',
            'note' => 'nullable|string|max:255',
        ]);

        $now = time();

        try {
            $this->subscriptions->follow($data['endpoint_id'], $data['note'] ?? null, $now);
            // Barang yang tadi muncul di hasil pencarian sudah sah & ada di tangan —
            // tak perlu menunggu penjualnya menerbitkan versi baru.
            $promoted = $this->search->promoteResultsFor($data['endpoint_id'], $now);
        } catch (Throwable $e) {
            return response()->json(['message' => $e->getMessage()], 422);
        }

        return response()->json(['following' => $this->subscriptions->following(), 'promoted' => $promoted]);
    }

    public function unfollow(Request $request, string $endpointId): JsonResponse
    {
        $this->subscriptions->unfollow($endpointId);

        if ($request->boolean('forget')) {
            $this->listings->forgetSeller($endpointId);
        }

        return response()->json(['following' => $this->subscriptions->following()]);
    }

    /**
     * Mulai pencarian fan-out. Jawaban datang ASINKRON lewat `p2p:listen`, jadi
     * respons ini cuma memberi `query_id` — UI menariknya lewat `searchResults()`.
     */
    public function search(Request $request): JsonResponse
    {
        $data = $request->validate([
            'terms' => 'required|string|max:'.SearchLimits::MAX_TERMS_LEN,
            'category' => 'nullable|string|max:64',
        ]);

        try {
            $dispatch = $this->search->search($data['terms'], $data['category'] ?? null, time());
        } catch (Throwable $e) {
            return response()->json(['message' => $e->getMessage()], 422);
        }

        return response()->json([
            'query_id' => $dispatch->queryId,
            'peers' => count($dispatch->peers),
            'notice' => $this->searchNotice(),
        ], 202);
    }

    public function searchResults(string $queryId): JsonResponse
    {
        $record = SearchQueryRecord::query()->find($queryId);
        $ranked = $this->ranker->rank($this->results->forQuery($queryId), (string) ($record->terms ?? ''));

        return response()->json([
            'query_id' => $queryId,
            'terms' => $record->terms ?? null,
            'following' => $this->subscriptions->following(),
            'results' => array_map(fn (RankedResult $r) => [
                ...$this->presentListing($r->listing),
                'score' => $r->score,
                'reason' => $r->reason,
                'answered_by' => $r->row->answered_by,
                'hop' => $r->row->hop,
            ], $ranked),
            'notice' => $this->searchNotice(),
        ]);
    }

    /**
     * Peringatan yang WAJIB ikut hasil pencarian
     * (32-market-catalog-and-discovery.md §"Search fan-out"). Dikirim dari server
     * supaya ia tak bergantung pada ingatan penulis komponen.
     */
    private function searchNotice(): array
    {
        return [
            'incomplete' => 'Hasil pencarian P2P TIDAK PERNAH LENGKAP — hanya peer yang tersambung dan mau menjawab yang terwakili.',
            'privacy' => 'Kata kunci pencarianmu terbaca oleh tiap peer yang dilewatinya. Pencarian ini tidak privat.',
        ];
    }

    /**
     * Bentuk listing untuk UI. `self_signed` selalu true dan ikut dikirim eksplisit:
     * UI DILARANG memberi penanda yang bisa dikira badge terverifikasi
     * (52-marketplace/00-listing-and-seller.md §5), jadi flag-nya dibuat sulit
     * dilupakan.
     */
    private function presentListing(Listing $listing): array
    {
        $reputation = $this->reputation->scoreFor($listing->sellerEndpointId, time());

        return [
            ...$listing->toArray(),
            'content_hash' => $listing->contentHash(),
            'self_signed' => true,
            'is_mine' => $listing->sellerEndpointId === $this->selfEndpoint(),
            'following_seller' => $this->subscriptions->isFollowing($listing->sellerEndpointId),
            'seller_reputation' => [
                'score' => $reputation->score,
                'full' => $reputation->full,
                'claims' => $reputation->claims,
                'unanswered' => $reputation->unanswered,
                'caveat' => $reputation->caveat(),
            ],
        ];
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
