<?php

namespace App\Plugins\DMarket\Http\Controllers;

use App\Commerce\Order\BuyerReplyAddress;
use App\Commerce\Order\Models\OrderRecord;
use App\Commerce\Order\OrderRecords;
use App\Commerce\Order\OrderService;
use App\Commerce\Order\OrderStatus;
use App\Commerce\Order\OrderVertical;
use App\Http\Controllers\Controller;
use App\Marketplace\Order\ContactStore;
use App\Marketplace\Order\DisputeNote;
use App\Marketplace\Order\MarketplaceOrderService;
use App\Marketplace\Order\ShippingContact;
use App\Plugins\DMarket\Http\Controllers\Concerns\UnlocksRoleKey;
use App\Services\P2pService;
use DLabs\DMarketLicensingKit\KeyVault\KeyEnvelope;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Throwable;

/**
 * Bagian **Barang** DMarket — pemenuhan pesanan (M3).
 *
 * Aturan PII dokumen ditegakkan di lapisan ini, bukan diserahkan ke komponen:
 * **isi alamat tak pernah ikut daftar**, dan di detail pun hanya keluar kalau
 * diminta eksplisit (`reveal_contact=1`). Yang selalu boleh tampil cuma
 * komitmennya (`contact_hash`) — cukup untuk membuktikan sengketa, tak cukup untuk
 * menyebarkan alamat siapa pun.
 */
class GoodsOrderController extends Controller
{
    use UnlocksRoleKey;

    public function __construct(
        private readonly MarketplaceOrderService $orders,
        private readonly OrderService $sharedOrders,
        private readonly ContactStore $contacts,
        private readonly P2pService $p2p,
    ) {}

    public function index(): JsonResponse
    {
        $rows = OrderRecord::query()
            ->where('vertical', OrderVertical::Marketplace->value)
            ->latest()
            ->get();

        return response()->json([
            'orders' => $rows->map(fn (OrderRecord $r) => $this->present($r, revealContact: false))->all(),
            'notices' => $this->notices(),
        ]);
    }

    public function show(Request $request, string $orderId): JsonResponse
    {
        $record = OrderRecord::query()
            ->where('order_id', $orderId)
            ->where('vertical', OrderVertical::Marketplace->value)
            ->first();

        if ($record === null) {
            return response()->json(['message' => 'Pesanan tak ditemukan.'], 404);
        }

        return response()->json([
            'order' => $this->present($record, revealContact: $request->boolean('reveal_contact')),
            'notices' => $this->notices(),
        ]);
    }

    // --- pembeli ------------------------------------------------------------

    public function submit(Request $request): JsonResponse
    {
        $data = $request->validate([
            'listing_id' => 'required|string|max:120',
            'quantity' => 'required|integer|min:1|max:999',
            'shipping_region' => 'required|string|max:64',
            'buyer_note' => 'nullable|string|max:1000',
            'passphrase' => 'required|string|min:14',
        ]);

        $key = $this->unlockRoleKey(KeyEnvelope::ROLE_BUYER, $data['passphrase']);
        if ($key === null) {
            return response()->json(['message' => 'Key buyer belum siap atau passphrase salah.'], 422);
        }

        $reply = $this->replyAddress();
        if ($reply === null) {
            return response()->json(['message' => 'Identitas P2P device ini belum siap — coba lagi sesaat.'], 409);
        }

        try {
            $record = $this->orders->submitFromListing(
                listingId: $data['listing_id'],
                quantity: $data['quantity'],
                shippingRegion: $data['shipping_region'],
                buyerReplyAddress: $reply,
                buyerNote: $data['buyer_note'] ?? null,
                buyerKey: $key,
                now: time(),
            );
        } catch (Throwable $e) {
            return response()->json(['message' => $e->getMessage()], 422);
        }

        return response()->json($this->present($record, revealContact: false), 201);
    }

    /**
     * Kirim alamat — langkah tersendiri, dan itu disengaja: pengungkapan data
     * pribadi tak boleh dipicu aksi penjual (52-marketplace/10-...md §3).
     */
    public function contact(Request $request, string $orderId): JsonResponse
    {
        $data = $request->validate([
            'recipient_name' => 'required|string|max:120',
            'phone' => 'required|string|max:40',
            'address_lines' => 'required|array|min:1|max:6',
            'address_lines.*' => 'string|max:200',
            'postal_code' => 'nullable|string|max:16',
            'notes' => 'nullable|string|max:300',
        ]);

        $contact = new ShippingContact(
            recipientName: $data['recipient_name'],
            phone: $data['phone'],
            addressLines: array_values($data['address_lines']),
            postalCode: $data['postal_code'] ?? null,
            notes: $data['notes'] ?? null,
        );

        try {
            $record = $this->orders->sendContact($orderId, $contact, time());
        } catch (Throwable $e) {
            return response()->json(['message' => $e->getMessage()], 422);
        }

        return response()->json([
            'order' => $this->present($record, revealContact: false),
            'contact_hash' => $contact->contactHash(),
        ]);
    }

