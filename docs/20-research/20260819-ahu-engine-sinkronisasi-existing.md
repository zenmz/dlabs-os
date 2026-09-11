# Observasi: perangkat sinkronisasi AHU yang sudah berjalan

> **Tanggal observasi: 2026-08-19.** Snapshot pada titik waktu itu — bukan kebenaran
> permanen, dan **bukan keputusan arsitektur**. Ini bahan mentah untuk merancang
> DMigrasi ([`../../plugins/DMigrasi/docs/README.md`](../../plugins/DMigrasi/docs/README.md)).
>
> **Arahan yang membingkai catatan ini:** sistem lama boleh dipelajari, **tidak untuk
> diturunkan**. DMigrasi adalah produk **generik multi-project**; yang di bawah ini
> adalah satu lingkungan. Karena itu tiap temuan di sini sudah disaring: mana yang
> prinsip (boleh masuk dokumen inti DMigrasi) dan mana yang cuma fakta satu tempat
> (tetap tinggal di sini atau di dokumen kasus AHU).

Sebelum DMigrasi ada, di lingkungan AHU sudah berjalan sebuah engine sinkronisasi
produksi. Nilainya bagi kita bukan arsitekturnya, melainkan dua hal: **fakta lingkungan
yang menutup pertanyaan terbuka**, dan **pelajaran dari kerusakan nyata** yang sudah
mereka bayar mahal.

---

## 1. Bentuk lingkungan

```
   MariaDB 10.6.21 (produksi, read-only bagi kita)
   AHU_FIDUSIA + domain lain berpola AHU_XXX
        │
        │  hanya SELECT. Hak binlog diminta & DITOLAK PERMANEN 2026-08-13.
        ▼
   PostgreSQL 16.9 — satu cluster, 31 database (satu per domain)
        ├─ skema `dhuta`  = PRODUKSI (sasaran sinkronisasi)
        └─ skema `public` = DEV/STAGING + tabel `*_temp` warisan
                            yang MASIH dilayani aplikasi lama
```

Angka skala yang membentuk seluruh pertimbangan performa:

| | |
|---|---|
| Cakupan yang sudah dipetakan | **362 mapping** di **18 domain** |
| Tabel terbesar yang teramati | **131,9 juta baris**, dibagi **334 partisi bulanan** |
| Database terbesar yang disebut | ~20 GB |
| Koneksi logis terdaftar | 24 |

## 2. Angka terukur — dan mana yang mengubah desain kita

| Pengukuran | Hasil | Artinya bagi DMigrasi |
|---|---|---|
| Mesin di dalam jaringan vs lewat VPN | **~90 MB/s vs ~4 MB/s (22×)** | runner **wajib** di dalam jaringan; menjalankan dari laptop lewat VPN bukan pilihan serius untuk data ratusan GB |
| Kompresi protokol MySQL di LAN | **94 → 51 detik saat DIMATIKAN** | kompresi menolong di jalur sempit, **merugikan** di jalur lebar (CPU sumber jadi hambatan) → jadikan setelan per-endpoint |
| Paralelisme 4 vs 8 pekerja | **10:05 vs 15:23 — 8 pekerja 52% LEBIH LAMBAT**, beban sumber hampir 2× | plafonnya **jalur jaringan ke sumber**, bukan kapasitas DB. Menambah pekerja bisa memperburuk |

Angka ketiga itu yang paling berharga, karena ia **membantah** asumsi yang sempat
kutulis di rancangan konkurensi ("naikkan pekerja selama throughput naik"). Adaptasi
harus bisa **turun**, punya plafon manual, dan diukur lebih dulu.

## 3. Bentuk engine lama, ringkas

Bukan untuk ditiru — untuk dikenali:

- Satu proses OS, **satu goroutine per mapping** (mapping ≈ satu tabel tujuan).
- Checkpoint di **SQLite (WAL)**, di-key per mapping: posisi CDC, cursor backfill,
  gerbang on/off, log, statistik.
- **CDC = watermark-poll**, bukan binlog — konsekuensi hak akses yang ditolak, bukan
  pilihan desain. Kursornya keyset komposit `(watermark, pk)`:
  `WHERE (wm > ?) OR (wm = ? AND pk > ?) ORDER BY wm, pk LIMIT n`, yang menyelesaikan
  masalah banyak baris berbagi timestamp yang sama.
- **Backfill** keyset atas PK, batch ~20.000, upsert `ON CONFLICT DO UPDATE`.
- **Serah-terima backfill→CDC**: batas atas diambil dari **`SELECT NOW()` di sumber**,
  bukan `MAX(watermark)`.
- Kendali berlapis empat level (layanan → cluster sumber → cluster tujuan → per tabel),
  dan yang dikembalikan bukan sekadar "mati" melainkan **level mana** yang menahan.
- Throttle berlapis: jadwal jam sibuk (Sen–Jum 06.00–18.00 WIB diperlakukan ketat),
  reaktif terhadap `Threads_running` + durasi query, token bucket per koneksi, dan
  plafon per tabel.
- Verifikasi lewat perintah terpisah, bukan otomatis: audit struktur, parity jumlah
  baris, kunci yatim, dan cakupan kunci.

**Transformasi terjadi di jalur aliran**: lookup ke tabel induk **di tujuan** dijalankan
saat batch mengalir, untuk mengisi kolom relasi. Ini titik perbedaan terpenting dengan
rancangan kita — lihat §5.

## 4. Pelajaran dari kerusakan nyata

Bagian paling mahal, dan yang paling layak diwarisi:

