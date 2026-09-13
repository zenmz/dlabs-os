# Runner proses: DRunner

Semua proses jangka panjang milik paket DLabsOS dijalankan oleh **satu** daemon Go, `drunnerd`
(source `daemons/drunner/`, slug `drunner`, `kind: "core"`). Ia menemukan sendiri apa yang bisa
dijalankan dari manifest paket, menjalankannya, mengawasinya, dan menyajikan keadaannya lewat
HTTP + SSE di `127.0.0.1:3034`.

launchd menjalankan **satu** hal di lapisan ini: runner itu sendiri, lewat
`deploy/launchd/com.dlabs.server-test.runner.plist`. Sisi Laravel punya plist sendiri yang berdiri
di luar runner (app Octane, `queue:work`, Reverb, `p2p:listen`) — lihat
[`30-runtime-paths.md`](30-runtime-paths.md).

Cara bekerja di dalam paketnya: [`daemons/drunner/README.md`](../../daemons/drunner/README.md) dan
[`daemons/drunner/CLAUDE.md`](../../daemons/drunner/CLAUDE.md).

## Unit

Satu hal yang dijalankan runner = satu **unit**, dan unit selalu berasal dari **deklarasi di
manifest**. Tak ada pemindaian "cari berkas yang berbit-executable lalu jalankan": itu jalur
eksekusi kode yang tak pernah diputuskan siapa pun, dan manifest sudah menjadi kontraknya.

Lima sumber, dipindai dalam urutan ini:

| Sumber | `asal` |
|---|---|
| `widgets/*/manifest.json` | `widget` |
| `plugins/*/manifest.json` | `plugin` |
| `daemons/*/manifest.json` | `core` |
| `daemons/drunner/units.d/*.json` | `repo` — unit milik repo yang bukan paket (mis. `core-self-update`, lihat [`80-pembaruan.md`](80-pembaruan.md)) |
| `storage/daemons/drunner/units.d/*.json` | `runtime` — unit yang di-generate |

Tiga yang pertama menyalin glob `DaemonManager::discover()` persis, termasuk urutannya.

### Dua aturan slug yang berlawanan

Keduanya hidup di satu manifest yang sama (DCode), dan tertukarnya tidak menghasilkan galat —
hanya unit bernama lain yang runtime dir-nya kosong:

- Blok `"daemon"` (tunggal) berslug dari **`manifest.slug`**, bukan dari `daemon.name`. Karena itu
  `dmigrasi` bernama `dmigrasid` tapi berslug `dmigrasi`, dan seluruh artefaknya di mesin
  (`storage/daemons/<slug>`) memakai slug itu.
- Tiap entri `"daemons"` (array) berslug dari **`name`**-nya sendiri.

Slug yang dideklarasikan dua manifest membuat **keduanya** ditahan, dengan kedua path manifestnya
disebutkan. Tidak ada "yang belakangan menang": menjalankan salah satunya berarti menjalankan
sesuatu yang tak pernah diputuskan siapa pun.

### Kontrak field

```jsonc
"daemon": {
  "name": "metricsd",                // informatif; bukan slug untuk blok tunggal
  "runtime": "go",
  "build": ["go build -o {RUNTIME}/metricsd ."],
  "ready": "{RUNTIME}/metricsd",     // ada = build dilewati
  "program": ["{RUNTIME}/metricsd", "-addr", "127.0.0.1:{PORT}"],
  "cwd": "{SOURCE}",
  "env": {},

  "port": 3030,                      // dideklarasikan, bukan dibuka runner
  "socket": "{RUNTIME}/x.sock",

  "type": "service",                 // service | oneshot
  "enabled": true,
  "restart": "on-failure",           // always | on-failure | never
  "backoff": { "min": "1s", "max": "60s", "factor": 2 },
  "crashloop": { "restarts": 5, "window": "60s" },
  "requires": ["p2p"],               // urutan start; stop dalam urutan terbalik
  "stop_signal": "TERM",
  "stop_timeout": "10s",
  "health": {                        // bentuk string URL juga diterima
    "type": "http",                  // http | tcp | unix | exec
    "url": "http://127.0.0.1:{PORT}/healthz",
    "interval": "15s", "timeout": "5s", "grace": "20s",
    "failures": 3,                   // kegagalan BERTURUT-TURUT sebelum ditindak
    "on_fail": "restart"             // restart | report
  },
  "log": { "max_size": "10MB", "keep": 3 },

  "schedule": {                      // hanya untuk type: oneshot, dan wajib baginya
    "cron": "*/5 * * * *",           // atau "every": "60s" — tak pernah keduanya
    "overlap": "skip",               // skip | queue | parallel
    "timeout": "5m"                  // bawaan 1 jam
  }
}
```

