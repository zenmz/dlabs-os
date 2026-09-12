<?php

namespace App\Events;

use Illuminate\Foundation\Events\Dispatchable;

/**
 * Dipancarkan `AuthorityIngestPipeline` tepat sesudah sebuah AuthorityEvent
 * `cert-revoke` tersimpan VALID — dari jalur mana pun ia datang (feed lisensi,
 * catch-up, ceremony/CLI lokal, atau promosi baris yang tadinya quarantined).
 *
 * Gunanya membalik arah dependensi: `Licensing\Store` tak boleh tahu soal
 * katalog/paket, padahal artefak dua lapisan itulah yang harus lenyap saat cert
 * dicabut. Listener di paket DMarket yang menyambungkannya — lapisan itu tinggal di paket
 * yang bisa saja tak terpasang.
 *
 * Tidak di-broadcast: ini kerja bersih-bersih server-side, bukan kabar untuk
 * browser (perubahan yang terlihat user sudah lewat EntitlementChanged).
 */
class CertRevoked
{
    use Dispatchable;

    public function __construct(public string $certId) {}
}
