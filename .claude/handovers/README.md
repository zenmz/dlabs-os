# Handover Sesi — Konvensi

Log historis per sesi kerja (manusia + Claude Code). Beda tujuan dari `docs/`: folder ini bukan dokumentasi produk (arsitektur/skema/rencana), tapi catatan operasional "apa yang terjadi di sesi ini" — supaya sesi baru bisa lanjut tanpa nanya ulang ke user, dan histori keputusan per sesi tidak hilang begitu chat context di-reset.

## Kenapa di `.claude/handovers/`, bukan `docs/30-sessions/`

- `docs/` isinya dokumen **evergreen** (reference selalu update in-place) atau **riset bertanggal** yang masih tentang produk/arsitektur. Handover sesi bukan keduanya — dia murni bookkeeping proses kerja, jadi tempatnya di `.claude/` (folder tooling Claude Code), bukan dokumentasi yang dibaca manusia lain.
- Satu file handover tetap yang **ditimpa terus tiap sesi** bukan pilihan: begitu ditimpa, histori "apa yang terjadi sesi lalu" hilang, dan kalau dua sesi jalan paralel/beririsan gampang tabrakan. Karena itu satu sesi = satu file baru.
- `docs/30-sessions/10-session-context.md` (konteks operasional: .env, port, sudoers) **tetap di `docs/`** — itu evergreen reference, bukan log sesi, jadi tidak ikut pindah.

## Konvensi penamaan

Format: **`YYYYMMDD-NN-topik-singkat.md`**

- `YYYYMMDD` — tanggal sesi, tanpa dash internal supaya sort alfabetis = sort kronologis.
- `NN` — urutan sesi di tanggal itu, mulai `01`. Sesi kedua di hari yang sama → `02`, dst. Kalau cuma satu sesi hari itu, tetap `01` (bukan diloncat).
- `topik-singkat` — kebab-case, ringkas, cukup buat nebak isinya dari nama file (mis. `desktop-rename-widget-metrics`).
- Contoh: `20260715-01-desktop-rename-widget-metrics.md`.

## Aturan main

- **Handover bersifat on-demand, bukan wajib tiap sesi.** Buat file handover **hanya** kalau sesi perlu dipecah/diteruskan (kerja belum tuntas dalam satu sesi) atau diminta user. Sesi yang tuntas dalam sekali jalan tidak perlu meninggalkan handover.
- **Kalau membuat handover: satu sesi = satu file baru.** Jangan edit/timpa file handover sesi sebelumnya — itu snapshot titik waktu, sama seperti `docs/20-research/`. Kalau ada koreksi terhadap sesi lalu, catat di file baru, bukan edit file lama.
- **Untuk tahu status TERKINI project**, baca file dengan tanggal+urutan **paling baru** (sort nama file terbesar = paling baru, atau `ls -t .claude/handovers/*.md | head -1`).
- Isi tiap file idealnya singkat: apa yang dikerjakan, keputusan penting (+kenapa), status akhir, next step yang disarankan, dan hal yang **sengaja tidak disentuh** (mis. perubahan pihak lain yang masih uncommitted).
- Kalau sesi menghasilkan **keputusan arsitektur permanen**, catat itu di `docs/00-reference/` (bukan cuma di sini) — handover ini untuk konteks proses, `docs/00-reference/` untuk kondisi sekarang yang jadi sumber kebenaran.
- File ini (`README.md`) sendiri tidak diberi angka — dia index/konvensi folder, bukan bagian log.

## Registri pekerjaan tertunda (`pending-work.yml`)

`pending-work.yml` = daftar mesin-terbaca **pekerjaan yang masih terbuka**, konsolidasi lintas-sesi. Dibuat 2026-07-30 saat pembersihan: 29 handover lama (2026-07-17 s/d 2026-07-29) yang sudah **basi** (deliverable-nya tercermin di kode/docs atau di-supersede sesi berikutnya) dihapus, dan item yang benar-benar masih tertunda dipindah ke sini supaya tidak hilang. Sortir: begitu satu item selesai dikerjakan, hapus barisnya di sana. File ini juga meta (tak diberi angka tanggal), sama seperti `README.md`.

**Kapan entri `done`/`reference` boleh ditahan.** Default-nya item selesai langsung dihapus barisnya. Pengecualiannya: selama satu klaster pekerjaannya belum tuntas, entri `done`/`reference` miliknya boleh ditahan sebagai arsip pembelajaran — polanya sering terulang di fase berikutnya, dan membuangnya lebih awal berarti mengulang kesalahan yang sama (klaster `dmigrasi` memakai keringanan ini). Begitu SELURUH pekerjaan klaster tuntas, pelajaran yang masih bernilai dipindah dulu ke `docs/` atau README paket (mis. `daemons/{slug}/CLAUDE.md`), baru seluruh entri klaster dihapus. Registri ini daftar pekerjaan terbuka, bukan gudang riwayat — riwayat lengkapnya sudah dijaga git.

Pembersihan kedua (2026-08-14) menghapus tiga handover terakhir yang tersisa (`20260730-01/02/03`) dengan alasan sama, sesudah isinya yang masih hidup diselamatkan ke `pending-work.yml`. Sekarang folder ini **kosong dari log sesi** — itu keadaan normal, bukan tanda ada yang hilang: handover memang on-demand. Untuk status terkini, baca `pending-work.yml` (pekerjaan terbuka), `docs/00-reference/` (kondisi sekarang), dan `plugins/DChat/docs/` (temuan bertanggal).