    public function reportPayment(Request $request, string $orderId): JsonResponse
    {
        $data = $request->validate([
            'transfer_reference' => 'required|string|max:255',
            'amount_claimed' => 'required|integer|min:1',
            'passphrase' => 'required|string|min:14',
        ]);

        $key = $this->unlockRoleKey(KeyEnvelope::ROLE_BUYER, $data['passphrase']);
        if ($key === null) {
            return response()->json(['message' => 'Key buyer belum siap atau passphrase salah.'], 422);
        }

        $now = time();

        try {
            $record = $this->sharedOrders->reportPayment($orderId, $data['transfer_reference'], $now, $data['amount_claimed'], null, $key, $now);
        } catch (Throwable $e) {
            return response()->json(['message' => $e->getMessage()], 422);
        }

        return response()->json($this->present($record, revealContact: false));
    }

    public function received(Request $request, string $orderId): JsonResponse
    {
        $data = $request->validate([
            'note' => 'nullable|string|max:500',
            'passphrase' => 'required|string|min:14',
        ]);

        $key = $this->unlockRoleKey(KeyEnvelope::ROLE_BUYER, $data['passphrase']);
        if ($key === null) {
            return response()->json(['message' => 'Key buyer belum siap atau passphrase salah.'], 422);
        }

        try {
            $record = $this->orders->confirmReceived($orderId, $data['note'] ?? null, $key, time());
        } catch (Throwable $e) {
            return response()->json(['message' => $e->getMessage()], 422);
        }

        return response()->json($this->present($record, revealContact: false));
    }

    // --- penjual ------------------------------------------------------------

    public function accept(Request $request, string $orderId): JsonResponse
    {
        $data = $request->validate([
            'item_minor' => 'required|integer|min:0',
            'shipping_minor' => 'required|integer|min:0',
            'currency' => 'required|string|max:8',
            'payment_deadline_days' => 'required|integer|min:1|max:30',
            'payment_instructions' => 'nullable|string|max:1000',
            'passphrase' => 'required|string|min:14',
        ]);

        $key = $this->unlockRoleKey(KeyEnvelope::ROLE_MERCHANT, $data['passphrase']);
        if ($key === null) {
            return response()->json(['message' => 'Key merchant belum siap atau passphrase salah.'], 422);
        }

        $now = time();

        try {
            $record = $this->orders->accept(
                orderId: $orderId,
                itemMinor: $data['item_minor'],
                shippingMinor: $data['shipping_minor'],
                currency: $data['currency'],
                paymentDeadline: $now + $data['payment_deadline_days'] * 86400,
                paymentInstructions: $data['payment_instructions'] ?? '',
                sellerKey: $key,
                now: $now,
            );
        } catch (Throwable $e) {
            return response()->json(['message' => $e->getMessage()], 422);
        }

        return response()->json($this->present($record, revealContact: false));
    }

    public function ship(Request $request, string $orderId): JsonResponse
    {
        $data = $request->validate([
            'carrier' => 'nullable|string|max:80',
            'tracking_ref' => 'nullable|string|max:120',
            'eta_days' => 'nullable|integer|min:1|max:120',
            'passphrase' => 'required|string|min:14',
        ]);

        $key = $this->unlockRoleKey(KeyEnvelope::ROLE_MERCHANT, $data['passphrase']);
        if ($key === null) {
            return response()->json(['message' => 'Key merchant belum siap atau passphrase salah.'], 422);
        }

        $now = time();

        try {
            $record = $this->orders->ship(
                orderId: $orderId,
                carrier: $data['carrier'] ?? null,
                trackingRef: $data['tracking_ref'] ?? null,
                etaAt: isset($data['eta_days']) ? $now + $data['eta_days'] * 86400 : null,
                sellerKey: $key,
                now: $now,
            );
        } catch (Throwable $e) {
            return response()->json(['message' => $e->getMessage()], 422);
        }

        return response()->json($this->present($record, revealContact: false));
    }

    // --- sengketa -----------------------------------------------------------

