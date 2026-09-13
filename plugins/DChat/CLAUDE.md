# CLAUDE.md — paket DChat (`dchat`)

Repo ini **satu paket DLabsOS**, bukan aplikasi yang berdiri sendiri. Isi repo = isi
folder terpasang = isi `.zip`-nya: `manifest.json` di akar, PHP datar, `frontend/`,
dan `daemon/{slugDaemon}/` kalau ada.

## Yang harus diketahui sebelum menyentuh apa pun

- **Tak ada host di sini.** Paket ini butuh instalasi DLabsOS (repo `dlabs-os/core`)
  untuk bisa jalan maupun diuji. `composer test` di repo ini tak akan berarti apa-apa —
  test PHP di `Tests/` dijalankan oleh host, yang memindai `plugins/*/Tests`.
- **Cara memasang untuk dikembangkan**: clone repo ini langsung jadi folder paket di
  instalasi core — `git clone git@git.dlabs.id:dlabs-os/DChat.git plugins/DChat`.
  Nama foldernya **wajib** `DChat`: namespace PSR-4 (`App\Plugins\DChat`) diturunkan
  dari nama folder, bukan dari slug.
- Sesudah mengubah apa pun di `frontend/`: `npm run build` lalu
  `php artisan octane:reload` di host. Paket dikirim sebagai **source**, dikompilasi
  ulang oleh host tujuan.
- Mengirimkannya ke instalasi lain: `php artisan plugin:pack dchat` di host, lalu
  `plugin:install` di tujuan.

## Aturan yang berlaku (dari platform, bukan dari repo ini)

- **Dialog & konfirmasi lewat `ctx.ui.confirm`/`ctx.ui.dialog`** — paket dilarang
  membuat modal sendiri; modal milik paket tak tahu window manager, jadi ia lolos dari
  z-order, fokus, dan tema.
- **Pakai token & pola desain inti** (`@dlabsos/ui`, `@dlabsos/shared`). Style custom
  hanya untuk yang benar-benar khas paket ini.
- **Kirim pesan antar-node lewat `ctx.p2p.mailbox`**, jangan bikin ALPN sendiri. Kalau
  paket ini mengonsumsi mailbox, ia **wajib** punya pendengar sisi-server:
  `php artisan p2p:listen` menguras dan meng-ACK inbox untuk semua app, jadi pendengar
  yang hanya hidup di browser kehilangan pesannya permanen begitu tab ditutup.
- **Inti 0-dependency ke paket.** Uji asamnya: hapus folder paket ini → core tetap boot.

## Konvensi bahasa & komentar

- Nama berkas kode dan identifier **bahasa Inggris**; komentar **bahasa Inggris**.
- Dokumentasi (`README.md`, `docs/`) **bahasa Indonesia**.
- Komentar: default **tidak ada**. Hanya WHY yang non-obvious, **satu baris**. Dilarang
  naratif-histori (tanggal sesi, "dulu X sekarang Y") — riwayat tempatnya di git.
  Penjaganya mekanis dan jalan di host: `tests/Feature/CommentConventionTest.php`.

## Selebihnya

Kontrak platform lengkap (mount/unmount, `ctx`, manifest, daur hidup pack/install) dan
seluruh keputusan arsitektur yang berlaku ada di repo core:
<https://git.dlabs.id/dlabs-os/core> — `docs/00-reference/50-workspace/10-plugins.md`
dan `docs/ADR.md`. Jangan menyalinnya ke sini; yang disalin akan basi sendiri.
