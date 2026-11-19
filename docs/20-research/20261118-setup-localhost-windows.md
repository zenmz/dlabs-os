# Rencana menyiapkan core di localhost Windows (18-11-2026)

Tujuannya: `core/` jalan di `http://127.0.0.1:5758` dengan versi terbaru dari `main`. Itu
mencakup dependency, skema database, build frontend, dan binary daemon. Toolchain dan cache
baru dipasang di D:, bukan C:.

## Kondisi awal (dicek 18-11-2026)

| Hal | Kondisi | Dampak |
|---|---|---|
| PHP 8.4 | Ada di PATH, ekstensi `sodium`, `intl`, `sqlite`, `zip` aktif | Siap |
| Composer | `composer.bat` ada di folder WinGet PHP | Siap |
| Node 24 dan npm 11 | Ada | Siap |
| `.env` | Ada, `APP_KEY` terisi, `APP_URL` di port 5758 | Siap |
| `vendor/` | `nikic/php-parser` masih 5.7, lockfile minta 5.9 | Perlu `composer install` |
| `node_modules/` | Ada package sisa yang tidak dipakai lagi | Perlu `npm install` |
| Database | 8 migration belum jalan, 3 di antaranya menghapus column | Perlu backup lalu migrate |
| Build frontend | Terakhir dibuat 15-09-2026 | Perlu `npm run build` |
| Binary daemon | Dibuat 13-09-2026, sudah ada 17 commit baru di `daemons/` | Perlu build ulang |
| Go | Tidak terpasang. Daemon minta Go 1.26 ke atas | Perlu dipasang |
| Rust | Tidak terpasang. Dipakai daemon P2P | Perlu dipasang |
| MSVC Build Tools | Folder Visual Studio 2022 kosong | Perlu dipasang, butuh admin |

Akun Windows ini bukan admin. Go dan Rust bisa dipasang per user. MSVC Build Tools tidak bisa.

## Lokasi di D:

| Isi | Lokasi | Variabel environment (level user) |
|---|---|---|
| Go | `D:\Dev\go` | `GOROOT`, PATH `D:\Dev\go\bin` |
| Workspace dan cache Go | `D:\Dev\cache\gopath`, `D:\Dev\cache\go-mod`, `D:\Dev\cache\go-build` | `GOPATH`, `GOMODCACHE`, `GOCACHE` |
| Toolchain Rust | `D:\Dev\rust\rustup` | `RUSTUP_HOME` |
| Cargo dan cache package-nya | `D:\Dev\rust\cargo` | `CARGO_HOME`, PATH `D:\Dev\rust\cargo\bin` |
| Cache Composer | `D:\Dev\cache\composer` | `COMPOSER_CACHE_DIR` |
| Cache npm | `D:\Dev\cache\npm` | `npm config set cache` |

Variabel environment di-set sebelum installer jalan. Kalau terbalik, `rustup` sudah telanjur
menulis ke `C:\Users\T490\.rustup`.

MSVC Build Tools tetap memakai C: sekitar 1–3 GB untuk Windows SDK dan cache paket, walaupun
lokasi pasangnya dipindah ke D:. Itu bawaan installer Microsoft.

## Urutan kerja

### Tahap A — dikerjakan pemilik workspace (butuh admin), bisa paralel dengan tahap B

1. Pasang **Visual Studio Build Tools 2022**, workload "Desktop development with C++".
   Di tab "Installation locations", arahkan ke D:.

### Tahap B — toolchain di D:

2. Buat folder `D:\Dev\...` dan set variabel environment di atas di level user.
3. Pindah cache Composer dan npm ke D:. Cache lama di C: dihapus sesudah yang baru dipakai.
4. Download zip Go 1.26 ke atas, lalu ekstrak ke `D:\Dev\go`.
5. Pasang Rust lewat `rustup-init` (toolchain `stable-x86_64-pc-windows-msvc`).
6. Cek: `go version`, `rustc --version`, `cargo --version`, dan pastikan tidak ada yang
   jatuh di C:.
7. **Restart VS Code** supaya terminal dan Claude Code membaca PATH baru.

### Tahap C — aplikasi

8. `composer install`.
9. `npm install`.
10. Salin `database/database.sqlite` ke `database/database.sqlite.bak-20261118`.
11. `php artisan migrate`.
12. `npm run build`.

### Tahap D — daemon

13. Build ulang runner (`daemons/drunner`) ke `storage/daemons/drunner/drunnerd.exe`.
14. `php artisan daemon:sync` untuk build daemon lain (metrics, DCode, DMigrasi, DNetAdmin,
    DataTracert, dan P2P), lalu reload runner. P2P (Rust) baru bisa ikut sesudah tahap A
    selesai. Kalau tahap A belum selesai, daemon Go tetap di-build dan P2P menyusul.

### Tahap E — jalan dan dicek

15. `php artisan serve --port=5758`. Octane tidak dipakai di Windows karena butuh `ext-pcntl`.
16. Buka halaman di browser. Cek dock terisi, window plugin bisa dibuka, dan console bersih.
17. Cek daemon menyala dan tidak ada error di log `storage/daemons/*/err.log`.

## Temuan saat dikerjakan (19-11-2026)

### Perintah build daemon rusak kalau path project ada spasinya

`php artisan daemon:sync` gagal di daemon pertama dengan error
`'D:\Joko\Project\Dlabs' is not recognized as an internal or external command`.

