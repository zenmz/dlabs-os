# Guardian — Member yang Mengonfirmasi Recovery

> Bagian dari klaster [`../../README.md`](../../README.md). Sub-role dari member
> biasa: aksi terjadi di dalam app member yang sama, bukan console terpisah.

Guardian adalah **member aktif** yang sudah menandatangani ack di
`RecoveryPolicy` sebuah wallet (didaftarkan saat pemilik memilihnya, tidak bisa
sepihak) — ketika pemilik itu kehilangan device/spend key, guardian yang
mengonfirmasi bahwa pemohon recovery benar-benar si pemilik, ATAU menandai
pengajuan mencurigakan sehingga recovery berhenti. Quorum default **2 guardian**.

| File | Isi |
|---|---|
| [`00-approve-recovery.md`](00-approve-recovery.md) | Terima notifikasi permintaan recovery, review binding history/pemilik, konfirmasi atau tandai mencurigakan. |
