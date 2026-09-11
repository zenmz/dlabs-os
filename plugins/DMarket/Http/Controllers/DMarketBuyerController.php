<?php

namespace App\Plugins\DMarket\Http\Controllers;

use App\Commerce\Order\BuyerReplyAddress;
use App\Commerce\Order\Models\OrderRecord;
use App\Commerce\Order\OrderService;
use App\Http\Controllers\Controller;
use App\Licensing\Catalog\MarketStore;
use App\Licensing\Runtime\GateReadiness;
use App\Licensing\Runtime\LicenseFreshness;
use App\Licensing\Runtime\Trial\TrialRecord;
use App\Licensing\Runtime\Trial\TrialService;
use App\Licensing\Store\Models\EntitlementCacheRecord;
use App\Plugins\DMarket\Http\Controllers\Concerns\UnlocksRoleKey;
use App\Services\P2pService;
use DLabs\DMarketLicensingKit\KeyVault\KeyEnvelope;
use DLabs\DMarketLicensingKit\KeyVault\UnlockedKey;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Http;
use Throwable;

/**
 * HTTP glue Buyer → service existing (`MarketStore`/`OrderService`,
 * 32-market-catalog-and-discovery.md + 35-order-protocol.md). Tak ada
 * logic order/lisensi baru di sini — cuma resolve identitas P2P device
 * lokal + unlock key buyer via passphrase (`HotKeyVault`, pola persis
 * `DMarketOpsController`), lalu panggil service.
 *
 * Storefront menampilkan **semua** produk yang katalognya lolos verifikasi,
 * termasuk `plugin:{slug}`/`widget:{slug}` premium — bukan cuma aktivasi OS
 * `dlabsos-core`. Produk tanpa rantai cert sah tetap tak muncul — `MarketStore`
 * cuma mengembalikan yang `valid`, jadi cakupan katalog yang luas bukan berarti
 * gerbang verifikasi longgar.
 */
class DMarketBuyerController extends Controller
{
    use UnlocksRoleKey;

    /** Aktivasi OS — bukan lagi batas scope, cuma produk yang punya layar sendiri. */
    private const string CORE_PRODUCT_ID = 'dlabsos-core';

    public function __construct(
        private readonly MarketStore $market,
        private readonly OrderService $orders,
        private readonly P2pService $p2p,
        private readonly TrialService $trials,
        private readonly GateReadiness $gate,
        private readonly LicenseFreshness $freshness,
    ) {}

    /** Katalog storefront — semua produk terverifikasi. Offer/produk quarantined TIDAK ikut (MarketStore cuma balikin yang valid). */
    public function catalog(): JsonResponse
    {
        $now = time();
        $products = $this->market->verifiedProducts();
        $summary = $this->market->statusSummary();

        $entries = array_map(fn ($product) => [
            'product' => $product->toArray(),
            'offers' => array_map(
                fn ($offer) => [...$offer->toArray(), 'offer_hash' => $offer->offerHash()],
                $this->market->offersForProduct($product->productId, $now),
            ),
        ], $products);

        // `product`/`offers` tunggal dipertahankan supaya layar aktivasi OS yang
        // sudah ada tak perlu ikut berubah bentuk saat katalog jadi jamak.
        $core = array_values(array_filter($entries, fn (array $e) => $e['product']['product_id'] === self::CORE_PRODUCT_ID));

        return response()->json([
            'products' => $entries,
            'product' => $core[0]['product'] ?? null,
            'product_verified' => $core !== [],
            'offers' => $core[0]['offers'] ?? [],
            // Ada objek belum lolos verifikasi (cert/binding belum catch-up) — dipakai UI utk badge "belum terverifikasi"/hint reprocess.
            'catalog_settling' => $summary['products_quarantined'] > 0 || $summary['offers_quarantined'] > 0,
        ]);
    }

    public function orders(): JsonResponse
    {
        return response()->json([
            'orders' => OrderRecord::query()->where('role', 'buyer')->latest()->get(),
        ]);
    }

    /**
     * License Center — SELURUH entitlement, bukan cuma yang aktif.
     *
     * Menyaring ke `state = active` akan membuat lisensi yang kedaluwarsa/
     * dicabut/dikarantina lenyap begitu saja dari layar. Justru itulah keadaan
     * yang paling perlu dilihat orang: hilangnya baris tak menjelaskan apa-apa,
     * sedangkan barisnya beserta `reason_code` menjelaskan kenapa sesuatu
     * berhenti bisa dibuka.
     *
     * Ikut dikirim: masa coba yang sedang berjalan (tak punya baris entitlement
     * sama sekali) dan kesegaran forest, supaya keduanya juga punya tempat di UI.
     */
    public function licenses(): JsonResponse
    {
        $records = EntitlementCacheRecord::query()->orderBy('product_id')->get();

        $trials = TrialRecord::query()->orderBy('product_id')->get()
            ->map(fn (TrialRecord $t) => [
                'product_id' => $t->product_id,
                ...$this->trials->evaluate($t->product_id)->toArray(),
            ])
            ->all();

        return response()->json([
            'licenses' => $records,
            'trials' => $trials,
            'freshness' => $this->freshness->summary(),
            // Mode observasi gerbang core: keadaan hari ini + rangkaian hari
            // sehat + dampak kalau diarmir. Gerbangnya sendiri masih mati.
            'gate_readiness' => $this->gate->summary(),
        ]);
    }

