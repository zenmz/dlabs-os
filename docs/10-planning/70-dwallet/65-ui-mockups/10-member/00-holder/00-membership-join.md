# Mockup — Gabung Komunitas (sebelum Wallet)

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#membership-join-sebelum-wallet).
> Rujukan: [`../../../10-identity-and-trust-net.md`](../../../10-identity-and-trust-net.md#membentuk-member-sebelum-membuat-wallet),
> [`../../../15-threat-model.md`](../../../15-threat-model.md).

## Role & konteks

Ini layar pertama seorang **calon member** — orang yang belum tergabung di pool
manapun dan belum bisa punya wallet. Alur ini terjadi **sebelum**
[`10-wallet-creation.md`](10-wallet-creation.md): tanpa `MembershipCert`, wallet
tidak bisa dibuat. Interface = window plugin DWallet di desktop DLabsOS. Yang
dibuat lokal di sini adalah `member_identity_key` (Ed25519) — beda dari key
wallet mana pun, dan tidak pernah dikirim keluar device. Yang dikirim ke jaringan
cuma `MembershipRequest` (profil + pubkey + proof-of-possession).

Trust dibentuk secara sosial: minimal **2 introducer aktif** menandatangani
endorsement, lalu membership operator memeriksa dan menerbitkan cert. Endorsement
adalah tindakan titik-waktu — kalau nanti introducer keluar, membership tetap
sah (lihat [`../../../10-identity-and-trust-net.md`](../../../10-identity-and-trust-net.md#membershipcert)).

## Form profil

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Gabung Komunitas                        │
├──────────────────────────────────────────────────────────┤
│  Pool: Komunitas Arisan Emas Bandung                        │
│  Asset: gold-995  ·  Issuer: koperasi-bandung.id             │
│                                                            │
│  Nama tampilan       [ Siti Aminah                      ]  │
│  Foto / bukti profil [ 📷 Unggah foto ]  belum ada          │
│  Kontak              [ +62 812-xxxx-xxxx                 ]  │
│                                                            │
│  Pilih 2 introducer aktif dari komunitas ini               │
│  ┌────────────────────────────────────────────────────┐  │
│  │ Introducer 1  [ Rani Wijaya          ▾ ]  ✓ active   │  │
│  │ Introducer 2  [ Dedi Kurniawan       ▾ ]  ✓ active   │  │
│  └────────────────────────────────────────────────────┘  │
│  ⓘ Introducer hanya menjamin bahwa kamu memang dikenal —    │
│    bukan menjamin saldo atau tindakanmu di masa depan.      │
│                                                            │
│  🔒 member_identity_key dibuat lokal di device ini,          │
│     dienkripsi seperti key sensitif lain — tidak dikirim.    │
│                                                            │
│                                      [ Batal ]  [ Ajukan → ] │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: tombol "Ajukan" nonaktif sampai nama, kontak, dan **kedua**
introducer terisi dengan member yang berstatus `active` (introducer `suspended`/
`exited` tidak boleh dipilih). Memilih introducer yang sama dua kali ditolak.

## Status menunggu endorsement

Setelah `MembershipRequest` terkirim, layar berpindah ke mode tunggu. Progress
naik saat tiap introducer menandatangani hash request.

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Gabung Komunitas                        │
├──────────────────────────────────────────────────────────┤
│  Status: Menunggu endorsement introducer                   │
│                                                            │
│  Progress: ●●○  (1 dari 2 introducer)                      │
│                                                            │
│  ✓ Rani Wijaya      sudah menandatangani     25 Jul 10:14  │
│  ⋯ Dedi Kurniawan   menunggu tanda tangan                  │
│                                                            │
│  Setelah 2/2 introducer sign, membership operator akan     │
│  memeriksa identitasmu lalu menerbitkan MembershipCert.    │
│  ⓘ Kamu bisa menutup window ini — status tersimpan.        │
╰──────────────────────────────────────────────────────────╯
```

Tahap berikutnya (2/2 → review operator) ditampilkan sebagai baris progress yang
sama, dengan langkah tambahan "⋯ Menunggu review membership operator". Sisi
introducer ada di [`../10-introducer/00-endorse-member.md`](../10-introducer/00-endorse-member.md);
sisi operator di [`../../20-pool/30-membership-operator/00-membership-review-issue.md`](../../20-pool/30-membership-operator/00-membership-review-issue.md).

## Status ditolak

Membership operator (atau introducer) bisa menolak — mis. tidak yakin identitas
pemohon benar (mitigasi Sybil, lihat baris "Member membuat wallet palsu atas nama
orang lain" di [`../../../15-threat-model.md`](../../../15-threat-model.md)).

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Gabung Komunitas                        │
├──────────────────────────────────────────────────────────┤
│  ✕ Permintaan tidak disetujui                              │
│                                                            │
│  Membership operator tidak dapat memverifikasi identitas.  │
│  Alasan: "Foto profil tidak jelas, mohon unggah ulang."    │
│                                                            │
│  Kamu bisa memperbaiki profil dan mengajukan ulang, atau   │
│  hubungi introducer untuk info lebih lanjut.               │
│                                                            │
│                                        [ Ajukan Ulang ]    │
╰──────────────────────────────────────────────────────────╯
```

## Status disetujui

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Gabung Komunitas                        │
├──────────────────────────────────────────────────────────┤
│  ✅ MembershipCert diterbitkan — kamu resmi member         │
│     Komunitas Arisan Emas Bandung                          │
│                                                            │
│  Member ID     member_8f3a…c21                             │
│  Diperkenalkan Rani Wijaya, Dedi Kurniawan                 │
│  Berlaku sejak 25 Jul 2026                                 │
│                                                            │
│  Langkah berikut: buat wallet pertamamu (saldo awal 0).    │
│                                                            │
│                                  [ Lanjut Buat Wallet → ]  │
╰──────────────────────────────────────────────────────────╯
```

Tombol "Lanjut Buat Wallet" membawa ke [`10-wallet-creation.md`](10-wallet-creation.md).

## Edge state — directory tampering

Kalau event directory tidak konsisten (mapping member tidak bisa diverifikasi),
tampilkan banner tampering bersama alih-alih menerima pengajuan — lihat
[`../../00-shared/20-incident-banner.md`](../../00-shared/20-incident-banner.md#directory-tampering-alert):

```text
│  ⛔ Directory event tidak konsisten terdeteksi — mapping    │
│    member tidak bisa diverifikasi. Hubungi issuer.         │
```

Catatan UX: layar ini tidak pernah menampilkan pubkey mentah sebagai identitas —
selalu nama + relasi introducer. `member_identity_key` yang hilang dipulihkan
lewat guardian/issuer + profile version baru, **bukan** dengan membuat member
kedua diam-diam.
