# Root CA — Mockup Ceremony Multisig Dingin DLabs

> Bagian dari klaster [`../../README.md`](../../README.md). **Status: eksplorasi
> konsep, bukan spec final.** Semua layar di folder ini dibayangkan sebagai
> **ceremony console cold** — dijalankan jarang, dari lingkungan terisolasi
> (idealnya mesin offline/air-gapped), oleh kuorum organisasi DLabs yang
> memegang share key Root CA. State lain dirujuk ke
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md).

Folder `00-root-ca/` adalah sudut pandang **DLabs Root CA** — otoritas
sertifikat tunggal yang mengesahkan genesis pool baru dan mensertifikasi signer
operasional (renewal signer, settlement operator). Root CA **bukan operator
harian**: ia tidak sequence block, tidak sign transaksi intra-pool, tidak
mengelola fee, tidak mengadili urusan internal pool. Perannya cuma satu titik
kepercayaan — mengesahkan bahwa `governance pubkey` sebuah pool sah diakui
seluruh network DWallet, lalu mendelegasikan kerja rutin ke key operasional yang
boleh online. Karena setiap aksi Root CA menyentuh key paling privileged di
sistem, layar di sini menonjolkan **kuorum M-of-N** (tidak ada satu klik satu
orang), **verifikasi paket genesis sebelum tanda tangan**, dan **pemisahan
cold/hot** (Root CA dingin cuma mensertifikasi signer, tidak menjalankan cek
rutin sendiri).

## Daftar file (2 layar Root CA)

| # | File | Isi |
|---|---|---|
| 1 | [`00-genesis-signing.md`](00-genesis-signing.md) | Terima genesis package pool, verifikasi kelengkapan + keabsahan governance pubkey, tanda tangani (`genesis_signed`) atau tolak — signing ceremony M-of-N. |
| 2 | [`10-cert-lifecycle.md`](10-cert-lifecycle.md) | Kelola masa berlaku cert (default 12 bln), approve reissue manual saat pool minta, sertifikasi/rotasi signer operasional. |

## Prinsip yang dipegang semua layar di sini

- **M-of-N cold, bukan satu orang.** Tidak ada aksi Root CA yang efektif dengan
  satu tanda tangan; kuorum organisasi wajib terpenuhi tiap ceremony.
- **Mengesahkan, bukan mengoperasikan.** Root CA menandatangani genesis/reissue
  dan mensertifikasi signer — tidak pernah ikut sign `MembershipCert`,
  `IssuerCert`, `WalletBindingCert`, atau transaksi harian pool.
- **Kendali pool tidak pernah pindah ke DLabs.** Menolak/mengexpirekan cert cuma
  memutus `SettlementCommit` lintas-pool; pool tetap jalan teknis di bawah
  governance root-nya sendiri.
- **Cold mensertifikasi hot.** Cek threshold renewal & tanda tangan tiap
  `SettlementCommit` didelegasikan ke signer operasional online — Root CA dingin
  cuma menerbitkan sertifikat yang memberi mereka wewenang.
