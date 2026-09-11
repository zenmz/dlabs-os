# Mockup — Custody Transfer

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#vaultcustodian-migration).
> Rujukan: [`../../../25-physical-verification.md`](../../../25-physical-verification.md#migrasi-custodianvault).

Layar ini sisi **custodian** dalam migrasi logam antar vault/custodian — operasi
jarang tapi kritikal. Tidak ada re-mint dan tidak ada "warisan tanggung jawab"
implisit: lot dibekukan (`in_transfer`), custodian lama attest inventory keluar,
custodian baru menerima + menghitung + re-assay bila perlu, lalu keduanya
menandatangani `CustodyTransferCertificate`. Interface **portal off-ledger tanpa
wallet** dari kedua sisi custodian. **Rekonsiliasi akhir dan penanganan shortfall
bukan di sini** — itu ranah auditor
([`../60-auditor/20-reconciliation.md`](../60-auditor/20-reconciliation.md));
portal custodian berhenti di dual-sign dan menyerahkan angka ke auditor.

## Lot in_transfer — mint/redeem dibekukan

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Custodian — Migrasi Custody                │
├──────────────────────────────────────────────────────────┤
│  Lot lot_2026-07-10-002:  Brankas Lama → Brankas Baru Bdg  │
│                                                            │
│  in_transfer ● → Attest keluar ○ → Attest masuk ○ →         │
│  Dual signature ○ → Rekonsiliasi (auditor) ○ → eligible ○   │
│                                                            │
│  ⚠ Mint/redeem baru terhadap lot ini DIBEKUKAN selama       │
│    proses berlangsung.                                      │
│                                                            │
│  Peran kamu:  ( ) Custodian lama (kirim)                    │
│               (•) Custodian baru (terima)                  │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: banner beku sama teksnya dengan
[`../../00-shared/20-incident-banner.md`](../../00-shared/20-incident-banner.md)
bagian custodian — reuse, bukan gambar baru. Pemilih peran menentukan form mana
yang muncul di bawah (attest keluar vs attest masuk).

## Attest keluar (custodian lama)

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Custodian — Attest Keluar                  │
├──────────────────────────────────────────────────────────┤
│  Lot: lot_2026-07-10-002   ·   dari Brankas Lama            │
│                                                            │
│  Kuantitas dikeluarkan:  [ 1.310.000 ] fine mg             │
│  Serial diserahkan:  AU-BDG-2025-0180, 0181                │
│  Evidence:  [ 📷 foto segel keluar ]  [ 📄 berita acara ]    │
│                                                            │
│  ✍ Sign — Custodian Lama                                    │
│                              [ Kirim ke custodian baru → ]  │
╰──────────────────────────────────────────────────────────╯
```

## Attest masuk + re-assay (custodian baru)

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Custodian — Attest Masuk & Hitung          │
├──────────────────────────────────────────────────────────┤
│  Lot: lot_2026-07-10-002   ·   ke Brankas Baru Bandung      │
│                                                            │
│  Custodian lama attest keluar:  1.310.000 fine mg          │
│                                                            │
│  Hitung diterima:   [ 1.308.500 ] fine mg                  │
│  Re-assay:  (•) ya, independen   ( ) tidak perlu           │
│  Assay report baru:  [ 📄 ]   hash: sha256:c4d0…12ff        │
│  Serial dicocokkan:  ✓ AU-BDG-2025-0180  ✓ 0181            │
│                                                            │
│  ⚠ Selisih 1.500 fine mg terdeteksi vs attest keluar.       │
│                                                            │
│  ✍ Sign — Custodian Baru                                    │
│                                     [ Lanjut ke dual-sign ] │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: selisih dihitung dan ditampilkan otomatis begitu "hitung diterima"
diisi — bukan disembunyikan sampai rekonsiliasi. Custodian baru tetap boleh
lanjut sign (mencatat angka jujur apa adanya); selisih **tidak menghentikan**
pencatatan, justru harus tercatat untuk ditindaklanjuti auditor.

## Dual-sign CustodyTransferCertificate

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Custodian — CustodyTransferCertificate     │
├──────────────────────────────────────────────────────────┤
│  Lot: lot_2026-07-10-002                                   │
│  Keluar (lama):   1.310.000 fine mg                        │
│  Masuk (baru):    1.308.500 fine mg                        │
│  Selisih:           1.500 fine mg  ⚠                        │
│                                                            │
│  [ ✓ Sign — Custodian Lama ]  [ ✓ Sign — Custodian Baru ]   │
│                                                            │
│  Berikutnya: auditor merekonsiliasi. custody_status tetap  │
│  in_transfer sampai auditor menyatakan eligible / incident.│
│                                    [ Serahkan ke auditor → ]│
╰──────────────────────────────────────────────────────────╯
```

## Shortfall — masuk incident, bukan diedit

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Custodian — lot_2026-07-10-002            │
├──────────────────────────────────────────────────────────┤
│  ⚠ Selisih 1.500 fine mg → rekonsiliasi auditor            │
│                                                            │
│  Selisih TIDAK ditutup lewat edit/delete histori.          │
│  Auditor yang memutuskan: quarantine / incident / eligible.│
│  Rekonsiliasi + shortfall:                                 │
│  ../60-auditor/20-reconciliation.md                        │
│  Escalation incident:                                      │
│  ../00-governance-root/30-fork-resolution.md               │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: layar ini sengaja **tidak** menyediakan tombol "koreksi angka".
Selisih diserahkan ke auditor; framing konsisten dengan invarian klaster bahwa
temuan jadi event baru. Custodian melihat status, tapi keputusan quarantine/
incident bukan di portal ini.
