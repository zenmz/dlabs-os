# Pemilik Manfaat — menutup Handover #10 tim modul BO

**Tanggal:** 2026-09-01
**Domain:** `pemilik-manfaat` (BO), `storage/dmigrasi/pemilik-manfaat/`
**Pemicu:** Handover #10 dari tim modul BO — lima kekurangan terukur (K-1..K-5) di
`pemilik_manfaat.dhuta`, lengkap dengan lampiran baris per baris.

## Keadaan saat sesi ini berakhir

| Butir | Keadaan |
|---|---|
| K-1 `transaksi_kuesioner_bo` → `tr_bo_biodata_kuesioner` | **selesai** — 8.744 baris, 21 tertahan |
| K-2 dua baris tanpa `id_laporan` | **selesai** — `id_laporan IS NULL` = 0 |
| K-3 139 `transaksi_bo` tertinggal | **belum** — cerminnya sudah memuat kelima id sampel, tinggal transform |
| K-4 800 rujukan kriteria | **selesai** — 848 baris, 0 sisa berbeda |
| K-5 tiga `setval` | **dijalankan**, tapi tidak menyelesaikan masalahnya (lihat §Yang harus dibaca) |

Rincian angka, bukti, dan batas tiap butir ada di
[`storage/dmigrasi/pemilik-manfaat/README.md`](../../storage/dmigrasi/pemilik-manfaat/README.md)
§Handover #10. Halaman ini hanya memuat yang tak ada di sana: apa yang belum tuntas dan
apa yang harus dikerjakan berikutnya.

## Yang harus dibaca sebelum menyentuh domain ini lagi

**1. `setval` sekali tidak menyelesaikan apa pun, dan itu terukur.** Dua jam sesudah K-5
dijalankan, sequence `tr_bo_transaksi_kuesioner` sudah tertinggal **2.528 id** lagi
(`last_value` 4.820.096 lawan `max(id)` 4.822.624). Sebabnya bukan aplikasi: 456 baris
yang lahir sesudahnya seluruhnya tulisan pipeline dari MySQL dan seluruhnya diklaim
`_dm_owned_keys`. Selama dua penulis berbagi satu ruang id, sequence akan **selalu** usang
dan penyimpanan aplikasi akan gagal `duplicate key` lagi — persis gejala yang K-5
dimaksudkan menyembuhkan. Yang menyelesaikannya memisahkan ruang id (mis. menggeser
sequence aplikasi jauh di atas jangkauan sumber). **Itu keputusan yang belum diambil.**

**2. Dua jalur tangan menunggu diulang lewat pipeline.** K-1 dan K-4 dikerjakan dari tabel
bantu yang ditarik langsung dari MySQL, karena backfill cerminnya tak kunjung dijadwalkan
(plafon global daemon 24 dipakai 17 pipeline). SQL-nya diturunkan dari `mapping dry-run`
jadi transform & gerbangnya identik, tapi:

- baris yang tertahan predikat **tidak** mendarat di `_dm_dlq` — di jalur daemon ia akan
  tercatat beserta kelasnya;
- tabel bantunya potret: tak punya `_dm_key`, tak ikut sweep, tak ada yang memberitahu
  kalau ia basi.

Begitu `stg_mysql.db_bo__transaksi_kriteria_bo` dan `db_bo__transaksi_kuesioner_bo` terisi:
jalankan ulang keduanya lewat jalur normal, lalu buang tabel bantunya
(`--buang-bantu` di kedua skrip). Arbiter `id_old` dan klaim `_dm_owned_keys` sudah ada,
jadi pipeline akan **meng-UPDATE, bukan menggandakan**.

**3. Uji terima Handover #10 akan tetap merah untuk satu angka, dan itu benar.** Mereka
menuntut `count(*) >= 9.402` di `tr_bo_biodata_kuesioner`; hari ini **9.382**. Selisihnya
21 baris yang tertahan karena `id_transaksi_kuesioner`-nya belum ada di `dhuta` — kuesioner
yang lahir sesudah cermin terakhir diperbarui. Ia menutup dirinya sendiri.

## Yang belum dikerjakan

1. **K-3** — menunggu transform pipeline. Tak ada yang perlu dilakukan tangan; cermin
   `db_bo__transaksi_bo` sudah memuat kelima id sampel (159640920, 159640932, 159640940,
   159640956, 159640960). Verifikasi: kelimanya harus muncul di
   `dhuta.tr_bo_pemilik_manfaat.id_bo_old`.
2. **Surat balasan ke tim modul BO** — belum dikirim. Isinya sudah disiapkan di README
   §Handover #10 dan §Batas yang dinyatakan: asal 268.407 baris (terjawab lewat
   `id_sumber_data`), status `wilayah_superapp_temp`, kepemilikan partisi, pembatalan §5
   yang datang terlambat, peringatan ruang id, dan permintaan menyamakan definisi
   populasi (mereka 2.983.157 lawan kita 2.982.481).