Semuanya opsional kecuali `program`. Bawaannya menyamai perilaku plist launchd
(`restart: on-failure` setara `KeepAlive{Crashed}`), jadi manifest yang tak menyebut apa pun
berjalan sebagaimana ia berjalan di bawah launchd.

Token: `{ROOT}` `{SOURCE}` `{RUNTIME}` `{HOME}` `{UID}` `{PORT}` `{SOCKET}` `{EXE}` `{CARGO_OUT}`.

`{EXE}` dan `{CARGO_OUT}` menggambarkan **sasaran build**, bukan mesin yang membaca manifest:
`{EXE}` = `.exe` di Windows dan kosong di tempat lain; `{CARGO_OUT}` = `target/release` saat
membangun untuk diri sendiri, dan `target/{triple}/release` begitu `--target` dipakai. Keduanya
yang membuat SATU perintah build melayani native maupun lintas-arch — pasangannya env
`GOOS`/`GOARCH`/`CARGO_BUILD_TARGET` yang disuntik pembangun, bukan ditulis di manifest, karena
Go dan cargo memang membacanya sendiri. Runner selalu memakai nilai native: ia tak pernah
membangun untuk mesin lain; yang lintas-arch hanya jalur artefak rilis (ADR-049).

`{SOURCE}` diturunkan dari **letak manifest**, bukan dari slug: manifest paket (dua sumber
pertama) → `{paket}/daemon/{slugDaemon}`, manifest core (sumber ketiga) → folder manifest itu
sendiri, dropin `units.d` (dua sumber terakhir) → `daemons/{slug}`. `{RUNTIME}` tetap
`storage/daemons/{slugDaemon}` untuk semuanya. Ketiga cabang itu ada di dua tempat yang harus
sama — `DaemonManager::sourceFor()` (PHP) dan `unit.DaemonSource()` (Go) — dan kesetaraannya
ditegakkan `fixture/setara-plist-proof.sh`.

`{PORT}` dan `{SOCKET}` diambil
dari `port` dan `socket` blok itu sendiri — itu gunanya mendeklarasikannya: satu nilai,
dipakai di argv, env, dan health sekaligus. Tiga angka port yang ditulis terpisah cepat atau
lambat berbeda, dan health yang menunjuk port yang salah melaporkan daemon sehat sebagai mati.
Token yang tak dikenal **dibiarkan utuh**, tidak diganti string kosong.

> **Menambah token = mengubah kontrak dua pembaca, dan urutannya mengikat.** `drunnerd` yang
> sedang hidup memindai manifest sendiri; begitu sebuah manifest memakai token yang belum
> dikenal binary runner yang terpasang, ia membangun ulang unit itu dengan token yang
> dibiarkan utuh — `cp {CARGO_OUT}/p2pd{EXE} …` — lalu unitnya MATI dengan `build failed`.
> Jadi: pasang binary runner yang baru DULU (`go build -o storage/daemons/drunner/drunnerd .`
> lalu restart runner), baru sentuh manifest. Kesetaraan kedua pembaca dibuktikan
> `fixture/setara-plist-proof.sh` (`BIN=… bash …` untuk menguji binary yang belum terpasang)
> dan dijaga `tests/Feature/Console/DaemonTokenParityTest.php`.

`port` dan `socket` tidak mengikat apa pun: runner tak membukanya dan tak memaksa unit
memakainya. Yang memakainya `doctor`, untuk memeriksa tabrakan.

## Unit yang dijadwalkan

`type: "oneshot"` menandai unit yang **selesai**, bukan yang harus terus hidup. Ia tak punya
backoff, tak punya health check, dan tak punya penghitung crash-loop: run yang gagal menunggu
jadwal berikutnya alih-alih diulang. `schedule` wajib baginya, dan hanya berlaku baginya —
menulisnya pada unit `service` ditolak, karena ia tak akan pernah dibaca siapa pun.

**Ekspresi cron 5 field**, dinilai pada **jam lokal mesin**: `*`, `n`, `a-b`, `*/k`, `a-b/k`,
dan daftar berkoma. Nama bulan dan hari (`JAN`, `MON`), field detik, dan pintasan `@daily`
**tidak** diterima — menguraikan nama jadi angka nol menghasilkan jadwal yang menyala pada
waktu yang tak pernah diminta siapa pun, tanpa satu galat pun. Bentuk `"every": "60s"` tersedia
untuk jadwal yang tak butuh penanggalan; batas bawahnya satu detik, yaitu granularitas
penjadwalnya sendiri.

