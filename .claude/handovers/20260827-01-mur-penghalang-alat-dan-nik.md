# 2026-08-27 — `m_user_reference`: tiga penghalang alat dicabut, NIK NOTARIS naik 3x

Sesi bertopik "maksimalkan migrasi `user_reference`" (project `ahuarchitecture`,
`docs/layanan/userman/`). Empat arah dikerjakan atas permintaan user: PEMILIK_MANFAAT,
PTP, deteksi perubahan, dan cakupan NIK.

**Commit:** `ec99fd4` (server.test, `daemons/dmigrasi`) dan `8a40c60` (ahuarchitecture,
`docs/layanan/userman`). Keduanya pakai pathspec eksplisit — ada sesi lain yang commit
di kedua repo sepanjang sesi ini.

---

## Yang berubah

**Tiga cacat kelas "setelan yang tak pernah sampai ke pelaksananya".** Ketiganya lahir
dari satu pertanyaan (kenapa PEMILIK_MANFAAT tak bisa lewat DMigrasi) dan tak satu pun
menimbulkan galat sebelumnya. Rinciannya di `daemons/dmigrasi/CLAUDE.md` §51–§53.

1. Byte NUL menjatuhkan CHUNK, bukan barisnya → kini dialihkan ke DLQ kelas `byte_nul`.
   Sambil itu ketahuan kolom biner tak pernah di-hex-encode padahal `stage/types.go`
   menjanjikannya, dan retry DLQ menimpa `error_class` entri byte_nul jadi `constraint`.
2. `columns.include/exclude` tak pernah sampai ke pembangun cermin. Parameter seleksi
   di `stage.BacaTabel` kini WAJIB, jadi kompiler menuntut ke-12 pemanggil memilih.
3. Sweep daemon selalu `keyset` (buta terhadap UPDATE). `sweep.kind` kini setelan
   mapping yang divalidasi DAN dibaca supervisor.

**NIK NOTARIS 9.535 → 29.900 (24,4% → 76,6%).** Sumber kedua `AHU_NOTARIAT.ahu_notaris`
(`username` + `nomor_ktp`) ketemu karena pencarian sebelumnya hanya menyisir nama kolom
`%nik%`/`%ktp%`. Total `m_user_reference` 25.408 → 45.773 ber-NIK.

---

## Keputusan yang perlu diketahui, beserta alasannya

- **Baris ber-NUL DIALIHKAN, bukan dibersihkan.** Membuang byte-nya adalah menafsirkan
  nilai di step 1 (I-1); sesudah dibuang, hasil tafsir tak bisa dibedakan dari nilai
  yang memang begitu di sumber. Payload DLQ-nya diagnostik (0x00 dirender `\x00`), dan
  karena itu retry MENOLAKNYA — menuliskannya akan menyimpan nilai yang berbeda dari
  sumbernya.

- **Kolom biner dikecualikan dari pengalihan NUL.** Cermin menyimpannya `bytea`, yang
  memang boleh memuat 0x00. Tanpa pengecualian ini, perbaikannya akan mengosongkan
  setiap kolom blob sambil lulus uji utamanya.

- **`stage.Buat` MENOLAK cermin yang bentuknya beda dari mapping**, tidak memperbaikinya
  sendiri. Menambah/membuang kolom cermin diam-diam berarti memutuskan hal yang cuma
  bisa diputuskan orang yang tahu kenapa mappingnya berubah.

- **Lima pipeline pindah ke `sweep.kind: checksum`**, tiga yang penanda waktunya 0%
  kosong (APOSTILE/KOPERASI/PARPOL) sengaja TETAP `keyset` — mereka kontrol yang
  membuktikan setelannya dibaca, bukan ditimpa borongan.

- **UPDATE NIK dibatasi `nik IS NULL`.** Bukan kehati-hatian berlebih: itu membuat
  pemuatan secara mekanis tak bisa menimpa, jadi sumber baru tak pernah diam-diam
  mengalahkan sumber lama, dan menjalankannya ulang aman.

