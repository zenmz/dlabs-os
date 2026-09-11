# Renewal Signer — Mockup Dashboard Auto-Renewal

> Bagian dari klaster [`../../README.md`](../../README.md). **Status: eksplorasi
> konsep, bukan spec final.** Layar di folder ini dibayangkan sebagai **console
> operasional online** milik operational renewal signer (key hot, machine-bound,
> disertifikasi Root CA cold — bukan Root CA itu sendiri). State lain dirujuk ke
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md).

Folder `30-renewal-signer/` adalah sudut pandang **operational renewal signer** —
service online yang menjalankan cek threshold auto-renewal cert secara rutin,
sehingga Root CA cold nyaris tak perlu dibuka untuk renewal biasa. Keputusannya
**murni cek angka**, tanpa judgment manusia: kumulatif `asset_network_fee`
trailing window (default 90 hari) vs **floor cost-recovery**, plus invariant
kesehatan (reserve coverage 100%, tidak ada suspension/incident terbuka). Lolos
→ reissue otomatis, cert baru menyambung sebelum yang lama expired. Tidak lolos →
cert dibiarkan expired natural (pool jatuh isolated) — dan ini **bukan fee
incident**, cuma konsekuensi normal aktivitas di bawah threshold. Prinsip yang
dijaga: threshold = **cost-recovery, bukan profit-gate**, dan kendali pool tidak
pernah pindah ke DLabs.

## Daftar file (1 layar renewal signer)

| # | File | Isi |
|---|---|---|
| 1 | [`00-renewal-dashboard.md`](00-renewal-dashboard.md) | Dashboard per pool: kumulatif fee trailing window vs floor, reserve coverage, incident terbuka; lolos → auto-reissue log; tidak lolos → cert dibiarkan expired (bukan incident). |

## Prinsip yang dipegang layar di sini

- **Cek angka, bukan judgment.** Auto-renewal deterministik dari fee terkumpul +
  invariant yang sudah ada — siapa pun bisa mengaudit sendiri hasilnya.
- **Threshold = cost-recovery.** Floor menutup biaya marginal DLabs melayani
  pool; tidak pernah dinaikkan jadi alat memaksa volume.
- **Gagal renewal ≠ incident.** Cert expired karena di bawah floor adalah
  konsekuensi normal, bukan penyimpangan yang perlu suspension/investigasi.
- **Online, tapi cuma menyambung.** Signer ini reissue rutin; reissue manual saat
  pool minta resume tetap ceremony Root CA cold, bukan di sini.
