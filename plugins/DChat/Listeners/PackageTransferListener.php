<?php

namespace App\Plugins\DChat\Listeners;

use App\Events\P2pInboundEvent;
use App\Plugins\DChat\Jobs\InstallPushedPackageJob;
use App\Plugins\DChat\Models\PackageJob;
use App\Plugins\DChat\Support\DChatMailbox;
use App\Plugins\DChat\Support\PackageOffer;
use App\Plugins\DChat\Support\PackagePush;
use App\Services\P2pService;
use Illuminate\Support\Facades\Log;
use Throwable;

/**
 * Server-side listener, required: `p2p:listen` drains and ACKs the daemon inbox for ALL apps, so a
 * browser-only listener loses transfers once the tab closes. No frame here can GRANT permission;
 * `install-request` only creates an `offered` row.
 */
class PackageTransferListener
{
    public function __construct(
        private readonly PackageOffer $offers,
        private readonly PackagePush $push,
        private readonly P2pService $p2p,
    ) {}

    public function handle(P2pInboundEvent $event): void
    {
        $payload = $event->payload;

        $app = (string) ($payload['app'] ?? '');

        if (($payload['type'] ?? null) !== 'mailbox' || ! in_array($app, [DChatMailbox::APP, DChatMailbox::LEGACY_APP], true)) {
            return;
        }

        $sender = (string) ($payload['sender'] ?? '');
        $msgType = (string) ($payload['msg_type'] ?? '');
        $body = $this->decode($payload['payload'] ?? null);

        if ($sender === '') {
            return;
        }

        if ($app === DChatMailbox::LEGACY_APP) {
            $this->rejectLegacy($sender, $msgType, $body);

            return;
        }

        try {
            match ($msgType) {
                DChatMailbox::TYPE_INSTALL_REQUEST => $this->offers->record($sender, $body),
                DChatMailbox::TYPE_INSTALL_ACCEPT => $this->onAccept($sender, $body),
                DChatMailbox::TYPE_INSTALL_DECLINE => $this->onDecline($sender, $body),
                DChatMailbox::TYPE_INSTALL_READY => $this->onReady($sender, $body),
                DChatMailbox::TYPE_INSTALL_RESULT => $this->onResult($sender, $body),
                default => null,
            };
        } catch (Throwable $e) {
            // One bad frame must not drop the SSE connection.
            Log::warning('package mailbox frame failed to process', [
                'msg_type' => $msgType,
                'sender' => $sender,
                'error' => $e->getMessage(),
            ]);
        }
    }

    /** SENDER side: offer accepted, so push the bytes now. */
    private function onAccept(string $sender, array $body): void
    {
        $job = $this->outbound($sender, $body);

        if (! $job || $job->state !== PackageJob::STATE_OFFERED) {
            return;
        }

        $job->forceFill(['state' => PackageJob::STATE_ACCEPTED, 'decided_at' => now()])->save();

        $this->push->deliver($job);
    }

    /** SENDER side: declined (by a person, or because idle offers are full). */
    private function onDecline(string $sender, array $body): void
    {
        $job = $this->outbound($sender, $body);

        if (! $job || $job->isSettled()) {
            return;
        }

        $this->push->settle($job, PackageJob::STATE_DECLINED, isset($body['reason']) ? (string) $body['reason'] : null);
    }

    /** RECEIVER side: bytes are pushed and ready, so install. */
    private function onReady(string $sender, array $body): void
    {
        $job = PackageJob::firstWhere('job_id', (string) ($body['job_id'] ?? ''));

        if (! $job || $job->peer_endpoint_id !== $sender || $job->direction !== PackageJob::DIRECTION_INBOUND) {
            return;
        }

        // Only offers already accepted on this machine may proceed; otherwise `install-ready` bypasses the decision.
        if ($job->state !== PackageJob::STATE_ACCEPTED) {
            return;
        }

        InstallPushedPackageJob::dispatch($job->job_id);
    }

    private function onResult(string $sender, array $body): void
    {
        $job = $this->outbound($sender, $body);

        if (! $job) {
            return;
        }

        $state = (string) ($body['state'] ?? '');

        if (! in_array($state, [PackageJob::STATE_INSTALLING, PackageJob::STATE_DONE, PackageJob::STATE_FAILED], true)) {
            return;
        }

        $job->forceFill([
            'state' => $state,
            'reason' => isset($body['reason']) ? (string) $body['reason'] : null,
            'version' => isset($body['version']) ? (string) $body['version'] : $job->version,
        ])->save();

        // Release the pin so the kernel sweeper may reclaim the bytes; unpinning does NOT delete them.
        if ($job->isSettled()) {
            $this->p2p->blobPin($job->artifact_sha256, false);
            $this->push->settle($job, $state, $job->reason);
        }
    }

    private function outbound(string $sender, array $body): ?PackageJob
    {
        $job = PackageJob::firstWhere('job_id', (string) ($body['job_id'] ?? ''));

        if (! $job || $job->peer_endpoint_id !== $sender || $job->direction !== PackageJob::DIRECTION_OUTBOUND) {
            return null;
        }

        return $job;
    }

    /** Old-version peers use the removed `dnode` app; reply with an explicit decline in that same app, or they hang in `offered` forever. */
    private function rejectLegacy(string $sender, string $msgType, array $body): void
    {
        [$type, $id, $reason] = $msgType === 'adopt-request'
            ? ['adopt-response', 'adopt-response:'.$sender.':'.time(), __('dchat::errors.adoption_removed')]
            : [
                DChatMailbox::TYPE_INSTALL_DECLINE,
                DChatMailbox::installDeclineId((string) ($body['job_id'] ?? $sender)),
                __('dchat::errors.legacy_app'),
            ];

        try {
            $this->p2p->mailboxSend($sender, DChatMailbox::LEGACY_APP, $type, $id, [
                'job_id' => $body['job_id'] ?? null,
                'accepted' => false,
                'reason' => $reason,
            ]);
        } catch (Throwable) {
            // An unreachable sender is no reason to hold anything here.
        }
    }

    /** @return array<string, mixed> */
    private function decode(mixed $raw): array
    {
        if (is_array($raw)) {
            return $raw;
        }

        $decoded = is_string($raw) ? json_decode($raw, true) : null;

        return is_array($decoded) ? $decoded : [];
    }
}
