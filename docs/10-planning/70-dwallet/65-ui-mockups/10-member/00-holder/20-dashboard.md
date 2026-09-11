# Mockup — Dashboard Wallet

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#mint-pipeline-deposit--authorization).
> Rujukan: [`../../../32-wallet-mechanism.md`](../../../32-wallet-mechanism.md),
> [`../../../25-physical-verification.md`](../../../25-physical-verification.md#proof-of-reserve-yang-jujur).

## Role & konteks

Ini beranda **member biasa** — layar yang paling sering dibuka. Interface = window
plugin DWallet di desktop DLabsOS. Satu member boleh punya beberapa wallet
(`Utama`, `Usaha`, `Fee`), semuanya tetap tergabung di bawah member yang sama di
directory (lihat [`../../../10-identity-and-trust-net.md`](../../../10-identity-and-trust-net.md#walletbindingcert)) —
karena itu ada tab wallet. Saldo ditampilkan dalam `fine_mg` (integer, sumber
kebenaran); tampilan gram/fiat adalah lapisan display via toggle bersama
([`../../00-shared/10-unit-display-toggle.md`](../../00-shared/10-unit-display-toggle.md)).
Reserve coverage pool ditaruh langsung di dashboard supaya **freshness-nya
terlihat**, bukan disembunyikan.

## State normal — wallet aktif

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet                                    ⚙  ⤢  │
├──────────────────────────────────────────────────────────┤
│  Om Dud                                    🔔  ＋ Wallet   │
│  ┌──────────────┬──────────────┬──────────────┐          │
│  │ ● Utama      │  Usaha       │  Fee (DLabs) │  ← tab    │
│  └──────────────┴──────────────┴──────────────┘          │
│                                                            │
│   Pool: Komunitas Arisan Emas Bandung                      │
│   Issuer: koperasi-bandung.id  ·  Root CA: ✓ DLabs         │
│                                                            │
│   ╭────────────────────────────────────────────────────╮ │
│   │        5.230.000 fine mg          ≈ 5,23 gram emas   │ │
│   │        Tersedia 5.180.000  ·  Terkunci 50.000        │ │
│   ╰────────────────────────────────────────────────────╯ │
│                                    [ Gram ]  [ Rupiah ]    │
│                                                            │
│   [ Kirim ]   [ Terima ]   [ Exchange ]   [ Redeem ]      │
│                                                            │
│   Riwayat                                                  │
│   ┌────────────────────────────────────────────────────┐ │
│   │ ⚙ Mint diterima (dari reserve)  +1.004.497  25 Jul  │ │
│   │ ↓ Terima dari Rani Wijaya        +1.000.000  25 Jul  │ │
│   │ ↑ Kirim ke Budi Santoso          −1.005.000  24 Jul  │ │
│   │ ⇄ Exchange → Koperasi Jogja        −500.000  20 Jul  │ │
│   │ ↑ Redeem fisik                     −200.000  15 Jul  │ │
│   └────────────────────────────────────────────────────┘ │
│                                                            │
│   Reserve coverage pool: 100,2%  ✓   checkpoint 3 mnt lalu │
╰──────────────────────────────────────────────────────────╯
        ▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁
        [🗂][💰][🌐][📊][⚙]              ← dock DLabsOS
```

Catatan UX pembeda mint vs transfer: entri **"Mint diterima (dari reserve)"**
memakai ikon `⚙` (sumber = reserve/issuer), sedangkan penerimaan dari member lain
memakai `↓` + nama pengirim. UI wajib membedakan keduanya secara visual — mint
bukan "dikirim orang", melainkan kredit `fine_mg` hasil pipeline deposit yang
digating dual-signature (lihat sisi operator di
[`../../20-pool/10-issuer/10-mint-authorization.md`](../../20-pool/10-issuer/10-mint-authorization.md)).

## Detail entri "mint diterima"

Saat entri mint di-tap:

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Detail: Mint Diterima                   │
├──────────────────────────────────────────────────────────┤
│  ⚙ Kredit dari reserve pool                                │
│                                                            │
│  Jumlah          +1.004.497 fine mg                        │
│  Sumber          Reserve pool (bukan member)               │
│  Lot             lot_2026-07-25-004                        │
│  Allocation      alloc_2026-07-25-004                      │
│  Mint auth       mint_2026-07-25-004 (dual-signature ✓)    │
│  Waktu           25 Jul 2026, 09:41                        │
│                                                            │
│  ⓘ Kredit ini muncul karena logam fisik senilai jumlah ini │
│    disetor & diassay masuk reserve, lalu di-mint issuer.    │
╰──────────────────────────────────────────────────────────╯
```

## Edge state — banner incident

Kalau ada insiden pool/wallet, banner reusable muncul di atas kartu saldo (lihat
[`../../00-shared/20-incident-banner.md`](../../00-shared/20-incident-banner.md)).
Contoh wallet suspended:

```text
│  ⚠ Wallet ini suspended — pengiriman/penerimaan            │
│    dinonaktifkan. Histori tetap terlihat.                  │
```

Contoh fork issuer (tombol Kirim/Exchange ikut nonaktif):

```text
│  ⛔ Issuer koperasi-bandung.id SUSPENDED — fork terdeteksi. │
│    Transaksi baru dihentikan. Last checkpoint chk_…1800.    │
```

Contoh coverage turun karena custodian incident:

```text
│  ⚠ Coverage pool turun (lot di-quarantine — insiden         │
│    custodian). Re-assay independen berjalan.                │
│   Reserve coverage pool: 98,7%  ⚠   checkpoint 4 mnt lalu   │
```

Catatan UX: reserve coverage yang **basi** (checkpoint terlalu lama) ditandai
warning kuning walau angkanya ≥100% — freshness sama pentingnya dengan nilai.
Aksi utama (Kirim/Exchange/Redeem) melanjutkan ke
[`60-transfer-compose.md`](60-transfer-compose.md),
[`80-exchange.md`](80-exchange.md), [`90-redemption.md`](90-redemption.md).
