# Mockup — Cert Lifecycle & Sertifikasi Signer (Root CA)

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#root-ca-cert-lifecycle-masa-berlaku--auto-renewal).
> Rujukan:
> [`../../../20-trust-architecture.md`](../../../20-trust-architecture.md#masa-berlaku-dan-auto-renewal-cert),
> [`../../../55-governance-recovery-operations.md`](../../../55-governance-recovery-operations.md#kontinuitas-root-ca-dan-governance-root).

Layar ini mengurus **apa yang terjadi pada cert setelah genesis**. Dua kerja
berbeda dikumpulkan di sini karena keduanya butuh key Root CA cold yang sama:
(1) **approve reissue manual** saat pool yang cert-nya expired/isolated minta
resume — permintaannya datang dari sisi governance root di
[`../../20-pool/00-governance-root/60-reissue-request.md`](../../20-pool/00-governance-root/60-reissue-request.md);
(2) **mensertifikasi/rotasi signer operasional** (renewal signer + settlement
operator) yang menjalankan kerja rutin online. Kunci konseptualnya: auto-renewal
**bukan** kerja Root CA — itu dijalankan renewal signer online berbasis threshold
(lihat [`../30-renewal-signer/00-renewal-dashboard.md`](../30-renewal-signer/00-renewal-dashboard.md)).
Root CA cold cuma turun tangan untuk hal yang memang butuh multisig dingin:
reissue manual (fallback saat auto-renewal tidak lolos) dan menerbitkan
sertifikat yang memberi signer operasional wewenangnya.

## Peta cert per status

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Root CA — Cert Lifecycle                   │
├──────────────────────────────────────────────────────────┤
│  Ceremony cold · kuorum DLabs 3-of-5                        │
│                                                            │
│  ┌─ Active — auto-renew ditangani signer operasional (2) ─ ┐ │
│  │  Koperasi Perak Solo    not_after 25 Jul 2027  ✓ sehat  │ │
│  │  Koperasi Bandung       not_after 12 Sep 2026  ✓ sehat  │ │
│  └────────────────────────────────────────────────────┘  │
│  ┌─ Expired / isolated — minta reissue manual (1) ─────── ┐ │
│  │  Paguyuban Emas Kudus   expired 20 Jul 2026            │ │
│  │  ⚠ Permintaan reissue manual masuk dari governance root │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  ℹ Renewal otomatis TIDAK muncul di sini — itu kerja signer   │
│    operasional online, bukan ceremony cold.                  │
│                                                            │
│  [ Approve Reissue Kudus → ]   [ Kelola Signer Operasional ]│
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: pool "active/sehat" sengaja **pasif** di layar Root CA — auto-renew
berjalan tanpa ceremony cold. Yang menuntut aksi cuma pool yang jatuh
expired/isolated dan meminta reissue manual. Ini memvisualkan pemisahan cold/hot:
Root CA cold nyaris tak pernah dibuka untuk renewal rutin.

## Approve reissue manual

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Root CA — Reissue Kudus                    │
├──────────────────────────────────────────────────────────┤
│  Pool: Paguyuban Emas Kudus     status: expired_isolated     │
│  Permintaan: req_reissue_2026_014 (dari governance root pool) │
│                                                            │
│  Kenapa tidak auto-renew:                                   │
│  ⚠ Trailing window 90 hari: fee 6.400 mg < floor 20.000 mg   │
│    (aktivitas pool di bawah cost-recovery — BUKAN incident)  │
│  ✓ Reserve coverage 100% · tidak ada suspension terbuka      │
│                                                            │
│  Reissue manual mengabaikan gate threshold otomatis — ini    │
│  keputusan sadar kuorum, bukan cek angka. Pool tetap kendali  │
│  governance root-nya; DLabs cuma menyambung rantai cert.     │
│                                                            │
│  Cert baru: masa berlaku 12 bulan (not_after 25 Jul 2027)    │
│                                                            │
│  Kuorum 3-of-5:  ✓ Andra  ✓ Bima  ⋯ Citra (kamu)  ○ ○        │
│                                                            │
│               [ Tolak ]  [ ✍ Tanda Tangani Reissue ]        │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: layar menampilkan **kenapa auto-renew gagal** (fee di bawah floor)
dan menegaskan itu **bukan fee incident** — konsisten dengan
[`55-governance-recovery-operations.md`](../../../55-governance-recovery-operations.md#cert-renewal-bukan-fee-incident).
Reissue manual "tidak pernah ditolak permanen" (pool boleh minta kapan saja),
tapi tetap ceremony M-of-N — bukan tombol otomatis. Setelah kuorum penuh, pool
kembali `active` dan bisa `SettlementCommit` lagi.

## Kelola signer operasional (cold mensertifikasi hot)

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Root CA — Signer Operasional               │
├──────────────────────────────────────────────────────────┤
│  Signer yang disertifikasi Root CA (online, machine-bound):  │
│                                                            │
│  ┌─ Renewal signer ───────────────────────────────────── ┐ │
│  │  rensign_02   ✓ active   cert not_after 01 Jan 2027     │ │
│  │  Menjalankan cek threshold + reissue otomatis rutin.    │ │
│  └────────────────────────────────────────────────────┘  │
│  ┌─ Settlement operator ─────────────────────────────── ┐ │
│  │  stlop_01     ✓ active   cert not_after 01 Jan 2027     │ │
│  │  Menandatangani SettlementCommit lintas-pool.          │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  ℹ Signer mati BUKAN insiden Root CA — cuma jeda layanan     │
│    sampai diresertifikasi ulang dari key cold ini.          │
│                                                            │
│         [ Rotasi / Resertifikasi Signer ]  [ Cabut Signer ] │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: layar ini mewujudkan pola cold/hot dari
[`55-governance-recovery-operations.md`](../../../55-governance-recovery-operations.md#kontinuitas-root-ca-dan-governance-root)
— Root CA dingin menerbitkan cert untuk key operasional yang boleh online.
Rotasi/cabut signer juga ceremony M-of-N (share key cold), tapi tidak menyentuh
cert pool mana pun: mengganti settlement operator tidak mengubah keabsahan
genesis pool, cuma siapa yang berwenang menandatangani `SettlementCommit`
ke depan.
