# Mockup — Ajukan Proposal Governance

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#governance-proposal).
> Rujukan: [`../../../55-governance-recovery-operations.md`](../../../55-governance-recovery-operations.md#governance-pool).

Layar ini titik masuk **satu founder** ke dalam alur governance:
proposal → review period → approval kuorum → effective. Yang mengajukan cukup
satu anggota kuorum, tapi yang **memberlakukan** tetap M-of-N tanda tangan
(itu di [`10-proposal-review-quorum.md`](10-proposal-review-quorum.md)). Karena
itu layar create sengaja "ringan" — ia belum menyentuh key kuorum, cuma
menuangkan usulan yang bisa didiskusikan dulu. Semua kategori di sini adalah
perubahan **high-risk** yang tak boleh diubah diam-diam oleh issuer: mengubahnya
lewat proposal memaksa jejak review + notice yang bisa diverifikasi member.

## Pilih kategori perubahan

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Governance — Proposal Baru                 │
├──────────────────────────────────────────────────────────┤
│  Kuorum pool: 3-of-5 founder   Kamu: Rani (share 2/5)       │
│                                                            │
│  Kategori perubahan (high-risk):                            │
│  ┌──────────────────────────────────────────────────────┐ │
│  │ ○ Founder / introducer rule                           │ │
│  │ ○ Membership / binding signer                          │ │
│  │ ○ Issuer / custodian / assayer                         │ │
│  │ ○ Asset spec (fineness, unit)                          │ │
│  │ ● Minimum introducer count                             │ │
│  │ ○ Mode settlement pool (gram-native ↔ fiat opsional)   │ │
│  │ ○ Cert validity + threshold auto-renewal Root CA       │ │
│  │ ○ Settlement / recovery key                            │ │
│  │ ○ Redemption / sweep threshold                         │ │
│  │ ○ Pool succession policy                               │ │
│  └──────────────────────────────────────────────────────┘ │
│                                                            │
│                                        [ Lanjut → ]        │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: nominal `DlabsFeePolicy` **tidak** ada di daftar — itu ditetapkan
sepihak DLabs, bukan objek governance pool. Yang bisa diubah pool cuma **mode
settlement** (mau pakai fee gram-native default atau pindah ke mode fiat
opsional), bukan angka fee-nya.

## Isi nilai + alasan

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Governance — Proposal Baru                 │
├──────────────────────────────────────────────────────────┤
│  Kategori:  Minimum introducer count                        │
│                                                            │
│  ┌─ Perubahan ────────────────────────────────────────── ┐ │
│  │  Nilai sekarang   :  2                                   │ │
│  │  Nilai diusulkan   :  [ 3 ]                               │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  Alasan (akan tampil ke seluruh member):                    │
│  ┌────────────────────────────────────────────────────┐  │
│  │ Komunitas membesar dari 40 → 180 member; 2 introducer  │  │
│  │ dinilai terlalu longgar untuk verifikasi identitas.     │  │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  Review period sebelum kuorum boleh tanda tangan:           │
│  ( ) 3 hari   (•) 7 hari (default)   ( ) 14 hari             │
│                                                            │
│  ⚠ Setelah diajukan, proposal immutable — perubahan isi     │
│    berarti proposal baru, bukan edit.                       │
│                                                            │
│                          [ Batal ]  [ Ajukan Proposal ]     │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: kolom "Nilai sekarang" diambil otomatis dari state pool berjalan
(read-only) supaya delta perubahan eksplisit — pengaju tak bisa salah ketik
baseline. Review period tak boleh 0: minimal ada jendela sanggahan.

## Proposal terkirim

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Governance — Proposal Baru                 │
├──────────────────────────────────────────────────────────┤
│  ✅ Proposal gov_2026-041 diajukan                           │
│                                                            │
│  Proposal → Review period ● → Approval kuorum ○ → Effective ○ │
│                                                            │
│  📢 Notice review dikirim ke seluruh member pool.             │
│  Diskusi dibuka. Kuorum baru boleh tanda tangan setelah      │
│  review period habis (7 hari).                              │
│                                                            │
│                          [ Buka Proposal → ]                │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: langsung diarahkan ke [`10-proposal-review-quorum.md`](10-proposal-review-quorum.md)
— proposal yang baru diajukan dan proposal yang sedang di-review adalah layar
yang sama, cuma beda state.
