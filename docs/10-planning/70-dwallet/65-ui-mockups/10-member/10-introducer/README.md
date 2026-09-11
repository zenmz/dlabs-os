# Introducer — Member yang Menjamin Calon Baru

> Bagian dari klaster [`../../README.md`](../../README.md). Sub-role dari member
> biasa: aksi terjadi di dalam app member yang sama, bukan console terpisah.

Introducer adalah **member aktif** yang menandatangani `MemberEndorsement` untuk
menjamin bahwa calon member benar-benar orang yang dikenalnya — pintu masuk
trust net pool. Bukan jabatan; setiap member aktif bisa diminta jadi introducer
oleh calon, dan minimal **2 introducer** diperlukan per calon sebelum membership
operator menerbitkan `MembershipCert`.

| File | Isi |
|---|---|
| [`00-endorse-member.md`](00-endorse-member.md) | Terima permintaan endorsement, verifikasi calon dikenal, tanda tangani `MemberEndorsement` atau tolak. |
