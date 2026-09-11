<?php

namespace DLabs\DMarketLicensingKit\Issuance;

use App\Licensing\License\LicenseBundle;
use App\Licensing\Store\LicenseTopic;
use App\Services\P2pService;
use RuntimeException;

/**
 * Kirim `LicenseBundle` (payload privat + bukti verifikasi offline) ke satu
 * recipient via mailbox generik kernel (Fase 4) — menutup celah yang
 * dicatat eksplisit sejak Fase 2 (`EntitlementCacheUpdater`) & Fase 3
 * (`LicenseBundleExportCommand`): "pengiriman LicenseBundle lewat mailbox
 * BELUM diwujudkan".
 *
 * `id` mailbox = `event_hash` IssuerEvent utama bundle (content-addressed,
 * BUKAN `license_id`) — sesuai kontrak `40-mailbox.md`: "id harus unik
 * per event/state pesan, bukan per entitas". Tiap issue/renew/revoke/
 * migrate menghasilkan IssuerEvent baru dengan event_hash baru, jadi tiap
 * state lisensi otomatis dapat id mailbox berbeda; resend bundle YANG SAMA
 * (retry manual) otomatis dedupe oleh kernel `(app,id)`.
 *
 * Tidak ada journal/idempotency baru di sini (beda dari Issuance write
 * path Fase 3 yang MEMBUAT event baru) — ini cuma MENGIRIM ULANG event
 * yang sudah ada & valid, kernel mailbox sendiri sudah idempoten.
 */
final class LicenseBundleMailboxSender
{
    public const string MSG_TYPE = 'license-bundle';

    public function __construct(private readonly P2pService $p2p) {}

    public function send(LicenseBundle $bundle, string $recipientEndpointId): void
    {
        $known = collect($this->p2p->listContacts())
            ->contains(fn (array $c) => ($c['endpoint_id'] ?? null) === $recipientEndpointId);

        if (! $known) {
            throw new RuntimeException(
                "Recipient {$recipientEndpointId} belum jadi kontak dikenal (enc_pubkey belum tersedia) — ".
                'tambah kontak dulu sebelum kirim LicenseBundle lewat mailbox.'
            );
        }

        $id = $bundle->event->eventHash();

        $this->p2p->mailboxSend($recipientEndpointId, LicenseTopic::APP, self::MSG_TYPE, $id, $bundle->toArray());
    }
}
