# Mockup — Review Period & Approval Kuorum

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#governance-proposal).
> Rujukan: [`../../../55-governance-recovery-operations.md`](../../../55-governance-recovery-operations.md#governance-pool).

Ini badan alur governance: satu proposal (dari [`00-proposal-create.md`](00-proposal-create.md))
melewati **review period** (countdown, diskusi terbuka), lalu **approval kuorum**
(M-of-N founder tanda tangan), lalu **effective sequence** + **signed directory
notice** ke seluruh pool. Layar dipakai semua anggota kuorum — masing-masing
melihat progress tanda tangan yang sama, sehingga tak ada kuorum "bayangan".
Titik penting: kuorum **tidak bisa** tanda tangan selagi review period berjalan
— jendela sanggahan wajib habis dulu. Ini mencegah 3 founder mempercepat
perubahan tanpa memberi member ruang protes.

## State — Review period berjalan

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Governance — Proposal gov_2026-041         │
├──────────────────────────────────────────────────────────┤
│  Proposal → Review period ● → Approval kuorum ○ → Effective ○ │
│                                                            │
│  Minimum introducer count:  2  →  3                          │
│  Diajukan: Rani · 18 Jul 2026                               │
│                                                            │
│  ┌─ Sisa review period ─────────────────────────────────┐ │
│  │  ⧗  4 hari 6 jam                                       │ │
│  │  Kuorum belum boleh tanda tangan sampai countdown habis.│ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  ┌─ Diskusi member (12) ────────────────────────────────┐ │
│  │  Budi     "Setuju, sudah sering ketemu member baru      │ │
│  │            yang tak jelas introducer-nya."              │ │
│  │  Siti     "3 kebanyakan buat member remote — usul 2     │ │
│  │            tapi wajib video call?"                      │ │
│  │  … 10 komentar lain                                    │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│                    [ Tulis Komentar ]  [ Lihat Semua → ]   │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: tombol "Sign sebagai governance" sengaja **tidak** muncul di state
ini — bukan disabled, tapi absen — supaya jelas bahwa tanda tangan belum jadi
opsi, bukan sekadar terkunci sementara.

## State — Approval kuorum

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Governance — Proposal gov_2026-041         │
├──────────────────────────────────────────────────────────┤
│  Proposal → Review period ✓ → Approval kuorum ● → Effective ○ │
│                                                            │
│  Minimum introducer count:  2  →  3                          │
│  Review period selesai 25 Jul 2026 · 14 komentar (arsip)     │
│                                                            │
│  ┌─ Tanda tangan kuorum ────────────────────────────────┐ │
│  │  ●●●○○   3 / 5 diperlukan (threshold M=3)              │ │
│  │                                                        │ │
│  │  ✓ Rani   sign · 25 Jul 09:12                          │ │
│  │  ✓ Dedi   sign · 25 Jul 10:40                          │ │
│  │  ✓ Budi   sign · 25 Jul 11:05                          │ │
│  │  ⋯ Eko    belum tanda tangan                           │ │
│  │  ⋯ Siti   belum tanda tangan                           │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  Threshold M=3 tercapai — proposal siap diberlakukan begitu │
│  effective sequence ditetapkan.                             │
│                                                            │
│                          [ ✓ Sudah kamu tanda tangani ]     │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: begitu founder ke-3 tanda tangan, threshold terpenuhi (●●●○○) — dua
share sisa (Eko, Siti) tetap boleh menambah tanda tangan untuk jejak, tapi tak
mengubah hasil. Founder yang sudah tanda tangani melihat tombol berubah jadi
konfirmasi non-aktif "✓ Sudah kamu tanda tangani" supaya tak double-sign.

## State — Effective + signed directory notice

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Governance — Proposal gov_2026-041         │
├──────────────────────────────────────────────────────────┤
│  ✅ Berlaku efektif                                          │
│                                                            │
│  Proposal → Review period ✓ → Approval kuorum ✓ → Effective ● │
│                                                            │
│  Effective sequence : 48512                                  │
│  Minimum introducer count sekarang : 3                       │
│                                                            │
│  📢 Signed directory notice terkirim ke seluruh member pool. │
│     Setiap member bisa verifikasi:                          │
│       · isi proposal (immutable sejak diajukan)             │
│       · 3 tanda tangan founder                              │
│       · effective sequence pada ledger                      │
│                                                            │
│  Aturan baru berlaku untuk endorsement mulai sequence ini —  │
│  membership yang sudah final di bawah 48512 tidak dicabut.   │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: effective sequence itu titik pada ledger, bukan jam dinding —
membuat "kapan aturan berlaku" deterministik dan bisa diaudit. Signed notice
membuat perubahan bukan pengumuman sepihak melainkan objek terverifikasi:
member yang tak setuju pun tahu persis siapa yang meneken.