Tanggal dan hari-pekan mengikuti **aturan Vixie**: kalau keduanya dibatasi, keduanya di-**OR**.
`0 0 13 * 5` menyala tiap tanggal 13 **dan** tiap Jumat, bukan hanya Jumat tanggal 13 — itu
perilaku setiap cron, dan ekspresi yang disalin dari crontab harus berperilaku sama di sini.
"Dibatasi" berarti field-nya bukan persis `*`, jadi `*/2` pada tanggal ikut membatasi.

**Ekspresi yang tak pernah menyala ditolak saat manifest dibaca.** `0 0 30 2 *` sah secara
sintaks dan tak akan menyala sekali pun; dibiarkan lolos, unitnya berstatus `scheduled`
selamanya sambil tak mengerjakan apa pun.

`overlap` menentukan apa yang terjadi saat jadwal tiba sementara run sebelumnya masih berjalan:

| Nilai | Perilaku |
|---|---|
| `skip` (bawaan) | tick dilewati, dan pelewatannya dicatat di log unit |
| `queue` | **satu** run ditahan; tick berikutnya dibuang, dan pembuangannya dicatat |
| `parallel` | dijalankan berdampingan |

`timeout` membatasi satu run. Yang lewat tenggat dihentikan bersama **seluruh process
group**-nya, sehingga anak dan cucu ikut mati, dan sebabnya masuk ke riwayat.

Riwayat run — mulai, durasi, exit code, sinyal, sebab — dibaca lewat `drunnerd riwayat <unit>`
dan `GET /units/{slug}/riwayat`. **Keluaran run tidak disimpan di sana**: ia sudah masuk log unit
yang dirotasi, dan menyalinnya ke basis data berarti dua tempat yang bisa berbeda isi.
`drunnerd run <unit>` menjalankan sekarang juga **tanpa menggeser jadwal berikutnya**.

## Apa yang dijalankan, dan apa yang ditahan

**Unit yang ditemukan dijalankan.** Paket sudah membawa setupnya sendiri di manifest; menuntut satu
perintah tambahan sesudah tiap install berarti daemon yang tak menyala tanpa ada yang tahu kenapa,
dan itu tak menimbulkan galat apa pun.

Dua hal menahannya, dan keduanya bisa dibedakan dari "belum diputuskan":

| Yang menahan | Sebab | Melepasnya |
|---|---|---|
| ada plist `com.dlabs.server-test.daemon.<slug>` | launchd akan menjalankannya sendiri saat login berikutnya; dua proses berebut satu port tak berteriak sama sekali | `drunnerd ambil-alih <slug>` |
| operator melepasnya lewat `drunnerd kembalikan` | kehendaknya bertahan melintasi pemindaian, `reload`, **dan** `start` | `drunnerd ambil-alih <slug>` |

Gerbang plist itu melikuidasi dirinya sendiri: begitu plist terakhir hilang tak ada lagi yang perlu
diputuskan siapa pun, dan di mesin tanpa launchd (Linux, Docker) ia tak pernah menahan apa pun.

**Menghentikan unit bukan melepasnya.** `drunnerd stop` menyimpan penanda yang bertahan melintasi
restart runner, tapi tidak menyatakan apa pun soal kepemilikan; `start` sesudahnya menjalankannya
lagi.

## Pemindaian manifest

Runner membaca ulang kelima sumber tiap beberapa detik (`--jeda-pindai`, bawaan `5s`, `0`
mematikannya) dan memasang perubahannya sendiri. Paket yang dipasang menyala tanpa satu perintah
pun; unit yang manifestnya berubah dipasang ulang; unit yang lenyap dari manifest dihentikan.

Tiga sifat yang menentukan perilakunya:

- **Pembandingnya sidik ternormalisasi** (argv, cwd, env) untuk memutuskan restart. Menyunting
  deskripsi manifest, merapikan spasi, atau menyimpan ulang berkasnya tidak memutus apa pun.
  Kebijakan restart/health/rotasi log ada di luar sidik: nilainya diperbarui di tempat dan berlaku
  pada putaran berikutnya, tanpa memutus proses yang sedang sehat.
