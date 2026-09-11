# Mockup — Suspend & Reinstate Member/Wallet

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#governance-proposal).
> Rujukan: [`../../../55-governance-recovery-operations.md`](../../../55-governance-recovery-operations.md#custodianassayer-incident).

Governance root bisa menandai satu member/wallet **suspended** — pengiriman dan
penerimaan dinonaktifkan — atau me-**reinstate**-nya. Ini bukan penghapusan:
**histori tetap terlihat**, saldo tetap ada, dan setiap perubahan status
membawa alasan yang tercatat. Suspension biasa dipicu insiden (dugaan compromise
akun, sengketa membership, perintah recovery) dan sengaja dibuat reversibel —
beda dari fork resolution yang mengubah chain. Banner yang tampil ke holder saat
wallet-nya suspended ada di [`../../00-shared/20-incident-banner.md`](../../00-shared/20-incident-banner.md).

## State — Daftar status member

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Governance — Status Member                 │
├──────────────────────────────────────────────────────────┤
│  Cari member / wallet:  [ _______________ ]                 │
│                                                            │
│  Member              wallet         status                  │
│  ────────────────────────────────────────────────────     │
│  Rani Kartika        w_rk_01        ● aktif                 │
│  Budi Santoso        w_bs_01        ⚠ suspended · recovery  │
│  Siti Aminah         w_sa_01        ● aktif                 │
│  Eko Prasetyo        w_ep_02        ⚠ suspended · sengketa  │
│                                                            │
│  Filter: [ semua ▾ ]  [ aktif ]  [ suspended ]              │
│                                                            │
│                          [ Buka Detail Member → ]          │
╰──────────────────────────────────────────────────────────╯
```

## State — Tandai suspended

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Governance — Suspend Wallet                │
├──────────────────────────────────────────────────────────┤
│  Member : Budi Santoso                                      │
│  Wallet : w_bs_01   ·   saldo 412,500 mg (tetap utuh)       │
│                                                            │
│  ⚠ Suspend menonaktifkan pengiriman & penerimaan wallet ini.│
│    Saldo & histori TIDAK dihapus — hanya dibekukan.         │
│                                                            │
│  Alasan (tercatat, tampil di directory):                    │
│  ┌────────────────────────────────────────────────────┐  │
│  │ Recovery pending — device owner hilang, menunggu       │  │
│  │ guardian quorum konfirmasi binding baru.               │  │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  Kategori: (•) recovery  ( ) sengketa membership            │
│            ( ) dugaan compromise  ( ) lainnya               │
│                                                            │
│  Tanda tangan kuorum: ●●○○○  (2/3 diperlukan)               │
│  ✓ Rani  ✓ Dedi  ⋯ Budi                                     │
│                                                            │
│                    [ Batal ]  [ Sign — Suspend ]           │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: suspension pun M-of-N — satu founder tak bisa membekukan wallet
orang sendirian. Alasan wajib dan menjadi bagian directory notice, jadi member
yang di-suspend (dan seluruh pool) tahu persis dasarnya.

## State — Reinstate

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Governance — Reinstate Wallet              │
├──────────────────────────────────────────────────────────┤
│  Member : Budi Santoso   ·   Wallet : w_bs_01               │
│  Status saat ini : ⚠ suspended (recovery) sejak 20 Jul      │
│                                                            │
│  ┌─ Riwayat status (tetap tersimpan) ───────────────────┐ │
│  │  20 Jul 09:00  suspended · recovery · sign Rani+Dedi   │ │
│  │  24 Jul 15:30  binding baru diterbitkan issuer         │ │
│  │  25 Jul 10:00  reinstate diminta                       │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  Alasan reinstate:                                          │
│  ┌────────────────────────────────────────────────────┐  │
│  │ Recovery selesai — binding version baru aktif, spend   │  │
│  │ key lama retired.                                      │  │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  Tanda tangan kuorum: ●●●   (3/3) ✓                         │
│                                                            │
│                    [ ✅ Sign — Reinstate ]                  │
╰──────────────────────────────────────────────────────────╯
```

## State — Reinstate selesai

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Governance — Status Member                 │
├──────────────────────────────────────────────────────────┤
│  ✅ w_bs_01 (Budi Santoso) reinstated — pengiriman &         │
│     penerimaan aktif kembali.                              │
│                                                            │
│  📢 Directory notice terkirim: status berubah suspended →    │
│     aktif, dengan alasan + tanda tangan kuorum.            │
│                                                            │
│  Seluruh histori suspension tetap terlihat di riwayat wallet │
│  — tidak ada jejak yang dihapus.                           │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: histori suspend/reinstate diperlakukan sebagai append-only, sama
seperti transaksi — reinstate menambah entri baru, bukan menghapus catatan
suspend. Ini menjaga akuntabilitas governance itu sendiri.
