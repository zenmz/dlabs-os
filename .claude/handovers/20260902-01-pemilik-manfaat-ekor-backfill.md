# Pemilik Manfaat — ekor backfill yang hilang senyap, dan penjadwal yang menyembunyikannya

**Tanggal:** 2026-09-01 (malam, sampai 23:15 WIB)
**Domain:** `pemilik-manfaat`, `storage/dmigrasi/pemilik-manfaat/`
**Commit:** `6f733faa`
**Pemicu:** menutup K-3 Handover #10 — dan menemukan bahwa K-3 bukan yang tim BO kira.

## Keadaan saat sesi ini berakhir

**Handover #10 tuntas, kelima butirnya, dan uji terima mereka LULUS.** K-1 8.765 baris
lewat pipeline · K-2 `id_laporan IS NULL` = 0 · **K-3 selesai 23:05:20** · K-4 848 baris ·
K-5 dijalankan (dan terbukti tak menyembuhkan).

| gerbang uji terima | ambang | hasil 2026-09-02 01:30 |
|---|---|---|
| `tr_bo_biodata_kuesioner` | ≥ 9.402 | **9.403** ✓ |
| `id_laporan IS NULL` | 0 | **0** ✓ |
| lima `id_bo_old` K-3 | 5 | **5** ✓ |
| larik kriteria terisi | naik ±800 | **2.867.699** ✓ |
| 638 baris aplikasi utuh | 638 | **638** ✓ |
| `id_old` ganda | 0 | **0** ✓ |
| utang cermin→target | tersebar, bukan batch | 1 · 11 · 0, semuanya < 15 menit ✓ |

Rincian angka ada di [`README.md`](../../storage/dmigrasi/pemilik-manfaat/README.md)
§K-3 dan §Pemulihannya. Halaman ini hanya memuat yang tak ada di sana.

## Yang harus dibaca sebelum menyentuh domain ini lagi

**1. `sweep` TIDAK bisa dipakai untuk kelas cacat ini, dan saya nyaris menjalankannya.**
Ia membandingkan **sumber dengan cermin**, bukan cermin dengan target
(`daemons/dmigrasi/sweep/`). Untuk baris yang ada di cermin tapi tak ada di target, kedua
sisi yang ia bandingkan sama-sama utuh — ia melapor bersih di atas kerusakan nyata.
Rencana yang disetujui memilih `sweep_now` sebagai mekanisme pemulihan; yang
menyelamatkannya membaca kodenya sebelum menjalankannya, bukan mengujinya sesudah.

**2. Cacah DLQ tak akan pernah turun, dan gerbang "DLQ berambang nol" mustahil dipenuhi.**
`resolved_at` **nol dari seluruh isi `_dm_dlq`**, sementara 1.853 entri menunjuk baris yang
kini sudah ada di target. Ia mengukur "pernah gagal", bukan "masih gagal". Jangan menulis
gerbang verifikasi di atasnya — saya sendiri sempat menulisnya di rencana ini. Yang
membuktikan pemulihan adalah anti-join cermin→target.

**3. Pipeline bisa berhenti mentransform berjam-jam dengan `galat 0` dan `alert 0`.**
Keempat token `pipeline:pemilik-manfaat` dipegang tugas `sweep` yang memblokir menunggu
token endpoint, dan merebutnya lagi tiap selesai satu chunk. `loopTransform` — yang tak
butuh endpoint sama sekali — tak pernah kebagian: `transform_rps` 0 selama 40+ menit
dengan `antrean` 1.699. Menaikkan prioritas **tak menolong**: tangga §80 sudah menaruh
`Transform(2)` di atas `Sapu(4)`, tapi prioritas menentukan pemegang BERIKUTNYA, bukan
mencabut dari pemegang.

