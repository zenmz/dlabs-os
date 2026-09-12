# Fidusia — obyek jaminan digabung ke pendaftaran.yml

Sesi 2026-09-02. Ditutup dengan **satu perintah masih menggantung** — baca bagian
terakhir lebih dulu.

## Yang sudah permanen

| | |
|---|---|
| `dhuta.tr_fds_value_jenis_kategori.id_atribut_jenis` → NOT NULL | lewat `NOT VALID` → `VALIDATE` → `SET NOT NULL`: 130 ms + 4,7 dtk + 128 ms, tanpa memblokir tulisan aplikasi |
| `obyek-jaminan.yml` validasi daring | **0 galat**, 5 peringatan |
| `pendaftaran.yml` di disk | kini 6 sasaran — dua sasaran obyek dipindah masuk |
| `storage/dmigrasi/fidusia/README.md` | matriks menyebut map ke-5 & ke-6 |

Kedua kolom arbiter `tr_fds_value_jenis_kategori` (`id_obyek_jaminan`, `id_atribut_jenis`)
sekarang NOT NULL. Sebelumnya rujukan yang meleset melahirkan baris ber-NULL yang di indeks
unik PostgreSQL tak pernah konflik dengan apa pun — disisipkan ulang tiap pemrosesan,
selamanya, tanpa satu galat pun.

## Kenapa digabung, bukan jadi pipeline sendiri

`fidusia-obyek-jaminan` sempat didaftarkan dan menyala. Begitu jalan, ia merencanakan
**334 chunk backfill** atas `stg_mysql.tbl_transaksi` — cermin yang sudah lengkap terisi
`fidusia-pendaftaran`. State backfill bersifat per-pipeline, jadi ia tak tahu pekerjaannya
sudah dikerjakan: ia akan membaca ulang 132 juta baris dari Galera lewat VPN, berebut token
endpoint dengan lima pipeline yang mengantre, dan menambah **nol** baris cermin. Tak ada
galat sama sekali.

Preseden penyelesaiannya sudah ada di berkas itu sendiri: `pendaftaran.yml` memuat empat
sasaran dalam satu `map:` — satu pemindaian cermin melahirkan semuanya. Obyek jaminan jadi
sasaran ke-5 dan atributnya ke-6.

**Urutannya mengikat**: `tr_fds_value_jenis_kategori.id_obyek_jaminan` me-lookup
`tr_fds_obyek_jaminan`, tabel yang ditulis sasaran ke-5. Obyek harus mendahului atributnya
dalam satu putaran. Jangan menukar posisi keduanya.

Pipeline `fidusia-obyek-jaminan` **dijeda**, belum dilepas.

## Yang menggantung saat sesi ditutup

```
POST /mapping/apply?pipeline=fidusia-pendaftaran
```

Terkirim, belum dijawab. Ia menunggu **token endpoint** untuk membaca katalog sumber —
plafon 2 per node, dan node `.101` sedang dipakai dengan 4 penunggu (§59). Curl-nya
di-`disown`, hasilnya mendarat di `/tmp/apply2-code.txt` + `/tmp/apply2-out.json`.
Membatalkan curl tak membatalkan handler di daemon, jadi ia dibiarkan.

**Periksa lebih dulu apakah ia sudah diterima:**

```bash
curl -sS "http://127.0.0.1:3033/mapping/versions?pipeline=fidusia-pendaftaran" \
  -H "X-Dmigrasi-Token: $(cat storage/daemons/dmigrasi/token)"
sqlite3 -readonly storage/daemons/dmigrasi/state.sqlite \
  "SELECT kind,state,count(*) FROM chunks WHERE pipeline_id='fidusia-pendaftaran' GROUP BY 1,2;"
```