3. **Beban baca berat ke primary — dan penyebabnya BUKAN `read_policy` yang hilang.**
   Sore ini `.102` 4/4 dengan 8 antre sementara `.105` 0/4. Dugaan pertama saya keliru dan
   dikoreksi sesi `cdc-polling-optimization`, sesudah saya periksa sendiri: `read_policy.prefer`
   **tak pernah dibaca jalur eksekusi** — pemakainya cuma `mapping/validasi.go:465`
   (validator) dan `daemon/supervisor.go:322` yang hanya mengambil `MaxReplicaLag`. Jadi
   `advokasi-keperdataan` "punya read_policy" itu kosmetik.
   Yang benar-benar memilih node `endpoint.Kolam.Pilih()` — smooth weighted round-robin
   murni atas `weight:` di YAML. Bobot domain ini `10/6/1/1`, jadi primary memikul ~56%
   pembacaan **karena memang ditulis begitu**. Idiom yang dimaksud `endpoint.go:224`
   justru kebalikannya: primary didaftarkan `weight: 0` — hadir sebagai acuan deteksi lag,
   bukan untuk dibaca.
   ⛔ Jangan ubah bobot sebagai "tuning": ia menyeret semantik lag replika. Keduanya
   (bobot berat ke primary, dan `prefer` yang divalidasi tanpa pelaksana) sudah dicatat di
   `pending-work.yml` oleh sesi itu.
4. **Perbaikan `PredikatGagalCast`** (pending-work `dmigrasi-predikat-cast-tak-menjaga-jangkauan`)
   masih ditahan — ia menyentuh `compile/`, dan sesi lain sedang menggarap paket itu.

## Jejak yang ditinggalkan di produksi

- `dhuta.tr_bo_biodata_kuesioner` — kolom `id_old` + `ux_dhuta_tr_bo_biodata_kuesioner_id_old`
  (baru, nullable; baris aplikasi ber-`id_old` NULL dan berada di luar klaim selamanya).
- `stg_mysql.bantu_transaksi_kriteria_bo` (6.145.596 baris) dan
  `stg_mysql.bantu_transaksi_kuesioner_bo` (8.765) — **UNLOGGED, sengaja ditinggalkan**
  sampai cermin resminya terisi. Buang sesudah itu.
- Tiga sequence di-`setval` 2026-09-01 14:46:55 WIB.

## Skrip yang dipakai (semuanya bermode ukur-saja secara bawaan)

`daemons/dmigrasi/skrip/`: `arbiter-biodata-kuesioner/`, `sequence-bo-setval/`
(+ `periksa-tabrakan.sh`), `kriteria-larik-pemilik-manfaat/`,
`biodata-kuesioner-tarik-tangan/` (+ `sisip.sql` yang diturunkan dari `mapping dry-run`).

⚠️ Versi pertama `periksa-tabrakan.sh` **salah** dan memerah tanpa sebab: ia menghitung
baris tulisan pipeline sebagai tabrakan. Yang membedakannya dari tulisan aplikasi adalah
klaim `_dm_owned_keys`, dengan kunci **majemuk** (`id|created_at`) sejak tabel dipartisi.
Sudah diperbaiki — dicatat karena skrip yang memerah tanpa sebab mengajari pembacanya
mengabaikan warna merah.

## Catatan koordinasi

Empat sesi bekerja di repo ini bersamaan. Dua hal yang menyentuh domain ini:

- **`apply` sempat tertahan satu jam** di antrean endpoint `.102`, dan terurai sendiri
  saat sesi lain me-restart daemon. Plafon global 24 dipakai 17 pipeline; antrean terbesar
  `wasiat` dan `advokasi-keperdataan`, bukan hanya fidusia.
- **Kepemilikan commit tercampur dua arah, dan keduanya dicatat di sini supaya tak
  dicari di commit yang salah.** Keempat folder skrip di atas ter-commit oleh sesi lain
  (`18be291f`) yang menyapu seluruh working tree, begitu pula perubahan `pending-work.yml`
  (`f094cc0e`). Sebaliknya, commit saya `6c9c3945` **ikut membawa suntingan sesi lain** di
  `pipeline.yml` — `poll: {interval: 60s → 15m, overlap: 120s → 5m}`, bagian dari
  pekerjaan pelambatan poll `cdc-polling-optimization` — dan pesan commit saya tak
  menyebutnya. Isinya utuh di kedua arah; yang tak cocok cuma atribusinya. Riwayat tidak
  ditulis ulang.
