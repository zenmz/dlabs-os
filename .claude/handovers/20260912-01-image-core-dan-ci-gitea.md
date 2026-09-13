# Image core tanpa paket non-core + CI Gitea Actions

Sesi ini menutup dua hal sekaligus: image Docker yang selama ini membawa paket di
luar core, dan ketiadaan CI (image selalu dibangun dari laptop). Yang tersisa satu
langkah, dan langkah itu milik manusia.

## Yang tersisa — satu-satunya penghalang

Langkah `Dorong ke registry` di `.gitea/workflows/build-image.yml` gagal:

```
+ docker login git.dlabs.id -u sysadmin --password-stdin
Error response from daemon: Get "https://git.dlabs.id/v2/": unauthorized
```

Token ephemeral yang Gitea 1.23.7 berikan ke tiap run ditolak registry-nya sendiri.
Registry-nya sehat — `GET /v2/token?scope=repository:dlabs-os/core:pull,push` dengan
PAT biasa mengembalikan JWT normal. Yang kurang kredensial ber-scope paket.

**Yang harus dikerjakan manusia, sekali:**

1. Gitea → Settings → Applications → token baru, scope **`write:package`** saja
   (jangan PAT admin).
2. Org `dlabs-os` → Settings → Actions → Secrets → `REGISTRY_TOKEN` berisi token itu.

Sesudah itu, dorong commit apa pun ke `dlabs-os/core` untuk memicu run; workflow
sudah memakai `REGISTRY_TOKEN` lebih dulu dan jatuh ke token run hanya kalau secret
kosong.

Commit dokumentasi terakhir monorepo (`f16e0274`) sengaja **belum** disalin ke core —
ditahan supaya tak menambah run merah sebelum secret ada. Salin dengan cara yang sama
seperti refresh di bawah, lalu push.

## Keadaan yang ditinggalkan

| Apa | Di mana | Keadaan |
|---|---|---|
| Pemangkasan paket non-core | `app/Console/Commands/PruneNonCorePackagesCommand.php` | jalan; build mencetak `21 paket non-core dibuang` |
| Pipeline image | `Dockerfile` (3 stage) | `deps` → `assets` → `runtime`; runtime menyalin pohon utuh dari `deps` |
| Runner | VPS `p2ptest` 72.62.122.22 | `act_runner` v0.2.11, systemd `act_runner.service`, label `vps-amd64`, mode **host**, `timeout: 6h`, log level `info` |
| `dlabs-os/core` | remote | isinya disegarkan dari HEAD monorepo minus `.dlabs/` + `storage/dmigrasi/`; tracked paket tepat lima |
| Monorepo | lokal | 4 commit sesi ini **belum didorong** ke `sysadmin/DLabsOS` |
| Container lokal | `core-peer-a-1` | hidup di `:15758`, memakai image lama (arm64) — belum dibangun ulang sejak perubahan ini |

## Yang sudah dibuktikan, bukan diasumsikan

- Log runner: `Image core bersih: plugins/DMarket plugins/DSystem widgets/AiChat widgets/Greeting widgets/Metrics`.
- Image di VPS memuat ketiga daemon: `p2pd` 13 MB, `metricsd` 9,4 MB, venv `ai-chat`.
- Manifest Vite hasil build memuat tepat dua entry plugin; nol berkas `public/build`
  menyebut `dmigrasi`/`dwebenv`/`datatracert`.
- `CorePackageIsolationTest` benar-benar menangkap pelanggaran — diuji dengan berkas
  probe yang sengaja merujuk paket non-core, dan gagal sebagaimana mestinya.
- Suite penuh hijau: 1763 test, 18029 asersi.

## Angka yang perlu diingat (perkiraan sebelumnya meleset)

Build **dingin** seluruhnya di VPS 2 vCPU — base, builder, composer, Rust `--release`
dengan LTO, sampai image jadi — **10 menit 37 detik**. Build kedua dengan cache
BuildKit hangat ~2 menit. Perkiraan awal 1,5–2,5 jam salah besar; batas waktu job
Gitea (3 jam) jauh dari tepi.

Sebagai pembanding: build yang sama di Docker Desktop macOS memakan 28 menit untuk
Rust saja, dan sempat **menjatuhkan daemon Docker** di tengah jalan (`rpc error: EOF`).

## Jebakan yang ditemukan di jalan

- **`bin/install.sh` hilang diam-diam saat isi repo disalin.** Ia lolos di monorepo
  hanya karena sudah terlacak sebelum `/bin/` masuk `.gitignore`; clone baru yang
  diisi dengan menyalin isi tak mewarisi itu. Diperbaiki jadi `/bin/*` +
  `!/bin/install.sh`.
- **`.env` build-time hampir ikut ke runtime.** Stage `deps` membuatnya supaya
  `php artisan` bisa boot; kalau ikut tersalin, `entrypoint.sh` melihat `.env` sudah
  ada dan container jalan tanpa APP_KEY maupun setelan P2P per-peer. Dihapus eksplisit
  di akhir stage.
- **Log job tak terbaca dari luar** — API Gitea 1.23 tak punya endpoint log, dan
  `act_runner` diam di journald pada level `info`. Untuk membaca output job dari VPS:
  set `log.level: debug` di `/var/lib/act_runner/config.yaml`, restart, baca
  `journalctl -u act_runner`. Kembalikan ke `info` sesudahnya.

## Cara menyegarkan isi `dlabs-os/core` lagi nanti

Isi, bukan riwayat — sama seperti mekanisme seed pertamanya, dan itulah yang membuat
ADR-015 tetap utuh:

```bash
cd <clone core>
git ls-files -z | xargs -0 rm -f
find . -path ./.git -prune -o -type d -empty -print0 | xargs -0 rmdir 2>/dev/null
git -C ~/projects/server.test archive HEAD | tar -x -C .
rm -rf .dlabs storage/dmigrasi
git add -A && git commit && git push
```

Sumbernya `HEAD`, bukan working tree: sesi lain bisa sedang memegang perubahan yang
belum di-commit.

## Yang sengaja tidak dikerjakan

- **Runner homelab.** SSH:22 ke 192.168.112.105 timeout dari mesin ini sepanjang sesi.
- **Memindahkan `origin` working tree ke `dlabs-os/core`.** Pertanyaannya masih
  terbuka di `docs/10-planning/15-cutover-repo-paket.md` — dan menyegarkan isi core
  ternyata tak menuntut jawabannya.
- **Membuat token / mengisi secret registry.** Itu menaruh kredensial lewat tangan
  agen; rencananya menyerahkan langkah ini ke manusia sejak awal.
