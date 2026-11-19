# DRunner — runner proses DLabsOS

`drunnerd` menemukan sendiri apa yang bisa dijalankan di repo ini, menjalankannya,
mengawasinya, dan menyajikan keadaannya lewat HTTP + SSE. Seluruh daemon paket
berjalan di bawahnya; launchd menjalankan satu hal di lapisan ini, yaitu runner.

Kontrak unit dan batasnya, untuk pembaca di luar paket ini:
[`docs/00-reference/35-process-runner.md`](../../docs/00-reference/35-process-runner.md).

## Bangun & jalankan

```bash
cd daemons/drunner
gofmt -w . && go vet ./... && go test ./... -count=1
go build -o ../../storage/daemons/drunner/drunnerd .
```

Runner dijalankan launchd lewat `deploy/launchd/com.dlabs.server-test.runner.plist`.
Ia **tidak** punya blok `daemon` di manifestnya, dan itu disengaja: blok itu akan
membuat runner ditemukan sebagai unit oleh dirinya sendiri — menghentikannya berarti
menghentikan yang menghentikan.

```bash
launchctl bootstrap gui/$(id -u) deploy/launchd/com.dlabs.server-test.runner.plist
launchctl bootout   gui/$(id -u)/com.dlabs.server-test.runner
```

## Perintah

```
drunnerd serve                     jalankan runner (satu instans; yang kedua keluar kode 3)
drunnerd status [--json] [--luring]
drunnerd start|stop|restart <unit>
drunnerd run <unit>                jalankan unit oneshot sekarang; jadwalnya tak bergeser
drunnerd logs [-n 200] <unit>      flag SEBELUM unit: flag Go berhenti pada argumen posisional
drunnerd riwayat [-n 20] <unit>    mulai, durasi, exit code, sebab
drunnerd reload                    muat ulang sekarang, tanpa menunggu pemindai
drunnerd doctor
drunnerd ambil-alih <unit>         pindahkan unit dari launchd ke runner
drunnerd kembalikan <unit>         kebalikannya
```

`status --luring` membaca manifest saja tanpa menghubungi runner — dipakai
`fixture/setara-plist-proof.sh` untuk membandingkan hasil discovery dengan rencana
yang dihasilkan `DaemonManager` PHP untuk slug yang sama.

## Unit

Satu hal yang dijalankan runner = satu **unit**. Ditemukan dari lima tempat, tiga di
antaranya menyalin glob `DaemonManager::discover()` persis:

1. `widgets/*/manifest.json`
2. `plugins/*/manifest.json`
3. `daemons/*/manifest.json`
4. `daemons/drunner/units.d/*.json` — dropin milik repo
5. `storage/daemons/drunner/units.d/*.json` — dropin yang di-generate runtime

Dropin repo boleh membawa kunci tingkat atas **`"bundle": false`**. Runner mengabaikannya —
ia hanya membaca kunci yang dikenalnya — dan yang membacanya `core:bundle`: dropin bertanda
itu tak ikut artefak rilis, dipakai untuk unit yang mekanismenya memang tak ada di instalasi
hasil artefak (`core-self-update` bekerja lewat git; artefak tak membawa `.git`). Dropin
tanpa penanda tetap disaring dengan syarat kedua: perintah artisan-nya harus ada di pohon
artefak. Lihat ADR-054 dan `docs/00-reference/75-rilis-native.md`.

Blok `"daemon"` (tunggal) dan `"daemons"` (array) keduanya berlaku. Token:
`{ROOT} {SOURCE} {RUNTIME} {HOME} {UID}`, ditambah `{PORT}` dan `{SOCKET}` yang
diambil dari `port`/`socket` blok itu sendiri.

Di perintah `build`, `{ROOT}`, `{SOURCE}`, dan `{RUNTIME}` diisi path relatif dari folder
source, karena build selalu jalan dengan cwd folder source dan lewat shell. Jadi path project
yang berspasi tidak memotong perintahnya. Di `program`, `ready`, `cwd`, dan `env` ketiganya
tetap absolut. Pasangannya di PHP: `DaemonManager::buildTokens()`.

`{SOURCE}` ditentukan **letak manifest**, bukan slug: manifest paket (sumber 1–2)
menunjuk `{paket}/daemon/{slug}`, manifest core (sumber 3) menunjuk folder manifest
itu sendiri, dan dropin `units.d` (sumber 4–5) tetap `daemons/{slug}`. Ketiganya
harus tetap sama dengan `DaemonManager::sourceFor()` di PHP. Token yang tak dikenal dibiarkan
utuh — diganti string kosong, ia melahirkan argumen seperti `127.0.0.1:` yang
gagal menyala dengan galat yang tak menyebut manifest sama sekali.