⛔ **KOREKSI — "tuas jeda berlingkup tabel" yang semula ditulis di sini TIDAK PERNAH
BEKERJA.** Jeda 22:58 dikirim memakai nama CERMIN (`db_bo__transaksi_bo`), sementara
`terjeda()` membandingkan scope dengan `e.Tabel` dari mapping — nama PENDEK
(`transaksi_bo`, `supervisor.go:571`). Tak pernah cocok, dan `/control` tetap menjawab
`ok: true` (cacat `dmigrasi-pause-menerima-nama-tabel-yang-tak-ada`). Transform jalan
23:04 karena sweep-nya kebetulan selesai, bukan karena jeda itu.

Yang tetap benar: `loopTransform` (`:1651`) memeriksa `LingkupPipeline` sementara poll &
sweep diperiksa per tabel (`:1112`), jadi jeda tabel **secara rancangan** tak menyentuh
transform. Yang belum terbukti: bahwa ia cukup melepas token pipeline tepat waktu.
**Nama scope-nya nama PENDEK**, dan keberhasilannya dibuktikan dari `fase` tiap tabel di
`GET /status` berbunyi `paused:` — bukan dari `ok: true`.

⛔ **`GET /pipelines` tetap menjawab `jalan` untuk pipeline yang dijeda** (cacat §60,
`daemons/dmigrasi/CLAUDE.md`). Catat sendiri daftar yang kamu jeda, dan buktikan
pencabutannya dari `metrics_window`/`select count(*) from jeda`, bukan dari route itu.

**4. Cara memulihkan, kalau terulang.** Antrekan ulang kuncinya — jangan menulis baris
dengan tangan:

```sql
INSERT INTO stg_mysql._dm_changeq_<cermin> (_dm_key, _dm_version, op)
SELECT s._dm_key, s._dm_version, 'U' FROM stg_mysql.<cermin> s
 WHERE <penyaring mapping> AND NOT EXISTS (SELECT 1 FROM <target> t WHERE t.<key> = s.<key>);
```

Transform mengonsumsinya lewat jalur normal: mapping, DLQ, dan gerbang kepemilikan yang
sama. **INDUK DULU, baru anaknya** — `id_laporan` memakai `lookup … on_missing: dlq`, jadi
menyapu anak lebih dulu justru menambah DLQ. Transform hanya membaca `seq` dan `_dm_key`
dari antrean (`transform/transform.go:466`); payloadnya ia baca ulang dari cermin.

## Yang belum dikerjakan

1. **Surat balasan ke tim modul BO** — draf lengkap di
   [`surat-balasan-handover10.md`](../../storage/dmigrasi/pemilik-manfaat/surat-balasan-handover10.md),
   **belum dikirim**. Di dalamnya ada satu pertanyaan yang hanya mereka bisa jawab:
   44.260 `transaksi_bo.id_transaksi` menggantung di `db_bo` sendiri (16 sampel diuji
   langsung ke MariaDB, nihil semua).
2. **`bantu_transaksi_kriteria_bo` (6.145.596 baris) MASIH DITAHAN**, dan itu disengaja:
   cermin resminya baru ±530 ribu dari 6,1 juta. Ia satu-satunya salinan lengkap yang kita
   punya. Buang HANYA sesudah cermin resminya penuh dan K-4 dijalankan ulang lewat
   pipeline. Kembarannya untuk K-1 sudah dibuang, karena jalur pipelinenya sudah terbukti.
3. **Ruang id `tr_bo_transaksi_kuesioner`** — masih satu ruang untuk dua penulis.
   Keputusan produk, menunggu pemilik repo. `setval` sudah terbukti bukan obatnya.
