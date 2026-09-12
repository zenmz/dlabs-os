<?php

namespace App\Plugins\DMarket\Listeners;

use App\Commerce\Order\OrderTopic;
use App\Events\OrderInboxChanged;
use App\Events\P2pInboundEvent;
use App\Plugins\DMarket\Jobs\FetchPurchasedArtifactJob;
use App\Plugins\DMarket\Order\LicenseOrderInbox;
use App\Plugins\DMarket\Order\OrderService;
use Illuminate\Support\Facades\Log;
use Throwable;

/**
 * Sisi terima order LISENSI via mailbox: filter SSE `type=mailbox &&
 * app=dmarket-order`, decode payload, dispatch ke `ingest*()` berdasar
 * `msg_type`. Payload rusak/order tak dikenal di-log & lanjut (TIDAK melempar
 * keluar) — satu frame rusak tak boleh menjatuhkan koneksi SSE `p2p:listen`
 * (mailbox at-least-once, peer bisa kirim ulang).
 *
 * `order-approved` ditangani `LicenseOrderInbox` karena isinya
 * `license_id`/`license_event_hash` — hanya bermakna di vertikal lisensi.
 * Vertikal barang berbagi app mailbox yang sama tapi punya listener sendiri di
 * paket `DMarketGoods`.
 */
class LicenseOrderMailboxListener
{
    public function __construct(
        private readonly OrderService $orders,
        private readonly LicenseOrderInbox $licenseOrders,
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

        $handler = $this->handlers()[$frame['msg_type'] ?? ''] ?? null;

        // Frame vertikal barang berbagi app mailbox ini dan ditangani paket
        // DMarketGoods. Berhenti di sini — kalau ikut dikabarkan, satu pesan
        // barang membuat layar disegarkan dua kali.
        if ($handler === null) {
            return;
        }

        try {
            $handler($decoded);

            // Sesudah frame benar-benar terproses (bukan sebelum, bukan saat
            // gagal): kabari layar bahwa daftarnya kemungkinan sudah basi.
            OrderInboxChanged::dispatch((string) $frame['msg_type']);
        } catch (Throwable $e) {
            Log::warning('LicenseOrderMailboxListener: gagal proses frame order lisensi', [
                'msg_type' => $frame['msg_type'] ?? null,
                'id' => $frame['id'] ?? null,
                'error' => $e->getMessage(),
            ]);
        }
    }

    /** @return array<string, callable(array): void> */
    private function handlers(): array
    {
        return [
            OrderTopic::MSG_ORDER_REQUEST => fn (array $d) => $this->orders->ingestIncomingRequest($d),
            OrderTopic::MSG_ORDER_ACCEPTED => fn (array $d) => $this->orders->ingestAccepted($d),
            OrderTopic::MSG_PAYMENT_REPORTED => fn (array $d) => $this->orders->ingestPaymentReported($d),
            OrderTopic::MSG_ORDER_APPROVED => fn (array $d) => $this->onApproved($d),
            'order-status' => fn (array $d) => $this->orders->ingestStatusNotice($d),
        ];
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
