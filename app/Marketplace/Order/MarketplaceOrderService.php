<?php

namespace App\Marketplace\Order;

use App\Commerce\Order\BuyerReplyAddress;
use App\Commerce\Order\Models\OrderRecord;
use App\Commerce\Order\OrderMessenger;
use App\Commerce\Order\OrderRecords;
use App\Commerce\Order\OrderStatus;
use App\Commerce\Order\OrderVertical;
use App\Commerce\SigningKey;
use App\Licensing\Canonical;
use App\Licensing\DomainSeparation;
use App\Marketplace\Store\ListingStore;
use Illuminate\Support\Str;
use RuntimeException;

/**
 * Pemenuhan pesanan barang fisik (M3,
 * 52-marketplace/10-fulfillment-and-disputes.md).
 *
 * Melengkapi `App\Commerce\Order\OrderService` yang memegang bagian bersama
 * (`reportPayment`/`cancel`/`reject`/notice) — yang di sini hanyalah yang memang
 * berbeda: pesanan lahir dari `Listing` (bukan `VendorOffer` bercert), harga final
 * memisahkan ongkir, dan ujungnya bukti serah-terima, bukan entitlement.
 *
 * Tiga aturan yang ditegakkan kode, bukan sekadar tertulis:
 *
 * 1. **`received` hanya dari pembeli.** Penjual tak boleh menyatakan barangnya sudah
 *    diterima — itu akan membuat "selesai" jadi klaim sepihak pihak yang paling
 *    diuntungkan.
 * 2. **Kontak (alamat/telepon) baru boleh dikirim sesudah `Accepted`,** lewat aksi
 *    eksplisit pembeli. Sebelum itu penjual belum tentu mau, dan pembeli belum
 *    melihat harga+ongkir finalnya.
 * 3. **Tak ada satu pun field PII yang masuk objek bertanda tangan.** Yang menempel
 *    di `Shipment` cuma `contact_hash`.
 */
final class MarketplaceOrderService
{
    public function __construct(
        private readonly OrderMessenger $messenger,
        private readonly ListingStore $listings,
        private readonly ContactStore $contacts,
    ) {}

    // ---------------------------------------------------------------
    // Pembeli
    // ---------------------------------------------------------------

    /**
     * Pesan dari listing yang tersimpan & terverifikasi di node ini — sejajar dengan
     * `OrderService::submit()` yang me-resolve offer terverifikasi. Pembeli tak boleh
     * mengarang harga/penjual: keduanya diambil dari objek listing, dan hash-nya ikut
     * ditandatangani supaya jelas versi mana yang dipesan.
     */
    public function submitFromListing(
        string $listingId,
        int $quantity,
        string $shippingRegion,
        BuyerReplyAddress $buyerReplyAddress,
        ?string $buyerNote,
        SigningKey $buyerKey,
        int $now,
    ): OrderRecord {
        if ($quantity < 1) {
            throw new RuntimeException('quantity wajib >= 1.');
        }

        $listing = $this->listings->activeById($listingId);
        if ($listing === null) {
            throw new RuntimeException("Listing \"{$listingId}\" tak ada/aktif di node ini — ikuti penjualnya dulu (merchant:follow).");
        }

        $this->messenger->assertKnownContact($listing->sellerEndpointId);

        $request = new ListingOrderRequest(
            networkId: DomainSeparation::NETWORK_ID,
            orderId: (string) Str::uuid(),
            listingId: $listing->listingId,
            listingContentHash: $listing->contentHash(),
            sellerEndpointId: $listing->sellerEndpointId,
            buyerSignerPubkey: $buyerKey->publicKey(),
            quantity: $quantity,
            shippingRegion: $shippingRegion,
            buyerReplyAddress: $buyerReplyAddress,
            buyerNote: $buyerNote,
            createdAt: $now,
            nonce: bin2hex(random_bytes(16)),
        );
        $signed = $request->withSignature($buyerKey->sign($request->signingBytes()));

        $record = OrderRecord::query()->create([
            'order_id' => $signed->orderId,
            'role' => 'buyer',
            'vertical' => OrderVertical::Marketplace->value,
            'counterparty_endpoint_id' => $listing->sellerEndpointId,
            'status' => OrderStatus::Submitted->value,
            'request_json' => $signed->toArray(),
        ]);

        $this->messenger->send(
            $listing->sellerEndpointId, MarketplaceOrderTopic::MSG_ORDER_REQUEST, $signed->orderId, $signed->toArray()
        );

        return $record;
    }

