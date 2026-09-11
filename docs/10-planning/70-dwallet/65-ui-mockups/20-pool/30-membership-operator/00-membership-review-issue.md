# Mockup — Review & Terbitkan Membership

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#membership-join-sebelum-wallet).
> Rujukan: [`../../../10-identity-and-trust-net.md`](../../../10-identity-and-trust-net.md#membentuk-member-sebelum-membuat-wallet).

Layar ini sisi **membership operator** dari alur join. Calon sudah mengisi profil
([`../../10-member/00-holder/00-membership-join.md`](../../10-member/00-holder/00-membership-join.md))
dan dua introducer sudah menandatangani endorsement
([`../../10-member/10-introducer/00-endorse-member.md`](../../10-member/10-introducer/00-endorse-member.md)).
Yang tersisa: keputusan manusia — apakah orang ini diterima jadi member. Operator
memverifikasi bahwa 2 endorsement valid (bukan dari akun yang sama, introducer
memang member aktif) dan evidence profil masuk akal, lalu menerbitkan
`MembershipCert` → member `active`, atau menolak dengan alasan. Interface **console
operator**; keputusan di sini gerbang sebelum member bisa bikin wallet.

## Queue MembershipRequest

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Antrean Keanggotaan            │
├──────────────────────────────────────────────────────────┤
│  Pool: Komunitas Bandung                                   │
│  Filter: [ menunggu review ▾ ]           3 permohonan       │
│                                                            │
│  Pemohon            Endorsement   Diajukan      Status      │
│  ─────────────────────────────────────────────────────────  │
│  Sari Wijaya        ✓ 2/2         2 jam lalu   ● siap review │
│  Budi Hartono       ⋯ 1/2         1 hari lalu  ○ menunggu    │
│  Dewi Anggraini     ✓ 2/2         3 jam lalu   ● siap review │
│                                                            │
│  [ Buka review → ]                                          │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: yang `1/2` tidak bisa dibuka untuk terbit cert — operator tak bisa
mendahului endorsement introducer. Statusnya jelas ("menunggu 2/2"), bukan
tombol issue yang disabled tanpa alasan.

## Panel verifikasi — 2 endorsement + evidence

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Review: Sari Wijaya            │
├──────────────────────────────────────────────────────────┤
│  ┌─ Profil pemohon ─────────────────────────────────────┐ │
│  │  Nama tampilan:  Sari Wijaya                          │ │
│  │  Master pubkey:  ed25519:9f3a…c210                    │ │
│  │  Evidence:  [ 📷 KTP ]  [ 📄 surat rekomendasi RT ]    │ │
│  └───────────────────────────────────────────────────┘   │
│                                                            │
│  ┌─ Endorsement (2/2) ──────────────────────────────────┐ │
│  │  ✓ Ahmad Fauzi     member sejak 2025 · sign valid      │ │
│  │  ✓ Rina Melati     member sejak 2024 · sign valid      │ │
│  │  ✓ Dua introducer berbeda (bukan akun sama)  ✓         │ │
│  └───────────────────────────────────────────────────┘   │
│                                                            │
│  Catatan operator: [ ................................... ] │
│                                                            │
│         [ ✕ Tolak ]        [ ✍ Terbitkan MembershipCert ]  │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: cek "dua introducer berbeda" ditegaskan eksplisit sebagai baris
✓ tersendiri — ini invarian trust-net (2 endorsement dari akun yang sama tidak
sah). Evidence dibuka sebagai lampiran, bukan diverifikasi otomatis oleh sistem:
kripto tidak membuktikan orangnya nyata, manusia operator yang menilai.

## MembershipCert terbit — member active

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Review: Sari Wijaya            │
├──────────────────────────────────────────────────────────┤
│  ✅ MembershipCert diterbitkan — Sari Wijaya kini active    │
│                                                            │
│  cert_id:   mcert_2026-07-25-031                           │
│  Berlaku:   sejak 25 Jul 2026                              │
│  Status member:  active                                    │
│                                                            │
│  Pemohon kini bisa membuat wallet pertamanya.              │
│                                          [ Kembali ke antrean ] │
╰──────────────────────────────────────────────────────────╯
```

## Tolak permohonan — dengan alasan bertanda tangan

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Tolak Permohonan               │
├──────────────────────────────────────────────────────────┤
│  Pemohon: Budi Hartono                                     │
│                                                            │
│  Alasan (wajib):                                           │
│  ( ) Evidence profil tidak memadai                         │
│  (•) Endorsement diragukan / dicurigai kolusi              │
│  ( ) Lainnya: [ ................................. ]        │
│                                                            │
│  ⚠ Penolakan dicatat sebagai event bertanda tangan —       │
│    bukan penghapusan diam-diam. Pemohon bisa mengajukan     │
│    ulang dengan endorsement/evidence baru.                 │
│                                                            │
│                     [ Batal ]   [ ✍ Konfirmasi Tolak ]     │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: alasan wajib dipilih; penolakan tanpa alasan tak bisa disubmit.
Framing "bukan penghapusan diam-diam" penting — konsisten dengan prinsip klaster
bahwa temuan/keputusan jadi event baru yang bisa diaudit, bukan mutasi histori.

## Kelola status member

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Kelola Member                  │
├──────────────────────────────────────────────────────────┤
│  Member: Rudi Salim   (mcert_2025-11-004)                  │
│  Status saat ini:  ● active                                │
│                                                            │
│  Ubah status:                                              │
│  ( ) pending      — belum lengkap / ditahan                │
│  (•) active       — anggota penuh                          │
│  ( ) suspended    — dibekukan sementara (histori tetap)    │
│  ( ) exited       — keluar / mengundurkan diri             │
│                                                            │
│  ⚠ Suspend/exit member yang punya wallet aktif TIDAK        │
│    menghapus saldo — itu ranah governance/recovery.         │
│    Lihat ../00-governance-root/40-member-suspension.md.    │
│                                                            │
│                     [ Batal ]   [ ✍ Simpan perubahan ]     │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: batas peran ditegaskan — membership operator mengubah **status
keanggotaan** (identitas/trust-net), bukan menyentuh saldo. Suspend member yang
memegang wallet dengan balance diarahkan ke jalur governance, supaya operator
tidak jadi jalan pintas untuk membekukan aset seseorang.
