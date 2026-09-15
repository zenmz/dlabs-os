# Planning: DRunner — yang belum ada

Runner proses sudah berdiri dan menjalankan seluruh daemon paket; cara kerjanya dijelaskan di
[`../00-reference/35-process-runner.md`](../00-reference/35-process-runner.md). Dokumen ini hanya
memuat yang **belum** ada, beserta alasan tiap-tiapnya belum dikerjakan.

Yang tidak berubah oleh apa pun di bawah ini:

- **Bukan pengganti launchd.** Satu plist tetap ada dan memang harus: sesuatu perlu menyalakan
  runner saat login dan membangkitkannya saat mati.
- **Bukan orkestrator multi-mesin.** Runner mengelola proses di satu host; koordinasi lintas-mesin
  urusan lapisan P2P.
- **Tidak menyentuh Supervisor eksternal.** Program `[program:]` di luar DWebEnv yang diimpor
  `discoverExternalPrograms()` tetap milik Supervisor.
- **Tidak ada auth/RBAC.** Single-user, localhost. Token API hanya mencegah halaman web sembarangan
  memerintah runner, bukan membedakan pengguna.
- **Tidak ada eksekusi berbasis pemindaian binary.** Unit selalu dari deklarasi manifest.

---

## 1. Sidecar Laravel jadi unit runner

`queue:work`, `reverb`, dan `p2p:listen` masih punya plist sendiri di `deploy/launchd/`. Ketiganya
bisa jadi dropin di `daemons/drunner/units.d/`, dan `schedule:run` sebagai unit `oneshot`
(`every: 60s`) memberi project ini scheduler Laravel yang pertama — hari ini `routes/console.php`
tak memuat satu pun task terjadwal, jadi menyalakannya lebih dulu menuntut ada yang ditulis di
sana untuk dijalankan.

Ini menyisakan dua plist: app Octane dan runner.

## 2. Web server jadi unit runner

Plist app Octane ikut diserap, menyisakan **satu** plist.

Konsekuensi yang harus diterima lebih dulu: merestart web server dari UI berarti UI itu ikut mati
sesaat. Itu bisa diterima karena `drunnerd` punya CLI dan API sendiri yang tak bergantung PHP —
pemulihan tak pernah lewat browser. Yang tidak boleh: menjadikan `drunnerd` unit bagi dirinya
sendiri.

## 3. UI di DSystem

Panel pengaturan DSystem ([`plugins/DSystem/README.md`](../../plugins/DSystem/README.md)) sudah
berpola `Split > Sidebar(NavItem…) > Content`; ditambahkan dua kategori di antara `plugin` dan
`appearance`.

**Proses** — `SettingsList` + `Row` (pola yang sudah dipakai daftar widget/plugin). Tiap baris:
`StatusDot` · nama unit · badge asal · uptime · PID · jumlah restart · tombol start/stop/restart.
Klik baris membuka detail: argv, cwd, env, health, riwayat restart, dan tail log live lewat SSE.
Unit `crashloop` naik ke atas dengan `Alert`.

**Jadwal** — daftar unit `oneshot`: ekspresi cron dalam bahasa manusia, nyala berikutnya, dan
riwayat run dari `GET /units/{slug}/riwayat`. Tombol "Jalankan sekarang" memetakan ke
`POST /units/{slug}/run`.

Backend: `RunnerController` di `plugins/DSystem/`. Pola penyerahan kredensial ke browser
mengikuti DMigrasi/DNetAdmin persis — Laravel memberi host/port/token lewat endpoint `info`, stream
**tak pernah** diproksikan lewat PHP, dan perintah tetap lewat Laravel supaya teraudit.

## 4. Proses per-project DWebEnv

*Terpisah, dan boleh dibatalkan.* Proses per-project DWebEnv menggantikan Supervisor lewat generator
unit dari tabel `project_processes` ke `storage/daemons/drunner/units.d/`, dan `SupervisorService`
menyusut jadi adapter.

Supervisor tetap terpasang di mesin dan dipakai project di luar DLabsOS; `provision.sh` STEP 6 dan
`discoverExternalPrograms()` tidak disentuh.

## 5. Pertanyaan terbuka lain

- **Alokasi port.** `port` sekarang dideklarasikan dan dipakai `doctor` untuk memeriksa tabrakan,
  tapi belum diputuskan apakah runner boleh **mengalokasikan** port dinamis dan menyuntikkannya
  lewat env. Itu akan memutus pola widget metrics yang mengimpor `manifest.daemon.port` langsung
  sebagai JSON.
- **Runner di Linux.** `drunnerd` sendiri portabel, tapi `ambil-alih` dan plist macOS-only. Image
  Docker uji hari ini menjalankan daemon lewat Supervisor karena `DaemonManager` hanya bisa
  `launchctl`; runner yang portabel membuat itu tak perlu lagi, tapi padanan systemd belum
  dirancang. Fase 9 DMigrasi menyebut kebutuhan ini.
- **Jadwal di zona yang berganti waktu.** Cron dinilai pada jam lokal, dan mesin ini duduk di zona
  tanpa DST — jam yang hilang dan jam yang berulang karena itu tak pernah muncul di sini. Belum
  diputuskan apakah jadwal di dalam jam semacam itu harus dilewati, dimajukan, atau dijalankan
  dua kali; memilih salah satunya tanpa mesin yang bisa membuktikannya berarti menulis kode yang
  tak ada yang bisa menguji.
- **Jendela crash-loop.** Waktu pulih unit yang buntu permanen (±74 detik) melampaui jendela
  crash-loop bawaan (60 detik), jadi unit semacam itu bisa berputar restart tanpa pernah dinyatakan
  `crashloop`. Melebarkan jendelanya adalah perubahan kebijakan yang belum diambil.
