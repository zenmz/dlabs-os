<?php

namespace App\Plugins\DNode\Listeners;

use App\Events\P2pInboundEvent;
use App\Plugins\DNode\Jobs\InstallPushedPackageJob;
use App\Plugins\DNode\Models\PushJob;
use App\Plugins\DNode\Support\DNodeMailbox;
use App\Plugins\DNode\Support\PackageOffer;
use App\Plugins\DNode\Support\PackagePush;
use App\Services\P2pService;
use Illuminate\Support\Facades\Log;
use Throwable;

/**
 * Pendengar sisi-server paket ini — WAJIB ada, bukan pilihan (ADR-205):
 * `php artisan p2p:listen` menguras dan meng-ACK inbox daemon untuk SEMUA `app`, jadi
 * pendengar yang cuma hidup di browser kehilangan kirimannya secara permanen begitu
 * tab ditutup. Tawaran paket justru paling sering mendarat saat tak ada tab terbuka.
 *
 * Tak satu pun frame di sini bisa MEMBERI izin. Yang paling jauh dilakukan
 * `install-request` adalah melahirkan baris `offered`; yang menggerakkannya cuma
 * keputusan yang diambil di layar mesin ini.
 */
class DNodeMailboxListener
{
    public function __construct(
        private readonly PackageOffer $offers,
        private readonly PackagePush $push,
        private readonly P2pService $p2p,
    ) {}

    public function handle(P2pInboundEvent $event): void
    {
        $payload = $event->payload;

        if (($payload['type'] ?? null) !== 'mailbox' || ($payload['app'] ?? null) !== DNodeMailbox::APP) {
            return;
        }

        $sender = (string) ($payload['sender'] ?? '');
        $msgType = (string) ($payload['msg_type'] ?? '');
        $body = $this->decode($payload['payload'] ?? null);

        if ($sender === '') {
            return;
        }

        try {
            match ($msgType) {
                DNodeMailbox::TYPE_INSTALL_REQUEST => $this->offers->record($sender, $body),
                DNodeMailbox::TYPE_INSTALL_ACCEPT => $this->onAccept($sender, $body),
                DNodeMailbox::TYPE_INSTALL_DECLINE => $this->onDecline($sender, $body),
                DNodeMailbox::TYPE_INSTALL_READY => $this->onReady($sender, $body),
                DNodeMailbox::TYPE_INSTALL_RESULT => $this->onResult($sender, $body),
                // Peer versi lama masih mengirim `adopt-request`. Dibalas penolakan
                // eksplisit, bukan dijatuhkan diam-diam: yang diam membuat pengirim
                // lama menunggu jawaban yang tak akan pernah datang.
                'adopt-request' => $this->rejectAdoption($sender),
                default => null,
            };
        } catch (Throwable $e) {
            // Satu frame rusak tak boleh menjatuhkan koneksi SSE — pola sama dengan
            // listener ingest lisensi/katalog.
            Log::warning('dnode mailbox gagal diproses', [
                'msg_type' => $msgType,
                'sender' => $sender,
                'error' => $e->getMessage(),
            ]);
        }
    }

    /** Sisi PENGIRIM: tawaran diterima → byte baru didorong sekarang. */
    private function onAccept(string $sender, array $body): void
    {
        $job = $this->outbound($sender, $body);

        if (! $job || $job->state !== PushJob::STATE_OFFERED) {
            return;
        }

        $job->forceFill(['state' => PushJob::STATE_ACCEPTED, 'decided_at' => now()])->save();

        $this->push->deliver($job);
    }

    /** Sisi PENGIRIM: ditolak (oleh orang, atau karena tawaran menganggur penuh). */
    private function onDecline(string $sender, array $body): void
    {
        $job = $this->outbound($sender, $body);

        if (! $job || $job->isSettled()) {
            return;
        }

        $this->push->settle($job, PushJob::STATE_DECLINED, isset($body['reason']) ? (string) $body['reason'] : null);
    }

    /** Sisi PENERIMA: byte sudah ada di pengirim & terdorong → pasang. */
    private function onReady(string $sender, array $body): void
    {
        $job = PushJob::firstWhere('job_id', (string) ($body['job_id'] ?? ''));

        if (! $job || $job->peer_endpoint_id !== $sender || $job->direction !== PushJob::DIRECTION_INBOUND) {
            return;
        }

        // Hanya tawaran yang SUDAH diterima di mesin ini yang boleh berlanjut. Tanpa
        // baris ini `install-ready` jadi jalan pintas melewati keputusannya.
        if ($job->state !== PushJob::STATE_ACCEPTED) {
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

        if (! in_array($state, [PushJob::STATE_INSTALLING, PushJob::STATE_DONE, PushJob::STATE_FAILED], true)) {
            return;
        }

        $job->forceFill([
            'state' => $state,
            'reason' => isset($body['reason']) ? (string) $body['reason'] : null,
            'version' => isset($body['version']) ? (string) $body['version'] : $job->version,
        ])->save();

        // Byte tak lagi diandalkan begitu kiriman berhenti bergerak — lepas pin supaya
        // ia kembali jadi kandidat sapu kernel. Melepas pin TIDAK menghapus byte-nya.
        if ($job->isSettled()) {
            $this->p2p->blobPin($job->artifact_sha256, false);
            $this->push->settle($job, $state, $job->reason);
        }
    }

    private function outbound(string $sender, array $body): ?PushJob
    {
        $job = PushJob::firstWhere('job_id', (string) ($body['job_id'] ?? ''));

        if (! $job || $job->peer_endpoint_id !== $sender || $job->direction !== PushJob::DIRECTION_OUTBOUND) {
            return null;
        }

        return $job;
    }

    private function rejectAdoption(string $sender): void
    {
        try {
            $this->p2p->mailboxSend($sender, DNodeMailbox::APP, 'adopt-response', 'adopt-response:'.$sender.':'.time(), [
                'accepted' => false,
                'reason' => __('dnode::errors.adoption_removed'),
            ]);
        } catch (Throwable) {
            // Pengirim tak terjangkau bukan alasan menahan apa pun di sisi ini.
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