**Dua aturan slug yang berlawanan, dan keduanya hidup di satu manifest yang sama
(DCode):** blok `"daemon"` tunggal berslug dari `manifest.slug` — bukan `daemon.name`
— sedangkan tiap entri `"daemons"` berslug dari `name`-nya sendiri. Jadi `dmigrasi`
bernama `dmigrasid` tapi berslug `dmigrasi`, dan seluruh artefak di mesin (plist,
`storage/daemons/<slug>`) memakai slug itu.

### Field baru (semuanya opsional)

| Field | Bawaan | Catatan |
|---|---|---|
| `type` | `service` | `oneshot` dijalankan menurut `schedule`, bukan diawasi terus-menerus |
| `enabled` | `true` | |
| `restart` | `on-failure` | setara `KeepAlive{Crashed}` launchd |
| `backoff` | 1s→60s, faktor 2 | launchd memakai 5 detik datar; di sini eksponensial |
| `crashloop` | 5 restart / 60s | launchd tak punya padanannya: ia mencoba selamanya |
| `requires` | — | urutan start; stop terbalik |
| `stop_signal` / `stop_timeout` | `TERM` / 10s | lalu naik ke `SIGKILL` ke seluruh grup |
| `health` | — | menerima bentuk **string URL lama** maupun objek |
| `health.timeout` | 5s | |
| `health.failures` | 3 | berapa kegagalan **berturut-turut** sebelum unit dihentikan |
| `port` / `socket` | — | deklarasi; dipakai `doctor` dan tersedia sebagai token |
| `schedule` | — | wajib untuk `oneshot`, ditolak untuk `service`; `cron` **atau** `every` |
| `schedule.overlap` | `skip` | `skip` \| `queue` (tahan satu) \| `parallel` |
| `schedule.timeout` | 1 jam | run yang lewat tenggat mati bersama process group-nya |
| `log` | 10MB, keep 3 | |

`port` dan `socket` tidak mengikat apa pun: runner tak membukanya dan tak memaksa
unit memakainya. Keduanya di luar sidik, jadi mendeklarasikannya tanpa memakainya
di argv tak merestart apa pun.

## Apa yang dijalankan, dan apa yang ditahan

**Unit yang ditemukan dijalankan — titik.** Satu paket sudah membawa setup-nya sendiri di
`manifest.json`; runner membacanya lalu menjalankannya, tanpa langkah manual sesudah
install. Menuntut satu perintah tambahan berarti daemon yang tak menyala tanpa ada yang
tahu kenapa, dan itu tak menimbulkan galat apa pun.

Dua hal menahannya, dan keduanya **bisa dibedakan dari "belum diputuskan"**:

| Yang menahan | Sebab | Cara melepasnya |
|---|---|---|
| plist launchd untuk slug itu masih ada | launchd akan menjalankannya sendiri saat login berikutnya — dua proses berebut satu port tak berteriak sama sekali | `drunnerd ambil-alih <slug>` (bootout, hapus plist, jalankan di sini) |
| operator sengaja melepasnya | `drunnerd kembalikan <slug>` mencatatnya; kehendak itu bertahan melintasi `reload` **dan** `start` | `drunnerd ambil-alih <slug>` |

Yang **tak** ditandai apa pun — paket yang baru dipasang, mesin tanpa launchd (Linux,
Docker) — langsung jalan. Gerbang plist itu melikuidasi dirinya sendiri: begitu plist
terakhir hilang, tak ada lagi yang perlu diputuskan siapa pun.

```bash
drunnerd ambil-alih <slug>      # bootout plist lama, hapus plist, jalankan di sini
drunnerd kembalikan <slug>      # lepas; lalu: php artisan daemon:sync --slug=<slug>
```

**Menghentikan unit bukan melepasnya.** `stop` menyimpan penanda yang bertahan melintasi
restart runner, tapi tak menyatakan apa pun soal kepemilikan; `start` sesudahnya
menjalankannya lagi. Keduanya disimpan terpisah di `unit_state` justru karena barisnya
sama — dan dua baris yang terlihat sama harus berperilaku berbeda.

## Unit yang dijadwalkan

`type: oneshot` menandai unit yang **selesai**. Ia tak punya backoff, health, maupun penghitung
crash-loop — run yang gagal menunggu jadwal berikutnya, dan menjalankannya lewat loop yang sama
dengan unit service akan menghapus beda itu diam-diam.

