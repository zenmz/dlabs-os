<?php

namespace DLabs\DMarketLicensingKit\Issuance;

/**
 * Antrean pengajuan cert yang menunggu tanda tangan Root Council.
 *
 * Kontraknya tinggal di kit, implementasinya milik plugin `DMarketOps`
 * (`EloquentSigningRequestQueue`). Plugin pemilik key (DMarketReseller,
 * DMarketReleasePublishing) mengajukan cert lewat interface ini, BUKAN lewat
 * HTTP ke `/api/plugins/dmarket-ops/requests` — panggilan HTTP dari dalam PHP
 * akan menabrak CSRF/`Sec-Fetch-Site` (gotcha yang sudah pernah menggigit repo
 * ini), kehilangan transaksi, dan menggandakan penanganan error.
 *
 * Karena tiap plugin adalah paket mandiri yang bisa diinstall terpisah,
 * pemanggil WAJIB memeriksa `app()->bound(SigningRequestQueue::class)` dulu dan
 * menurunkan diri dengan anggun kalau DMarketOps tak terpasang di node ini.
 */
interface SigningRequestQueue
{
    /**
     * @return array{request_id: string, cert_type: string, cert_id: string, holder_pubkey: string, status: string}
     *
     * @throws SigningRequestConflictException cert_id sudah punya request pending/issued
     */
    public function enqueue(SigningRequestDraft $draft): array;
}