    /**
     * Kirim alamat & kontak ke penjual. Sengaja LANGKAH TERSENDIRI, bukan otomatis
     * saat `Accepted` tiba: kalau otomatis, pengungkapan data pribadi jadi dipicu
     * aksi penjual, dan pembeli tak sempat mundur setelah melihat harga finalnya.
     */
    public function sendContact(string $orderId, ShippingContact $contact, int $now): OrderRecord
    {
        $record = OrderRecords::require($orderId, 'buyer');

        if ($record->status !== OrderStatus::Accepted->value && $record->status !== OrderStatus::PaymentReported->value) {
            throw new RuntimeException(
                'Kontak hanya boleh dikirim setelah penjual menerima pesanan (Accepted) — status sekarang: '.$record->status.'.'
            );
        }

        // Salinan sendiri disimpan supaya pembeli bisa membuktikan alamat mana yang
        // ia berikan kalau ada sengketa; retensinya ikut aturan yang sama.
        $this->contacts->put($orderId, 'buyer', $contact, $now);

        $this->messenger->send(
            OrderRecords::counterpartyOf($record), MarketplaceOrderTopic::MSG_CONTACT, $orderId,
            ['order_id' => $orderId, 'contact' => $contact->toArray()],
        );

        return $record->refresh();
    }

    public function confirmReceived(string $orderId, ?string $buyerNote, SigningKey $buyerKey, int $now): OrderRecord
    {
        // `require(..., 'buyer')` inilah penegakan "penjual tak boleh menyatakan
        // barangnya diterima" — bukan sekadar konvensi pemanggil.
        $record = OrderRecords::require($orderId, 'buyer');
        OrderRecords::stateMachineFor($record)->assertAllows(OrderStatus::from($record->status), OrderStatus::Received);

        $confirmation = new DeliveryConfirmation(DomainSeparation::NETWORK_ID, $orderId, $now, $buyerNote);
        $signed = $confirmation->withSignature($buyerKey->sign($confirmation->signingBytes()));

        $this->applyFulfillment($record, ['delivery' => $signed->toArray()], OrderStatus::Received, $now);
        $this->messenger->send(
            OrderRecords::counterpartyOf($record), MarketplaceOrderTopic::MSG_RECEIVED, $orderId, $signed->toArray()
        );

        return $record->refresh();
    }

    // ---------------------------------------------------------------
    // Penjual
    // ---------------------------------------------------------------

    public function accept(
        string $orderId,
        int $itemMinor,
        int $shippingMinor,
        string $currency,
        int $paymentDeadline,
        string $paymentInstructions,
        SigningKey $sellerKey,
        int $now,
    ): OrderRecord {
        $record = OrderRecords::require($orderId, 'seller');
        OrderRecords::stateMachineFor($record)->assertAllows(OrderStatus::from($record->status), OrderStatus::Accepted);

        $request = ListingOrderRequest::fromArray($record->request_json);

        $accepted = new ListingOrderAccepted(
            networkId: $request->networkId,
            orderId: $orderId,
            listingContentHash: $request->listingContentHash,
            itemMinor: $itemMinor,
            shippingMinor: $shippingMinor,
            currency: $currency,
            paymentDeadline: $paymentDeadline,
            paymentInstructions: $paymentInstructions,
        );
        $signed = $accepted->withSignature($sellerKey->sign($accepted->signingBytes()));

        $record->update(['status' => OrderStatus::Accepted->value, 'accepted_json' => $signed->toArray()]);
        $this->messenger->send(
            OrderRecords::counterpartyOf($record), MarketplaceOrderTopic::MSG_ORDER_ACCEPTED, $orderId, $signed->toArray()
        );

        return $record->refresh();
    }