    public function dispute(Request $request, string $orderId): JsonResponse
    {
        $data = $request->validate([
            'as' => 'required|in:buyer,seller',
            'reason_code' => 'required|in:'.implode(',', DisputeNote::KNOWN_REASONS),
            'note' => 'nullable|string|max:1000',
            'respond' => 'boolean',
            'passphrase' => 'required|string|min:14',
        ]);

        $role = $data['as'];
        $key = $this->unlockRoleKey($role === 'seller' ? KeyEnvelope::ROLE_MERCHANT : KeyEnvelope::ROLE_BUYER, $data['passphrase']);
        if ($key === null) {
            return response()->json(['message' => 'Key belum siap atau passphrase salah.'], 422);
        }

        $now = time();

        try {
            $record = ($data['respond'] ?? false)
                ? $this->orders->respondToDispute($orderId, $role, $data['reason_code'], $data['note'] ?? null, $key, $now)
                : $this->orders->openDispute($orderId, $role, $data['reason_code'], $data['note'] ?? null, $key, $now);
        } catch (Throwable $e) {
            return response()->json(['message' => $e->getMessage()], 422);
        }

        return response()->json($this->present($record, revealContact: false));
    }

    // --- internal -----------------------------------------------------------

    /**
     * @param  bool  $revealContact  isi alamat hanya ikut kalau diminta EKSPLISIT —
     *                               alamat tak boleh muncul cuma karena seseorang
     *                               membuka layar
     */
    private function present(OrderRecord $record, bool $revealContact): array
    {
        $contact = $this->contacts->find($record->order_id, (string) $record->role);

        return [
            'order_id' => $record->order_id,
            'role' => $record->role,
            'status' => $record->status,
            'counterparty_endpoint_id' => $record->counterparty_endpoint_id,
            'request' => $record->request_json,
            'accepted' => $record->accepted_json,
            'payment_reported' => $record->payment_reported_json,
            'fulfillment' => $record->fulfillment_json,
            'receipt_issued_at' => $record->receipt_issued_at,
            'contact' => [
                'present' => $contact !== null,
                'hash' => $contact?->contact_hash,
                'purge_after' => $contact?->purge_after,
                // Isi alamat: hanya kalau diminta, dan hanya milik peran baris ini.
                'details' => $revealContact && $contact !== null ? $contact->toContact()->toArray() : null,
            ],
            'allowed' => $this->allowedActions($record),
        ];
    }

    /** Aksi yang benar-benar legal dari state machine — UI tak perlu menebaknya sendiri. */
    private function allowedActions(OrderRecord $record): array
    {
        $machine = OrderRecords::stateMachineFor($record);
        $status = OrderStatus::from($record->status);
        $isBuyer = $record->role === 'buyer';

        return [
            'contact' => $isBuyer && in_array($record->status, ['accepted', 'payment_reported'], true),
            'report_payment' => $isBuyer && $machine->allows($status, OrderStatus::PaymentReported),
            'received' => $isBuyer && $machine->allows($status, OrderStatus::Received),
            'accept' => ! $isBuyer && $machine->allows($status, OrderStatus::Accepted),
            'ship' => ! $isBuyer && $machine->allows($status, OrderStatus::Shipped),
            'dispute' => $machine->allows($status, OrderStatus::Disputed),
            'respond_dispute' => $record->status === 'disputed',
            'issue_receipt' => in_array($record->status, ['received', 'disputed'], true) && $record->receipt_issued_at === null,
        ];
    }

    /**
     * Kalimat yang WAJIB tampil di layar pesanan
     * (52-marketplace/10-fulfillment-and-disputes.md §4 & §5). Dikirim server supaya
     * tak bergantung pada ingatan penulis komponen.
     */
    private function notices(): array
    {
        return [
            'payment_risk' => 'Pembayaran manual di luar sistem. Pihak yang membayar lebih dulu menanggung risiko penuh.',
            'dispute' => 'Sengketa DICATAT, bukan diputus — tak ada penahanan dana, pembatalan, atau pihak yang dimenangkan sistem.',
            'pii' => 'Alamat yang kamu kirim pindah ke komputer penjual dan tak bisa ditarik kembali. Salinan lokalmu dibuang 90 hari setelah pesanan berujung.',
        ];
    }

    private function replyAddress(): ?BuyerReplyAddress
    {
        try {
            $endpointId = $this->p2p->endpointId();
        } catch (Throwable) {
            return null;
        }

        if ($endpointId === '') {
            return null;
        }

        $self = collect($this->p2p->listContacts())->firstWhere('endpoint_id', $endpointId);
        if (($self['enc_pubkey'] ?? null) === null) {
            return null;
        }

        return new BuyerReplyAddress($endpointId, $self['enc_pubkey'], time() + 14 * 86400);
    }
}
