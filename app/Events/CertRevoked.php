<?php

namespace App\Events;

use Illuminate\Foundation\Events\Dispatchable;

/**
 * Dipancarkan `AuthorityIngestPipeline` tepat sesudah sebuah AuthorityEvent
 * `cert-revoke` tersimpan VALID — dari jalur mana pun ia datang (feed lisensi,
 * catch-up, ceremony/CLI lokal, atau promosi baris yang tadinya quarantined).
 *
 * Gunanya membalik arah dependensi: `Licensing\Store` tak boleh tahu soal
 * `Catalog`/`Package` (arah hari ini Catalog → Store), padahal artefak dua
 * lapisan itulah yang harus lenyap saat cert dicabut. Listener
 * `App\Listeners\PurgeRevokedCertArtifacts` yang menyambungkannya.
 *
 * Tidak di-broadcast: ini kerja bersih-bersih server-side, bukan kabar untuk
 * browser (perubahan yang terlihat user sudah lewat EntitlementChanged).
 */
class CertRevoked
{
    use Dispatchable;

    public function __construct(public string $certId) {}
}
