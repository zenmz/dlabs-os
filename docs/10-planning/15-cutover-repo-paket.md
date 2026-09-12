# Cutover Repo Paket — Checklist

Menjalankan ADR-013 sampai tuntas di mesin ini: working tree `~/projects/server.test`
jadi clone `dlabs-os/core`, dan 21 paket custom jadi clone masing-masing di
`plugins/{Nama}/`.

Mesin ini mesin **pengembangan yang diperlakukan berstatus produksi** (ADR-002) —
bukan server pelanggan, tapi juga bukan sandbox: plist launchd menyebut path
absolut, DWebEnv memegang path project nyata, dan `database.sqlite` +
`storage/daemons/` milik mesin ini, bukan milik repo mana pun. Jangan disambi.

Pemisahan **kode**-nya sudah selesai dan hijau — `app/` nol `use App\Plugins\*`,
`packages/` habis, tiap paket memegang uji & migration-nya sendiri. Yang tersisa
di dokumen ini murni kerja git.

## Yang dikirim bersama core, dan yang tidak

Penanda tunggalnya `"protected": true` di manifest (ADR-119/338); daftar di bawah
ini turunan dari itu, bukan sumber kebenaran kedua.

| Ikut `dlabs-os/core` | Punya repo sendiri |
|---|---|
| `plugins/DMarket` (App Store) | 21 paket sisanya — lihat pembagiannya di bawah |
| `plugins/DSystem` | |
| `widgets/AiChat`, `widgets/Greeting`, `widgets/Metrics` | |

## Keadaan sekarang

**Seluruh 21 paket custom sudah di-cutover.** Repo dibuat/ditimpa di `dlabs-os`,
isi didorong, head remote diverifikasi cocok dengan lokal, baru dilepas dari index
core. `plugins/` di repo core kini tinggal `DMarket` dan `DSystem` — dua paket
bawaan — plus tiga widget bawaan di `widgets/`.

Sepuluh paket yang repo seed-nya sudah ada (`DChat`, `DChitChat`, `DCode`,
`DMigrasi`, `DNetAdmin`, `DProject`, `DTabula`, `DWallet`, `DWebEnv`,
`DataTracert`) ditimpa isinya. Riwayat seed lamanya **tidak hilang**: tersimpan
sebagai tag `seed-sebelum-cutover-20260912` di masing-masing repo.

## Memindahkan working tree ke `dlabs-os/core`: JANGAN, setidaknya belum

Langkah ini terdengar seperti sekadar mengganti `git remote set-url`. Ia bukan,
dan menjalankannya apa adanya merusak dua hal sekaligus.

**Pertama, `.dlabs/` terlacak di working tree ini** — 180 file, termasuk
`.dlabs/dmigrasi/ahu/10-kredensial.md`, plus 138 file `storage/dmigrasi/`.
Mendorong riwayat ini ke `dlabs-os/core` berarti memasukkan kredensial klien ke
repo yang dibagikan, persis yang ADR-015 larang. Dan `git rm --cached` saja tak
cukup: kredensialnya tetap ada di **riwayat**.

**Kedua, `dlabs-os/core` bukan repo kosong menunggu diisi.** Ia repo hidup dengan
riwayat **terpisah** — nol commit-nya ada di lokal — tapi pesan commit-nya sama
persis dengan yang ada di sini pada SHA berbeda. Artinya ia salinan repo ini yang
sudah **ditulis ulang dan dibersihkan dari `.dlabs/`**, dan masih dirawat (commit
terakhir hari yang sama dengan cutover ini). Mendorong riwayat lokal ke sana
bukan fast-forward — ia menimpa jalur kerja yang berjalan paralel.

Jadi "cutover working tree" bukan pekerjaan git biasa, melainkan pertanyaan yang
belum terjawab: **proses apa yang menjaga `dlabs-os/core` tetap sinkron, dan
apakah working tree ini memang seharusnya pindah ke sana sama sekali?** Selama
ADR-015 berlaku, repo lama `sysadmin/DLabsOS` justru punya peran sendiri sebagai
repo kerja-kasus privat — dan working tree yang memuat `.dlabs/` cocok di sana,
bukan di core.

