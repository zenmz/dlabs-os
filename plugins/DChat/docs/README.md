# QA Manual DChat — Skenario Uji & Temuan Bug

Artefak uji coba manual langsung di browser (bukan hasil `php artisan test`/Pest — itu tetap hidup di kode test). Formatnya **YAML**, bukan markdown naratif, supaya gampang di-grep/diproses mesin dan tetap ringkas. Dua jenis file di sini:

1. **Checklist skenario (evergreen, tanpa prefix tanggal)** — mis. [`skenario-uji-dchat.yml`](skenario-uji-dchat.yml). Matriks skenario konektivitas/lifecycle (online, offline, tutup browser, relay, grup, edge) beserta kontrak `diharapkan` + `jangan_sampai`. **Dipakai ulang tiap sesi uji, di-edit in-place** saat perilaku berubah. Tujuannya: uji UI mendalam supaya user akhir tidak menerima bug dalam bentuk apa pun.
2. **Registri temuan (point-in-time, prefix tanggal `YYYYMMDD-`)** — snapshot bug yang ditemukan di satu sesi uji.

Keduanya saling-silang: skenario `known-gap` menaut ke `id` temuan; temuan boleh menaut balik ke `id` skenario.

## Konvensi

- **Registri temuan:** satu file per sesi uji, prefix tanggal: **`YYYYMMDD-topik-singkat.yml`** — sama sifatnya seperti `20-research/` (point-in-time, snapshot sesi itu). Kalau uji ulang topik yang sama di hari lain, buat file baru, **jangan timpa** file lama.
- **Checklist skenario:** file evergreen **tanpa prefix tanggal** (mis. `skenario-uji-dchat.yml`) — penanda "ini dipakai ulang & di-edit in-place", pola sama seperti `README.md` yang juga tanpa prefix. Skema tiap skenario: `id`, `kategori`, `judul`, `prakondisi`, `langkah`, `diharapkan` (kontrak yang harus user lihat), `jangan_sampai` (mode gagal terlarang), `status` (`ok`/`known-gap`/`belum-diuji`), `ref_bug` (tautan ke `id` temuan), `catatan`.
- Isi file **boleh diedit in-place selama sesi uji masih berjalan** (nambah entry, update status) — baru dianggap "beku" setelah sesi itu selesai.
- Skema tiap entry:
  ```yaml
  bugs:
    - id: topik-singkat-01           # unik dalam file ini
      judul: "Ringkasan satu baris"
      deskripsi: "Penjelasan lebih lengkap gejalanya"
      langkah_reproduksi:
        - "Langkah 1"
        - "Langkah 2"
      environment: "mis. Peer-A lokal (localhost:15758) vs Peer-C VPS (72.62.122.22:15760)"
      severity: low | medium | high | critical
      status: open | fixed | wontfix | needs-triage
      catatan: "opsional — konteks tambahan, link commit fix, dsb."
  ```
- Kalau sebuah bug dari sini benar-benar mau dikerjakan sebagai pekerjaan terjadwal, pindahkan ringkasannya ke `.dlabs/handovers/pending-work.yml` (DChat paket bawaan) — file di folder ini murni catatan temuan, bukan tracker pengerjaan.
- `docs/index.yml` core hanya mendaftar dokumen core — file di folder ini tak perlu didaftarkan di sana.
