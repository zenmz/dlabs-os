<?php

namespace App\Plugins\DMarket\Order;

use App\Commerce\Order\BuyerReplyAddress;
use App\Commerce\Order\Models\OrderRecord;
use App\Commerce\Order\OrderMessenger;
use App\Commerce\Order\OrderRecords;
use App\Commerce\Order\OrderStatus;
use App\Commerce\Order\OrderTopic;
use App\Commerce\Order\OrderVertical;
use App\Commerce\SigningKey;
use App\Licensing\DomainSeparation;
use App\Licensing\License\LicensePayload;
use App\Plugins\DMarket\Catalog\MarketStore;
use Illuminate\Support\Str;
use RuntimeException;

/**
 * Protokol order bersama (35-order-protocol.md) — dipakai KEDUA sisi (buyer &
 * seller, dibedakan kolom `role`) dan KEDUA vertikal (lisensi & barang fisik).
 *
 * Metode `submit/accept/reportPayment/reject/cancel` = aksi party sendiri
 * (bangun + tandatangani + kirim). Metode `ingest*` = terima pesan masuk dari
 * `LicenseOrderMailboxListener` (paket DMarket).
 *
 * **Kelas ini TIDAK tahu apa-apa soal lisensi.** Kalau ia menerima
 * `LicenseIssuanceService`/`LicenseBundleAssembler`/`LicenseBundleMailboxSender`
 * di konstruktor, sekadar mengirim order pun akan menyeret seluruh mesin
 * penerbitan — dan tak ada cara menyelesaikan order tanpa menerbitkan lisensi.
 * Ujung transaksi milik service vertikal
 * (`LicenseOrderApproval` (paket penerbitan) untuk lisensi).
 *
 * `submit()` me-resolve `offer_id` → `VendorOffer` TERVERIFIKASI dari `MarketStore`
 * — `offer_hash`/`accepted_terms_hash`/`requested_product_id`/`requested_kind`/
 * `seller_endpoint_id` semuanya dari objek katalog yang lolos `CatalogVerifier`,
 * bukan input buyer mentah.
 */
final class OrderService
{
    /** Jendela penjaga kirim-ganda: cukup lebar untuk klik gugup, jauh lebih sempit dari niat beli kedua yang sungguhan. */
    private const int DOUBLE_SUBMIT_WINDOW_SECONDS = 30;

    public function __construct(
        private readonly OrderMessenger $messenger,
        private readonly MarketStore $market,
    ) {}

    // ---------------------------------------------------------------
    // Buyer-side aksi
    // ---------------------------------------------------------------

    /** @throws RuntimeException offer_id tak ditemukan/belum terverifikasi, produk tak dikenal, atau term_days tak cocok. */
    public function submit(
        string $offerId,
        ?int $requestedTermDays,
        BuyerReplyAddress $buyerReplyAddress,
        ?string $buyerNote,
        SigningKey $buyerKey,
        int $now,
        OrderVertical $vertical = OrderVertical::License,
    ): OrderRecord {
        $offer = $this->market->verifiedOfferById($offerId);
        if ($offer === null) {
            throw new RuntimeException("Offer \"{$offerId}\" tidak ditemukan atau belum terverifikasi di MarketStore.");
        }
        if (! $offer->isValidAt($now)) {
            throw new RuntimeException("Offer \"{$offerId}\" sudah tidak berlaku (expired atau belum mulai).");
        }

        $product = $this->market->verifiedProduct($offer->productId);
        if ($product === null) {
            throw new RuntimeException("ProductDefinition \"{$offer->productId}\" tidak ditemukan/terverifikasi di MarketStore.");
        }

        if ($offer->kind === LicensePayload::KIND_SUBSCRIPTION) {
            if ($requestedTermDays === null) {
                throw new RuntimeException('requestedTermDays wajib diisi utk offer kind=subscription.');
            }
            if ($offer->termDays !== null && $requestedTermDays !== $offer->termDays) {
                throw new RuntimeException("requestedTermDays ({$requestedTermDays}) tidak cocok term_days offer ({$offer->termDays}).");
            }
            if (! $product->allowsTermDays($requestedTermDays)) {
                throw new RuntimeException('requestedTermDays tidak termasuk allowed_terms_days ProductDefinition.');
            }
        } else {
            $requestedTermDays = null;
        }

        $this->messenger->assertKnownContact($offer->sellerEndpointId);

        // Penjaga kirim-ganda: dua klik pada tombol yang sama dulu melahirkan DUA
        // order sah, dan penjual menerima dua permintaan yang tak bisa ia bedakan
        // dari dua niat beli sungguhan. Yang dipakai jendela waktu, bukan larangan
        // permanen — memesan offer yang sama dua kali itu sah, memesannya dua kali
        // dalam hitungan detik hampir pasti bukan.
        $duplikat = OrderRecord::query()
            ->where('role', 'buyer')
            ->where('status', OrderStatus::Submitted->value)
            ->where('request_json->offer_hash', $offer->offerHash())
            ->where('created_at', '>=', now()->subSeconds(self::DOUBLE_SUBMIT_WINDOW_SECONDS))
            ->latest('created_at')
            ->first();

        if ($duplikat !== null) {
            return $duplikat;
        }

        $request = new OrderRequest(
            networkId: DomainSeparation::NETWORK_ID,
            orderId: (string) Str::uuid(),
            offerHash: $offer->offerHash(),
            sellerEndpointId: $offer->sellerEndpointId,
            signerEndpointBindingHash: $offer->signerEndpointBindingHash,
            buyerNodePubkey: $buyerKey->publicKey(),
            requestedProductId: $offer->productId,
            requestedKind: $offer->kind,
            requestedTermDays: $requestedTermDays,
            acceptedTermsHash: $product->termsHash,
            buyerReplyAddress: $buyerReplyAddress,
            buyerNote: $buyerNote,
            createdAt: $now,
            nonce: bin2hex(random_bytes(16)),
        );
        $signed = $request->withSignature($buyerKey->sign($request->signingBytes()));

        $record = OrderRecord::query()->create([
            'order_id' => $signed->orderId,
            'role' => 'buyer',
            'vertical' => $vertical->value,
            'counterparty_endpoint_id' => $offer->sellerEndpointId,
            'seller_cert_id' => $offer->sellerCertId,
            'status' => OrderStatus::Submitted->value,
            'request_json' => $signed->toArray(),
        ]);

        $this->messenger->send($offer->sellerEndpointId, OrderTopic::MSG_ORDER_REQUEST, $signed->orderId, $signed->toArray());

        return $record;
    }