Perintah build di manifest memakai token seperti `{RUNTIME}`. Token itu diganti dengan path
apa adanya, tanpa tanda kutip (`DaemonManager::tokens()`, dan pasangannya di Go
`daemons/drunner/unit/token.go`). Path project ini `D:\Joko\Project\Dlabs Projects\core`, jadi
shell memotong perintahnya di spasi. Ini bukan masalah khusus Windows: di macOS atau Linux
hasilnya sama kalau path-nya ada spasi.

Untuk sementara daemon di-build manual dengan perintah yang sama, cuma path-nya dikutip.
Perbaikan kodenya perlu dikerjakan terpisah, dan PHP serta Go perlu diubah bersamaan supaya
hasilnya tetap sama.

### Daemon milik plugin belum punya varian Windows

Manifest DCode, DMigrasi, DNetAdmin, dan DataTracert menulis output build tanpa `.exe`
(misalnya `{RUNTIME}/termd`), dan tidak punya blok `windows`. Daemon Python DCode juga memakai
`.venv/bin/pip`, yang tidak ada di Windows. Daemon core (Metrics, AI Chat, P2P) sudah memakai
`{EXE}` atau blok `windows`.

Akibatnya empat daemon plugin itu tidak di-build dan tidak jalan di Windows. Perbaikannya ada di
repo masing-masing plugin.

### Repo plugin ikut disamakan dengan `main`

Sesudah core di-reset ke `origin/main`, DWebEnv dan DCode masih ada di branch kerja lama
(`feat/managed-projects` dan `feat/open-folder`) yang butuh commit core yang sudah dibuang.
Hasilnya error `Interface "App\Contracts\ManagedProjects" not found` dan endpoint DCode balas
500.

Perubahan lokal DCode, DWebEnv, dan DMigrasi disimpan ke `git stash` dengan pesan
`lokal sebelum ikut main 19-11-2026`. Branch lamanya tetap ada. Semua plugin lalu pindah ke
`main` dan di-pull. Sesudah itu migration plugin dijalankan (3 migration baru, semuanya
menambah column atau table) dan frontend di-build ulang.

### DMigrasi punya dua path yang tidak bisa dibuat di Windows

Selain `daemon/dmigrasi/backfill/nul.go`, upstream sekarang juga punya file bernama `:` di
`daemon/dmigrasi/skrip/perbaiki-sisa-perkumpulan/`. Dua-duanya dikecualikan lewat
sparse-checkout, lalu pull dijalankan dengan `git -c core.protectNTFS=false merge --ff-only`.
Kalau `nul.go` hilang dari index, `git status` di Windows salah menampilkannya sebagai
`D manifest.json`.

### Cara menyalakan semuanya

Runner belum dipasang sebagai autostart, karena Task Scheduler ONLOGON butuh admin. Proses ini
dinyalakan manual dari folder `core`:

```powershell
php artisan serve --port=5758
php artisan reverb:start
.\storage\daemons\drunner\drunnerd.exe serve --root "D:\Joko\Project\Dlabs Projects\core" --addr 127.0.0.1:3034
php artisan p2p:listen
php artisan queue:work
```

Runner lalu menyalakan AI Chat, Metrics, dan P2P sendiri.

`p2p:listen` dan `queue:work` **tidak** dijalankan runner. Di macOS keduanya punya plist launchd
sendiri (`deploy/launchd/`), dan Windows tidak punya padanannya. Tambahan 19-11-2026:

- Tanpa `p2p:listen`, pesan mailbox yang masuk menumpuk di inbox daemon dan tidak diproses.
  Akibatnya pesan DChat tidak tersimpan ke riwayat kalau window DChat tertutup, asisten AI tidak
  menjawab kontak, dan handover tugas antar-node tidak masuk. Saat pertama dinyalakan
  19-11-2026, inbox berisi 31 pesan DChat yang tertahan.
- `p2p:listen` sempat putus-sambung terus di Windows: koneksi ke `/events` daemon putus sesudah
  frame `identity` pertama ("Unable to read from stream"). Penyebabnya `read_timeout => 0` di
  `app/Console/Commands/P2pListen.php`. Guzzle meneruskannya ke `stream_set_timeout(…, 0, 0)`,
  dan di Windows setiap `fread` saat stream sedang diam langsung gagal. Sudah diganti 60 detik.
  Ini aman karena daemon mengirim keep-alive SSE tiap 15 detik. Diuji 19-11-2026: koneksi
  bertahan tanpa putus.
- Ada dua job `RebuildAssetsJob` dari 13-09-2026 di antrean. Begitu `queue:work` dinyalakan,
  keduanya ikut jalan. Putuskan dulu apakah dua job itu dijalankan atau dibuang.
- Supaya proses tetap jalan walau terminal ditutup, nyalakan di latar belakang dan simpan
  output-nya ke `storage/logs/`:

  ```powershell
  $core = "D:\Joko\Project\Dlabs Projects\core"
  Start-Process php -ArgumentList '"artisan"','p2p:listen' -WorkingDirectory $core -WindowStyle Hidden -RedirectStandardOutput "$core\storage\logs\p2p-listen.out.log" -RedirectStandardError "$core\storage\logs\p2p-listen.err.log"
  ```

## Risiko

- Migration menghapus column data sinkronisasi lama, biaya di tabel DProject, dan column AI di
  tabel projects. Backup di langkah 10 adalah satu-satunya jalan kembali.
- Kalau tahap A belum selesai, daemon P2P tetap memakai binary lama dari 13-09-2026.
- `artisan serve` tidak ikut mati saat shell-nya dihentikan. Matikan lewat port 5758 sebelum
  menyalakan ulang.
