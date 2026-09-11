# Mockup — Browse Directory Komunitas

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#membership-join-sebelum-wallet).
> Rujukan: [`../../../10-identity-and-trust-net.md`](../../../10-identity-and-trust-net.md#trustdirectory),
> [`../../../12-wallet-creation.md`](../../../12-wallet-creation.md#5-endorsement-trustnet).

## Role & konteks

Layar ini dipakai **member biasa** untuk menjelajah anggota lain di poolnya —
mandiri, bukan cuma saat memilih recipient transfer. Interface = window plugin
DWallet. Prinsip TrustNet: tidak ada wallet anonim; setiap `account_id` terikat
ke satu `member_id`, dan setiap member aktif bisa melihat **milik siapa**, **siapa
introducernya**, dan **status**-nya (lihat
[`../../../10-identity-and-trust-net.md`](../../../10-identity-and-trust-net.md)).
Directory menampilkan nama + relasi introducer, **bukan** pubkey mentah.

## Browse directory

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Directory Komunitas Bandung             │
├──────────────────────────────────────────────────────────┤
│  🔍  Cari member…                                          │
│  ┌────────────────────────────────────────────────────┐  │
│  │ 👤 Budi Santoso                          active       │ │
│  │    Diperkenalkan oleh: Rani, Dedi                    │ │
│  │    Wallet: Usaha, Fee                                │ │
│  │ ─────────────────────────────────────────────────── │ │
│  │ 👤 Rani Wijaya                    active · founder    │ │
│  │    Wallet: Utama                                     │ │
│  │ ─────────────────────────────────────────────────── │ │
│  │ 👤 Eko Prasetyo                          suspended    │ │
│  │    ⚠ Wallet dibekukan — transaksi baru ditolak       │ │
│  └────────────────────────────────────────────────────┘  │
│  Menampilkan 3 dari 128 member · urut: nama ▾             │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: badge status (`active` / `active · founder` / `suspended` / `exited`)
selalu terlihat. Member `suspended`/`exited` tetap muncul (histori tak dihapus,
supaya lawan transaksi lama tetap terbaca) tapi tidak bisa dijadikan recipient.

## Detail profil member + introducer chain

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Profil: Budi Santoso                    │
├──────────────────────────────────────────────────────────┤
│  👤 Budi Santoso                                           │
│  Member ID   member_1c9d…44a                              │
│  Status      active · Bergabung 12 Jan 2026               │
│                                                            │
│  ┌─ Introducer chain ─────────────────────────────────┐  │
│  │  Diperkenalkan oleh                                 │ │
│  │   ├─ 👤 Rani Wijaya      (founder)                  │ │
│  │   └─ 👤 Dedi Kurniawan   (active)                   │ │
│  │  Endorsement titik-waktu — tetap sah walau          │ │
│  │  introducer keluar.                                 │ │
│  └────────────────────────────────────────────────────┘ │
│                                                            │
│  Wallet yang terlihat pool                                │
│  ┌────────────────────────────────────────────────────┐  │
│  │ Usaha  · active                                     │ │
│  │ Fee    · active (issuer processing fee wallet)      │ │
│  └────────────────────────────────────────────────────┘ │
│                                                            │
│                                        [ Kirim ke Budi ]  │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: "Kirim ke Budi" membawa ke [`60-transfer-compose.md`](60-transfer-compose.md)
dengan recipient sudah terisi. Kalau member `suspended`, tombol kirim nonaktif
dengan alasan tersurat. Introducer chain bisa di-expand lebih dalam kalau pola
mencurigakan perlu ditelusuri (mis. satu introducer menjamin banyak member) —
tapi itu memicu review governance, bukan pembatalan otomatis.

## Edge state — directory tampering

Kalau event directory tidak konsisten, seluruh daftar diberi banner dan mapping
tidak boleh dipercaya untuk transaksi (lihat
[`../../00-shared/20-incident-banner.md`](../../00-shared/20-incident-banner.md#directory-tampering-alert)):

```text
│  ⛔ Directory event tidak konsisten terdeteksi — mapping    │
│    wallet ke member tidak bisa diverifikasi. Hubungi issuer.│
```

## Edge state — member suspended (banner profil)

Lihat banner suspension bersama di
[`../../00-shared/20-incident-banner.md`](../../00-shared/20-incident-banner.md#suspension-memberwallet-dari-governancerecovery):

```text
│  ⚠ Member ini suspended oleh governance — pengiriman ke     │
│    wallet-nya dinonaktifkan. Histori tetap terlihat.        │
```

Catatan UX: menambah wallet baru dari sini mengarah ke
[`40-add-wallet.md`](40-add-wallet.md).
