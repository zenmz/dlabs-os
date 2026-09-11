# Mockup — State Transfer (Queued & Rejected)

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#transfer-intra-pool).
> Rujukan: [`../../../35-transaction-protocol.md`](../../../35-transaction-protocol.md#retry-dan-ambiguous-result),
> [`../../../35-transaction-protocol.md`](../../../35-transaction-protocol.md#offline).

Sesudah holder menandatangani intent di
[`65-transfer-fee-sign.md`](65-transfer-fee-sign.md), transfer tidak selalu
langsung `Committed`. Dua cabang non-happy-path ini yang digambar di sini:

- **`Queued`** — issuer tidak terjangkau saat pengiriman. Wallet menahan intent
  yang sudah disign dan mengirim ulang **`intent_id` yang sama** begitu issuer
  online. Offline **hanya** boleh mengantre, tidak pernah memberi finalitas.
- **`Rejected`** — issuer menerima intent tetapi menolaknya (balance kurang,
  signature/binding invalid, atau policy). Ini keputusan otoritatif, bukan
  timeout.

Prinsip protokol yang mendasari (tidak boleh diregresi): **timeout tidak boleh
membuat intent baru** — client meng-*query*/retry `intent_id` yang sama sampai
menerima receipt atau rejection otoritatif
([`../../../35-transaction-protocol.md`](../../../35-transaction-protocol.md#retry-dan-ambiguous-result)).

## State `Queued` — issuer offline, menunggu online

Banner menjelaskan bahwa transfer belum terkirim ke issuer, hanya diantre lokal.
Tidak ada klaim "berhasil". `intent_id` ditampilkan supaya jelas retry aman.

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Kirim · Utama (Komunitas Bandung)        │
├──────────────────────────────────────────────────────────┤
│  ⋯ Diantre — menunggu issuer online                        │
│                                                            │
│  ┌────────────────────────────────────────────────────┐  │
│  │  📢 Issuer koperasi-bandung.id belum terjangkau.     │  │
│  │     Transfer kamu SUDAH ditandatangani dan disimpan  │  │
│  │     di device ini, tapi BELUM sampai ke issuer.      │  │
│  │     Wallet akan mengirim ulang otomatis saat issuer  │  │
│  │     online — memakai intent_id yang sama, jadi tidak │  │
│  │     akan tergandakan.                                │  │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  ↑ Kirim ke Budi Santoso              1.000.000 fine mg    │
│    Total debit (termasuk fee)         1.008.500 fine mg    │
│                                                            │
│  intent_id : intent_7b1c…   (tetap saat retry)             │
│  Status    : Queued  ·  percobaan kirim berikutnya ⟳       │
│                                                            │
│  ⚠ Ini BUKAN bukti settlement. Saldo baru berubah setelah  │
│    issuer commit dan receipt tervalidasi.                  │
│                                                            │
│                  [ Batalkan (belum terkirim) ]  [ Retry ⟳ ]│
╰──────────────────────────────────────────────────────────╯
```

Catatan penting untuk `Queued`:

- **Offline hanya mengantre.** Draft boleh dibuat offline, tetapi directory/
  checkpoint penerima harus masih dalam *freshness window*; issuer bisa meminta
  re-sign kalau member/policy/head sudah berubah saat akhirnya terkirim
  ([`../../../35-transaction-protocol.md`](../../../35-transaction-protocol.md#offline)).
- **Batal masih aman** selama masih `Queued` (belum sampai issuer) — nilainya
  belum terkunci di ledger. Begitu masuk `Validating`/`Committed`, jalur ini
  tidak berlaku lagi.
- Retry mengirim **intent yang sama**, bukan intent baru. Tidak ada risiko
  double-spend dari menekan Retry berkali-kali.

## State `Rejected` — issuer menolak (otoritatif)

Berbeda dari `Queued`: intent **sampai** ke issuer, divalidasi, dan ditolak.
Banner menyebut alasan konkret. Holder bisa memperbaiki dan menyusun ulang,
tapi intent lama tidak akan tiba-tiba jadi committed.

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Kirim · Utama (Komunitas Bandung)        │
├──────────────────────────────────────────────────────────┤
│  ✕ Transfer ditolak issuer                                 │
│                                                            │
│  ↑ Kirim ke Budi Santoso              1.000.000 fine mg    │
│  intent_id : intent_7b1c…   ·   Status: Rejected           │
│                                                            │
│  ┌─ Alasan penolakan ───────────────────────────────────┐ │
│  │  ⛔ Saldo tidak cukup setelah lock                     │ │
│  │     Butuh 1.008.500 fine mg, tersedia 900.000.        │ │
│  │     Kurangi jumlah atau tunggu saldo masuk.           │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  Tidak ada saldo yang terpotong. Kamu bisa susun ulang.    │
│                                                            │
│                        [ Tutup ]   [ Susun Ulang → ]       │
╰──────────────────────────────────────────────────────────╯
```

Variasi alasan reject (banner sama, isi berbeda) — dipetakan dari validasi
issuer di
[`../../../35-transaction-protocol.md`](../../../35-transaction-protocol.md#validasi-issuer)
dan [`#identity-mismatch`](../../../35-transaction-protocol.md#identity-mismatch):

```text
│  ⛔ Signature / binding invalid                             │
│     Spend key tidak cocok dengan binding aktif, atau        │
│     member/binding suspended. Coba recovery bila key hilang.│
```

```text
│  ⛔ Ditolak oleh policy                                     │
│     account_seq tidak urut, intent kedaluwarsa, atau        │
│     penerima hanya memberi pubkey tanpa binding.           │
```

## Catatan UX

- **Pisahkan tegas "belum sampai" (Queued) dari "ditolak" (Rejected).** Yang
  pertama masih bisa berhasil sendiri saat issuer online; yang kedua sudah
  final dan butuh aksi holder.
- **Jangan pernah menampilkan "berhasil" dari ack jaringan.** Baik `Queued`
  maupun `Validating` bukan settlement — status `Committed` hanya muncul setelah
  receipt tervalidasi ([`75-transaction-receipt.md`](75-transaction-receipt.md)).
- Sisi issuer yang melakukan sequencing/validasi/penolakan ada di
  [`../../20-pool/10-issuer/30-transfer-finalize.md`](../../20-pool/10-issuer/30-transfer-finalize.md).
- Kalau penyebabnya fork issuer (bukan penolakan biasa), yang tampil adalah
  banner suspension dari
  [`../../00-shared/20-incident-banner.md`](../../00-shared/20-incident-banner.md),
  bukan layar Rejected ini.