- **Perubahan harus bertahan dua pembacaan** sebelum dipasang. Editor, `git checkout`, dan
  `plugin:install` menulis manifest tak-atomik; pembacaan yang menangkapnya setengah jadi melihat
  JSON rusak, dan memasangnya seketika menghentikan daemon yang sehat karena sepersekian detik isi
  berkas yang belum selesai ditulis. Manifest yang rusak dan **dibiarkan** rusak tetap lolos dan
  tetap dilaporkan `broken`.
- **Yang dipindai deklarasi, bukan kode sumber.** Mengubah `.go` sebuah paket tidak membangun ulang
  apa pun dan tidak merestart apa pun. Build tetap digerakkan `php artisan daemon:sync`,
  `plugin:install`, dan `widget:install`.

  Lanjutannya yang lebih menjebak: **`daemon:sync` membangun ulang binary tapi tetap tidak
  merestart prosesnya**, karena binary bukan bagian dari sidik argv/cwd/env — dan `--force` hanya
  memaksa build, bukan restart. Proses lama terus melayani kode lama sementara berkasnya sudah
  baru, jadi perbaikan terbaca "tidak bekerja" padahal belum pernah dijalankan. Bandingkan waktu
  binary dengan waktu mulai proses (`ps -o lstart= -p $(pgrep -f <nama>)`), lalu jalankan
  `drunnerd restart <slug>` — perintah yang memang sudah disebut baris keluaran `daemon:sync`.

Unit yang lenyap dari manifest dihentikan, tapi **artefaknya tidak dihapus**. Membongkar berkas
atas dasar "manifestnya tak terbaca hari ini" adalah cara satu koma salah ketik menyapu daemon yang
sehat.

## Pembagian kerja dengan Laravel

`php artisan daemon:sync` tetap ada dan tetap berguna, dengan peran yang lebih sempit:

1. **Build dijalankan** untuk semua slug — artefaknya tetap harus ada sebelum runner mencoba
   menjalankannya, dan build adalah bagian sync yang masih bermakna bagi unit runner.
2. **Runner disuruh `POST /reload`**, lalu ditanya `GET /units` slug mana yang dipegangnya.
3. **Slug yang dipegang runner tidak dirender descriptor service-nya** (plist/unit file/task,
   tergantung OS — lihat `App\Support\Daemon\ServiceManager`) dan tidak disentuh service-manager.

Urutan langkah 2 bagian dari kontraknya. Paket yang baru dipasang belum dikenal runner sampai ia
diminta membaca ulang; PHP yang bertanya lebih dulu akan menyimpulkan slug itu bebas lalu menulis
plist untuknya — dan sejak itu runner melihat plist tersebut dan menolak menjalankannya selamanya.

Runner **tidak pernah menulis plist**. Dua penulis atas satu berkas berarti tak ada yang berwenang;
pemulihan plist selalu lewat `daemon:sync`.

Kalau runner **terpasang tapi diam**, `daemon:sync` berhenti dengan galat alih-alih menebak —
diam-diam kembali menulis plist adalah persis bahaya yang gerbang ini tutup. Pelariannya
`--abaikan-runner`. Di mesin yang memang tak punya runner (instalasi baru, CI, image Docker),
`daemon:sync` bekerja seperti biasa dan service-manager OS (launchd macOS, systemd Linux, Task
Scheduler Windows — lihat `App\Support\Daemon\ServiceManager`) tetap yang menjalankan daemon —
karena itu substitusi token di `DaemonManager` harus tetap setara dengan pembaca Go, dan
kesetaraan itu ditegakkan `daemons/drunner/fixture/setara-plist-proof.sh` (untuk jalur launchd;
runner sendiri baru mendukung macOS, lihat batas di `daemons/drunner/CLAUDE.md`).

## Batas yang dinyatakan

Ditulis di sini supaya tak ada yang bersandar pada jaminan yang tak pernah diberikan:

- **`requires` menjamin urutan MEMULAI, bukan kesiapan.** Yang menjamin kesiapan adalah health
  check. Keduanya sengaja dipisah: unit yang menunggu pendahulunya sehat tanpa batas akan
  menggantung selamanya kalau pendahulunya memang tak pernah sehat.
- **Health check membuktikan pintunya masih dibuka**, bukan bahwa unitnya mengerjakan pekerjaannya
  dengan benar.
- **Unit yang buntu permanen butuh `grace + failures × (interval + timeout)` untuk dipulihkan** —
  dengan bawaan ±74 detik, bukan satu interval. Itu harga dari tidak membunuh daemon sehat atas
  satu probe yang meleset, dan angka itu **melampaui jendela crash-loop bawaan (60 detik)**:
  unit yang buntu permanen bisa berputar restart tanpa pernah dinyatakan `crashloop`.