    public function reportPayment(
        string $orderId,
        string $transferReference,
        int $transferTimeClaimed,
        int $amountClaimed,
        ?string $proofBlobId,
        SigningKey $buyerKey,
        int $now,
    ): OrderRecord {
        $record = OrderRecords::require($orderId, 'buyer');
        OrderRecords::stateMachineFor($record)->assertAllows(OrderStatus::from($record->status), OrderStatus::PaymentReported);

        $reported = new PaymentReported($record->request_json['network_id'], $orderId, $transferReference, $transferTimeClaimed, $amountClaimed, $proofBlobId);
        $signed = $reported->withSignature($buyerKey->sign($reported->signingBytes()));

        $record->update(['status' => OrderStatus::PaymentReported->value, 'payment_reported_json' => $signed->toArray()]);

        // Lawan transaksi dibaca dari kolomnya, BUKAN dari parsing request_json:
        // bentuk request berbeda antar vertikal (M3), jadi parsing di sini akan
        // membuat jalur bersama ini pecah untuk order barang fisik.
        $this->messenger->send(OrderRecords::counterpartyOf($record), OrderTopic::MSG_PAYMENT_REPORTED, $orderId, $signed->toArray());

        return $record->refresh();
    }

    public function cancel(string $orderId, string $reasonCode, int $now): OrderRecord
    {
        $record = OrderRecords::require($orderId, 'buyer');
        OrderRecords::stateMachineFor($record)->assertAllows(OrderStatus::from($record->status), OrderStatus::Cancelled);
        $record->update(['status' => OrderStatus::Cancelled->value, 'reason_code' => $reasonCode]);

        $this->messenger->sendStatusNotice(OrderRecords::counterpartyOf($record), $orderId, OrderStatus::Cancelled, $reasonCode, $now);

        return $record->refresh();
    }

    // ---------------------------------------------------------------
    // Seller-side aksi
    // ---------------------------------------------------------------

    public function accept(
        string $orderId,
        int $amountMinor,
        string $currency,
        int $paymentDeadline,
        string $paymentInstructions,
        SigningKey $sellerKey,
        int $now,
    ): OrderRecord {
        $record = OrderRecords::require($orderId, 'seller');
        OrderRecords::stateMachineFor($record)->assertAllows(OrderStatus::from($record->status), OrderStatus::Accepted);

        $request = OrderRequest::fromArray($record->request_json);

        $accepted = new OrderAccepted($request->networkId, $orderId, $request->offerHash, $amountMinor, $currency, $paymentDeadline, $paymentInstructions);
        $signed = $accepted->withSignature($sellerKey->sign($accepted->signingBytes()));

        $record->update(['status' => OrderStatus::Accepted->value, 'accepted_json' => $signed->toArray()]);

        $this->messenger->send(OrderRecords::counterpartyOf($record), OrderTopic::MSG_ORDER_ACCEPTED, $orderId, $signed->toArray());

        return $record->refresh();
    }

    public function reject(string $orderId, string $reasonCode, int $now): OrderRecord
    {
        $record = OrderRecords::require($orderId, 'seller');
        OrderRecords::stateMachineFor($record)->assertAllows(OrderStatus::from($record->status), OrderStatus::Rejected);
        $record->update(['status' => OrderStatus::Rejected->value, 'reason_code' => $reasonCode]);

        $this->messenger->sendStatusNotice(OrderRecords::counterpartyOf($record), $orderId, OrderStatus::Rejected, $reasonCode, $now);

        return $record->refresh();
    }

