<?php

namespace App\Listeners;

use App\Events\P2pInboundEvent;
use App\Licensing\License\LicenseBundle;
use App\Licensing\Store\LicenseTopic;
use DLabs\DMarketLicensingKit\Issuance\LicenseBundleImporter;
use DLabs\DMarketLicensingKit\Issuance\LicenseBundleMailboxSender;
use DLabs\DMarketLicensingKit\Order\LicenseOrderService;
use Illuminate\Support\Facades\Log;
use Throwable;

/**
 * Sisi terima `LicenseBundle` via mailbox generik kernel (Fase 4) — tangkap
 * SSE `type=mailbox` dari daemon (via `p2p:listen`, jembatan sama
 * `LicenseFeedIngestListener`/`CaptureAgentReply`), filter app+msg_type
 * cocok, decode payload, verifikasi+ingest 100% OFFLINE lewat
 * `LicenseBundleImporter` (Fase 3, TIDAK diubah — tak pernah sentuh
 * `P2pService`, reuse pipeline ingest core apa adanya).
 */
class LicenseBundleMailboxListener
{
    public function __construct(
        private readonly LicenseBundleImporter $importer,
        private readonly LicenseOrderService $orders,
    ) {}

    public function handle(P2pInboundEvent $event): void
    {
        $frame = $event->payload;

        if (($frame['type'] ?? null) !== 'mailbox') {
            return;
        }
        if (($frame['app'] ?? null) !== LicenseTopic::APP) {
            return;
        }
        if (($frame['msg_type'] ?? null) !== LicenseBundleMailboxSender::MSG_TYPE) {
            return;
        }

        $decoded = json_decode((string) ($frame['payload'] ?? ''), true);
        if (! is_array($decoded)) {
            return;
        }

        try {
            $bundle = LicenseBundle::fromArray($decoded);
            $this->importer->import($bundle, time());

            // Fase 6B: kalau bundle ini hasil order protocol (orderRefHash diisi
            // LicenseOrderService::approve() sbg order_id), tandai order lokal 'delivered'.
            // Tak melempar keluar kalau order-nya tak ada/bukan alur order (mis.
            // bundle dikirim manual via license:bundle:send Fase 4 tanpa order).
            if ($bundle->payload->orderRefHash !== null) {
                $this->orders->markDelivered($bundle->payload->orderRefHash);
            }
        } catch (Throwable $e) {
            // Bundle invalid/self-contained tak lengkap/malformed TIDAK boleh menjatuhkan
            // koneksi SSE p2p:listen (mailbox at-least-once — peer lain bisa kirim ulang
            // valid) — log & lanjut, sama disiplin fail-closed-tapi-tak-fatal LicenseFeedIngestListener.
            Log::warning('LicenseBundleMailboxListener: gagal import bundle mailbox', [
                'id' => $frame['id'] ?? null,
                'error' => $e->getMessage(),
            ]);
        }
    }
}
