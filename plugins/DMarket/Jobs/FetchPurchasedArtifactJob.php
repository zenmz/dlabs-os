<?php

namespace App\Plugins\DMarket\Jobs;

use App\Commerce\Order\OrderRecords;
use App\Plugins\DMarket\Package\PackageDelivery;
use App\Plugins\DMarket\Package\PackageDeliveryService;
use Illuminate\Bus\Queueable;
use Illuminate\Contracts\Queue\ShouldBeUnique;
use Illuminate\Contracts\Queue\ShouldQueue;
use Illuminate\Foundation\Bus\Dispatchable;
use Illuminate\Queue\InteractsWithQueue;
use Illuminate\Queue\SerializesModels;
use Illuminate\Support\Facades\Log;

/** Runs on the queue, not inline in the listener: a blob pull can block the p2p:listen SSE loop for minutes. */
class FetchPurchasedArtifactJob implements ShouldBeUnique, ShouldQueue
{
    use Dispatchable, InteractsWithQueue, Queueable, SerializesModels;

    // Mailbox is at-least-once; must exceed worst-case job lifetime (3 x 600s timeout + 60+300 backoff).
    public int $uniqueFor = 2400;

    // Enough for 64 MB over a slow path.
    public int $timeout = 600;

    public int $tries = 3;

    // Seller may be offline at approve time.
    public array $backoff = [60, 300];

    public function __construct(public string $orderId) {}

    public function uniqueId(): string
    {
        return $this->orderId;
    }

    public function handle(PackageDeliveryService $delivery): void
    {
        $record = OrderRecords::find($this->orderId, 'buyer');
        if ($record === null) {
            return;
        }

        $result = $delivery->deliverForOrder($record);

        if ($result->state === PackageDelivery::STATE_VERIFIED) {
            return;
        }

        Log::info('FetchPurchasedArtifactJob: artifact bytes not yet fetched', [
            'order_id' => $this->orderId,
            'release_id' => $result->releaseId,
            'state' => $result->state,
            'retryable' => $result->retryable,
            'reason' => $result->reason,
            'attempts' => $result->attempts,
        ]);

        // PackageDeliveryService never throws, so $tries/$backoff alone would never retry.
        if ($result->retryable && $this->attempts() < $this->tries) {
            $this->release($this->backoff[min($this->attempts(), count($this->backoff)) - 1] ?? 300);
        }
    }
}
