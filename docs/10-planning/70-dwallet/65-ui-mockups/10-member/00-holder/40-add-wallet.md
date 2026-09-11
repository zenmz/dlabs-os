# Mockup — Tambah Wallet Baru

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#wallet-activation).
> Rujukan: [`../../../12-wallet-creation.md`](../../../12-wallet-creation.md#5-endorsement-trustnet),
> [`../../../10-identity-and-trust-net.md`](../../../10-identity-and-trust-net.md#walletbindingcert).

## Role & konteks

Layar ini dipakai **member yang sudah aktif** untuk membuat wallet **tambahan**
di pool yang sama (mis. memisah `Usaha` dari `Utama`). Interface = window plugin
DWallet. Beda pokok dari wallet pertama ([`10-wallet-creation.md`](10-wallet-creation.md)):
**tidak perlu 2 introducer lagi** — cukup member signature + issuer approval,
karena identitas member sudah terjamin di TrustNet (lihat baris "Wallet tambahan
member aktif" di [`../../../12-wallet-creation.md`](../../../12-wallet-creation.md#5-endorsement-trustnet)).
Seluruh pool tetap melihat wallet tambahan itu di bawah member yang sama.

Key tetap dibuat lokal (master/spend/recovery baru per wallet), dan backup + test
restore tetap wajib — bagian itu identik alur wallet pertama, jadi tidak digambar
ulang di sini; layar lanjut ke langkah backup [`10-wallet-creation.md`](10-wallet-creation.md#langkah-4--aktivasi--backup-wajib--test-restore).

## Form tambah wallet

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Tambah Wallet                           │
├──────────────────────────────────────────────────────────┤
│  Pool: Komunitas Arisan Emas Bandung  (sudah member aktif) │
│  Member: Om Dud · member_8f3a…c21                          │
│                                                            │
│  Label wallet baru  [ Tabungan Anak                     ]  │
│                                                            │
│  ┌────────────────────────────────────────────────────┐  │
│  │ 🔒 master/spend/recovery key baru dibuat lokal di    │ │
│  │    device ini — tidak dikirim keluar.               │ │
│  │ ✓ Cukup tanda tanganmu + persetujuan issuer.        │ │
│  │   Tanpa 2 introducer lagi (kamu sudah member aktif).│ │
│  └────────────────────────────────────────────────────┘ │
│                                                            │
│                                     [ Batal ]  [ Buat → ] │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: label wallet wajib unik antar wallet milik member (biar tab dashboard
tidak ambigu). Tombol "Buat" nonaktif sampai label terisi.

## Proses — key + binding

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Tambah Wallet                           │
├──────────────────────────────────────────────────────────┤
│  Membuat "Tabungan Anak"…                                 │
│                                                            │
│  ✓ master_key / spend_key / recovery_key dibuat (lokal)   │
│  ✓ account_id dihitung                                    │
│  ✓ member_signature dibuat                                │
│  ⋯ menunggu approval + WalletBindingCert dari issuer…      │
│                                                            │
│  🔒 Private key tidak pernah meninggalkan device kamu.     │
╰──────────────────────────────────────────────────────────╯
```

## Selesai — aktif, saldo 0

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Tambah Wallet                           │
├──────────────────────────────────────────────────────────┤
│  ✅ Wallet "Tabungan Anak" aktif — saldo 0 fine mg         │
│     account_id  acc_a41c…7d2                              │
│                                                            │
│  Wajib backup recovery package sebelum dipakai.           │
│  [ Lanjut ke Backup & Test Restore → ]                    │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: sisi issuer (validasi + terbitkan binding + `account_open`) ada di
[`../../20-pool/10-issuer/00-account-binding-open.md`](../../20-pool/10-issuer/00-account-binding-open.md).
Wallet baru langsung muncul sebagai tab di [`20-dashboard.md`](20-dashboard.md)
setelah backup selesai. Idempotensi & error registration mengikuti aturan yang
sama dengan wallet pertama (retry `request_id`, jangan regenerate `account_id`).
