# Mockup — Rekonsiliasi (Migrasi Vault & Korroborasi Fork)

> Bagian dari klaster [`../../README.md`](../../README.md). Rujukan:
> [`../../../25-physical-verification.md`](../../../25-physical-verification.md#migrasi-custodianvault),
> [`../../../55-governance-recovery-operations.md`](../../../55-governance-recovery-operations.md#siapa-memilih-checkpoint-dan-bagaimana).

Dua kerja rekonsiliasi yang keduanya bersandar pada satu prinsip:
**auditor mencocokkan sumber yang independen, lalu menandatangani hasilnya
sebagai input yang tidak bisa dipalsukan sepihak.** Pertama, saat lot logam
pindah vault — auditor mencocokkan attest keluar (custodian lama) dengan hitung
masuk (custodian baru) sebelum lot boleh kembali `eligible`. Kedua, saat chain
issuer fork — attestation auditor atas checkpoint yang sudah direplikasi
sebelum fork menjadi `auditor_attestation_refs[]` di `ForkResolution`, yang
mencegah issuer kompromi "memilih" cabang yang menguntungkannya.

Prinsip tak-bisa-ditawar di kedua kasus: **selisih/temuan jadi event baru,
bukan histori yang diedit.** Console ini tidak punya tombol "perbaiki angka".

## Migrasi vault — antrian rekonsiliasi

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Audit — Rekonsiliasi Migrasi Vault         │
├──────────────────────────────────────────────────────────┤
│  Lot menunggu rekonsiliasi auditor: 1                       │
│                                                            │
│  ▸ lot_2026-07-10-002   Brankas Lama → Brankas Baru Bdg    │
│    Status: dual-sign ✓ · menunggu rekonsiliasi auditor      │
│    Custodian lama attest keluar: 1.310.000 fine mg          │
│    Custodian baru hitung masuk:  1.310.000 fine mg          │
│    Re-assay baru: fineness 999,2 (cocok AssetSpec)          │
│                                                            │
│  ▸ lot_2026-06-02-014   (selesai — eligible 05 Jul)  ✓     │
│                                                            │
│  [ Buka Rekonsiliasi lot_2026-07-10-002 → ]                 │
╰──────────────────────────────────────────────────────────╯
```

Konteks: langkah 1–4 migrasi (in_transfer → attest keluar → hitung masuk →
dual signature `CustodyTransferCertificate`) dikerjakan custodian di
[`../40-custodian/10-custody-transfer.md`](../40-custodian/10-custody-transfer.md).
Auditor masuk di **langkah 6** — lot tidak boleh `eligible` sampai auditor
merekonsiliasi.

## Rekonsiliasi cocok — auditor menandatangani

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Audit — Rekonsiliasi lot_2026-07-10-002    │
├──────────────────────────────────────────────────────────┤
│  Sumber yang dicocokkan (independen):                       │
│   ① Attest keluar   custodian lama   1.310.000 fine mg      │
│   ② Hitung masuk    custodian baru   1.310.000 fine mg      │
│   ③ Re-assay        assayer baru     999,2 · 1.310.000 mg   │
│   ④ Allocation historis lot          tetap (tidak berubah)  │
│                                                            │
│  Selisih ①↔②:  0 fine mg          ✓ cocok                   │
│  Fineness ③ vs AssetSpec:         ✓ dalam toleransi         │
│                                                            │
│  Custody version: v2 (lot_id & allocation historis tetap)   │
│                                                            │
│  Dengan menandatangani, lot kembali ELIGIBLE dan            │
│  coverage pool memperhitungkannya lagi.                     │
│                                                            │
│  [ Batal ]        [ 🔒 Tandatangani Rekonsiliasi → ]        │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: keempat sumber ditata **berdampingan sebagai daftar bernomor** agar
auditor melihat "apa dicocokkan dengan apa", bukan angka tunggal yang harus
dipercaya. Bahwa `lot_id` dan allocation historis **tetap** ditegaskan —
migrasi bukan re-mint, tidak ada "warisan tanggung jawab" baru. Signature di
sini adalah gerbang terakhir sebelum `eligible`, sengaja dibuat sadar-konsekuensi
("coverage memperhitungkannya lagi").

## Shortfall terdeteksi — masuk incident, BUKAN diedit

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Audit — Rekonsiliasi lot_2026-07-10-002    │
├──────────────────────────────────────────────────────────┤
│  ⚠ SELISIH TERDETEKSI                                       │
│                                                            │
│   ① Attest keluar   custodian lama   1.310.000 fine mg      │
│   ② Hitung masuk    custodian baru   1.308.500 fine mg      │
│   ───────────────────────────────────────────────────────  │
│   Selisih:                            −1.500 fine mg  ⛔     │
│                                                            │
│  Auditor TIDAK bisa menutup selisih ini dengan mengubah     │
│  angka. Yang terjadi:                                       │
│   • lot tetap NON-eligible (di-quarantine)                  │
│   • dibuat shortfall event baru (immutable)                 │
│   • attestation lama TIDAK diedit/dihapus                   │
│   • coverage pool turun → cek auto-suspend                  │
│                                                            │
│  [ Buat Shortfall Event & Buka Incident Flow → ]           │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: layar ini sengaja **tidak menyediakan field untuk mengoreksi
angka** — satu-satunya jalan keluar adalah membuat event baru. Empat konsekuensi
dieja sebagai daftar supaya auditor paham apa yang akan terjadi sebelum menekan.
Incident lanjut di [`../../../55-governance-recovery-operations.md`](../../../55-governance-recovery-operations.md#custodianassayer-incident);
banner quarantine reuse [`../../00-shared/20-incident-banner.md`](../../00-shared/20-incident-banner.md).

## Korroborasi lintas-replika saat fork

Saat issuer fork, governance root memilih cabang sah lewat prosedur
deterministik-dengan-atestasi. Auditor bukan pemilih — auditor **menyediakan
bukti**: apakah checkpoint kandidat cocok dengan salinan yang sudah direplikasi
ke auditor/monitor **sebelum** fork terjadi. Replika independen inilah yang
mencegah issuer kompromi mengarang cabang.

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Audit — Korroborasi Fork (koperasi-bdg)    │
├──────────────────────────────────────────────────────────┤
│  ⛔ Fork terdeteksi · issuer koperasi-bandung.id            │
│     Conflicting block di (epoch 3, seq_48232)               │
│                                                            │
│  Kandidat checkpoint sah:  chk_2026-07-24-1800              │
│  contested_from_sequence:  seq_48232                        │
│                                                            │
│  Replika independen yang dicocokkan auditor:                │
│   ✓ Salinan auditor lokal   → root cocok                    │
│   ✓ Replika monitor #2      → root cocok                    │
│   ✓ Snapshot member (3)     → root cocok                    │
│   ⛔ Cabang issuer B         → root BERBEDA (di atas cutoff) │
│                                                            │
│  Kesimpulan: chk_2026-07-24-1800 uncontested & terkorroborasi│
│  di ≥3 replika independen sebelum fork.                     │
│                                                            │
│  [ 🔒 Terbitkan Auditor Attestation → ForkResolution ]      │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: yang auditor tandatangani di sini bukan "cabang mana yang menang"
(itu wewenang governance root, M-of-N) melainkan **fakta korroborasi** —
"checkpoint X cocok di replika independen ini sebelum fork". Attestation itu
lalu jadi `auditor_attestation_refs[]` di `ForkResolution`. Baris cabang yang
root-nya berbeda ditandai `⛔` eksplisit supaya terlihat *apa* yang tidak cocok,
bukan cuma yang cocok. Layar governance yang mengonsumsi attestation ini:
[`../00-governance-root/30-fork-resolution.md`](../00-governance-root/30-fork-resolution.md).
