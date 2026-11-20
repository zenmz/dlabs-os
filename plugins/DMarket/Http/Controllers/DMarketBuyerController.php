<?php

namespace App\Plugins\DMarket\Http\Controllers;

use App\Commerce\Order\BuyerReplyAddress;
use App\Commerce\Order\Models\OrderRecord;
use App\Http\Controllers\Controller;
use App\KeyVault\KeyEnvelope;
use App\KeyVault\UnlockedKey;
use App\KeyVault\UnlocksRoleKey;
use App\Licensing\Runtime\GateReadiness;
use App\Licensing\Runtime\LicenseFreshness;
use App\Licensing\Runtime\Trial\TrialRecord;
use App\Licensing\Runtime\Trial\TrialService;
use App\Licensing\Store\Models\EntitlementCacheRecord;
use App\Plugins\DMarket\Catalog\MarketStore;
use App\Plugins\DMarket\Order\OrderService;
use App\Services\P2pService;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Http;
use Throwable;

/** Buyer HTTP glue over `MarketStore`/`OrderService`; shows every verified product, not just OS activation. */
class DMarketBuyerController extends Controller
{
    use UnlocksRoleKey;

    /** OS activation is no longer a scope limit, only a product with its own screen. */
    private const string CORE_PRODUCT_ID = 'dlabsos-core';

    public function __construct(
        private readonly MarketStore $market,
        private readonly OrderService $orders,
        private readonly P2pService $p2p,
        private readonly TrialService $trials,
        private readonly GateReadiness $gate,
        private readonly LicenseFreshness $freshness,
    ) {}

    /** Storefront catalog: verified products only (MarketStore returns only `valid`, so quarantined ones are absent). */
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

        // single `product`/`offers` kept so the existing OS activation screen keeps its shape
        $core = array_values(array_filter($entries, fn (array $e) => $e['product']['product_id'] === self::CORE_PRODUCT_ID));

        return response()->json([
            'products' => $entries,
            'product' => $core[0]['product'] ?? null,
            'product_verified' => $core !== [],
            'offers' => $core[0]['offers'] ?? [],
            // unverified objects exist (cert/binding not caught up yet); the UI uses this for the badge/reprocess hint
            'catalog_settling' => $summary['products_quarantined'] > 0 || $summary['offers_quarantined'] > 0,
        ]);
    }

    public function orders(): JsonResponse
    {
        return response()->json([
            'orders' => OrderRecord::query()->where('role', 'buyer')->latest()->get(),
        ]);
    }

    /** License Center: ALL entitlements, since hiding expired/revoked ones would hide why something stopped unlocking. */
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
            // core gate observation mode: today's state, healthy streak, impact if armed; the gate itself is still off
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
            return response()->json(['message' => 'Buyer key is not ready or the passphrase is wrong.'], 422);
        }

        $replyAddress = $this->resolveBuyerReplyAddress();
        if ($replyAddress === null) {
            return response()->json(['message' => 'This device\'s P2P identity is not ready (the daemon has not asserted enc_pubkey yet) — try again shortly.'], 409);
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
            return response()->json(['message' => 'Buyer key is not ready or the passphrase is wrong.'], 422);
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

    /** Cancel is a local transition with no new buyer signature (see OrderService::cancel), so no passphrase. */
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

    /** This device's own P2P identity: `endpoint_id` from the daemon `/identity`, `encryption_pubkey` from its own `/crdt/contacts` entry. */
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
