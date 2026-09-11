# Mockup — Persiapan & Submit Genesis Pool

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#root-ca-cert-lifecycle-masa-berlaku--auto-renewal).
> Rujukan: [`../../../55-governance-recovery-operations.md`](../../../55-governance-recovery-operations.md#kontinuitas-root-ca-dan-governance-root).

Ini **sisi founder/pool** dari genesis ceremony — merakit komponen pool baru,
membayar genesis fee one-time fiat, lalu submit ke DLabs Root CA. Sisi Root CA
yang **mengesahkan** submission ini ada di
[`../../30-dlabs/00-root-ca/00-genesis-signing.md`](../../30-dlabs/00-root-ca/00-genesis-signing.md)
— DLabs bukan operator harian pool, ia hanya menandatangani bahwa governance
pubkey pool ini sah diakui network. Pool sebenarnya bisa jalan teknis tanpa
pengesahan, tapi **terisolasi** dari settlement lintas-pool sampai genesis
ditandatangani. Layar ini menonjolkan bahwa genesis fee itu **satu-satunya**
fee fiat wajib dan sifatnya one-time — renewal cert nanti tidak menambah fee ini.

## State — Rakit komponen genesis

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Governance — Genesis Pool Baru             │
├──────────────────────────────────────────────────────────┤
│  Nama pool: Koperasi Perak Solo                             │
│                                                            │
│  ┌─ Komponen genesis ───────────────────────────────────┐ │
│  │  ✓ Governance root pubkey (kuorum 3-of-5 founder)      │ │
│  │  ✓ Founder member list (4 orang, semua backup+restore) │ │
│  │  ✓ Issuer certificate                                  │ │
│  │  ✓ Custodian certificate                               │ │
│  │  ✓ Assayer certificate                                 │ │
│  │  ✓ DLabs member + billing certificate                  │ │
│  │  ✓ Minimum introducer count  (2)                       │ │
│  │  ✓ Asset spec  →  silver-999  (dari registry DLabs)    │ │
│  │  ✓ Fee policy awal  →  policy_v1_2026                  │ │
│  │  ✓ TrustDirectory genesis checkpoint                   │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  Semua komponen lengkap.                                    │
│                                                            │
│  ⓘ Governance root wajib multisig M-of-N — genesis menolak  │
│    single-key satu orang (single point of failure pool).    │
│                                                            │
│                          [ Lanjut ke Genesis Fee → ]        │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: asset spec **tidak** diketik bebas — dipilih dari registry kanonik
DLabs (mis. `silver-999`, `gold-995`) supaya dua pool memakai definisi fineness
identik dan bisa saling exchange. Ceklist governance root menegaskan syarat
multisig sejak titik nol, bukan ditambahkan belakangan.

## State — Genesis fee (one-time fiat)

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Governance — Genesis Pool Baru             │
├──────────────────────────────────────────────────────────┤
│  ┌─ Genesis fee (one-time, fiat) ───────────────────────┐ │
│  │  Rp 5.000.000 — dibayar off-ledger sebelum submit.     │ │
│  │                                                        │ │
│  │  Kenapa fiat, sekali ini saja:                         │ │
│  │   · Ledger pool ini belum eksis — belum ada jalur      │ │
│  │     gram-native untuk membayar di titik ini.           │ │
│  │   · Ini SATU-SATUNYA fee fiat wajib di DWallet.        │ │
│  │   · Renewal cert nanti TIDAK menambah fee ini lagi;    │ │
│  │     auto-renewal jalan dari threshold aktivitas pool.  │ │
│  │                                                        │ │
│  │  Status: ⋯ belum dibayar                               │ │
│  │                              [ ✓ Bayar & Konfirmasi ]  │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│                                        [ Kembali ]         │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: fee ini di-*frame* sebagai anomali yang dijelaskan, bukan pola —
teks eksplisit menyebut "satu-satunya" dan "tidak menambah lagi" supaya founder
tidak mengira DWallet punya biaya fiat berulang. Semua fee harian tetap
gram-native.

## State — Submit ke DLabs Root CA (menunggu tanda tangan)

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Governance — Genesis Pool Baru             │
├──────────────────────────────────────────────────────────┤
│  ✓ Komponen lengkap   ✓ Genesis fee dibayar                 │
│                                                            │
│  Status: pending_root_ca_signature                          │
│                                                            │
│  Genesis package terkirim ke DLabs Root CA untuk verifikasi. │
│  DLabs mengesahkan bahwa governance pubkey pool ini sah      │
│  diakui network — bukan mengambil alih operasi pool.        │
│                                                            │
│  ⋯ Menunggu tanda tangan Root CA…                           │
│                                                            │
│  Sisi Root CA: ../../30-dlabs/00-root-ca/00-genesis-signing.md │
╰──────────────────────────────────────────────────────────╯
```

## State — Genesis disahkan (pool masuk network)

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Governance — Genesis Pool Baru             │
├──────────────────────────────────────────────────────────┤
│  ✅ genesis_signed — Koperasi Perak Solo resmi masuk network │
│                                                            │
│  Sertifikat Root CA : root-ca-cert_2026_007                 │
│  Berlaku sampai     : 25 Jul 2027                           │
│                                                            │
│  Pool ini sekarang bisa exchange dengan pool lain yang       │
│  disahkan Root CA yang sama. Operasi internal (mint,        │
│  transfer, membership) sepenuhnya di bawah governance root.  │
│                                                            │
│                          [ Buka Detail Pool → ]             │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: kalau Root CA menolak (mis. custodian cert belum terverifikasi),
pool **tetap** bisa jalan teknis tapi terisolasi dari settlement network sampai
disubmit ulang dan disahkan — kegagalan pengesahan bukan penghentian pool,
karena otoritas harian ada di governance root, bukan DLabs.
