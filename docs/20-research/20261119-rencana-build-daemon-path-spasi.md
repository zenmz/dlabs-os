# Rencana: build daemon gagal kalau path project ada spasi (19-11-2026)

## 1. Yang diminta

Pemilik workspace minta bug `daemon:sync` diperbaiki. Bug ini muncul kalau path project mengandung
spasi. Di mesin ini path-nya `D:\Joko\Project\Dlabs Projects\core`, dan semua daemon yang perintah
build-nya memakai path gagal di-build. Error yang muncul:

```
Build daemon "ai-chat" gagal pada `{RUNTIME}\.venv\Scripts\pip.exe install ...`:
'D:\Joko\Project\Dlabs' is not recognized as an internal or external command
```

Tidak ada layar yang berubah. Yang berubah perilaku build di `php artisan daemon:sync`,
`php artisan daemon:build`, dan build yang dijalankan runner `drunnerd`.

## 2. Yang sudah tercatat

- `docs/20-research/20261118-setup-localhost-windows.md` bagian "Temuan saat dikerjakan" mencatat
  gejalanya. Saat ini daemon di-build manual.
- `tests/Feature/Console/DaemonTokenParityTest.php` sudah menjaga supaya **himpunan** token PHP
  dan Go sama. Nilainya belum dijaga.
- `docs/00-reference/30-runtime-paths.md` menetapkan aturan lokasi: daemon paket di
  `{paket}/daemon/{slug}`, artefak di `storage/daemons/{slug}`.
- Belum ada temuan lama tentang path berspasi di `docs/`.

## 3. Path kode

**PHP (`daemon:sync`, `daemon:build`)**

- `app/Console/Commands/DaemonBuildCommand.php:69` memanggil `DaemonManager::build()`.
- `app/Support/DaemonManager.php:170` `tokens()`. `{ROOT}`, `{SOURCE}`, dan `{RUNTIME}` diisi path
  absolut (baris 175–177).
- `app/Support/DaemonManager.php:362` `build()` mengambil token yang sama.
- `app/Support/DaemonManager.php:397–400` menjalankan `Process::path($source)->run(strtr($cmd, $tokens))`.
  String itu dijalankan lewat shell (`/bin/sh -c` atau `cmd /C`), jadi spasi di path memotong
  perintahnya.
- `app/Support/DaemonManager.php:480–496` memakai token yang sama untuk `program`, `cwd`, dan `env`.
  Itu argv, bukan string shell, jadi spasi di sana aman dan **tidak boleh** dikutip.

**Go (`drunnerd`)**

- `daemons/drunner/unit/token.go:19` `Token()` dengan nilai absolut yang sama.
- `daemons/drunner/unit/parse.go:175` mengganti token di perintah build saat manifest dibaca.
- `daemons/drunner/unit/parse.go:178–206` memakai token yang sama untuk `ready`, `program`, `cwd`,
  dan `env`.
- `daemons/drunner/build/build.go:63` menjalankan tiap perintah lewat `shellCommand()`, yaitu
  `/bin/sh -c` (`build/shell_unix.go`) atau `cmd.exe /C` (`build/shell_windows.go`). Cwd-nya
  folder source (`build.go:65`).

**Token yang dipakai di perintah build manifest saat ini:** hanya `{RUNTIME}`, `{EXE}`, dan
`{CARGO_OUT}`. Sumbernya ada di `widgets/AiChat`, `widgets/Metrics`, `daemons/p2p`, dan empat
plugin (DCode, DMigrasi, DNetAdmin, DataTracert). `{EXE}` dan `{CARGO_OUT}` tidak pernah berisi
spasi.

## 4. Ruang lingkup

**a. Salinan.** Ada dua salinan yang perlu berubah bersamaan: PHP (`DaemonManager`) dan Go
(`unit/token.go`, `unit/parse.go`). Kalau hanya satu yang diperbaiki, build lewat `daemon:sync`
dan build lewat runner menghasilkan perilaku berbeda.