Jawab itu dulu. Sampai terjawab, `origin` working tree ini tetap
`sysadmin/DLabsOS`.

### Dua hal yang diuji dan mengubah rencana
### Dua hal yang diuji dan mengubah rencana

**Urutannya dibalik.** Rencana awal menyuruh `rm --cached` dari core lebih dulu.
Itu salah: ada jendela saat satu-satunya salinan isi paket cuma di disk mesin ini.
Yang benar — init, buat repo, push, **verifikasi head cocok**, baru lepas.

**`.gitignore` pakai daftar eksplisit, bukan `/plugins/*` + pengecualian.** Pola
blanket diuji dan ditolak: ia ikut mengabaikan paket yang belum di-cutover tapi
masih terlacak core, dan file baru di `plugins/DMigrasi/` hilang dari
`git status` tanpa peringatan apa pun. Daftar eksplisit juga membuat sisa
pekerjaan terbaca sebagai daftar yang menyusut — tambahkan barisnya tiap satu
paket selesai.

**Push-to-create untuk organisasi dimatikan** di forge ini (Gitea 1.23.7), jadi
repo wajib dibuat lewat API lebih dulu; langkah itu tak bisa dilewati.

## Urutan

Jendelanya harus pendek. Kerjakan berurutan, jangan paralel.

**1 — Amankan dulu.** `git -C ~/projects/server.test status` bersih (kerja sesi lain
sudah di-commit). Salin `database/database.sqlite` dan `storage/` ke luar working
tree. Catat `launchctl list | grep dlabs` supaya keadaan sebelum-sesudah bisa
dibandingkan.

**2 — Hentikan yang menulis.** `drunnerd` dan `p2p:listen` menulis ke
`storage/daemons/` sepanjang waktu. Hentikan keduanya sebelum menyentuh git;
jangan restart Supervisor (ADR-002 — `supervisorctl` yang hang menjatuhkan panel).

**3 — Untuk tiap paket yang keluar**, satu per satu. **Urutannya mengikat**:
melepas dari core sebelum paketnya terdorong berarti ada jendela saat satu-satunya
salinan isi paket itu cuma ada di disk mesin ini.

1. `git -C plugins/{Nama} init -b main && git add -A && git commit` — folder jadi repo sendiri. *(Sudah dikerjakan untuk sebelas paket — lihat "Keadaan sekarang" di atas.)*
2. Buat repo kosong `dlabs-os/{Nama}` di Gitea. Nama repo **wajib** = nama folder, StudlyCase (ADR-014): PSR-4 diturunkan dari basename folder, dan repo bernama slug melahirkan folder yang kelasnya tak pernah ketemu — gagalnya senyap. *Push-to-create untuk organisasi **dimatikan** di forge ini, jadi langkah ini tak bisa dilewati.*
3. `git -C plugins/{Nama} remote add origin … && git push -u origin main`.

   Untuk kesebelas paket sekaligus — token diberikan lewat environment, **jangan
   ditulis ke file mana pun**, dan loop-nya idempoten (repo yang sudah ada dijawab
   HTTP 409 dan dilewati, bukan dianggap gagal):

   ```bash
   read -rs GITEA_TOKEN && export GITEA_TOKEN
   for n in DKit DMarketCatalog DMarketGoods DMarketGovernance DMarketIssuance \
            DMarketOps DMarketOrderApproval DMarketReleasePublishing \
            DMarketReseller DMarketResellerAdmin DWalletIssuance; do
     printf '%-28s ' "$n"
     code=$(curl -s -o /dev/null -w '%{http_code}' -X POST \
       https://git.dlabs.id/api/v1/orgs/dlabs-os/repos \
       -H "Authorization: token $GITEA_TOKEN" -H 'Content-Type: application/json' \
       -d "{\"name\":\"$n\",\"private\":true,\"auto_init\":false,\"default_branch\":\"main\"}")
     case "$code" in 201|409) git -C "plugins/$n" push -u origin main >/dev/null 2>&1 \
       && echo "OK ($code)" || echo "PUSH GAGAL" ;; *) echo "BUAT GAGAL ($code)" ;; esac
   done
   unset GITEA_TOKEN
   ```