    /**
     * Resi OPSIONAL — memaksanya akan mengecualikan antar-sendiri/COD, transaksi
     * lingkaran-kenal yang justru paling cocok untuk marketplace ini
     * (menjawab pertanyaan terbuka §6 dokumen pemenuhan).
     */
    public function ship(
        string $orderId,
        ?string $carrier,
        ?string $trackingRef,
        ?int $etaAt,
        SigningKey $sellerKey,
        int $now,
    ): OrderRecord {
        $record = OrderRecords::require($orderId, 'seller');
        OrderRecords::stateMachineFor($record)->assertAllows(OrderStatus::from($record->status), OrderStatus::Shipped);

        $contact = $this->contacts->find($orderId, 'seller');
        if ($contact === null) {
            throw new RuntimeException('Belum ada alamat dari pembeli untuk pesanan ini — minta pembeli mengirim kontaknya dulu.');
        }

        $shipment = new Shipment(
            networkId: DomainSeparation::NETWORK_ID,
            orderId: $orderId,
            contactHash: (string) $contact->contact_hash,
            shippedAt: $now,
            carrier: $carrier,
            trackingRef: $trackingRef,
            etaAt: $etaAt,
        );
        $signed = $shipment->withSignature($sellerKey->sign($shipment->signingBytes()));

        $this->applyFulfillment($record, ['shipment' => $signed->toArray()], OrderStatus::Shipped, $now);
        $this->messenger->send(
            OrderRecords::counterpartyOf($record), MarketplaceOrderTopic::MSG_SHIPPED, $orderId, $signed->toArray()
        );

        return $record->refresh();
    }

    // ---------------------------------------------------------------
    // Sengketa — dicatat, bukan diputus
    // ---------------------------------------------------------------

    /**
     * Membuka sengketa TIDAK membatalkan apa pun, tidak menahan dana (tak ada dana
     * yang lewat sistem ini), dan tidak menentukan siapa yang benar. Ia cuma
     * pernyataan bertanda tangan — dan kalau tak disepakati, ia tetap terbuka.
     */
    public function openDispute(string $orderId, string $role, string $reasonCode, ?string $noteText, SigningKey $key, int $now): OrderRecord
    {
        return $this->writeDispute($orderId, $role, DisputeNote::KIND_OPEN, $reasonCode, $noteText, $key, $now);
    }

    public function respondToDispute(string $orderId, string $role, string $reasonCode, ?string $noteText, SigningKey $key, int $now): OrderRecord
    {
        return $this->writeDispute($orderId, $role, DisputeNote::KIND_RESPONSE, $reasonCode, $noteText, $key, $now);
    }

    private function writeDispute(string $orderId, string $role, string $kind, string $reasonCode, ?string $noteText, SigningKey $key, int $now): OrderRecord
    {
        if (! in_array($reasonCode, DisputeNote::KNOWN_REASONS, true)) {
            throw new RuntimeException('reason_code tak dikenal: '.$reasonCode);
        }

        $record = OrderRecords::require($orderId, $role);

        $status = OrderStatus::from($record->status);
        $machine = OrderRecords::stateMachineFor($record);
        if ($kind === DisputeNote::KIND_OPEN) {
            $machine->assertAllows($status, OrderStatus::Disputed);
        } elseif ($status !== OrderStatus::Disputed) {
            throw new RuntimeException('Tak ada sengketa terbuka untuk pesanan ini.');
        }

        $note = new DisputeNote(
            networkId: DomainSeparation::NETWORK_ID,
            orderId: $orderId,
            kind: $kind,
            byRole: $role,
            reasonCode: $reasonCode,
            // Teksnya TIDAK ikut objek — hanya hash. Isinya menyusul lewat mailbox.
            noteHash: $noteText === null ? null : Canonical::sha256Hex($noteText),
            openedAt: $now,
        );
        $signed = $note->withSignature($key->sign($note->signingBytes()));

        $this->appendDispute($record, $signed->toArray(), $now);
        $this->messenger->send(
            OrderRecords::counterpartyOf($record), MarketplaceOrderTopic::MSG_DISPUTE, $orderId.':'.$kind.':'.$role,
            ['note' => $signed->toArray(), 'note_text' => $noteText],
        );

        return $record->refresh();
    }

    // ---------------------------------------------------------------
    // Ingest pesan masuk (dipanggil DMarketOrderMailboxListener)
    // ---------------------------------------------------------------

    public function ingestIncomingRequest(array $requestArray): void
    {
        $request = ListingOrderRequest::fromArray($requestArray);
        if (OrderRecords::find($request->orderId, 'seller') !== null) {
            return; // retry mailbox at-least-once — dedupe diam-diam
        }

        OrderRecord::query()->create([
            'order_id' => $request->orderId,
            'role' => 'seller',
            'vertical' => OrderVertical::Marketplace->value,
            'counterparty_endpoint_id' => $request->buyerReplyAddress->endpointId,
            'status' => OrderStatus::Submitted->value,
            'request_json' => $requestArray,
        ]);
    }

