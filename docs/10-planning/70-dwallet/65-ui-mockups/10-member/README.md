# Tier Member — Individu End-User

> Bagian dari klaster mockup [`../README.md`](../README.md).

Tingkat paling bawah trust network: **individu** yang mengendalikan wallet-nya
sendiri. Semua surface di tier ini adalah **wallet app DLabsOS** (bukan console
operator). Sub-role selain holder (introducer, guardian, beneficiary) bukan
aplikasi terpisah — mereka **aksi tambahan di dalam app member yang sama**, jadi
dipisah folder untuk kejelasan peran, bukan karena beda platform.

| Role | Folder | Peran |
|---|---|---|
| Holder | [`00-holder/`](00-holder/README.md) | Wallet app utama: join, buat wallet, saldo, transfer, exchange, redemption, recovery. |
| Introducer | [`10-introducer/`](10-introducer/README.md) | Menandatangani endorsement calon member baru (min. 2 introducer). |
| Guardian | [`20-guardian/`](20-guardian/README.md) | Mengonfirmasi pemilik saat recovery device/key hilang (quorum). |
| Beneficiary | [`30-beneficiary/`](30-beneficiary/README.md) | Menerima warisan via `SuccessionDirective`/adjudikasi pool. |