**b. Data.** Tidak berlaku. Tidak ada perubahan DB.

**c. Layanan lain.** Tidak berlaku.

**d. Izin dan menu.** Tidak berlaku.

**e. Wording.** Tidak ada teks layar yang berubah.

### Pilihan cara memperbaikinya

**Opsi A: kutip nilai token waktu disubstitusi ke perintah build.** Opsi ini bentrok dengan
manifest yang sudah mengutip sendiri. P2P di Windows memakai
`powershell -Command "Copy-Item -Force '{CARGO_OUT}/p2pd.exe' '{RUNTIME}/p2pd.exe'"`. Kalau
`{RUNTIME}` ditambah tanda kutip ganda, string `-Command`-nya patah. Aturan kutip `sh` dan
`cmd.exe` juga berbeda, jadi butuh dua fungsi kutip yang perlu sama persis di PHP dan Go.

**Opsi B (rekomendasi): di perintah build, token path diisi path relatif dari folder source.**
Perintah build selalu jalan dengan cwd = folder source (`DaemonManager.php:397`, `build.go:65`).
Jadi `{RUNTIME}` bisa diisi misalnya `../../../../storage/daemons/metrics`. Path relatif ini hanya
berisi `..` dan nama folder tetap (`storage`, `daemons`, slug), jadi tidak pernah ada spasi, apa
pun lokasi project-nya. Manifest yang sudah mengutip sendiri tetap jalan. Tidak ada aturan kutip
per shell yang perlu disamakan.

Yang diubah ke relatif hanya token **untuk perintah build**: `{ROOT}`, `{SOURCE}`, dan `{RUNTIME}`.
`program`, `ready`, `cwd`, dan `env` tetap absolut, karena dibaca dari tempat lain dan tidak lewat
shell.

Kalau path relatif tidak bisa dibentuk, karena source dan runtime ada di drive berbeda, nilainya
kembali ke path absolut seperti sekarang.

### File yang disentuh

- `app/Support/DaemonManager.php`: token build relatif di `build()`.
- `daemons/drunner/unit/token.go` dan `daemons/drunner/unit/parse.go`: pasangannya di Go.
- Test baru PHP di `tests/Feature/Console/` dan test baru Go di `daemons/drunner/unit/`.
- `daemons/drunner/README.md` bagian token: satu kalimat bahwa di perintah build, token path
  berisi path relatif dari folder source.

## 5. Rencana langkah

1. **PHP.** Tambah fungsi kecil di `DaemonManager` yang mengubah path absolut jadi relatif
   terhadap folder source, dengan fallback ke path absolut. `build()` memakai hasilnya untuk
   `{ROOT}`, `{SOURCE}`, dan `{RUNTIME}`. Pengecekan `ready` tetap pakai token absolut.
   Uji: test baru yang memanggil `build()` untuk daemon palsu di folder berspasi, dengan perintah
   build yang menulis file ke `{RUNTIME}`. Test ini gagal sebelum perbaikan dan lewat sesudahnya.
2. **Go.** Fungsi yang sama di `unit`. `parse.go:175` memakai token versi build. Uji: `go test
   ./...` di `daemons/drunner`, ditambah test yang mengecek token build relatif dan token
   `program` tetap absolut.
3. **Kesetaraan PHP dan Go.** Tambah satu kasus di test kesetaraan yang membandingkan nilai token
   build dari dua sisi untuk satu manifest contoh.
4. **Uji di mesin ini.** Jalankan `php artisan daemon:sync --force --dry-run --abaikan-runner` dari
   path berspasi ini. AI Chat, Metrics, dan P2P perlu ter-build tanpa error. Lalu restart runner
   dan pastikan ketiga daemon menyala lagi.
5. **Test yang sudah ada.** Jalankan `composer test:core` (ADR-039: perubahan di inti), plus
   `CrossOsConventionTest` dan `CommentConventionTest`.

