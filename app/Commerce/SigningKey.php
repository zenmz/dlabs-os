<?php

namespace App\Commerce;

/**
 * Kunci penandatangan yang dipakai protokol order — kontrak MINIMAL supaya
 * `App\Commerce\Order\*` tak perlu tahu dari mana materi kuncinya berasal.
 *
 * Implementasi hari ini cuma satu (`DLabs\DMarketLicensingKit\KeyVault\UnlockedKey`,
 * envelope Argon2id + machine-bound), tapi interface ini bukan abstraksi spekulatif:
 * tanpa itu kernel commerce bergantung pada paket yang namanya harfiah "licensing
 * kit" — persis kebalikan dari pemisahan yang sedang dikerjakan, dan vertikal barang
 * fisik nanti mewarisi ketergantungan yang tak ada hubungannya dengan lisensi.
 */
interface SigningKey
{
    public function sign(string $bytes): string;

    /** Public key hex (ed25519) — identitas penandatangan di objek wire. */
    public function publicKey(): string;
}