Ekspresi cron 5 field dinilai pada jam lokal, dengan **aturan Vixie** untuk tanggal/hari-pekan
(keduanya di-OR kalau sama-sama dibatasi). Nama bulan/hari, field detik, dan `@daily` ditolak.
Ekspresi yang tak pernah menyala (`0 0 30 2 *`) ditolak saat manifest diurai, bukan didiamkan.

Keputusan "apakah tick ini menyala" ada di `jadwal.Lanjut`, sebagai fungsi murni. Aturannya satu:
nyala berikutnya dihitung dari **sekarang**, bukan dari jadwal yang terlewat — mesin yang tidur
semalam kalau tidak akan membangunkan ratusan run beruntun. Itu tak bisa dibuktikan skrip mana
pun di sini (`kill -STOP` memajukan jam dinding, jadi ia bukan tiruan mesin tidur), dan karena
itu waktunya masuk sebagai argumen dan pembuktiannya di `jadwal/jadwal_test.go`.

## Pemindaian manifest

Runner membaca ulang kelima sumber tiap `--jeda-pindai` (bawaan `5s`, `0` mematikannya)
dan memasang perubahannya sendiri: paket yang dipasang menyala tanpa satu perintah pun,
unit yang manifestnya berubah dipasang ulang, unit yang lenyap dihentikan.

Perubahan harus **bertahan dua pembacaan** sebelum dipasang. Editor, `git checkout`, dan
`plugin:install` menulis manifest tak-atomik; pembacaan yang menangkapnya setengah jadi
melihat JSON rusak, dan memasangnya seketika menghentikan daemon yang sehat karena
sepersekian detik isi berkas yang belum selesai ditulis. Manifest yang rusak dan
**dibiarkan** rusak tetap lolos dan tetap dilaporkan `broken`.

Yang dipindai **deklarasi, bukan kode sumber** — lihat §Batas.

Runner **tidak pernah menulis plist**. Pemulihannya lewat `daemon:sync`, supaya hanya
ada satu yang berwenang atas berkas itu.

Dan sebaliknya, `php artisan daemon:sync` **menyuruh runner reload lalu bertanya**
`GET /units`, dan melewati slug yang dipegangnya — build tetap jalan, plist dan
`launchctl` tidak. Urutan itu bagian dari kontraknya: paket yang baru dipasang belum
dikenal runner sampai ia diminta membaca ulang, dan PHP yang bertanya lebih dulu akan
menyimpulkan slug itu bebas lalu menulis plist untuknya — sejak itu runner melihat plist
tersebut dan menolak menjalankannya selamanya. Kalau runner **terpasang tapi diam**,
`daemon:sync` berhenti alih-alih menebak; pelariannya `--abaikan-runner`.

## Batas yang dinyatakan

Ditulis di sini supaya tak ada yang bersandar pada jaminan yang tak pernah diberikan:

- **`requires` menjamin urutan MEMULAI, bukan kesiapan.** B disuruh jalan sesudah A
  disuruh jalan; A belum tentu siap melayani. Yang menjamin kesiapan adalah health
  check A. Keduanya sengaja dipisah — unit yang menunggu pendahulunya sehat tanpa
  batas akan menggantung selamanya kalau pendahulunya memang tak pernah sehat.
- **Rotasi log copy-truncate bisa kehilangan baris.** Baris yang ditulis unit antara
  penyalinan dan pemotongan hilang. Itu harga dari fd berkas yang diwarisi, dan fd
  berkas dipilih karena pipe tak selamat dari adopsi (lihat di bawah).
- **Proses yang diadopsi tak bisa di-`Wait()`.** Sesudah runner restart, anak-anaknya
  diwarisi launchd. Kematiannya dideteksi dengan menanyai keberadaannya tiap detik —
  bukan lewat notifikasi.
- **Health check membuktikan pintunya masih dibuka**, bukan bahwa unitnya mengerjakan
  pekerjaannya dengan benar.
- **Unit yang buntu permanen butuh `grace + failures × (interval + timeout)` untuk
  dipulihkan** — dengan bawaan, ~74 detik, bukan satu interval. Itu harga dari tidak
  membunuh daemon sehat atas satu probe yang meleset.
- **74 detik itu melampaui jendela crash-loop bawaan (60 detik)**, jadi unit yang buntu
  permanen bisa berputar restart tanpa pernah dinyatakan `crashloop`, yaitu persis
  perilaku yang tabel `crashloop` di atas mau cegah. Dinyatakan, belum ditangani.