- **Mesin yang beku lebih sering daripada satu interval health tak pernah dihakimi**: tiap
  probe-nya diampuni sebagai lompatan waktu. Pengampunan itu dinilai dari **jam dinding**, bukan
  dari selisih jam dinding dan jam monotonik.
- **Rotasi log copy-truncate bisa kehilangan baris** yang ditulis antara penyalinan dan pemotongan.
  Itu harga dari fd berkas yang diwarisi, dan fd berkas dipilih karena pipe tak selamat dari
  adopsi.
- **Proses yang diadopsi tak bisa di-`Wait()`.** Kematiannya dideteksi dengan menanyai
  keberadaannya tiap detik, bukan lewat notifikasi.
- **`doctor` tidak menjalankan apa pun**, jadi ia tak bisa menjawab apakah program yang disebut
  manifest benar-benar bisa berjalan, dan ia tak melihat port yang dipakai proses di luar runner.
- **Granularitas jadwal satu menit untuk cron, satu detik untuk `every`.** Detik pada ekspresi
  cron tidak ada, dan itu bukan kelalaian: jadwal yang bisa menyebut detik menggoda orang
  menaruh pekerjaan berat di sana.
- **Tick yang tertinggal dijalankan SEKALI, bukan dikejar satu per satu.** Mesin yang tidur
  delapan jam meninggalkan jadwal `every: 60s` tertinggal 480 tick; menjalankan semuanya bukan
  mengejar ketertinggalan melainkan badai yang tak pernah diminta siapa pun. Konsekuensinya
  dinyatakan: pekerjaan yang **harus** dijalankan untuk tiap satuan waktu tak boleh bersandar
  pada penjadwal ini.
- **Jam lokal, dan zona berganti waktu belum ditangani.** Jam yang hilang dan jam yang berulang
  saat pergantian DST akan membuat jadwal di dalam jam itu terlewat atau menyala dua kali.
- **`overlap: queue` menahan paling banyak satu.** Antrean tak berbatas adalah kebocoran memori
  yang menyamar jadi fitur. Yang dibuang dicatat di log unit, bukan dihilangkan diam-diam.
- **Run yang buntu menahan tick berikutnya sampai tenggatnya habis** — dengan bawaan satu jam.
  Unit yang jadwalnya rapat sebaiknya menyebut `timeout` sendiri.
- **Run terjadwal tidak diadopsi.** Run yang selamat dari matinya runner secara mendadak
  ditinggalkan hidup (tidak dibunuh), catatannya dibuang, dan pembuangannya dilaporkan.
- **`doctor` tidak menilai apakah sebuah jadwal masuk akal**, hanya apakah ia bisa diurai.
- **Runner berhenti rapi = seluruh unitnya ikut berhenti.** SIGTERM, `launchctl kickstart -k`, dan
  `bootout` semuanya menghentikan unit di bawahnya. Alternatifnya meninggalkan daemon yatim yang
  tak terawasi. Konsekuensinya: **membangun ulang `drunnerd` memutus semua daemon sesaat.** Adopsi
  hanya berlaku saat runner mati mendadak (`kill -9`, panik, mesin tercekik).
- **Belum ada padanan systemd.** `ambil-alih` dan plist jelas macOS-only.
- **Windows: runner jalan, launchd tidak ada.** `drunnerd` dikompilasi untuk `GOOS=windows` sejak
  port Windows — grup proses POSIX diganti **job object** (`CREATE_NEW_PROCESS_GROUP` +
  `KILL_ON_JOB_CLOSE`), sinyal berhenti halus jadi `CTRL_BREAK`, dan `RLIMIT_NOFILE` tak punya
  padanan sehingga dilewati dengan sebutan apa adanya di log, bukan dilaporkan sebagai `0 -> 0`.
  Yang TIDAK ada di sana: `ambil-alih`/`kembalikan` (tak ada plist untuk dilepas — `launchctl`
  gagal dengan pesan jelas, bukan diam), `SIGUSR1`/`SIGUSR2` (ditolak saat parse, bukan gagal
  senyap), dan argv lengkap pada verifikasi PID-reuse — Win32 hanya memberi path executable,
  jadi yang memisahkan proses daur-ulang tinggal waktu start.
- **Perbedaan per-OS di manifest, bukan di kode.** Blok `"windows"` di dalam blok `daemon` menimpa
  field secara dangkal saat berjalan di Windows (ADR-021); `unit.gabungVarianOS()` dan
  `DaemonManager::mergeOsVariant()` harus tetap sepakat, seperti halnya token.