- **5 akun NOTARIS yang kedua sumber NIK-nya bertentangan dibuang lewat bentuk query**
  (UNION ALL dulu, `HAVING count(DISTINCT nik)=1` atas gabungannya) — bukan dipilih
  tangan. Kelimanya tetap memegang NIK lamanya; bahwa NIK mereka kini diketahui ambigu
  perlu ditindaklanjuti di sumbernya.

---

## Status akhir produksi

Daemon dmigrasi restart 11:41 dengan binary baru, 9/9 pipeline `jalan`, **nol alert**.
`m_user_reference` 223.624 baris, 45.773 ber-NIK, `md5` tanpa penanda **0**, NIK bukan
16 digit **0**, DLQ tertahan **0**.

Bukti: `dlq`/`mapping`/`poll`/`sweep`/`serve-proof` LULUS; `hashcheck` & `exprcheck` 0
tak setara; ranjau fixture baru **M17** (byte NUL) + kontrolnya, `FixtureVersion` naik
ke `3`, `seed --audit` jadi 26 pemeriksaan.

---

## Pekerjaan yang MASIH TERBUKA

1. **PEMILIK_MANFAAT belum pindah ke DMigrasi** — ini yang paling bernilai berikutnya.
   Kedua penghalang alatnya sudah dicabut dan dibuktikan, tapi pipeline-nya belum
   didaftarkan: 64.301 akun masih muatan SQL 2026-08-26 **tanpa CDC**. Yang tersisa:
   daftarkan `pemilik_manfaat.yml` ke daemon (`POST /pipelines`), backfill dengan
   `--resnapshot`, lalu `periksa`. Harapkan ~5 baris masuk DLQ `byte_nul` — itu perilaku
   yang benar, bukan kegagalan.

2. **Selisih PTP 425.723 vs 228.871 belum diturunkan sampai cocok.** Bukti kuat mengarah
   ke "PTP bukan lubang" (2.000/2.000 sampel akunnya sudah ada di `userman.public.m_users`
   lengkap dengan NIK; 188.666 baris yang hanya ada di arsip seluruhnya dari tabel DEV
   `m_users_temp`). Tapi selama dua angka itu belum dipertemukan, kesimpulannya belum
   boleh jadi keputusan. Detail di `10-etl-…` §3.

3. **3 kegagalan BAWAAN di `fixture/step2-proof.sh`** (retensi antrean: "entri tua yang
   sudah dikonsumsi dibuang", "entri tabel tanpa konsumen dibuang", "jumlahnya
   dilaporkan terpisah"). Sudah diverifikasi identik dengan baseline HEAD lewat worktree
   terpisah — **bukan** regresi sesi ini, dan belum disentuh.

---

## Sengaja TIDAK disentuh

- `storage/dmigrasi/mur-*/pipeline.yml` (untracked) tidak di-commit ke server.test —
  sumber kebenarannya `ahuarchitecture/docs/layanan/userman/11-pipeline-dmigrasi/`, dan
  kelimanya sudah diperbarui + di-commit di sana supaya keduanya tak menyimpang.
- `ahuarchitecture/docs/04-kredensial.md` uncommitted — suntingan sesi lain.
- `docs/10-planning/95-dmigrasi/` dan `pending-work.yml` tidak diubah.

---

## Pelajaran yang layak dibawa

- **Uji bisa hijau sambil tak menguji jalurnya.** Satu uji dibuang di tengah sesi karena
  tetap PASS walau supervisor disabotase — ia memanggil fungsi penerjemah langsung, bukan
  jalur yang dilewati pemanggilnya (§35). Penggantinya memeriksa `sweep.Opsi` yang
  benar-benar diserahkan, dan terbukti memerah.
- **Regresi bisa muncul hanya di jalur penuh.** "20.000 baris masuk antrean untuk 50
  baris yang berubah" tak muncul sama sekali di uji minimal. Yang memisahkan regresi dari
  kegoyahan skrip: baseline HEAD dibangun di `git worktree` terpisah lalu dijalankan
  dengan kondisi identik, dua kali masing-masing.
- **Cocok karena kebetulan tak bisa dibedakan dari cocok karena benar** sampai ada yang
  mengubah salah satunya. Tiga skrip fixture membangun cermin tanpa `--mapping` lalu
  membacanya dengan mapping; itu aman selama `exclude` tak berlaku, dan langsung pecah
  begitu berlaku.
