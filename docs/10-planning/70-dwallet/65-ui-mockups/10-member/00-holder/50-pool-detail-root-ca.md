# Mockup — Detail Pool & Verifikasi Root CA

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#root-ca-cert-lifecycle-masa-berlaku--auto-renewal).
> Rujukan: [`../../../20-trust-architecture.md`](../../../20-trust-architecture.md#dlabs-sebagai-root-ca--pengesah-tunggal-pool),
> [`../../../28-pool-boundary.md`](../../../28-pool-boundary.md).

## Role & konteks

Layar ini adalah **viewer** milik member biasa — muncul saat badge `✓ DLabs` di
layar lain di-tap. Interface = window plugin DWallet. Isinya **read-only**: member
memverifikasi status trust poolnya (siapa issuer/custodian/assayer, apakah pool
disahkan Root CA, kapan cert berlaku sampai, apakah auto-renewal aman). Member
**tidak** melakukan aksi governance di sini; kalau cert sudah expired, tombol
"Minta Reissue Manual" cuma menautkan ke layar governance yang berwenang.

Root CA cert berlaku **12 bulan** dengan **auto-renewal berbasis threshold** —
begitu `not_after` lewat tanpa reissue, isolasi adalah **hard cutoff** (pool lain
menolak rantai cert seketika). Yang hilang saat expired hanya kemampuan
settlement lintas pool; kendali pool (transfer, mint, membership) tetap di
governance root pool. Lihat
[`../../../20-trust-architecture.md`](../../../20-trust-architecture.md#masa-berlaku-dan-auto-renewal-cert).

## State `active` — disahkan & renewal aman

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Detail Pool                             │
├──────────────────────────────────────────────────────────┤
│  Komunitas Arisan Emas Bandung                             │
│                                                            │
│  ┌─ Status Root CA ───────────────────────────────────┐  │
│  │  ✅ Disahkan DLabs Root CA                           │ │
│  │  Genesis ditandatangani : 14 Jan 2026               │ │
│  │  Sertifikat             : root-ca-cert_2026_003     │ │
│  │  Berlaku sampai         : 14 Jan 2027               │ │
│  │  Auto-renewal : ✓ threshold fee 90 hari terpenuhi   │ │
│  │    (akan reissue otomatis, tanpa fee tambahan)      │ │
│  └────────────────────────────────────────────────────┘ │
│                                                            │
│  ┌─ Certificate pool ─────────────────────────────────┐  │
│  │  Governance root : gov_pubkey_bdg_2026              │ │
│  │  Issuer          : koperasi-bandung.id              │ │
│  │  Custodian       : Brankas Utama Bandung            │ │
│  │  Assayer         : assayer_cert_2026_014            │ │
│  └────────────────────────────────────────────────────┘ │
│                                                            │
│  Asset spec  : gold-995 (minimum fineness 995 ppm)        │
│  Fee policy  : policy_v3_2026                             │
│  TrustDirectory checkpoint : 3 menit lalu (fresh)         │
│                                                            │
│                            [ Lihat Reserve Coverage → ]   │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: monitoring sisi renewal (threshold lolos vs belum, per-pool) bukan
tampilan member — itu dashboard DLabs renewal-signer, lihat
[`../../30-dlabs/30-renewal-signer/00-renewal-dashboard.md`](../../30-dlabs/30-renewal-signer/00-renewal-dashboard.md).

## State — belum/tidak disahkan Root CA

```text
│  ┌─ Status Root CA ───────────────────────────────────┐  │
│  │  ⚠ BELUM disahkan DLabs Root CA                     │ │
│  │  Pool ini berjalan teknis tapi TERISOLASI dari      │ │
│  │  settlement network — tidak bisa exchange dengan    │ │
│  │  pool lain yang disahkan Root CA.                   │ │
│  └────────────────────────────────────────────────────┘ │
```

## State `renewal_window` — menjelang expired, threshold belum terpenuhi

```text
│  ┌─ Status Root CA ───────────────────────────────────┐  │
│  │  ⚠ Berlaku sampai: 3 Ags 2026 (12 hari lagi)        │ │
│  │  Threshold auto-renewal fee 90 hari terakhir BELUM  │ │
│  │  terpenuhi — cert akan expired tanpa reissue        │ │
│  │  otomatis.                                          │ │
│  │  Kendali pool tetap di governance root; yang hilang │ │
│  │  cuma kemampuan exchange lintas pool setelah expired.│ │
│  └────────────────────────────────────────────────────┘ │
```

## State `expired_isolated` — cert lewat `not_after`

```text
│  ┌─ Status Root CA ───────────────────────────────────┐  │
│  │  ⛔ Cert EXPIRED sejak 14 Jan 2027                   │ │
│  │  Pool ini sekarang identik pool belum-disahkan —    │ │
│  │  terisolasi dari settlement network.                │ │
│  │  Operasi internal (transfer, mint, membership)      │ │
│  │  TIDAK terganggu — sepenuhnya dikendalikan          │ │
│  │  governance root pool, bukan DLabs.                 │ │
│  │                          [ Minta Reissue Manual → ] │ │
│  └────────────────────────────────────────────────────┘ │
```

Catatan UX: "Minta Reissue Manual" **bukan** aksi member — tombol ini hanya
menautkan ke layar governance yang berwenang mengajukannya,
[`../../20-pool/00-governance-root/60-reissue-request.md`](../../20-pool/00-governance-root/60-reissue-request.md).
Member biasa yang membukanya akan melihat status pengajuan, bukan form
penandatanganan. Transisi `renewal_window → expired_isolated` bukan degradasi
bertahap dengan grace — begitu `not_after` lewat, verifikasi kriptografis pool
lain menolak rantai cert seketika.
