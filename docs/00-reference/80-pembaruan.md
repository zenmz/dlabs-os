# Pembaruan node lewat git

Tiap instalasi DLabsOS yang dipasang dari clone adalah kumpulan repo git: satu repo core
(yang sekaligus membawa seluruh paket bawaan) dan satu repo per paket non-bawaan
(ADR-013/044). Pembaruan node = menarik commit baru di repo-repo itu lalu membangun ulang
instalasinya.

Statusnya **R&D**: yang terdeteksi langsung diterapkan. Kanal rilis, versi, dan rollback
belum ada, dan dokumen ini tak berpura-pura punya keduanya.

## Perintah

```bash
php artisan update:check                  # lapor keadaan tiap repo, tak menyentuh apa pun
php artisan update:check --only=core
php artisan update:apply                  # tarik + bangun ulang (melewati saklar otomatis)
php artisan update:apply --terjadwal      # hormati saklar — dipakai unit drunner
php artisan update:apply --dry-run        # sebutkan yang AKAN ditarik
php artisan update:apply --no-rebuild     # tarik saja
php artisan update:rebuild                # langkah pembangunan ulang saja
```

## Saklar otomatis, dan kenapa ia tak menggerbang semuanya

`App\Support\Updater\UpdatePolicy` menyimpan satu nilai di `Setting` (`updater_auto`,
bawaan **menyala** — node tanpa orang di depannya harus tetap ikut mutakhir sendiri).
Dibaca segar tiap panggil, jadi mematikannya berlaku seketika tanpa `octane:reload`.

Yang digerbang **hanya `--terjadwal`**, yaitu jalur yang dipanggil unit drunner. Penerapan
tangan — `update:apply` polos, atau tombol Terapkan di layar — sengaja lewat begitu saja.
Saklar yang juga membungkam tombol itu menghasilkan tombol yang tak melakukan apa pun
tanpa mengatakan kenapa, dan itu kebalikan dari gunanya saklar ini.

## Yang diperiksa, dan apa yang membuat sebuah repo dilewati

Per repo: `git fetch --prune`, lalu keadaannya diputuskan sekali.

| Keadaan | Tindakan |
|---|---|
| mutakhir | tak disentuh |
| tertinggal, bersih, bisa fast-forward | `git merge --ff-only` |
| ada perubahan belum di-commit | **dilewati**, alasannya disebut |
| ada commit belum di-push | **dilewati**, alasannya disebut |
| riwayat menyimpang | **dilewati** — menuntut keputusan orang, bukan merge dari cron |
| HEAD terlepas / cabang tanpa upstream | **dilewati** |

Penjaga "kerja belum tersalin" adalah `App\Support\PackageRepoGuard` — helper yang sama
yang menahan `plugin:uninstall` menghapus folder repo. Yang dilindungi bukan keberadaan
`.git`, melainkan pekerjaan yang belum ada salinannya di tempat lain.

Konsekuensi yang disengaja: di mesin pengembang, yang working tree-nya hampir selalu kotor,
pembaruan otomatis praktis tak pernah menarik apa pun — dan itu memang perilaku yang
diinginkan, bukan saklar yang lupa dipasang.

Repo yang mutakhir **tetap disebut** di laporan. Daftar yang hanya memuat yang bermasalah
mengajari orang membaca sekilas, lalu menyimpulkan "tak ada yang diperiksa" dari layar
yang kosong.

## Sesudah menarik

Kalau ada satu saja repo yang berubah, `PluginLifecycle::rebuild()` dijalankan **sekali**:
autoload composer, `package:discover`, `npm run build`, `migrate --force`, `daemon:sync`,
`p2p:listen-reload`, `octane:reload`. Langkahnya sama persis dengan pemasangan paket,
karena kebutuhannya memang sama.

⚠️ **Rebuild dijalankan sebagai proses baru** (`php artisan update:rebuild`), bukan
dipanggil langsung dari proses yang barusan menarik. PHP memuat kelas secara malas, jadi
kelas yang diautoload sesudah merge akan datang dari pohon yang sudah berubah di tengah
jalan. Untuk alasan yang sama, **repo core ditarik paling akhir** — ia satu-satunya yang
memuat kode proses itu sendiri.

## Penjadwalan

Dropin drunner `daemons/drunner/units.d/core-self-update.json`: unit `oneshot`, cron
`*/15 * * * *`, `overlap: skip`, timeout 30 menit. Bukan entri scheduler Laravel — tak ada
instalasi yang menjalankan `schedule:run`, jadi entri di sana akan jadi jaminan tanpa
penegak (alasan yang sama dengan `dmigrasi-vpn-jaga`).

`overlap: skip` bukan hiasan: satu siklus memuat `npm run build`, yang bisa jauh lebih
lama dari selang cron-nya.

Dropin itu bertanda **`"bundle": false`**, jadi ia tak ikut artefak `core:bundle`. Alasannya
bukan kehati-hatian: pembaruan di halaman ini seluruhnya bekerja lewat git, sementara artefak
sengaja tak membawa `.git` — `RepoInventory` di instalasi seperti itu kosong, dan unit ini
jadi cron yang tak punya pegangan. Kanal pembaruan untuk instalasi hasil artefak adalah
pertanyaan yang belum dijawab (ADR-052 menolaknya sebagai lingkup terpisah); penyaringnya
sendiri dijelaskan di [`75-rilis-native.md`](75-rilis-native.md) dan ADR-054.

Cara kerja runner sendiri ada di [`35-process-runner.md`](35-process-runner.md).

## Di layar

Pusat Sistem → **Pembaruan** (`plugins/DSystem/frontend/components/UpdatePanel.svelte`):
saklar otomatis, tabel keadaan tiap repo, tombol periksa & terapkan, dan hasil jalan
terakhir. Logikanya tetap di core (`app/Support/Updater/`) — mencopot DSystem menghilangkan
layarnya, bukan pembaruannya.

Permintaannya dipecah supaya barisnya bisa tampil sebelum satu pun keadaan diketahui:

| Endpoint | Isi |
|---|---|
| `GET /api/plugins/dsystem/updates` | daftar repo + saklar + jalan terakhir — **tanpa menyentuh git** |
| `GET /api/plugins/dsystem/updates/{name}` | keadaan satu repo, berikut `git fetch`-nya |
| `PUT /api/plugins/dsystem/updates/settings` | `{auto: bool}` |
| `POST /api/plugins/dsystem/updates/apply` | tarik + bangun ulang sekarang |

Layar melepas semua permintaan per-repo sekaligus dan tiap baris memutar ikonnya sendiri
sampai jawabannya mendarat. Menggabungkannya jadi satu permintaan berarti satu worker Octane
tertahan selama seluruh `git fetch` berlangsung — di instalasi dengan dua puluhan repo itu
lebih dari semenit dengan layar kosong, tanpa tanda sudah sampai mana.

## Batas

- **Instalasi hasil `core:bundle` tak tersentuh.** Artefaknya sengaja tak membawa `.git`
  ([`75-rilis-native.md`](75-rilis-native.md)), jadi di mesin seperti itu tak ada yang bisa
  di-`fetch`. Kanal pembaruan berbasis artefak adalah pekerjaan tersendiri.
- **Tak ada rollback.** Yang tersedia adalah `git` di mesin itu.
- **Tak ada pemeriksaan tanda tangan commit.** Kepercayaannya bersandar pada remote yang
  sudah dikonfigurasi di clone itu.
