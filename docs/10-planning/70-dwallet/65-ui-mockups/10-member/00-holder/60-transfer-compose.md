# Mockup — Susun Transfer (Pilih Penerima)

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#transfer-intra-pool).
> Rujukan: [`../../../35-transaction-protocol.md`](../../../35-transaction-protocol.md#transfer-flow),
> [`../../../10-identity-and-trust-net.md`](../../../10-identity-and-trust-net.md#ux-transaksi).

Layar pertama alur kirim, dibuka holder dari dashboard. Prinsip yang tidak
boleh diregresi: **wallet tidak pernah menampilkan pubkey mentah sebagai
identitas utama.** Penerima selalu dipilih dari TrustDirectory — nama member
plus rantai perkenalan (`introduced_by`) — supaya holder tahu *siapa* yang ia
kirimi, bukan sekadar string kunci. Directory dijamin konsisten lewat
checkpoint bertanda tangan; kalau checkpoint yang dipegang wallet terlalu lama,
resolusi identitas bisa gagal dan transfer ditolak issuer (lihat
[`../../../35-transaction-protocol.md`](../../../35-transaction-protocol.md#identity-mismatch)).

Layar ini murni *compose* (state `Draft`). Rincian fee, toggle unit, dan
tanda tangan intent ada di layar berikutnya
([`65-transfer-fee-sign.md`](65-transfer-fee-sign.md)).

## Cari & pilih penerima dari TrustDirectory

Kotak cari memfilter member pool yang bindingnya aktif. Tiap kandidat
menampilkan siapa yang memperkenalkannya dan wallet label tujuan — dua sinyal
yang membuat holder yakin ia memilih orang yang benar.

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Kirim · Utama (Komunitas Bandung)        │
├──────────────────────────────────────────────────────────┤
│  Kirim kepada:                                             │
│  ┌────────────────────────────────────────────────────┐  │
│  │ 🔍  bud|                                              │  │
│  ├────────────────────────────────────────────────────┤  │
│  │ 👤 Budi Santoso                                       │  │
│  │    Diperkenalkan oleh: Rani, Dedi  ·  Wallet: Usaha   │  │
│  │    member_id: member_4c9a…       binding ✓ aktif      │  │
│  │ ─────────────────────────────────────────────────    │  │
│  │ 👤 Budiman Halim                                      │  │
│  │    Diperkenalkan oleh: (founder)   ·  Wallet: Utama   │  │
│  │    member_id: member_71e2…       binding ✓ aktif      │  │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  ℹ Tidak menemukan orangnya? Penerima harus member pool    │
│    ini dengan binding aktif. Untuk kirim ke pool lain,     │
│    pakai Exchange Lintas Pool → 80-exchange.md             │
╰──────────────────────────────────────────────────────────╯
```

## Penerima terpilih — konfirmasi identitas

Setelah dipilih, kartu penerima diperlihatkan penuh sebelum holder lanjut ke
jumlah. Ini kesempatan terakhir mengoreksi identitas sebelum masuk ke fee &
sign. Tombol lanjut aktif hanya kalau binding penerima valid.

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Kirim · Utama (Komunitas Bandung)        │
├──────────────────────────────────────────────────────────┤
│  Kirim kepada:                                             │
│  ┌────────────────────────────────────────────────────┐  │
│  │ 👤 Budi Santoso                            [ Ganti ] │  │
│  │    Wallet: Usaha  ·  Pool: Komunitas Bandung         │  │
│  │    Diperkenalkan oleh: Rani Wijaya, Dedi Kurniawan   │  │
│  │    Directory checkpoint: chk_2026-07-25-0912 ✓ segar │  │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  Jumlah:  [ 1.000.000            ] fine mg  (≈ 1 gram)     │
│                                          [ Gram ] [ Rupiah ]│
│                                                            │
│  Saldo tersedia: 5.230.000 fine mg                         │
│                                                            │
│                       [ Batal ]   [ Lanjut ke Rincian → ]  │
╰──────────────────────────────────────────────────────────╯
```

## Penerima tidak bisa dipakai — banner + tombol nonaktif

Kalau binding penerima suspended, tidak ditemukan, atau signature directory
tidak konsisten, layar tetap boleh dibuka tetapi tombol lanjut nonaktif dan
banner menjelaskan alasannya. Banner memakai komponen bersama
[`../../00-shared/20-incident-banner.md`](../../00-shared/20-incident-banner.md).

```text
│  ⚠ Wallet Budi Santoso suspended — penerimaan dinonaktifkan.│
│    Histori tetap terlihat, tapi kamu tidak bisa mengirim.   │
│                                    [ Lanjut → ] (disabled)  │
```

```text
│  ⛔ Directory event tidak konsisten — mapping wallet ke      │
│    member tidak bisa diverifikasi. Hubungi issuer.          │
│                                    [ Lanjut → ] (disabled)  │
```

## Catatan UX

- **Directory-first, bukan address-first.** Kotak cari tidak menerima paste
  pubkey mentah sebagai jalur utama; kalaupun ditempel, wallet tetap harus
  meresolusi ke member+binding sebelum mengizinkan lanjut.
- **Wallet sumber jelas di titlebar** ("Utama · Komunitas Bandung") supaya
  holder yang punya beberapa wallet tidak salah pool.
- **Toggle Gram/Rupiah** hanya mengubah tampilan input, bukan nilai yang akan
  disign (lihat [`../../00-shared/10-unit-display-toggle.md`](../../00-shared/10-unit-display-toggle.md)).
- State lain (`Queued` saat issuer offline, `Rejected`) tidak digambar di sini
  — lihat [`70-transfer-states.md`](70-transfer-states.md). Sisi issuer yang
  men-sequence/menolak ada di
  [`../../20-pool/10-issuer/30-transfer-finalize.md`](../../20-pool/10-issuer/30-transfer-finalize.md).