    public function storeOrder(Request $request): JsonResponse
    {
        $data = $request->validate([
            'offer_id' => 'required|string',
            'requested_term_days' => 'nullable|integer|min:1',
            'buyer_note' => 'nullable|string|max:1000',
            'passphrase' => 'required|string|min:14',
        ]);

        $key = $this->unlockBuyerKey($data['passphrase']);
        if ($key === null) {
            return response()->json(['message' => 'Key buyer belum siap atau passphrase salah.'], 422);
        }

        $replyAddress = $this->resolveBuyerReplyAddress();
        if ($replyAddress === null) {
            return response()->json(['message' => 'Identitas P2P device ini belum siap (daemon belum assert enc_pubkey) — coba lagi sesaat.'], 409);
        }

        try {
            $record = $this->orders->submit(
                offerId: $data['offer_id'],
                requestedTermDays: $data['requested_term_days'] ?? null,
                buyerReplyAddress: $replyAddress,
                buyerNote: $data['buyer_note'] ?? null,
                buyerKey: $key,
                now: time(),
            );
        } catch (Throwable $e) {
            return response()->json(['message' => $e->getMessage()], 422);
        }

        return response()->json($record, 201);
    }

    public function reportPayment(Request $request, string $orderId): JsonResponse
    {
        $data = $request->validate([
            'transfer_reference' => 'required|string|max:255',
            'transfer_time_claimed' => 'nullable|integer',
            'amount_claimed' => 'required|integer|min:1',
            'proof_blob_id' => 'nullable|string',
            'passphrase' => 'required|string|min:14',
        ]);

        $key = $this->unlockBuyerKey($data['passphrase']);
        if ($key === null) {
            return response()->json(['message' => 'Key buyer belum siap atau passphrase salah.'], 422);
        }

        $now = time();

        try {
            $record = $this->orders->reportPayment(
                orderId: $orderId,
                transferReference: $data['transfer_reference'],
                transferTimeClaimed: $data['transfer_time_claimed'] ?? $now,
                amountClaimed: $data['amount_claimed'],
                proofBlobId: $data['proof_blob_id'] ?? null,
                buyerKey: $key,
                now: $now,
            );
        } catch (Throwable $e) {
            return response()->json(['message' => $e->getMessage()], 422);
        }

        return response()->json($record);
    }

    /** Cancel = transisi lokal, tanpa signature buyer baru (lihat OrderService::cancel) — tak butuh passphrase. */
    public function cancel(Request $request, string $orderId): JsonResponse
    {
        $data = $request->validate(['reason_code' => 'nullable|string|max:255']);

        try {
            $record = $this->orders->cancel($orderId, $data['reason_code'] ?? 'cancelled-by-buyer', time());
        } catch (Throwable $e) {
            return response()->json(['message' => $e->getMessage()], 422);
        }

        return response()->json($record);
    }

    private function unlockBuyerKey(string $passphrase): ?UnlockedKey
    {
        return $this->unlockRoleKey(KeyEnvelope::ROLE_BUYER, $passphrase);
    }

    /**
     * Identitas P2P device buyer ini sendiri: `endpoint_id` via `GET {daemon}/identity`,
     * `encryption_pubkey` (X25519 mailbox) via entri diri di `/crdt/contacts` (daemon
     * meng-assert enc_pubkey diri ke store CRDT yang sama saat boot — lihat
     * daemons/p2p/src/boot.rs). Sama pola manual yang dipakai `order:submit` CLI,
     * cuma di sini di-resolve server-side, bukan diketik operator.
     */
    private function resolveBuyerReplyAddress(): ?BuyerReplyAddress
    {
        try {
            $endpointId = (string) (Http::acceptJson()->get($this->p2p->daemonBase().'/identity')->throw()->json('endpoint_id') ?? '');
        } catch (Throwable) {
            return null;
        }
        if ($endpointId === '') {
            return null;
        }

        $self = collect($this->p2p->listContacts())->firstWhere('endpoint_id', $endpointId);
        $encPubkey = $self['enc_pubkey'] ?? null;
        if ($encPubkey === null) {
            return null;
        }

        return new BuyerReplyAddress($endpointId, $encPubkey, time() + 7 * 86400);
    }
}
