<?php

namespace App\Plugins\DChat\Support;

use App\Plugins\DChat\Models\AutoSender;
use App\Plugins\DChat\Models\PackageJob;
use App\Services\P2pService;
use Illuminate\Support\Carbon;

/**
 * RECEIVING side of package offers. Each offer is decided individually via `accept()`/`decline()`
 * from this machine's screen; incoming frames only create `offered` rows. The one exception is {@see AutoSender}.
 */
final class PackageOffer
{
    /** Idle offers per sender; low ceiling: one transfer, one decision. */
    public const MAX_PENDING_PER_SENDER = 3;

    public const MAX_PENDING_TOTAL = 20;

    public function __construct(private readonly P2pService $p2p) {}

    /**
     * Record an incoming offer. `$sender` comes from the kernel-verified mailbox envelope; payload values are never trusted for identity.
     *
     * @return PackageJob|null null = rejected up front; the reason was already replied to the sender.
     */
    public function record(string $sender, array $body): ?PackageJob
    {
        $jobId = (string) ($body['job_id'] ?? '');
        $sha256 = (string) ($body['sha256'] ?? '');

        if ($jobId === '' || ! preg_match('/^[0-9a-f]{64}$/', $sha256)) {
            return null;
        }

        $existing = PackageJob::firstWhere('job_id', $jobId);

        if ($existing) {
            return $existing;    // mailbox at-least-once; tawaran yang sama boleh mendarat dua kali
        }

        $this->expireStale();

        $tolakan = $this->capacityRefusal($sender);

        if ($tolakan !== null) {
            $this->reply($sender, $jobId, DChatMailbox::TYPE_INSTALL_DECLINE, DChatMailbox::installDeclineId($jobId), $tolakan);

            return null;
        }

        $job = PackageJob::create([
            'job_id' => $jobId,
            'direction' => PackageJob::DIRECTION_INBOUND,
            'peer_endpoint_id' => $sender,
            'slug' => (string) ($body['slug'] ?? ''),
            'type' => ($body['type'] ?? 'plugin') === 'widget' ? 'widget' : 'plugin',
            'name' => isset($body['name']) ? (string) $body['name'] : null,
            'version' => isset($body['version']) ? (string) $body['version'] : null,
            'artifact_sha256' => $sha256,
            'size' => (int) ($body['size'] ?? 0),
            'state' => PackageJob::STATE_OFFERED,
            'offer_expires_at' => Carbon::now()->addDays(PackageJob::OFFER_TTL_DAYS),
        ]);

        if (AutoSender::allows($sender)) {
            $this->accept($job);
        }

        return $job;
    }

    public function accept(PackageJob $job): void
    {
        $this->assertDecidable($job);

        $job->forceFill(['state' => PackageJob::STATE_ACCEPTED, 'decided_at' => Carbon::now()])->save();

        $this->reply(
            $job->peer_endpoint_id,
            $job->job_id,
            DChatMailbox::TYPE_INSTALL_ACCEPT,
            DChatMailbox::installAcceptId($job->job_id),
            null,
        );
    }

    public function decline(PackageJob $job, ?string $reason = null): void
    {
        $this->assertDecidable($job);

        $job->forceFill([
            'state' => PackageJob::STATE_DECLINED,
            'reason' => $reason,
            'decided_at' => Carbon::now(),
        ])->save();

        $this->reply(
            $job->peer_endpoint_id,
            $job->job_id,
            DChatMailbox::TYPE_INSTALL_DECLINE,
            DChatMailbox::installDeclineId($job->job_id),
            $reason ?? __('dchat::errors.declined_by_user'),
        );
    }

    /** Expired offers are released instead of lingering as live rows. */
    public function expireStale(): void
    {
        PackageJob::query()
            ->where('state', PackageJob::STATE_OFFERED)
            ->whereNotNull('offer_expires_at')
            ->where('offer_expires_at', '<', Carbon::now())
            ->update(['state' => PackageJob::STATE_EXPIRED, 'reason' => __('dchat::errors.offer_expired')]);
    }

    private function assertDecidable(PackageJob $job): void
    {
        if ($job->isOfferExpired()) {
            $job->forceFill(['state' => PackageJob::STATE_EXPIRED, 'reason' => __('dchat::errors.offer_expired')])->save();

            throw new DChatException('dchat::errors.offer_expired');
        }

        if ($job->state !== PackageJob::STATE_OFFERED) {
            throw new DChatException('dchat::errors.offer_not_pending');
        }
    }

    /** A "full" rejection is REPLIED, not dropped, or the sender hangs in `offered` forever. */
    private function capacityRefusal(string $sender): ?string
    {
        $pending = PackageJob::query()
            ->where('direction', PackageJob::DIRECTION_INBOUND)
            ->where('state', PackageJob::STATE_OFFERED);

        if ((clone $pending)->where('peer_endpoint_id', $sender)->count() >= self::MAX_PENDING_PER_SENDER) {
            return __('dchat::errors.too_many_offers_from_sender', ['max' => self::MAX_PENDING_PER_SENDER]);
        }

        if ($pending->count() >= self::MAX_PENDING_TOTAL) {
            return __('dchat::errors.too_many_offers_total', ['max' => self::MAX_PENDING_TOTAL]);
        }

        return null;
    }

    private function reply(string $peer, string $jobId, string $type, string $id, ?string $reason): void
    {
        $this->p2p->mailboxSend($peer, DChatMailbox::APP, $type, $id, array_filter([
            'job_id' => $jobId,
            'reason' => $reason,
        ], fn ($v) => $v !== null));
    }
}
