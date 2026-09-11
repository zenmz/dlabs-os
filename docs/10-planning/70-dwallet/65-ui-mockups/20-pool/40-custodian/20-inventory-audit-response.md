# Mockup — Inventory & Respons Audit Fisik

> Bagian dari klaster [`../../README.md`](../../README.md). State machine incident:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#vaultcustodian-migration).
> Rujukan: [`../../../25-physical-verification.md`](../../../25-physical-verification.md#objek-reserve),
> [`../../../20-trust-architecture.md`](../../../20-trust-architecture.md#independensi-dan-akses-fisik-auditor).

Layar ini sisi **custodian** saat auditor datang menghitung — inti dari "proof of
reserve yang jujur". Auditor **independen** punya hak akses fisik langsung ke
vault dan hak memicu audit ad-hoc (termasuk lewat quorum member), jadwalnya
sengaja tak sepenuhnya bisa ditebak. Tugas custodian: menyediakan inventory dan
**memproduksi bukti fisik yang cocok dengan `assay_report_hash` di ledger** saat
diminta. Kemampuan ini **tidak opsional** — kalau custodian tak bisa menghasilkan
dokumen/logam yang cocok, lot terkait di-`quarantine` dan masuk incident yang sama
dengan re-assay tidak cocok. Interface **portal off-ledger tanpa wallet**. Sisi
auditor: [`../60-auditor/30-physical-audit.md`](../60-auditor/30-physical-audit.md).

## Inventory vault (pandangan custodian)

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Custodian — Inventory Vault                │
├──────────────────────────────────────────────────────────┤
│  Vault: Brankas Utama Bandung  ·  dual-control  ·  gold-995 │
│                                                            │
│  Lot                  Fine mg      Serial        Dokumen    │
│  ─────────────────────────────────────────────────────────  │
│  lot_2026-07-25-004  1.004.497   AU-…0041/42   ✓ hash cocok │
│  lot_2026-07-24-011  2.500.000   AU-…0038/39   ✓ hash cocok │
│  lot_2026-07-24-009    780.000   AU-…0037      ⚠ report basi │
│                                                            │
│  Total eligible di vault: 4.284.497 fine mg                 │
│                          [ Siapkan respons audit ad-hoc → ] │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: kolom "Dokumen" adalah sinyal kesiapan audit — "hash cocok" berarti
file asli custodian masih menghasilkan `assay_report_hash` yang sama; "report
basi" = peringatan dini bahwa lot itu berisiko quarantine kalau diaudit sekarang.

## Permintaan audit ad-hoc masuk

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Custodian — Audit Ad-hoc Diminta          │
├──────────────────────────────────────────────────────────┤
│  ⚠ Auditor Independen Nusantara meminta audit fisik         │
│    ad-hoc (unannounced).                                    │
│                                                            │
│  Dipicu oleh:  quorum member (12 tanda tangan)             │
│  Lingkup:      seluruh lot vault Bandung                    │
│  Jadwal:       kunjungan fisik hari ini, 14:00             │
│                                                            │
│  Yang harus disiapkan:                                     │
│  • Akses fisik vault (dual-control hadir)                   │
│  • Foto serial + assay report tiap lot                      │
│  • Logam untuk hitung/timbang independen                    │
│                                     [ Konfirmasi kesiapan ] │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: custodian tidak bisa menolak/menunda audit ad-hoc yang sah — layar
ini soal *bersiap*, bukan *menyetujui*. Pemicu (auditor sendiri vs quorum member)
ditampilkan supaya transparan bahwa akses ini hak yang diakui, bukan permintaan
yang bisa dinegosiasi.

## Produksi bukti fisik (per lot)

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Custodian — Produksi Bukti: lot_…009      │
├──────────────────────────────────────────────────────────┤
│  Diminta auditor untuk lot_2026-07-24-009:                 │
│                                                            │
│  Ledger hash:      sha256:a1f0…77bc                        │
│  File custodian:   [ 📄 assay_report_009.pdf ]              │
│  Hash dihitung:    sha256:a1f0…77bc   ✓ COCOK               │
│                                                            │
│  Serial fisik:     [ 📷 foto AU-…0037 + segel ]             │
│  Logam ditimbang:  780.000 fine mg  ✓ sesuai attestation    │
│                                                            │
│                              [ ✍ Serahkan bukti ke auditor ]│
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: hash dihitung ulang dari file yang custodian serahkan lalu
dibandingkan langsung dengan hash ledger — "COCOK" hijau baru muncul kalau sama
persis. Ini yang membuat "custodian pegang file" bermakna: file harus benar-benar
menghasilkan hash yang sama, bukan sekadar diklaim ada.

## Gagal produksi → quarantine + incident

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Custodian — lot_2026-07-24-009            │
├──────────────────────────────────────────────────────────┤
│  ⛔ Bukti tidak dapat diproduksi / tidak cocok:             │
│     • File assay report hilang, atau                        │
│     • Hash file ≠ hash ledger, atau                         │
│     • Logam fisik ≠ attestation                             │
│                                                            │
│  → lot_2026-07-24-009 di-QUARANTINE otomatis               │
│    dikeluarkan dari eligible reserve; coverage pool turun.  │
│    Masuk incident flow sama seperti re-assay tidak cocok.   │
│                                                            │
│  Hash yang tak bisa diverifikasi = bukti HILANG,            │
│  bukan diasumsikan valid.                                   │
│  Lihat ../60-auditor/30-physical-audit.md                  │
│  dan ../00-governance-root/30-fork-resolution.md.          │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: penegasan "bukti hilang, bukan diasumsikan valid" diambil langsung
dari dokumen teknis — kegagalan produksi diperlakukan seberat re-assay yang tidak
cocok, bukan sekadar catatan administratif. Custodian melihat konsekuensinya
(quarantine + coverage turun), tapi keputusan incident dieskalasi ke auditor/
governance.
