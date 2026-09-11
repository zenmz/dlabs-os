<?php

namespace DLabs\DMarketLicensingKit\Order;

use App\Commerce\Order\Models\OrderRecord;
use App\Commerce\Order\OrderMessenger;
use App\Commerce\Order\OrderRecords;
use App\Commerce\Order\OrderRequest;
use App\Commerce\Order\OrderStatus;
use App\Commerce\Order\OrderTopic;
use App\Commerce\Order\OrderVertical;
use App\Commerce\SigningKey;
use App\Licensing\License\LicensePayload;
use DLabs\DMarketLicensingKit\Issuance\LicenseBundleAssembler;
use DLabs\DMarketLicensingKit\Issuance\LicenseBundleMailboxSender;
use DLabs\DMarketLicensingKit\Issuance\LicenseIssuanceService;
use Illuminate\Support\Str;
use RuntimeException;

/**
 * Ujung transaksi VERTIKAL LISENSI (35-order-protocol.md §"Terminal state
 * ditentukan vertikal") — tiga langkah pertama order (`Request → Accepted →
 * PaymentReported`) milik `App\Commerce\Order\OrderService` dan tak tahu apa-apa
 * soal lisensi; kelas ini yang menutupnya dengan menerbitkan `IssuerEvent` +
 * mengirim `LicenseBundle`.
 *
 * Pemisahan ini bukan kerapian belaka: selama penerbitan lisensi menempel di
 * protokol bersama, satu-satunya cara menambah vertikal barang fisik adalah
 * menyisipkan cabang ke dalam alur yang menerbitkan entitlement — jalur yang
 * DILARANG dibuka konteks tanpa cert (docs/ADR.md ADR-347).
 */
final class LicenseOrderService
{
    public function __construct(
        private readonly OrderMessenger $messenger,
        private readonly LicenseIssuanceService $issuance,
        private readonly LicenseBundleAssembler $bundleAssembler,
        private readonly LicenseBundleMailboxSender $bundleSender,
        private readonly OrderSellerResolver $sellers,
    ) {}

    /**
     * Idempoten by design: kalau record sudah `approved`/`delivered`, langsung
     * kembalikan record existing TANPA memanggil `LicenseIssuanceService::issue()`
     * lagi (guard di level ini, ekstra terhadap idempotency `issue()` sendiri via
     * orderRefHash + journal Fase 3 — dua lapis, bukan gantung ke satu saja).
     *
     * @throws RuntimeException kalau order bukan vertikal lisensi
     * @throws OrderSellerMismatchException kalau cert penerbit bukan pemilik offer yang dipesan
     */
    public function approve(string $orderId, string $issuerCertId, SigningKey $sellerKey, int $now): OrderRecord
    {
        $record = OrderRecords::require($orderId, 'seller');

        // Penjaga eksplisit di samping state machine: pemanggil yang keliru dapat
        // pesan yang menjelaskan, bukan "transisi tak legal" yang membingungkan.
        if (OrderRecords::verticalOf($record) !== OrderVertical::License) {
            throw new RuntimeException("Order {$orderId} bukan vertikal lisensi — penerbitan lisensi tidak berlaku untuknya.");
        }

        // SEBELUM cek status/idempotensi: pemanggil bercert salah tak boleh dapat
        // 200 hanya karena order kebetulan sudah approved oleh cert yang benar.
        //
        // Satu node bisa memegang beberapa peran sekaligus (admin sekaligus
        // reseller), jadi "key-nya ada di mesin ini" bukan bukti berwenang.
        // Tanpa penjaga ini, order untuk offer reseller bisa di-approve dengan
        // cert operational — lisensi terbit dengan penerbit yang bukan penjual.
        $expected = $this->sellers->sellerCertIdOf($record);
        if ($expected === null) {
            throw new OrderSellerMismatchException(
                "Order {$orderId}: cert penjual pemilik offer tak bisa ditentukan di mesin ini "
                .'— offer asalnya tak ada di katalog lokal, jadi penerbitan lisensi ditahan (fail-closed).'
            );
        }
        if (! hash_equals($expected, $issuerCertId)) {
            throw new OrderSellerMismatchException(
                "Order {$orderId} ditujukan ke cert penjual \"{$expected}\" — tak bisa di-approve dengan cert \"{$issuerCertId}\"."
            );
        }

        $status = OrderStatus::from($record->status);

        if ($status === OrderStatus::Approved || $status === OrderStatus::Delivered) {
            return $record;
        }
        OrderRecords::stateMachineFor($record)->assertAllows($status, OrderStatus::Approved);

        $request = OrderRequest::fromArray($record->request_json);

        $effectiveExpiry = $request->requestedKind === LicensePayload::KIND_SUBSCRIPTION && $request->requestedTermDays !== null
            ? $now + $request->requestedTermDays * 86400
            : null;

        ['event' => $event, 'payload' => $payload] = $this->issuance->issue(
            issuerCertId: $issuerCertId,
            productId: $request->requestedProductId,
            kind: $request->requestedKind,
            nodePubkey: $request->buyerReplyAddress->endpointId,
            effectiveExpiry: $effectiveExpiry,
            termsHash: $request->acceptedTermsHash,
            orderRefHash: $orderId,
            authorizationRefs: [],
            key: $sellerKey,
            now: $now,
        );

        $approved = new OrderApproved($request->networkId, $orderId, (string) Str::uuid(), $payload->licenseId, $event->eventHash(), $now);
        $signedApproved = $approved->withSignature($sellerKey->sign($approved->signingBytes()));

        $record->update([
            'status' => OrderStatus::Approved->value,
            'approved_json' => $signedApproved->toArray(),
            'license_id' => $payload->licenseId,
            'license_event_hash' => $event->eventHash(),
        ]);

        $this->messenger->send($request->buyerReplyAddress->endpointId, OrderTopic::MSG_ORDER_APPROVED, $orderId, $signedApproved->toArray());

        $bundle = $this->bundleAssembler->assemble($payload->licenseId, [$payload->commitment() => $payload]);
        $this->bundleSender->send($bundle, $request->buyerReplyAddress->endpointId);

        return $record->refresh();
    }

    /** Buyer menerima OrderApproved — dipanggil `DMarketOrderMailboxListener`. */
    public function ingestApproved(array $approvedArray): void
    {
        $record = OrderRecords::find($approvedArray['order_id'], 'buyer');
        if ($record === null || $record->status !== OrderStatus::PaymentReported->value) {
            return;
        }

        $record->update([
            'status' => OrderStatus::Approved->value,
            'approved_json' => $approvedArray,
            'license_id' => $approvedArray['license_id'],
            'license_event_hash' => $approvedArray['license_event_hash'],
        ]);
    }

    /** Dipanggil `LicenseBundleMailboxListener` (Fase 4) setelah import sukses, via `LicensePayload::orderRefHash`. */
    public function markDelivered(string $orderId): void
    {
        $record = OrderRecords::find($orderId, 'buyer');
        if ($record === null || $record->status !== OrderStatus::Approved->value) {
            return;
        }
        $record->update(['status' => OrderStatus::Delivered->value]);
    }
}
