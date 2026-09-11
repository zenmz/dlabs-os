# Mockup — Fork Resolution (Adjudikasi Fork Issuer)

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#governance-proposal).
> Rujukan: [`../../../55-governance-recovery-operations.md`](../../../55-governance-recovery-operations.md#siapa-memilih-checkpoint-dan-bagaimana).

Saat monitor mendeteksi issuer men-sign dua block berbeda untuk `(ledger_epoch,
sequence)` yang sama (fork/key compromise), issuer di-`suspended` dan transaksi
baru berhenti. Yang **memilih chain sah** adalah **governance root pool**, bukan
Root CA DLabs — fork intra-pool urusan internal pool. Prosedurnya bukan voting
bebas melainkan **deterministik-dengan-atestasi**: kumpulkan semua block konflik,
cari sequence tertinggi yang masih uncontested, korroborasi dengan replika
independen (auditor/monitor/member), lalu tanda tangani `ForkResolution` M-of-N.
Layar ini memandu kuorum melewati empat langkah itu tanpa memberi ruang
"memilih cabang favorit" — semua kandidat immutable, dan yang menang harus cocok
dengan salinan yang sudah tereplikasi sebelum fork.

Banner suspension yang tampil ke holder saat proses ini berjalan ada di
[`../../00-shared/20-incident-banner.md`](../../00-shared/20-incident-banner.md).

## State — Fork terdeteksi (issuer suspended)

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Governance — Fork Resolution               │
├──────────────────────────────────────────────────────────┤
│  ⛔ Issuer koperasi-solo.id SUSPENDED — fork terdeteksi     │
│                                                            │
│  Duplicate sequence di epoch 7:                            │
│    · sequence 39004 punya 2 block tertandatangani konflik  │
│  Operational cert issuer sudah dicabut. Transaksi baru      │
│  dihentikan; block lama TIDAK dihapus (semua immutable).    │
│                                                            │
│  Langkah: 1 Kumpulkan ● → 2 Uncontested ○ → 3 Korroborasi ○ │
│           → 4 Tanda tangani ○                              │
│                                                            │
│                          [ Mulai Adjudikasi → ]            │
╰──────────────────────────────────────────────────────────╯
```

## State — Langkah 1-2: kumpulkan block konflik & cari uncontested

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Governance — Fork Resolution               │
├──────────────────────────────────────────────────────────┤
│  Epoch 7 · issuer koperasi-solo.id                          │
│                                                            │
│  seq    block                       status                 │
│  ────────────────────────────────────────────────────     │
│  39002  blk_a1..  (1 versi sah)     ✓ uncontested          │
│  39003  blk_b7..  (1 versi sah)     ✓ uncontested  ◀ tertinggi│
│  39004  blk_c2..  ⚠ konflik dgn ────┐                      │
│         blk_c9..  ⚠ ────────────────┘ 2 sibling            │
│  39005  blk_d4..  (cabang blk_c2)   ○ belum final          │
│  39005' blk_d8..  (cabang blk_c9)   ○ belum final          │
│                                                            │
│  ┌─ Kandidat checkpoint ────────────────────────────────┐ │
│  │  Last uncontested : sequence 39003 (blk_b7..)          │ │
│  │  Contested from   : sequence 39004                     │ │
│  │  Semua transaksi ≥ 39004 (cabang mana pun) belum final.│ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│               [ Lanjut ke Korroborasi Lintas-Replika → ]   │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: "sequence tertinggi uncontested" = block terakhir yang punya
*tepat satu* versi sah tanpa sibling konflik (di sini 39003). UI menandainya
otomatis `◀ tertinggi` — governance tidak mengetik nomornya, cuma
mengkonfirmasi. Cabang di atas 39004 ditampilkan berdampingan (39005 vs 39005')
supaya jelas tak ada yang dihapus, cuma tak diberlakukan.

## State — Langkah 3: korroborasi lintas-replika (auditor attestation)

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Governance — Fork Resolution               │
├──────────────────────────────────────────────────────────┤
│  Kandidat: last_uncontested = seq 39003 (blk_b7..)         │
│                                                            │
│  Checkpoint kandidat harus cocok dgn salinan yang sudah      │
│  tereplikasi SEBELUM fork — ini yang mencegah issuer         │
│  kompromi "memilih" cabang yang menguntungkannya.           │
│                                                            │
│  ┌─ Korroborasi replika independen ─────────────────────┐ │
│  │  ✓ Auditor A (att_9f2..)   cocok · sampai seq 39003   │ │
│  │  ✓ Auditor B (att_1c8..)   cocok · sampai seq 39003   │ │
│  │  ✓ Monitor pool (att_44d..) cocok · sampai seq 39003  │ │
│  │  ✓ Replika member (14 node) cocok · sampai seq 39003  │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  ✅ 4 sumber independen mengonfirmasi blk_b7.. sebagai       │
│     salinan terakhir yang identik sebelum fork.            │
│                                                            │
│  Detail rekonsiliasi auditor:                              │
│  ../../20-pool/60-auditor/20-reconciliation.md            │
│                                                            │
│                          [ Lanjut ke Tanda Tangan → ]      │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: kalau salah satu replika **tidak** cocok, tombol lanjut dikunci —
UI menuntut ketidaksesuaian diinvestigasi dulu, karena checkpoint yang tak
tereplikasi bisa jadi hasil manipulasi issuer.

## State — Langkah 4: tanda tangani ForkResolution (M-of-N)

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Governance — Fork Resolution               │
├──────────────────────────────────────────────────────────┤
│  ForkResolution — tinjau sebelum tanda tangan               │
│                                                            │
│  ┌────────────────────────────────────────────────────┐  │
│  │ pool_id                     : pool_solo                │  │
│  │ forked_issuer_id            : koperasi-solo.id         │  │
│  │ contested_from_sequence     : 39004                    │  │
│  │ last_uncontested_checkpoint : blk_b7..  (seq 39003)    │  │
│  │ successor_issuer_id         : koperasi-solo.id#2       │  │
│  │ new_ledger_epoch            : 8                        │  │
│  │ auditor_attestation_refs[]  : att_9f2, att_1c8, att_44d│  │
│  │ reason                      : duplicate-sequence fork  │  │
│  │ governance_root_signatures[]: ●●●○○  (3/5 diperlukan)  │  │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  ✓ Rani   ✓ Dedi   ⋯ Budi   ⋯ Eko   ⋯ Siti                 │
│                                                            │
│  Epoch 8 mulai dari blk_b7.. sebagai basis (sequence reset  │
│  ke 0 per epoch). Holder dgn intent belum final boleh       │
│  re-submit ke epoch baru (idempoten via intent_id).         │
│                                                            │
│                          [ Sign sebagai governance ]        │
╰──────────────────────────────────────────────────────────╯
```

## State — Resolved + incident notice

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Governance — Fork Resolution               │
├──────────────────────────────────────────────────────────┤
│  ✅ ForkResolution ditandatangani (3/5) — epoch 8 aktif      │
│                                                            │
│  Successor issuer : koperasi-solo.id#2                       │
│  Basis epoch 8    : blk_b7.. (last uncontested seq 39003)    │
│                                                            │
│  📢 Incident notice berisi ForkResolution dikirim ke SELURUH │
│     member. Setiap member bisa verifikasi sendiri kenapa     │
│     cabang blk_b7.. yang menang — bukan keputusan tertutup.  │
│                                                            │
│  Transaksi contested di atas seq 39003 tidak dihapus, tapi   │
│  tidak diberlakukan. Holder terdampak lihat status di        │
│  wallet masing-masing.                                      │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: incident notice sengaja membawa **objek `ForkResolution` utuh**,
bukan ringkasan naratif — transparansi berarti member bisa mengecek attestation
refs dan tanda tangan founder sendiri, bukan sekadar percaya pengumuman.