| Kejadian | Akar | Pelajaran |
|---|---|---|
| **Tiga proses menulis satu tabel** → 446 berkas menempel ke baris orang lain | tak ada penjaga kepemilikan | satu penulis per tabel tujuan harus **dipaksa sistem**, bukan disiplin manual |
| Klaim lock hilang diam-diam | advisory lock Postgres bersifat **session-level**; dipanggil lewat pool, ia lenyap begitu koneksi dikembalikan | lock **wajib** dipegang di koneksi **dedicated** selama pekerjaan hidup |
| Batch ditolak seluruhnya | dua baris berkunci sama dalam satu batch → `ON CONFLICT DO UPDATE cannot affect row a second time` | dedup dalam batch sebelum upsert |
| Baris bertambah tiap backfill diulang | **kunci NULL** tak pernah konflik, jadi selalu jadi baris baru | buang/karantina baris berkunci NULL |
| Baris masuk sebagai baris BARU alih-alih update | nilai kunci di sumber punya **spasi di ujung**, di tujuan tersimpan ter-trim | kolom yang dipakai sebagai kunci **wajib** dinormalisasi lebih dulu |
| 232 baris ditulis ke tempat yang salah | skema dev & prod dijangkau **koneksi yang sama**, pembedanya cuma nama skema | pembeda prod/dev jangan cuma satu kata di query |

## 5. Tiga pertanyaan rekonsiliasi yang berbeda — dan boleh berbeda jawaban

Temuan konseptual yang langsung berguna: "apakah datanya sama?" ternyata **tiga**
pertanyaan, dan mencampurnya menghasilkan alarm palsu.

| Pertanyaan | Cara | Batas |
|---|---|---|
| Sama **banyaknya**? | `COUNT(*)` dua sisi, memakai **query sumber yang sama persis** dengan yang dipakai sinkronisasi (bukan `COUNT(*)` tabel mentah — kalau ada join/filter, populasinya beda) | tak melihat isi kolom; tak mendeteksi hapus-lalu-tambah berjumlah sama |
| Ada baris tujuan yang **sudah tak punya asal**? | bandingkan **himpunan kunci** dua sisi | mahal — seluruh kunci dimuat ke memori |
| Ada baris sumber yang **belum sampai**? | sapu seluruh kunci sumber, tanyakan keberadaannya ke tujuan per batch | memeriksa **keberadaan kunci**, bukan isi |

Yang penting: pertanyaan 1 dan 2 bisa memberi angka yang tampak bertentangan pada tabel
yang sama, **dan keduanya benar** — karena yang satu menghitung populasi query sumber
sementara yang lain menghitung populasi efektif setelah baris tertentu dibuang aturan.
Perbedaan sebesar jumlah baris yang dibuang adalah **keadaan normal, bukan temuan**.

## 6. Yang dipertimbangkan vs yang sengaja ditinggal

**Layak dipertimbangkan** (mekanisme, bukan bentuk):

- Pemisahan tiga pertanyaan rekonsiliasi di atas.
- Gerbang kendali berlapis yang **menyebut level penahannya**.
- Urutan antar-pekerjaan yang **ditegakkan mesin** (tabel induk harus selesai sebelum
  tabel yang me-lookup-nya), bukan catatan manual.
- Membaca batch berikutnya sambil menulis batch sekarang.
- Beberapa pembaca paralel atas satu tabel besar.
- Pengetahuan domain: pola tabel `*_temp` warisan, tabel tanpa PK formal, dan tabel
  sumber berpartisi bulanan.

**Sengaja ditinggal — inilah "model lama" yang tidak diturunkan:**

> **Transformasi di jalur aliran.** Melakukan lookup ke tabel tujuan sementara data
> mengalir memaksa lahirnya cache lookup, pemangkasan kunci partisi, prefetch dua fase
> untuk join yang lambat, dan sharding pembaca — satu kelas kerumitan yang seluruhnya
> ada karena join dikerjakan **saat data bergerak**.
>
> Di rancangan dua langkah DMigrasi, kerumitan itu **hilang dengan sendirinya**: begitu
> semua tabel mendarat di staging, lookup dan join kembali jadi SQL biasa di satu
> database. Ini bukan klaim bahwa kita lebih pintar — engine lama tidak punya pilihan
> itu karena ia menulis langsung ke skema akhir.

## 7. Yang justru DIBUKA oleh observasi ini

Observasi menutup beberapa pertanyaan, tapi membuka yang lebih berat — semuanya masuk
[`../../plugins/DMigrasi/docs/95-open-questions.md`](../../plugins/DMigrasi/docs/95-open-questions.md):

1. DMigrasi **menggantikan** engine yang berjalan, atau **hidup berdampingan**? Kalau
   berdampingan, dua engine menulis tabel yang sama — persis kerusakan di §4 baris 1.
2. Target kita **skema yang sudah ada dan sudah terisi**, atau skema baru?
3. **Staging ditaruh di mana?** Konsep itu tak punya preseden di sana, dan cluster
   tujuan adalah produksi.
4. Sumber berpartisi bulanan (334 partisi) — rancangan kita belum mengenalnya.

---

## Sumber

- **Observasi langsung 2026-08-19** atas dokumentasi teknis & kode engine sinkronisasi
  yang sedang berjalan di lingkungan AHU, dibaca read-only. Sesuai keputusan pemisahan
  repo, catatan ini **tidak menautkan path ke repo mana pun di luar `server.test`** dan
  ditulis mandiri.
- Seluruh angka di §2 berasal dari pengukuran yang terdokumentasi di lingkungan itu
  beserta tanggalnya (2026-08-09 sampai 2026-08-15); untuk memverifikasi ulang, jalankan
  pembandingan yang sama dari mesin di dalam jaringan dan dari luar VPN.
- Kredensial & alamat untuk menjangkau lingkungan itu:
  [`../../.dlabs/dmigrasi/ahu/10-kredensial.md`](../../.dlabs/dmigrasi/ahu/10-kredensial.md)
  (rahasia).