4. **Baru sesudah push sukses:** `git -C ~/projects/server.test rm -r --cached plugins/{Nama}` — lepas dari index core, **file tetap di disk**.
5. Untuk repo seed yang sudah menua: push isi mesin ini sebagai kebenaran, jangan merge. Ini menimpa — putuskan per paket, jangan diborong.

**4 — `.gitignore` core.** Hari ini `.gitignore` belum punya satu baris `plugins`
sama sekali. Isi dengan pola abaikan-semua + pengecualian paket bawaan:

```gitignore
/plugins/*
!/plugins/DMarket/
!/plugins/DSystem/
```

Widget seluruhnya bawaan, jadi `widgets/` tak perlu diabaikan.

**5 — Verifikasi di mesin ini** (sebelum menyentuh clone bersih):

- `composer dump-autoload && php artisan config:clear`
- `composer test` hijau — 1.758 test, termasuk uji milik paket lewat glob `plugins/*/Tests` di `phpunit.xml`
- `npm run build` bersih, lalu `php artisan octane:reload`
- `php artisan migrate:status` — nol `Pending`. Migration paket dimuat provider masing-masing; kalau satu paket gagal ter-register, tabelnya berubah jadi `Pending` di sini, bukan error.
- Buka `/` dan buka DMarket, DMarket Barang, DWallet. Console bersih.

**6 — Verifikasi yang sesungguhnya: clone bersih core**, di direktori lain, tanpa
satu pun paket non-bawaan:

```bash
git clone …/dlabs-os/core /tmp/core-bersih && cd /tmp/core-bersih
composer install && npm run build && php artisan migrate
```

Harus **ada**: desktop menyala, App Store terbuka, status lisensi terbaca.

Harus **tidak ada** — ini inti seluruh pemisahan (ADR-016):

```bash
php artisan list | grep -E '^\s+(key|license:issue|license:revoke|governance|wallet|listing|market|merchant):' ; # harus kosong
grep -rl 'Issuance' vendor/ ;                                                                                     # harus kosong
ls plugins/ ;                                                                                                      # hanya DMarket & DSystem
```

**7 — Setelah hijau:** hidupkan kembali `drunnerd` + `p2p:listen`, bandingkan
`launchctl list` dengan catatan langkah 1, lalu hapus entri
`pemisahan-repo-cutover-working-tree` dari `pending-work.yml` (ADR-009: item selesai
dihapus barisnya, bukan ditandai).

## Kalau harus mundur

Sampai langkah 3 selesai untuk sebuah paket, `git -C ~/projects/server.test reset`
mengembalikan index tanpa menyentuh file. Sesudah `plugins/{Nama}/.git` lahir,
mundur berarti menghapus folder `.git` itu dan `git add` ulang di core — file kerja
tak pernah ikut hilang selama `rm -r --cached` (bukan `rm -r`) yang dipakai.

`storage/daemons/` dan `database.sqlite` tak pernah masuk repo mana pun; kalau
keduanya utuh, mesin ini bisa dipulihkan walau seluruh langkah git dibatalkan.

## Utang yang sengaja tak dibereskan di sini

- **Empat plugin kantor masih menyimpan salinan `frontend/lib/status.js` sendiri** (`DMarketOps`, `DMarketCatalog`, `DMarketGovernance`, `DMarketOrderApproval`), sementara paket lain sudah menunjuk `plugins/DMarket/frontend/lib/status.js`. Duplikasi ini mendahului pemisahan repo dan tak menghalanginya — tapi begitu tiap paket punya repo sendiri, salinan yang menyimpang jadi lebih sulit terlihat.
- **Dokumen desain paket masih tinggal di `docs/` core** (`10-planning/50-dmarket/52-marketplace/` untuk DMarketGoods, `10-planning/70-dwallet/` untuk DWallet), sementara `DChat`/`DMigrasi`/`DProject` sudah membawa `docs/`-nya sendiri. Memindahkannya keputusan tersendiri: `70-dwallet/70-next-steps.md` dirujuk `CLAUDE.md` dan `pending-work.yml` sebagai sumber kebenaran status fase.
