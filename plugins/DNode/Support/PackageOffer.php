<?php

namespace App\Plugins\DNode\Support;

use App\Plugins\DNode\Models\AutoSender;
use App\Plugins\DNode\Models\PushJob;
use App\Services\P2pService;
use Illuminate\Support\Carbon;

/**
 * Sisi yang MENERIMA tawaran paket.
 *
 * Tak ada izin tahan lama lagi: tiap tawaran diputuskan sendiri-sendiri, dan yang
 * menggerakkannya cuma `accept()`/`decline()` yang dipanggil dari layar mesin ini.
 * Frame yang masuk paling jauh melahirkan baris `offered`.
 *
 * Pengecualiannya satu dan harus dinyalakan dari sini juga: {@see AutoSender}, untuk
 * node tanpa layar yang tak punya siapa pun untuk mengklik.
 */
final class PackageOffer
{
    /** Tawaran menganggur per pengirim. Plafonnya rendah: satu kiriman satu keputusan. */
    public const MAX_PENDING_PER_SENDER = 3;

    public const MAX_PENDING_TOTAL = 20;

    public function __construct(private readonly P2pService $p2p) {}

    /**
     * Catat tawaran masuk. `$sender` datang dari amplop mailbox yang tanda tangannya
     * sudah diverifikasi kernel (ADR-026) — nilai di dalam payload tak pernah dipercaya
     * untuk menentukan siapa yang menawarkan.
     *
     * @return PushJob|null null = ditolak di muka; alasannya sudah dibalas ke pengirim.
     */
    public function record(string $sender, array $body): ?PushJob
    {
        $jobId = (string) ($body['job_id'] ?? '');
        $sha256 = (string) ($body['sha256'] ?? '');

        if ($jobId === '' || ! preg_match('/^[0-9a-f]{64}$/', $sha256)) {
            return null;
        }

        $existing = PushJob::firstWhere('job_id', $jobId);

        if ($existing) {
            return $existing;    // mailbox at-least-once; tawaran yang sama boleh mendarat dua kali
        }

        $this->expireStale();

        $tolakan = $this->capacityRefusal($sender);

        if ($tolakan !== null) {
            $this->reply($sender, $jobId, DNodeMailbox::TYPE_INSTALL_DECLINE, DNodeMailbox::installDeclineId($jobId), $tolakan);

            return null;
        }

        $job = PushJob::create([
            'job_id' => $jobId,
            'direction' => PushJob::DIRECTION_INBOUND,
            'peer_endpoint_id' => $sender,
            'slug' => (string) ($body['slug'] ?? ''),
            'type' => ($body['type'] ?? 'plugin') === 'widget' ? 'widget' : 'plugin',
            'name' => isset($body['name']) ? (string) $body['name'] : null,
            'version' => isset($body['version']) ? (string) $body['version'] : null,
            'artifact_sha256' => $sha256,
            'size' => (int) ($body['size'] ?? 0),
            'state' => PushJob::STATE_OFFERED,
            'offer_expires_at' => Carbon::now()->addDays(PushJob::OFFER_TTL_DAYS),
        ]);

        if (AutoSender::allows($sender)) {
            $this->accept($job);
        }

        return $job;
    }

    public function accept(PushJob $job): void
    {
        $this->assertDecidable($job);

        $job->forceFill(['state' => PushJob::STATE_ACCEPTED, 'decided_at' => Carbon::now()])->save();

        $this->reply(
            $job->peer_endpoint_id,
            $job->job_id,
            DNodeMailbox::TYPE_INSTALL_ACCEPT,
            DNodeMailbox::installAcceptId($job->job_id),
            null,
        );
    }

    public function decline(PushJob $job, ?string $reason = null): void
    {
        $this->assertDecidable($job);

        $job->forceFill([
            'state' => PushJob::STATE_DECLINED,
            'reason' => $reason,
            'decided_at' => Carbon::now(),
        ])->save();

        $this->reply(
            $job->peer_endpoint_id,
            $job->job_id,
            DNodeMailbox::TYPE_INSTALL_DECLINE,
            DNodeMailbox::installDeclineId($job->job_id),
            $reason ?? __('dnode::errors.declined_by_user'),
        );
    }

    /** Tawaran lewat umur dilepas, bukan dibiarkan menggantung sebagai baris hidup. */
    public function expireStale(): void
    {
        PushJob::query()
            ->where('state', PushJob::STATE_OFFERED)
            ->whereNotNull('offer_expires_at')
            ->where('offer_expires_at', '<', Carbon::now())
            ->update(['state' => PushJob::STATE_EXPIRED, 'reason' => __('dnode::errors.offer_expired')]);
    }

    private function assertDecidable(PushJob $job): void
    {
        if ($job->isOfferExpired()) {
            $job->forceFill(['state' => PushJob::STATE_EXPIRED, 'reason' => __('dnode::errors.offer_expired')])->save();

            throw new DNodeException('dnode::errors.offer_expired');
        }

        if ($job->state !== PushJob::STATE_OFFERED) {
            throw new DNodeException('dnode::errors.offer_not_pending');
        }
    }

    /**
     * Penolakan karena penuh DIBALAS, bukan dibuang diam-diam: pengirim yang tak
     * dikabari akan menggantung di `offered` selamanya, dan Anda menemukan riwayat
     * yang hilang tanpa jejak.
     */
    private function capacityRefusal(string $sender): ?string
    {
        $pending = PushJob::query()
            ->where('direction', PushJob::DIRECTION_INBOUND)
            ->where('state', PushJob::STATE_OFFERED);

        if ((clone $pending)->where('peer_endpoint_id', $sender)->count() >= self::MAX_PENDING_PER_SENDER) {
            return __('dnode::errors.too_many_offers_from_sender', ['max' => self::MAX_PENDING_PER_SENDER]);
        }

        if ($pending->count() >= self::MAX_PENDING_TOTAL) {
            return __('dnode::errors.too_many_offers_total', ['max' => self::MAX_PENDING_TOTAL]);
        }

        return null;
    }

    private function reply(string $peer, string $jobId, string $type, string $id, ?string $reason): void
    {
        $this->p2p->mailboxSend($peer, DNodeMailbox::APP, $type, $id, array_filter([
            'job_id' => $jobId,
            'reason' => $reason,
        ], fn ($v) => $v !== null));
    }
}