4. **Dua cermin baru masih kosong — dan sebabnya BUKAN rebutan slot.** Sepanjang hari ini
   saya (dan handover sebelumnya) menyatakan backfillnya kelaparan token. Keliru:
   `strategy: fullscan` memetakan ke `strategiTakDikelola` (`daemon/supervisor.go:1926`,
   komentarnya sendiri: *"Belum dijalankan supervisor"*) — strategi yang dinyatakan tapi
   belum diimplementasikan. Keduanya tak pernah ikut antrean sama sekali. Sudah diperbaiki
   jadi `strategy: sweep_only` dan di-`apply`; **backfillnya belum tuntas saat sesi ini
   berakhir — periksa `stg_mysql.db_bo__transaksi_kriteria_bo` (harus ±6,1 juta) dan
   `db_bo__transaksi_kuesioner_bo` (±8.765) sebelum melangkah.**
   ⚠️ Tiga sasaran lain masih `fullscan` dan karena itu juga tak dijaga siapa pun:
   `kriteria_bo` (56), `jenis_identitas` (3), `master_lembaga_kuesioner` (8). Cerminnya
   terisi karena pernah dimuat lewat CLI, bukan karena daemon menjaganya.
   Selama cermin resminya kosong, K-1 & K-4 bersandar pada
   dua tabel bantu UNLOGGED di `stg_mysql` (`bantu_transaksi_kriteria_bo` 6.145.596 baris,
   `bantu_transaksi_kuesioner_bo` 8.765) yang **tak ikut sweep dan tak ada yang
   memberitahu kalau ia basi**. Begitu cermin resminya terisi: jalankan ulang lewat
   pipeline (arbiter `id_old` dan klaim `_dm_owned_keys` sudah ada, jadi ia meng-UPDATE
   bukan menggandakan), lalu `--buang-bantu` di kedua skrip.
5. **Empat cacat mekanis dicatat, tak satu pun diperbaiki** — `pending-work.yml` klaster
   `dmigrasi`: `dmigrasi-ekor-backfill-tak-pernah-ditransform`,
   `dmigrasi-token-pipeline-ditahan-selama-menunggu-token-endpoint`,
   `dmigrasi-dlq-tak-pernah-ditandai-selesai`. Yang kedua bukan masalah domain ini saja:
   pipeline mana pun di mesin ini bisa berhenti mentransform tanpa gejala.

## Dua rencana saya sendiri yang gugur sesudah diuji

**1. `sweep_now` sebagai mekanisme pemulihan — gugur sebelum dijalankan.** `sweep`
membandingkan sumber dengan cermin, bukan cermin dengan target.

**2. Plafon manual (`--plafon-endpoint`/`--plafon-pipeline`) — gugur SESUDAH manifest
disunting, sebelum daemon di-restart.** Sesi `cdc-polling-optimization` menahannya dan saya
verifikasi sendiri:

- Commit `b073a84b` (2026-09-01 19:07) justru **melepas** kedua flag itu atas permintaan
  pemilik repo, dan mengukur byte step1 naik **1,92×** sesudahnya. Menulisnya kembali
  berarti membalik perubahan berumur tiga jam yang sudah terukur.
- `Gerbang.Sesuaikan` (`gerbang.go:381`) hanya menyetel kolam `!eksplisit`, jadi plafon
  operator **membuka loop kendali tuner** — ia menaikkan paralel, gerbang tak ikut,
  throughput tak berubah, lalu ia menyimpulkan "tak ada perbaikan" dan mundur sampai
  paralel=1. Plafon manual adalah penyebab gejalanya, bukan obatnya.
- Dan manfaatnya nol dari awal: jumlah pekerja backfill diambil **langsung dari tuner**
  (`backfill/run.go:634` `mau := r.opt.Tuner.Paralel()`, juga `pekerjaAwal()` dan
  `supervisor.go:1424`), bukan dari gerbang. Empat token di atas tuner yang duduk di
  paralel=1 tetap menghasilkan satu pekerja — dan kolam justru tampak LAPANG saat backfill
  tercekik.

Manifest dikembalikan lewat `git checkout`; daemon **tidak jadi di-restart**. Satu klaim
lain dari sesi lain — bahwa daemon yang berjalan sudah memakai `--plafon-endpoint 4` —
**tidak** saya teruskan: prosesnya nyata cuma `--plafon-global 48`.

## Jejak yang ditinggalkan di produksi

- Empat jeda berlingkup tabel dipasang 22:58 & 23:11 dengan nama yang SALAH (nama cermin,
  bukan nama pendek) — tak menghentikan apa pun, dan sudah dicabut.