    public function ingestAccepted(array $acceptedArray): void
    {
        $record = OrderRecords::find($acceptedArray['order_id'] ?? '', 'buyer');
        if ($record === null || $record->status !== OrderStatus::Submitted->value) {
            return;
        }

        $record->update(['status' => OrderStatus::Accepted->value, 'accepted_json' => $acceptedArray]);
    }

    /** Penjual menerima alamat pembeli — satu-satunya jalur PII masuk ke node ini. */
    public function ingestContact(array $payload, int $now): void
    {
        $orderId = (string) ($payload['order_id'] ?? '');
        $record = OrderRecords::find($orderId, 'seller');
        if ($record === null || ! is_array($payload['contact'] ?? null)) {
            return;
        }

        // Kontak yang datang sebelum penjual menerima pesanan tak punya alasan
        // disimpan — pesanan itu belum tentu jadi.
        if (! in_array($record->status, [OrderStatus::Accepted->value, OrderStatus::PaymentReported->value], true)) {
            return;
        }

        $this->contacts->put($orderId, 'seller', ShippingContact::fromArray($payload['contact']), $now);
    }

    public function ingestShipped(array $shipmentArray, int $now): void
    {
        $record = OrderRecords::find($shipmentArray['order_id'] ?? '', 'buyer');
        if ($record === null || ! OrderRecords::stateMachineFor($record)->allows(OrderStatus::from($record->status), OrderStatus::Shipped)) {
            return;
        }

        $this->applyFulfillment($record, ['shipment' => $shipmentArray], OrderStatus::Shipped, $now);
    }

    public function ingestReceived(array $confirmationArray, int $now): void
    {
        $record = OrderRecords::find($confirmationArray['order_id'] ?? '', 'seller');
        if ($record === null || ! OrderRecords::stateMachineFor($record)->allows(OrderStatus::from($record->status), OrderStatus::Received)) {
            return;
        }

        $this->applyFulfillment($record, ['delivery' => $confirmationArray], OrderStatus::Received, $now);
    }

    public function ingestDispute(array $payload, int $now): void
    {
        $noteArray = $payload['note'] ?? null;
        if (! is_array($noteArray)) {
            return;
        }

        $note = DisputeNote::fromArray($noteArray);
        // Peran penerbit ada di objeknya; baris lokal kita adalah peran LAWANnya.
        $record = OrderRecords::find($note->orderId, $note->byRole === 'buyer' ? 'seller' : 'buyer');
        if ($record === null) {
            return;
        }

        if ($note->kind === DisputeNote::KIND_OPEN
            && ! OrderRecords::stateMachineFor($record)->allows(OrderStatus::from($record->status), OrderStatus::Disputed)) {
            return;
        }

        $this->appendDispute($record, $noteArray, $now, $note->kind === DisputeNote::KIND_OPEN);
    }

    // ---------------------------------------------------------------
    // Internal
    // ---------------------------------------------------------------

    private function applyFulfillment(OrderRecord $record, array $patch, OrderStatus $status, int $now): void
    {
        $record->update([
            'status' => $status->value,
            'fulfillment_json' => [...(array) ($record->fulfillment_json ?? []), ...$patch],
        ]);

        $this->markTerminalIfNeeded($record, $status, $now);
    }

    private function appendDispute(OrderRecord $record, array $noteArray, int $now, bool $opening = true): void
    {
        $fulfillment = (array) ($record->fulfillment_json ?? []);
        $fulfillment['disputes'] = [...($fulfillment['disputes'] ?? []), $noteArray];

        $update = ['fulfillment_json' => $fulfillment];
        if ($opening && $record->status !== OrderStatus::Disputed->value) {
            $update['status'] = OrderStatus::Disputed->value;
        }

        $record->update($update);

        if (($update['status'] ?? null) === OrderStatus::Disputed->value) {
            $this->markTerminalIfNeeded($record, OrderStatus::Disputed, $now);
        }
    }

    /**
     * Pesanan yang sampai di ujungnya memulai hitung mundur retensi kontak. Ditaruh
     * di sini, bukan di pemanggil, supaya tak ada jalur yang lupa — data alamat yang
     * "kelupaan" adalah persis kegagalan yang mahal.
     */
    private function markTerminalIfNeeded(OrderRecord $record, OrderStatus $status, int $now): void
    {
        if (in_array($status, [OrderStatus::Received, OrderStatus::Disputed], true)) {
            $this->contacts->schedulePurge($record->order_id, $now);
        }
    }
}
