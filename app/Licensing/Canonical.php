<?php

namespace App\Licensing;

/**
 * Canonical encoding + hashing + ed25519 sign/verify untuk seluruh struct
 * lisensi. Satu implementasi tunggal dipakai oleh Cert/Governance/License/
 * Package supaya byte yang ditandatangani identik di setiap tempat
 * (invariant WAJIB di 05-design-invariants.md).
 *
 * Implementasinya sendiri **domain-netral** dan tinggal di
 * {@see \App\Support\Canonical}, karena subsistem kedua
 * (ledger logam `app/Wallet/`) membutuhkan primitif yang persis sama. Kelas ini
 * dipertahankan sebagai nama yang sudah dipakai ~39 berkas di jalur licensing —
 * API-nya identik, tak ada perilaku yang berubah.
 *
 * Yang sengaja TIDAK ikut netral: {@see DomainSeparation}. Tag domain & kosakata
 * `object_type` justru harus terpisah per subsistem — itu mekanisme yang
 * mencegah signature DMarket dipakai ulang sebagai objek DWallet dan sebaliknya.
 */
final class Canonical extends \App\Support\Canonical {}