- **CDC dijeda di SELURUH pipeline 2026-09-02 02:00** atas keputusan pemilik repo: 65 tabel
  di 19 pipeline, berlingkup tabel, dengan nama pendek yang benar. Pipeline-nya sendiri
  tetap `jalan`; transform tak tersentuh. ⚠️ Jeda tabel menghentikan **poll DAN sweep**
  sekaligus (satu `loopTabel`), jadi deteksi DELETE dan perubahan senyap ikut mati selama
  ini berlaku. Daftar lengkap:
  `storage/daemons/dmigrasi/DIJEDA-CDC-oleh-sesi-pemilik-manfaat.json` — cabut dari sana,
  dan buktikan pencabutannya dari `fase` tiap tabel, bukan dari `ok: true`.
- Tiga pipeline fidusia sempat dijeda 22:12 dan **dicabut 22:22** — jeda itu keliru sasaran
  (yang memegang `.102` `perkumpulan`, bukan fidusia) dan tak membeli apa pun. Kedua sesi
  fidusia dikabari sebelum dan sesudah.
- `stg_mysql.bantu_transaksi_kriteria_bo` & `bantu_transaksi_kuesioner_bo` — masih parkir.

## Kekeliruan sendiri yang dicatat supaya tak diulang

- **`periksa-utang-transform.sh` versi pertama mencetak `SEMUA BAGIAN LULUS` di atas data
  yang jelas rusak.** `read -r ts n` memecah timestamp PostgreSQL pada spasinya, jadi `n`
  terisi jam dan perbandingan integer gagal diam-diam. Sudah diperbaiki dengan pemisah TAB
  **dan** penolakan eksplisit kalau sebarannya tak terbaca sebagai angka. Ini kambuhan
  pelajaran yang sama dengan `periksa-tabrakan.sh` sesi sebelumnya.
- **Anti-join tanpa penyaring mapping melebihkan besar-besaran.** Tanpa syarat
  induk-harus-ada, `transaksi_bo` melaporkan 59.553 utang — 57.105 di antaranya anak yatim
  `db_bo` yang memang tak punya induk untuk dirujuk. Syarat tiap pasangan di skrip itu
  WAJIB memuat seluruh penyaring mapping.
- **Jeda fidusia dipasang di atas hipotesis yang tak diperiksa.** Saya menjeda tiga
  pipeline orang lain sebelum memeriksa siapa yang benar-benar memegang slotnya. Ia dicabut
  10 menit kemudian tanpa kerugian, tapi urutannya terbalik: periksa pemegangnya dulu.

## Catatan koordinasi

Empat sesi bekerja di repo ini. `fidusia` dan `fidusia-deep` memeriksa tanda tangan
`_dm_seen_at` di domainnya sesudah dikabari; **keduanya melaporkan nol utang** di anggota
yang diuji. Sebabnya bentuk, bukan keberuntungan: backfill fidusia per-anggota partisi
berbatas atas tertutup — anggota baru lahir sebagai TABEL baru, bukan sebagai id yang lebih
besar di tabel lama, jadi tak ada ekor terbuka yang bisa tumbuh. Keluarga yang anggotanya
bertambah (`tbl_transaksi_roya`, tanggal 1 & 16) belum diperiksa dan disebut `fidusia`
sendiri sebagai kandidat.

`fidusia` juga melaporkan 12+ chunk `state='failed'`, `attempts=1`, `rows_done=0` pada
21:06–22:16 (`baca sumber: invalid connection`, `COPY ke temp: timeout`) yang **tak pernah
dicoba ulang**. Jam kejadiannya di luar jendela jeda saya (22:12–22:22). Kalau gejala
sejenis muncul di domain ini, kemungkinan infrastruktur bersama.

Commit `6f733faa` memakai pathspec eksplisit; suntingan sesi lain di `.dlabs/`,
`storage/dmigrasi/fidusia/`, dan `storage/dmigrasi/advokasi-keperdataan/` **tidak** ikut
terbawa.
