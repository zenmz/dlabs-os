<?php

namespace App\Listeners;

use App\Commerce\Order\OrderService;
use App\Commerce\Order\OrderTopic;
use App\Events\OrderInboxChanged;
use App\Events\P2pInboundEvent;
use App\Jobs\FetchPurchasedArtifactJob;
use App\Marketplace\Order\MarketplaceOrderService;
use App\Marketplace\Order\MarketplaceOrderTopic;
use App\Marketplace\Reputation\ReputationService;
use App\Marketplace\Reputation\ReputationTopic;
use DLabs\DMarketLicensingKit\Order\LicenseOrderService;
use Illuminate\Support\Facades\Log;
use Throwable;

/**
 * Sisi terima order protocol via mailbox (Fase 6B) — pola persis
 * `LicenseBundleMailboxListener` (Fase 4): filter SSE `type=mailbox &&
 * app=dmarket-order`, decode payload, dispatch ke `ingest*()` berdasar
 * `msg_type`. Payload rusak/order tak dikenal di-log & lanjut (TIDAK melempar
 * keluar) — satu frame rusak tak boleh menjatuhkan koneksi SSE `p2p:listen`
 * (mailbox at-least-once, peer bisa kirim ulang).
 *
 * Pesan bersama ditangani `OrderService` (core), sedangkan `order-approved`
 * ditangani `LicenseOrderService` karena isinya `license_id`/`license_event_hash`
 * — hanya bermakna di vertikal lisensi. Kalau vertikal barang fisik nanti punya
 * pesan ujungnya sendiri (`shipped`/`received`), ia dapat cabang sendiri di sini,
 * bukan menumpang jalur lisensi.
 */
class DMarketOrderMailboxListener
{
    public function __construct(
        private readonly OrderService $orders,
        private readonly LicenseOrderService $licenseOrders,
        private readonly MarketplaceOrderService $marketOrders,
        private readonly ReputationService $reputation,
    ) {}

    public function handle(P2pInboundEvent $event): void
    {
        $frame = $event->payload;

        if (($frame['type'] ?? null) !== 'mailbox') {
            return;
        }
        if (($frame['app'] ?? null) !== OrderTopic::APP) {
            return;
        }

        $decoded = json_decode((string) ($frame['payload'] ?? ''), true);
        if (! is_array($decoded)) {
            return;
        }

        $now = time();

        try {
            match ($frame['msg_type'] ?? null) {
                OrderTopic::MSG_ORDER_REQUEST => $this->orders->ingestIncomingRequest($decoded),
                OrderTopic::MSG_ORDER_ACCEPTED => $this->orders->ingestAccepted($decoded),
                OrderTopic::MSG_PAYMENT_REPORTED => $this->orders->ingestPaymentReported($decoded),
                OrderTopic::MSG_ORDER_APPROVED => $this->onApproved($decoded),
                'order-status' => $this->orders->ingestStatusNotice($decoded),

                // Vertikal barang fisik (M3) — cabangnya sendiri, seperti yang sudah
                // diantisipasi sejak M0: pesan ini tak pernah menyentuh jalur lisensi.
                MarketplaceOrderTopic::MSG_ORDER_REQUEST => $this->marketOrders->ingestIncomingRequest($decoded),
                MarketplaceOrderTopic::MSG_ORDER_ACCEPTED => $this->marketOrders->ingestAccepted($decoded),
                MarketplaceOrderTopic::MSG_CONTACT => $this->marketOrders->ingestContact($decoded, $now),
                MarketplaceOrderTopic::MSG_SHIPPED => $this->marketOrders->ingestShipped($decoded, $now),
                MarketplaceOrderTopic::MSG_RECEIVED => $this->marketOrders->ingestReceived($decoded, $now),
                MarketplaceOrderTopic::MSG_DISPUTE => $this->marketOrders->ingestDispute($decoded, $now),

                // Kesaksian transaksi (M4) — permintaan pengakuan & pengembaliannya
                // selalu 1:1 ke lawan transaksi order tertentu, jadi ia menumpang
                // app yang sama, bukan hubungan baru.
                ReputationTopic::MSG_RECEIPT,
                ReputationTopic::MSG_RECEIPT_COUNTERSIGNED => $this->reputation->ingestReceipt($decoded, $now),

                default => null,
            };

            // Sesudah frame benar-benar terproses (bukan sebelum, bukan saat
            // gagal): kabari layar bahwa daftarnya kemungkinan sudah basi.
            OrderInboxChanged::dispatch((string) ($frame['msg_type'] ?? ''));
        } catch (Throwable $e) {
            Log::warning('DMarketOrderMailboxListener: gagal proses frame order', [
                'msg_type' => $frame['msg_type'] ?? null,
                'id' => $frame['id'] ?? null,
                'error' => $e->getMessage(),
            ]);
        }
    }

    /**
     * Order approved: lisensinya diproses seperti biasa, lalu byte artifact-nya
     * DIANTREKAN untuk ditarik.
     *
     * Byte sengaja tidak ditarik di sini: listener ini hidup di dalam koneksi SSE
     * `p2p:listen`, dan satu tarikan blob bisa menahan seluruh aliran mailbox
     * selama puluhan detik. Pola metadata-dulu-byte-menyusul ini persis
     * `DChatMessageMailboxListener`.
     *
     * Kalau lisensinya sendiri gagal diproses, tak ada yang diantrekan — tanpa
     * order approved yang tercatat, job hanya akan menemukan record yang statusnya
     * belum berubah dan berakhir sia-sia.
     */
    private function onApproved(array $decoded): void
    {
        $this->licenseOrders->ingestApproved($decoded);

        $orderId = (string) ($decoded['order_id'] ?? '');
        if ($orderId !== '') {
            FetchPurchasedArtifactJob::dispatch($orderId);
        }
    }
}
