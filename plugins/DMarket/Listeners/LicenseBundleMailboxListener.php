<?php

namespace App\Plugins\DMarket\Listeners;

use App\Events\P2pInboundEvent;
use App\Licensing\License\LicenseBundle;
use App\Licensing\Store\LicenseTopic;
use App\Plugins\DMarket\Order\LicenseBundleImporter;
use App\Plugins\DMarket\Order\LicenseOrderInbox;
use Illuminate\Support\Facades\Log;
use Throwable;

/** Receives `LicenseBundle` via the kernel mailbox and imports it offline through `LicenseBundleImporter`. */
class LicenseBundleMailboxListener
{
    public function __construct(
        private readonly LicenseBundleImporter $importer,
        private readonly LicenseOrderInbox $orders,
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
        if (($frame['msg_type'] ?? null) !== LicenseTopic::MSG_BUNDLE) {
            return;
        }

        $decoded = json_decode((string) ($frame['payload'] ?? ''), true);
        if (! is_array($decoded)) {
            return;
        }

        try {
            $bundle = LicenseBundle::fromArray($decoded);
            $this->importer->import($bundle, time());

            // bundle from an order: mark the local order 'delivered'; ignore when there is no such order (manual bundle send)
            if ($bundle->payload->orderRefHash !== null) {
                $this->orders->markDelivered($bundle->payload->orderRefHash);
            }
        } catch (Throwable $e) {
            // a bad bundle must not drop the p2p:listen SSE connection (mailbox is at-least-once); log and continue
            Log::warning('LicenseBundleMailboxListener: failed to import mailbox bundle', [
                'id' => $frame['id'] ?? null,
                'error' => $e->getMessage(),
            ]);
        }
    }
}