Rencana rebuild yang dibuang & disusun ulang = apply diterima. Sebelum sesi ini rencananya
**703 dari 26.557 chunk** selesai (2,6%), jadi ongkos penyusunan ulang ~3,5 juta baris —
murah. Kalau ditolak, §34 menjamin tak ada yang tersimpan; salinan mapping lama ada di
`/tmp/pendaftaran.bak.yml` (satu-satunya bedanya baris `name:` dan penambahan di bawah
baris 714 — sudah dibuktikan dengan `diff`).

## Sesudah apply hijau

1. Lepas `fidusia-obyek-jaminan` — `DELETE /pipelines?pipeline=…`. Aman: handler cuma
   melepas lock dan melupakan konfig, **tak** menyentuh schema staging bersama (§55).
2. Hapus `storage/dmigrasi/fidusia/obyek-jaminan.yml` — isinya sudah pindah seluruhnya
   (header dokumentasi, dua sasaran, dan blok "kolom tujuan yang tidak dipetakan").
3. 334 chunk backfill yatim milik pipeline itu tinggal di `state.sqlite`. Tak terlihat
   di mana pun sesudah dilepas, tapi akan **dipakai ulang** kalau ada yang mendaftarkan id
   yang sama kelak (§73).

## Verifikasi muatan, sesudah rebuild menyentuh anggota pertama

Angka pembanding diukur dari **cermin**, sebelum pemuatan — bukan sesudahnya:

| di `tbl_transaksi_202401_1` | harus |
|---|---|
| baris `tr_fds_obyek_jaminan` | 355.947 |
| baris `tr_fds_value_jenis_kategori` | 1.415.134 |
| `id_atribut_jenis IS NULL` | 0 — `keys_match` menyaring `-1`,`1`,`2`,`~a`,`~b` |
| `id_jenis_kategori_obyek IS NULL` | ±0,67% (kunci `2`, batas yang dinyatakan) |

Jalankan **dua kali**. Angka yang naik pada putaran kedua = arbiter tak pernah cocok.
Dan kontrol wajib (§3): dengan `keys_match` dicabut, baris ber-`id_atribut_jenis` NULL
harus MUNCUL — uji yang lulus di kedua setelan tak membuktikan penyaringnya bekerja.

## Penghambat sesungguhnya, dan ia bukan akibat apply

26 ribu chunk rebuild bergerak dengan **2 pekerja**. Tuner tak pernah disuapi rebuild:
`Tuner.Lapor` punya tepat satu pemanggil produksi, dan itu backfill (§72). Begitu backfill
fidusia habis, tuner diam di `ParalelAwal` selamanya. Ini yang menentukan kapan keenam
sasaran terisi, bukan mappingnya.

⛔ Perbaikan yang paling wajar ditulis justru memperburuknya: memanggil `Lapor(0, …)` dari
rebuild membuat cabang `t.lalu == 0` selalu benar → paralel berlipat dua tiap jendela tanpa
rem. Memisahkan "belum ada pembanding" dari "nol terukur" adalah prasyarat sebelum pelapor
baru mana pun ditambahkan.

## Dua hal yang tak terselesaikan sesi ini

- **Siapa menulis 3.840.301 baris `tr_fds_obyek_jaminan` yang sudah ada.** Kepala mapping
  (sesi lain) menyebutnya tulisan APLIKASI; pengukuran sesi sebelumnya menyebutnya keluaran
  `sync-core` yang beku 2026-08-28 — 701.635 dari 701.635 baris Juli menempel pada induk
  `is_legacy = true`. Query pembuktiannya (join penuh ke `tr_fds_pendaftaran`) melewati
  batas 2 menit dan belum diulang. Selama `on_delete: ignore` ini tak berakibat apa-apa;
  ia jadi menentukan begitu ada yang menaikkannya ke `hard`, karena `owned_rows: all` tak
  punya penyaring kepemilikan di cabang penghapusan (§17).
- **`~a` (bukti hak) dan kunci kategori `2`** tetap tak dipetakan, sebabnya tertulis di
  mapping.
