# Mockup — Buat Wallet (Onboarding)

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#wallet-activation).
> Rujukan: [`../../../12-wallet-creation.md`](../../../12-wallet-creation.md),
> [`../../../10-identity-and-trust-net.md`](../../../10-identity-and-trust-net.md).

## Role & konteks

Layar ini dipakai **member yang sudah punya `MembershipCert`** tapi belum punya
wallet di pool ini. Interface = window plugin DWallet. Stepper 4 langkah memandu
dari pilih pool sampai wallet aktif dengan saldo 0. Poin desain kunci: **tiga
signing key (`master_key`, `spend_key`, `recovery_key`) dibuat lokal dan tidak
pernah meninggalkan device**, dan **tombol "Selesai" nonaktif sampai test restore
backup berhasil** — sesuai [`../../../12-wallet-creation.md`](../../../12-wallet-creation.md#backup-dan-restore).
Wallet baru selalu bersaldo 0; mint/transfer masuk adalah proses terpisah.

State machine aktivasi: `local_only → pending_trust → pending_issuer →
active_zero_balance`. Sisi issuer (terbitkan `WalletBindingCert` + `account_open`)
ada di [`../../20-pool/10-issuer/00-account-binding-open.md`](../../20-pool/10-issuer/00-account-binding-open.md).

## Langkah 1 — pilih pool & introducer

Pool yang genesis-nya belum disahkan Root CA tetap muncul (siapa pun bisa
menjalankan pool secara teknis), tapi diberi warning: wallet di situ terisolasi
dari settlement network — lihat
[`../../../20-trust-architecture.md`](../../../20-trust-architecture.md#dlabs-sebagai-root-ca--pengesah-tunggal-pool).

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Buat Wallet                             │
├──────────────────────────────────────────────────────────┤
│   Langkah 1 dari 4  ─●───○───○───○─                       │
│                                                            │
│   Pilih Pool                                               │
│   ┌────────────────────────────────────────────────────┐ │
│   │ ◉ Komunitas Arisan Emas Bandung                     │ │
│   │   Issuer: koperasi-bandung.id · Root CA: ✓ DLabs    │ │
│   │   Asset: gold-995                                    │ │
│   │                                                      │ │
│   │ ○ Koperasi Perak Jogja                               │ │
│   │   Issuer: kop-jogja.id · Root CA: ✓ DLabs           │ │
│   │   Asset: silver-999                                  │ │
│   │                                                      │ │
│   │ ○ Pool Eksperimen                                    │ │
│   │   ⚠ Root CA: belum disahkan — terisolasi dari network│ │
│   └────────────────────────────────────────────────────┘ │
│                                                            │
│   Kamu belum jadi member pool ini.                         │
│   Perlu 2 introducer aktif untuk gabung.                   │
│   Introducer  [ Rani ▾ ]   [ Dedi ▾ ]                     │
│                                                            │
│                                      [ Batal ]  [ Lanjut → ]│
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: kalau user sudah member pool terpilih, blok introducer disembunyikan
dan langkah lompat ke pembuatan key (alur "wallet tambahan" ada di file
tersendiri, [`40-add-wallet.md`](40-add-wallet.md)). Memilih pool
belum-disahkan memunculkan konfirmasi eksplisit sebelum lanjut.

## Langkah 2 — konfirmasi endorsement

Ringkas: menunggu 2 introducer + issuer sebelum key dibentuk (state
`pending_trust → pending_issuer`).

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Buat Wallet                             │
├──────────────────────────────────────────────────────────┤
│   Langkah 2 dari 4  ─●───●───○───○─                       │
│                                                            │
│   Menunggu endorsement TrustNet                           │
│   ✓ Rani menandatangani binding                           │
│   ⋯ Menunggu Dedi                                         │
│   ⋯ Menunggu validasi issuer                              │
│                                                            │
│   ⓘ Key wallet baru dibuat setelah issuer menyetujui.      │
│                                          [ ← Kembali ]     │
╰──────────────────────────────────────────────────────────╯
```

## Langkah 3 — key generation lokal

Setelah endorsement disetujui. Tiga key dibuat dari OS CSPRNG, di-encrypt (OS
secure storage / Argon2id+XChaCha20-Poly1305), dan **tidak pernah** dikirim
keluar — lihat [`../../../12-wallet-creation.md`](../../../12-wallet-creation.md#2-generate-entropy-dan-key-lokal).

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Buat Wallet                             │
├──────────────────────────────────────────────────────────┤
│   Langkah 3 dari 4  ─●───●───●───○─                       │
│                                                            │
│   Membuat key wallet secara lokal…                        │
│                                                            │
│   ✓ master_key    dibuat (device ini)                     │
│   ✓ spend_key     dibuat (device ini)                     │
│   ✓ recovery_key  dibuat (device ini)                     │
│   ✓ account_id    dihitung                                │
│   ⋯ menunggu tanda tangan issuer (WalletBindingCert)…      │
│                                                            │
│   🔒 Private key tidak pernah meninggalkan device kamu.     │
│                                                            │
│   Label wallet  [ Utama                                 ]  │
│                                                            │
│                                          [ ← Kembali ]     │
╰──────────────────────────────────────────────────────────╯
```

## Langkah 4 — aktivasi + backup wajib & test restore

Wallet sudah aktif (`active_zero_balance`), tapi tombol "Selesai" sengaja
nonaktif sampai **test restore** berhasil — backup tanpa terbukti bisa dipulihkan
sama saja tidak ada.

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Buat Wallet                             │
├──────────────────────────────────────────────────────────┤
│   Langkah 4 dari 4  ─●───●───●───●─                       │
│                                                            │
│   ✅ Wallet "Utama" aktif — saldo awal 0 fine mg           │
│      account_id  acc_7b2e…9f0                              │
│                                                            │
│   Wajib: backup recovery package                          │
│   ┌────────────────────────────────────────────────────┐ │
│   │  📦  recovery-utama-2026-07-25.dlbackup             │ │
│   │      [ Unduh ]      [ Salin ke clipboard ]          │ │
│   │  Berisi master/recovery material, pool id, account  │ │
│   │  id, binding refs — bukan saldo.                    │ │
│   └────────────────────────────────────────────────────┘ │
│                                                            │
│   Sebelum lanjut, kami perlu memastikan backup ini valid: │
│   [ Test Restore Sekarang ]      ○ belum diuji            │
│                                                            │
│                          [ Selesai ]  (nonaktif sampai     │
│                                        test restore ✓)     │
╰──────────────────────────────────────────────────────────╯
```

Setelah test restore sukses:

```text
│   [ Test Restore Sekarang ]      ✓ backup terverifikasi    │
│                                          [ Selesai ]        │
```

## Edge state — registration gagal (idempotensi)

Kalau key lokal berhasil dibuat tapi registration ke issuer gagal, wallet tetap
`local_only`; retry memakai `request_id` yang sama, bukan bikin account baru
(regenerate `account_id` diam-diam = wallet lain).

```text
│  ⚠ Registrasi belum tuntas — koneksi ke issuer terputus.   │
│    Key sudah aman di device ini (status: local_only).       │
│    [ Coba Lagi ]   [ Hapus Draft (butuh keputusan backup) ] │
```

Catatan UX: variasi state lengkap ada di
[`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#wallet-activation).
Selesai → masuk [`20-dashboard.md`](20-dashboard.md).
