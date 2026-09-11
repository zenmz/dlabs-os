# Mockup — Endorse Calon Member (Sisi Introducer)

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#membership-join-sebelum-wallet).
> Rujukan: [`../../../10-identity-and-trust-net.md`](../../../10-identity-and-trust-net.md#membershipcert),
> [`../../../55-governance-recovery-operations.md`](../../../55-governance-recovery-operations.md#governance-pool).

Layar ini muncul di app member biasa ketika **calon member memilih kamu sebagai
introducer** saat mengisi form join (sisi calon: holder
[`../00-holder/00-membership-join.md`](../00-holder/00-membership-join.md)).
Kamu tidak mendaftar jadi introducer sepihak — permintaan datang ke kamu, dan
kamu memutuskan menjamin atau menolak. Tanda tanganmu adalah pernyataan
titik-waktu: "aku kenal orang ini secara nyata." Endorsement kamu masuk
directory dan **terlihat seluruh pool** (`endorsement_refs` di `MembershipCert`),
jadi kalau kelak satu introducer menjamin banyak member bermasalah, polanya bisa
terdeteksi dan memicu review governance — bukan pembatalan otomatis, tapi jejak
tanggung jawab tetap melekat pada kamu.

## Notifikasi: permintaan endorsement masuk

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Permintaan Endorsement                   │
├──────────────────────────────────────────────────────────┤
│  👤 Ahmad Fauzi memintamu menjaminnya sebagai member         │
│     Pool: Komunitas Arisan Emas Bandung                      │
│                                                            │
│  Diajukan: 25 Jul 2026, 14:20                                │
│  Introducer diminta: kamu + 1 lainnya (Rani Wijaya)          │
│                                                            │
│                              [ Abaikan ]  [ Tinjau → ]      │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: "Abaikan" tidak sama dengan "Tolak" — mengabaikan hanya menunda
(calon bisa cari introducer lain), sedangkan menolak (di layar berikut)
mengirim sinyal eksplisit. Keduanya tidak membekukan apa pun; calon belum jadi
member.

## Tinjau calon + verifikasi

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Tinjau Calon Member                      │
├──────────────────────────────────────────────────────────┤
│  👤 Ahmad Fauzi                                              │
│     member_identity: pubkey Ed25519 (baru, belum member)     │
│     Kontak: +62 813-xxxx-xxxx                                │
│     Foto/bukti profil: [ Lihat lampiran ]                    │
│                                                            │
│  Yang kamu tanda tangani: hash MembershipRequest ini.        │
│  ┌─ request_hash ─────────────────────────────────────── ┐ │
│  │  a3f9…c210  (proof_of_possession terverifikasi ✓)       │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  ⚠ Endorsement = pernyataan bahwa kamu MENGENAL orang ini    │
│    secara nyata. Kalau tidak yakin, tolak — jangan menjamin  │
│    orang asing.                                             │
│                                                            │
│  ○ Aku kenal Ahmad Fauzi secara langsung / nyata            │
│  ○ Foto & kontak cocok dengan orang yang kumaksud           │
│                                                            │
│                      [ Tolak ]  [ Tanda Tangani Endorsement ] │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: tombol "Tanda Tangani" nonaktif sampai kedua checkbox konfirmasi
dicentang — memaksa introducer sadar bobot tindakannya (mitigasi Sybil, lihat
[`../../../10-identity-and-trust-net.md`](../../../10-identity-and-trust-net.md#membershipcert)).
Yang ditandatangani adalah hash `MembershipRequest`, bukan sekadar klik "setuju".

## Sudah tanda tangan — menunggu introducer lain + operator

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Endorsement Terkirim                     │
├──────────────────────────────────────────────────────────┤
│  ✓ MemberEndorsement kamu untuk Ahmad Fauzi ditandatangani   │
│                                                            │
│  Progress calon: ●●○ (2/2 introducer)                       │
│  ✓ Kamu — ditandatangani                                    │
│  ✓ Rani Wijaya — ditandatangani                             │
│                                                            │
│  ⋯ Berikutnya: membership operator memeriksa lalu            │
│    menerbitkan MembershipCert (sisi operator:               │
│    membership-review-issue).                                 │
│                                                            │
│  📢 Endorsement ini masuk directory dan terlihat pool.        │
│                                          [ Selesai ]         │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: introducer melihat progress kolektif (berapa introducer sudah sign)
tapi keputusan akhir bukan di tangannya — link ke sisi operator
[`../../20-pool/30-membership-operator/00-membership-review-issue.md`](../../20-pool/30-membership-operator/00-membership-review-issue.md)
memperjelas bahwa tanda tangan introducer perlu, tapi tidak cukup sendiri.

## Menolak menjamin

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Tolak Endorsement                        │
├──────────────────────────────────────────────────────────┤
│  ✕ Kamu menolak menjamin Ahmad Fauzi                        │
│                                                            │
│  Alasan (opsional, tidak dibagikan ke calon):               │
│  [ Tidak yakin mengenal orang ini secara langsung  ]        │
│                                                            │
│  Calon akan diberi tahu bahwa satu introducer menolak dan    │
│  bisa memilih introducer lain. Kamu tidak menandatangani     │
│  apa pun.                                                   │
│                                          [ Konfirmasi ]      │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: penolakan tidak menyandera calon — dia bebas mencari penjamin lain.
Alasan bersifat internal (tidak dibocorkan ke calon) untuk menghindari friksi
sosial, tapi tetap tercatat agar governance bisa memeriksa pola bila perlu.
