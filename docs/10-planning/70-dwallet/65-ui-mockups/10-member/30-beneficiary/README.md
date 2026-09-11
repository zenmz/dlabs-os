# Beneficiary — Penerima Suksesi (Warisan Aset)

> Bagian dari klaster [`../../README.md`](../../README.md). Sub-role dari member
> biasa: aksi terjadi di dalam app member yang sama, bukan console terpisah.

Beneficiary adalah **member aktif** yang menerima saldo pemilik yang
meninggal/tidak dapat bertindak — lewat `SuccessionDirective` yang didaftarkan
pemilik (jalur A), atau lewat adjudikasi pool succession policy jika tak ada
directive (jalur B). Tidak ada pewarisan ke identity anonim. Penerimaan selalu
berupa `recovery_adjustment` yang visible di directory (recovery event, bukan
transfer biasa), dengan cooling-off panjang + notice pool.

| File | Isi |
|---|---|
| [`00-succession-claim.md`](00-succession-claim.md) | Notifikasi klaim suksesi (jalur A / jalur B) + konfirmasi penerimaan `recovery_adjustment` ke wallet-mu. |