- **Mesin yang beku lebih sering daripada satu interval health tak pernah dihakimi sama
  sekali**: tiap probe-nya diampuni sebagai lompatan waktu.
- **Probe yang jaraknya mustahil diampuni berdasarkan JAM DINDING**, bukan divergensi
  dinding-vs-monotonik. Yang kedua tak bisa dibuktikan skrip mana pun di sini (`kill -STOP`
  memajukan kedua jam; sleep macOS tidak).
- **`doctor` tidak menjalankan apa pun**, jadi ia tak bisa menjawab apakah program
  yang disebut manifest benar-benar bisa berjalan. Deteksi tabrakan portnya adalah
  dibaca dari `port` yang dideklarasikan, dan baru ditebak dari argv kalau unitnya tak
  mendeklarasikan port. Ia juga tak melihat port yang dipakai proses di luar runner.
- **Yang dipindai adalah deklarasi, bukan kode sumber.** `starting` melewati build kalau
  artefak `ready` sudah ada, jadi mengubah `.go` sebuah paket tidak membangun ulang apa
  pun dan tidak merestart apa pun. Build tetap digerakkan `daemon:sync`/`plugin:install`.
- **Latensi pemindai = dua tick**, jadi ±10 detik dengan bawaan. Itu harga dari menolak
  memasang manifest yang belum selesai ditulis.
- **Tick yang tertinggal dijalankan SEKALI**, bukan dikejar satu per satu. Pekerjaan yang harus
  jalan untuk tiap satuan waktu tak boleh bersandar pada penjadwal ini.
- **Jam lokal; zona berganti waktu belum ditangani.** Jadwal di dalam jam yang hilang atau
  berulang saat pergantian DST akan terlewat atau menyala dua kali.
- **Cron bergranularitas satu menit**; `every` satu detik, yaitu jarak detak penjadwalnya.
- **`overlap: queue` menahan paling banyak satu**, dan yang dibuang dicatat di log unit.
- **Run yang buntu menahan tick berikutnya sampai tenggatnya habis** — bawaannya satu jam.
- **Run terjadwal tidak diadopsi.** Yang selamat dari matinya runner ditinggalkan hidup,
  catatannya dibuang, dan pembuangannya dilaporkan.
- **Runner berhenti rapi = seluruh unitnya ikut berhenti.** SIGTERM, `launchctl
  kickstart -k`, dan `bootout` semuanya menghentikan unit di bawahnya. Alternatifnya
  meninggalkan daemon yatim yang tak terawasi. Konsekuensinya: **membangun ulang
  `drunnerd` memutus semua daemon sesaat.** Adopsi hanya berlaku saat runner mati
  MENDADAK (`kill -9`, panik, mesin tercekik) — di situ unitnya selamat dan
  diambil kembali utuh.
- **Belum ada padanan systemd.** `ambil-alih` dan plist jelas macOS-only.

## Pembuktian

```bash
go build -o ../../storage/daemons/drunner/drunnerd .    # exit code-nya diperiksa DULU
fixture/setara-plist-proof.sh
for s in stop-group adopsi reload pindai jadwal crashloop sehat lompat otomatis log urutan doctor; do
  fixture/$s-proof.sh || echo "MERAH: $s"
done
```

Semua skrip kecuali `setara-plist` berjalan di **akar repo palsu** di bawah `/tmp`,
dengan port dan runtime dir sendiri. Nol sentuhan ke launchd dan ke tujuh daemon yang
benar-benar hidup di mesin ini.

`setara-plist-proof.sh` adalah kontrol pembanding utamanya: argv, cwd, dan env hasil
discovery Go dicocokkan dengan `DaemonManager::rencana()` — fungsi yang sama yang dipakai
`renderPlist`, bukan tiruan substitusi yang ditulis ulang di skrip. Ia menuntut HIMPUNAN
slug-nya sama, bukan cuma irisannya: slug yang hanya dilihat satu pembaca berarti daemon
yang menyala di satu mesin dan tidak di mesin lain. Kesetiaan itu masih penting justru
karena di mesin TANPA runner, plist yang dirender PHP-lah yang menjalankan daemonnya.
Skripnya read-only.

Tiap skrip memuat **kontrol pembanding**-nya sendiri — bagian yang harus MERAH kalau
penjaganya dilepas, atau yang membuktikan fixture-nya memang berbahaya. Tanpa itu,
"anak ikut mati" bisa hijau karena anaknya memang tak pernah selamat, dan "masuk
crashloop" bisa hijau karena implementasinya menyerah pada percobaan pertama.