    /**
     * Penjual menutup order yang menggantung sesudah tenggat bayar lewat.
     *
     * BUKAN auto-expire. Ketiadaan cron itu keputusan sadar (lihat docblock
     * `OrderStatus::Expired`): di desktop single-user, order akan mati saat
     * mesinnya kebetulan menyala dan tak mati saat kebetulan tidur. Yang
     * berwenang menghanguskan adalah penjual — yang sampai sesi ini tak punya
     * cara apa pun melakukannya: dari `accepted` hanya `payment_reported` dan
     * `expired` yang legal, sementara `reject()` cuma sah dari `submitted`.
     *
     * Sebelum tenggat ditolak: `payment_deadline` itu janji penjual sendiri ke
     * buyer, dan boleh dibatalkan kapan saja berarti angkanya tak bermakna.
     *
     * @throws RuntimeException status bukan `accepted`, atau tenggat belum lewat.
     */
    public function expire(string $orderId, string $reasonCode, int $now): OrderRecord
    {
        $record = OrderRecords::require($orderId, 'seller');
        OrderRecords::stateMachineFor($record)->assertAllows(OrderStatus::from($record->status), OrderStatus::Expired);

        // Baris pra-`accepted_json` (atau tanpa tenggat) diperlakukan sebagai boleh —
        // pola sama `OrderRecords::counterpartyOf()` untuk baris yang lahir sebelum
        // kolomnya ada.
        $deadline = $record->accepted_json['payment_deadline'] ?? null;
        if ($deadline !== null && $now < (int) $deadline) {
            $sisa = (int) ceil(((int) $deadline - $now) / 86400);
            throw new RuntimeException("Tenggat bayar order {$orderId} belum lewat (masih {$sisa} hari) — order belum boleh dihanguskan.");
        }

        $record->update(['status' => OrderStatus::Expired->value, 'reason_code' => $reasonCode]);

        $this->messenger->sendStatusNotice(OrderRecords::counterpartyOf($record), $orderId, OrderStatus::Expired, $reasonCode, $now);

        return $record->refresh();
    }

    // ---------------------------------------------------------------
    // Ingest pesan masuk (dipanggil listener mailbox paket DMarket)
    // ---------------------------------------------------------------

    /**
     * Seller menerima OrderRequest baru — buat record lokal role=seller (idempoten,
     * order_id sudah unik).
     *
     * Vertikal ditentukan PENERIMA, bukan diambil dari isi pesan: kalau vertikal ikut
     * kiriman, pengirim bisa menyatakan ordernya "lisensi" dan membuka jalur
     * `approved` untuk transaksi yang sebenarnya bukan lisensi.
     */
    public function ingestIncomingRequest(array $requestArray, OrderVertical $vertical = OrderVertical::License): void
    {
        $orderId = $requestArray['order_id'];
        if (OrderRecords::find($orderId, 'seller') !== null) {
            return; // sudah pernah diterima (retry mailbox at-least-once) — dedupe diam-diam
        }

        OrderRecord::query()->create([
            'order_id' => $orderId,
            'role' => 'seller',
            'vertical' => $vertical->value,
            'counterparty_endpoint_id' => $requestArray['buyer_reply_address']['endpoint_id'] ?? null,
            // Diturunkan LOKAL dari katalog terverifikasi, bukan diklaim pengirim:
            // inilah yang membuat inbox bisa disaring per cert dan `approve()`
            // bisa menolak cert yang bukan pemilik offer.
            'seller_cert_id' => OrderSellerResolver::certIdFromOfferHash($requestArray['offer_hash'] ?? null),
            'status' => OrderStatus::Submitted->value,
            'request_json' => $requestArray,
        ]);
    }

    public function ingestAccepted(array $acceptedArray): void
    {
        $record = OrderRecords::find($acceptedArray['order_id'], 'buyer');
        if ($record === null || $record->status !== OrderStatus::Submitted->value) {
            return;
        }
        $record->update(['status' => OrderStatus::Accepted->value, 'accepted_json' => $acceptedArray]);
    }

    public function ingestPaymentReported(array $reportedArray): void
    {
        $record = OrderRecords::find($reportedArray['order_id'], 'seller');
        if ($record === null || $record->status !== OrderStatus::Accepted->value) {
            return;
        }
        $record->update(['status' => OrderStatus::PaymentReported->value, 'payment_reported_json' => $reportedArray]);
    }

    public function ingestStatusNotice(array $notice): void
    {
        $orderId = $notice['order_id'] ?? null;
        $status = OrderStatus::tryFrom($notice['status'] ?? '');
        if ($orderId === null || $status === null) {
            return;
        }

        // Notice `order-status` diterima pihak lawan — di DB satu pihak normal cuma
        // ada 1 row per order_id (buyer XOR seller); ambil yang mana pun cocok.
        $record = OrderRecord::query()->where('order_id', $orderId)->first();
        if ($record === null || ! OrderRecords::stateMachineFor($record)->allows(OrderStatus::from($record->status), $status)) {
            return;
        }

        $record->update(['status' => $status->value, 'reason_code' => $notice['reason_code'] ?? null]);
    }
}
