<?php

namespace App\Events;

use Illuminate\Foundation\Events\Dispatchable;

/**
 * Dipancarkan `AuthorityIngestPipeline` tepat sesudah sebuah AuthorityEvent
 * tersimpan VALID — dari jalur mana pun ia datang (feed lisensi, catch-up,
 * ceremony/CLI lokal, atau promosi baris yang tadinya quarantined).
 *
 * Kembaran arah-maju dari {@see CertRevoked}, dan gunanya sama: membalik arah
 * dependensi. Cert governance yang baru tiba bisa MEMBUKA gembok artefak yang
 * menunggunya di lapisan lain (offer/product katalog, release package yang
 * menanti `cert:<release-signer>`), tapi `Licensing\Store` tak boleh tahu
 * lapisan itu ada — apalagi sejak lapisan itu tinggal di paket terpisah yang
 * bisa saja tak terpasang.
 *
 * Tidak di-broadcast: ini kerja server-side, bukan kabar untuk browser.
 */
class AuthorityEventStored
{
    use Dispatchable;

    public function __construct(public string $eventHash, public string $action) {}
}