## 6. Pertanyaan terbuka dan DUGAAN

- **DUGAAN:** `python -m venv` dengan path relatif tetap menulis path absolut yang benar ke
  `pyvenv.cfg`, jadi venv AI Chat tetap bisa dipakai dari runner. Ini dibuktikan di langkah 4.
- **DUGAAN:** `Copy-Item` di manifest P2P membaca path relatif terhadap cwd proses, yaitu folder
  source. Ini juga dibuktikan di langkah 4.
- **Batas yang tidak diperbaiki:** `{HOME}` tetap absolut. Kalau suatu saat ada perintah build yang
  memakai `{HOME}` dan home user-nya berspasi, masalah yang sama muncul lagi. Saat ini tidak ada
  manifest yang memakai `{HOME}` di build.

## Hasil pengerjaan (19-11-2026)

- PHP: `DaemonManager::buildTokens()` dan `DaemonManager::relativePath()`. `build()` memakai
  token build untuk perintah shell, dan token absolut untuk pengecekan `ready`.
- Go: `unit.BuildToken()` di `unit/token.go`, dipakai `unit/parse.go` untuk field `build`.
- Test baru: `tests/Feature/Console/DaemonBuildPathSpasiTest.php`, satu kasus baru di
  `DaemonTokenParityTest`, dan `TestBuildTokensRelativeToSourceSoSpacesCannotSplitTheShellCommand`
  di Go. Test lama `TestTokensSubstitutedInFivePlacesOnly` disesuaikan.
- Kontrol: dengan perbaikan dicopot, test build berspasi di PHP dan dua test Go jadi merah.
- Dua DUGAAN di §6 terbukti benar di mesin ini. `php artisan daemon:build --slug ai-chat
  --slug metrics --slug p2p --force` jalan dari path berspasi, venv AI Chat dibuat ulang dari
  nol, dan `pyvenv.cfg` mencatat path absolut yang benar. `p2pd.exe` yang dihapus dibuat ulang
  dengan isi identik dengan hasil cargo.
- Perbandingan nilai token PHP–Go tidak dibuat lewat menjalankan Go dari test PHP. Penggantinya:
  test kesetaraan mengecek kedua sisi merelatifkan token yang sama, dan test di dua sisi memakai
  susunan folder yang sama dengan hasil yang sama.

### Temuan baru: runner di Windows merusak tanda kutip di perintah build

Saat runner yang sudah diperbaiki diminta build Metrics sendiri, path relatifnya benar tapi
build tetap gagal:

```
invalid value "\"-s" for flag -ldflags: missing =<value> in <pattern>=<value>
```

`build/shell_windows.go` mengoper perintah ke `exec.Command(cmd.exe, "/C", perintah)`. Go
meng-escape argumen itu dengan aturan Windows biasa, jadi `"` jadi `\"`. Tapi `cmd.exe` tidak
membaca `\"` sebagai escape. Hasilnya `-ldflags="-s -w"` sampai ke `go build` sebagai `\"-s`.
Masalah ini sudah ada sebelum perbaikan path. Artinya runner di Windows belum pernah bisa build
daemon yang manifest-nya memakai tanda kutip. Jalur PHP (`daemon:sync` dan `daemon:build`)
tidak kena.

Perbaikan yang umum dipakai: di Windows, isi `SysProcAttr.CmdLine` dengan baris perintah utuh
supaya Go tidak meng-escape ulang. Ini belum dikerjakan karena di luar ruang lingkup rencana ini.

## Yang tidak dikerjakan

- Varian Windows untuk daemon DCode, DMigrasi, DNetAdmin, dan DataTracert. Itu ada di repo plugin
  masing-masing.
- Pemasangan runner sebagai autostart di Windows.
- Path berspasi di `program` atau `cwd`. Dua-duanya argv, jadi sudah aman.
