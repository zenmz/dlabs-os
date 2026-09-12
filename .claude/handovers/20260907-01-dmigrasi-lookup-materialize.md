# DMigrasi — `lookup.materialize`: bayangan lookup diisi di transaksi tulis yang sama

Sesi 2026-09-04 s.d. 2026-09-07. Engine-nya **selesai dan terbukti**; **rollout produksi
belum dikerjakan** — itu keputusan yang sengaja ditahan sampai buktinya terlihat.

Tiga pipeline fidusia **masih dijeda**. Baca bagian terakhir sebelum mencabutnya.

## Kenapa pekerjaan ini ada

`fidusia-pendaftaran` dijeda 2026-09-03 karena sembilan situs `lookup:` membaca
`dhuta._dm_lookup_pendaftaran` — tabel bantu yang disalin tangan, **beku**, dengan
`on_missing: skip_row` di atasnya. Begitu CDC memasukkan induk baru, lookup tak
menemukannya dan baris anak dibuang **diam-diam**: tanpa galat, tanpa DLQ.

`pending-work.yml` menawarkan tiga jalan keluar. Dua di antaranya gugur setelah diukur
ulang di produksi (2026-09-04, primary `192.168.72.91`):

| yang diukur | hasil |
|---|---|
| lookup lewat tabel bantu, probe 2.000 baris | **18,7 ms** |
| lookup lewat induk + `prune`, bentuk SQL persis rendering `PrunePeriode` | **17.929 ms** (planning 371 ms) |
| selisih | **960×**, bukan 300× seperti tercatat |

**(a) kembalikan `table:` ke induk + `prune` — gugur dua kali.** Bukan "3–4 jam":
491,7 juta baris × ~9 ms/baris/situs ≈ puluhan hari. Dan ia **regresi kebenaran** —
komentar `pendaftaran.yml:230-235` mencatat bahwa dengan `prune`, 132 baris ber-awalan
yang bukan bulan `created_at`-nya anaknya dibuang diam-diam dan 11 ber-awalan bukan 6
digit dialihkan ke DLQ. Tabel bantu menemukan ke-143 baris itu sebagaimana mestinya.

**(b) segarkan tabel bantu rutin** memelihara utang, bukan melunasi.

Ditempuh **(c): perbaiki di engine.**

Satu jebakan pengukuran yang patut diingat: anti-join `l.no_transaksi = p.no_transaksi`
mula-mula melaporkan 140 baris "hilang". Semuanya ber-`no_transaksi` **NULL** — baris
tujuan yang bukan tulisan DMigrasi — dan NULL tak pernah cocok di join (§13). Drift
sesungguhnya **nol**. Tiap hitungan drift harus memisahkan `coalesce(no_transaksi,'')
<> ''` lebih dulu.

## Yang sudah permanen

Enam commit, `4306b7dc` → `dd1be170`.

| | |
|---|---|
| kontrak | `lookup.materialize: <bayangan>` di pembaca; `publishes_shadow: {table, columns}` di penulis |
| identitas baris bayangan | diturunkan dari `target_key` penerbitnya — **tidak** dideklarasikan sendiri |
| compiler, sisi baca | `BentukLookup` mengalihkan `Ref` ke bayangan; `l.Table` tetap menyebut induk sungguhan |
| compiler, sisi tulis | `bayanganDari` menyisipkan CTE companion ber-`RETURNING` ke pernyataan tulis yang SAMA |
| compiler, sisi hapus | `cabutTurunan` mencabut entri peta DAN baris bayangan; dipakai `hapus()` cabang hard **dan** `yatim()` |
| gerbang | validator satu-mapping + gerbang registri lintas-pipeline (`periksaBayangan`) di `apply` **dan** `nyalakanSupervisor` |
| bukti | 30+ uji Go, `fixture/materialize-proof.sh` (7 bagian) atas PostgreSQL sungguhan |

**Kenapa bentuk ini, bukan "segarkan berkala":** bayangan diisi di dalam transaksi yang
sama dengan upsert induknya, jadi ia **tak pernah basi secara struktural**. Preseden
mekanismenya sudah ada di paket ini — `_dm_owned_keys` diisi persis begitu.

**`l.Table` sengaja tetap menyebut induk sungguhan.** Ia yang dipakai `BusurLookup`
menyusun urutan tulis dan yang faktanya diperiksa validator; yang berpindah ke bayangan
hanya `Ref` saat perenderan. Melebur kedua peran ke satu nama akan mengulang §44/§54.

**Engine TIDAK membuat tabel bayangan.** DDL cuma boleh menyentuh schema `stg_`,
sementara bayangan harus duduk di schema target. Ia dibuat sekali dengan tangan —
LOGGED, dengan indeks unik atas `target_key` penerbitnya (arbiter `ON CONFLICT`) dan
indeks biasa atas kolom kunci lookup. Validator yang memeriksa bentuknya.

## Tiga cacat yang ditemukan SESUDAH Tahap A+B dikirim

Ketiganya lolos 21 uji unit yang sudah hijau, dan ketiganya ketahuan saat **menyusun
fixture-nya** — sebelum satu baris skrip pembuktian dijalankan. Ditutup di `6752d33e`.

**1. Validator menolak justru kasus yang melahirkan fitur ini.** `publishes_shadow`
menuntut tiap kolom bayangan ada di `fields:`. Tapi
`dhuta.tr_fds_pendaftaran.id_pendaftaran` ber-`DEFAULT nextval(...)` — tak ada di
`fields:` mana pun — dan itu persis kolom yang dicari kesembilan lookup fidusia. Seluruh
sebab fitur ini ada adalah membaca kembali nilai yang **hanya target yang tahu**, dan
`RETURNING` mengembalikannya walau kami tak menuliskannya. Kini diadu dengan **katalog
tabel target**, bukan `fields:`.

Ia lolos 21 uji karena fixture ujinya memakai kolom yang kebetulan ada di `fields:`.

**2. `dijaminUnik` menanyai tabel yang tak dibaca.** Ia menanyai indeks `l.Table` padahal
`Ref` sudah menunjuk bayangan, dan ia mematikan probe cocok-ganda. Arbiter bayangan
`target_key` **selalu** lebih lebar daripada kolom `on` pada induk berpartisi (kunci
partisi wajib ikut) — jadi ini bukan kasus langka melainkan kasus baku, dan akibatnya
`more than one row returned by a subquery` di tengah batch.

**3. `on_delete: hard` meninggalkan baris bayangan.** Lookup lalu menjawab "induknya
ada" untuk induk yang sudah tidak ada — dan pada `skip_row` itu membuang baris anak tanpa
galat maupun DLQ, persis keadaan yang bayangan diciptakan untuk mencegahnya.

Ada **tempat ketiga** dengan cacat yang sama yang hampir terlewat: `yatim()`, jalur
rebuild greenfield. `petaHapusDari` jadi `cabutTurunan` yang dipakai kedua pemanggil.

**`soft` dan `ignore` sengaja TIDAK diseragamkan** — barisnya masih ada di target, jadi
rujukan yang menemukannya menjawab benar. Yang ditutup di sisi lain adalah penolakan
baru: penanda soft-delete tak boleh diterbitkan ke bayangan, sebab cabang `soft` adalah
`UPDATE` yang tak pernah melewati CTE penerbitan, jadi nilainya di bayangan membeku.

## Bukti, dan batasnya

`./fixture/materialize-proof.sh` — hijau, idempoten, mulai dari NOL, membuat tabel sumber
& target sendiri lalu membuangnya. Fixture-nya meniru bentuk **produksi**: induk
berpartisi, `id_induk` ber-DEFAULT, tiga pembaca atas cermin yang sama (lewat bayangan,
lewat salinan beku, dan lookup biasa sebagai kontrol).

Asersi yang membawa berat skrip ini — satu putaran, satu cermin, dua pembaca yang
berangkat dari titik identik:

```
anak lewat BAYANGAN: ketiganya ditemukan = 3
anak lewat BEKU:     ketiganya HILANG    = 0
hilang tanpa satu entri DLQ pun          = 0
```

Bagian 3 memisahkan `RETURNING` dari `WHERE` dengan angka yang tak bisa dipalsukan:
induk 30, bayangan **29** — selisihnya baris asing yang ditahan gerbang adopt.

Tiga sabotase, masing-masing memerahkan bagiannya **dan hanya bagiannya**: cabut CTE
penerbitan → 9 asersi jalur tulis, validator tetap hijau; cabut pencabutan bayangan →
tepat 2 asersi hapus; `Ref` tak berpindah → bagian 2.

**Batas yang ditemukan sabotase ketiga, dan sudah ditulis di dalam skripnya:** ia TIDAK
memerahkan asersi inti bagian 5, sebab membaca induk sungguhan juga menemukan induk baru
— benar, cuma mahal. Jadi bagian 5 membuktikan "bayangan bekerja sebaik membaca induknya,
sementara salinan beku tidak". Yang membuktikan `Ref` benar-benar pindah adalah bagian 2.
Jangan mengutip bagian 5 untuk klaim yang lebih besar.

Yang **tidak** dibuktikan (dicetak skripnya sendiri): kecepatan (angka 960× milik
produksi, bukan fixture), gerbang registri lintas-pipeline (hanya lewat jalur daemon,
bukan CLI), jalur `yatim` ujung-ke-ujung, baris yang terlanjur dibuang sebelum induknya
datang, dan konkurensi.

### Keadaan yang perlu diketahui, bukan disebabkan sesi ini

`dmigrasid exprcheck` **tidak hijau**: 21 fungsi, 1.152 kasus, **46 tidak setara**, exit 1
— seluruhnya pada `coalesce` polimorfik atas angka. Dibuktikan **pra-ada**: binary
dibangun dari commit sebelum pekerjaan ini di worktree terpisah dan hasilnya identik baris
per baris. CLAUDE.md menyebut `exprcheck` sebagai prasyarat, jadi ini utang yang berdiri
sendiri. `hashcheck` bersih (52.721 baris, 0 tak setara); `keluarga-proof.sh` tetap hijau.

## Yang menggantung saat sesi ditutup

**Tiga pipeline fidusia dijeda, dan ketiganya harus dicabut bersamaan:**

| pipeline | dijeda |
|---|---|
| `fidusia-pendaftaran` | 2026-09-03 08:33 |
| `fidusia-identitas-pemberi` | 2026-09-04 (sesi ini) |
| `fidusia-identitas-penerima` | 2026-09-04 (sesi ini) |

Dua yang terakhir dijeda sesi ini karena keduanya berstatus `jalan` padahal memakai tabel
bantu beku yang sama dengan `on_missing: skip_row` — jeda `fidusia-pendaftaran` hanya
menutup sepertiga permukaannya.

**Rollout yang belum dikerjakan**, dan urutannya mengikat:

1. **Bangun ulang `dhuta._dm_lookup_pendaftaran`.** Yang ada sekarang **UNLOGGED** —
   restart PostgreSQL yang tak bersih mengosongkannya, dan sesudah itu tiap baris anak
   terbuang senyap. Yang dibutuhkan: LOGGED, `UNIQUE (no_transaksi, created_at)` sebagai
   arbiter, dan indeks biasa `(no_transaksi)` untuk predikat lookup. Yang ada hari ini
   cuma btree non-unik di `no_transaksi` — arbiternya belum ada.
   Kesetaraannya dengan induk dibuktikan `COUNT(*)` dalam satu snapshot `REPEATABLE READ`,
   bukan dari `reltuples` (§43).
2. **Tulis ulang tiga mapping** (`pendaftaran.yml`, `identitas-pemberi.yml`,
   `identitas-penerima.yml`): `table:` kembali ke `tr_fds_pendaftaran`, tambah
   `materialize: _dm_lookup_pendaftaran`, dan `publishes_shadow: {table:
   _dm_lookup_pendaftaran, columns: [id_pendaftaran]}` di sasaran induk.
3. **Apply SEKALI untuk ketiganya.** `bentukTabel()` mem-hash seluruh `e.Map` termasuk
   `Fields`, jadi perubahan APA PUN di situs-situs itu membuang 6.640 rencana `done` dan
   mengulang 491,7 juta baris (±3–4 jam lewat bayangan). Toll itu dibayar **satu kali
   untuk semua perubahan**, bukan per suntingan.
4. **Cabut jeda ketiganya**, lalu buktikan: satu baris uji ber-`no_transaksi` yang sengaja
   belum ada di bayangan harus **tercatat**, bukan hilang. Dan bandingkan `_dm_dlq` kelas
   `fk` **dan** `constraint` per tabel sebelum vs sesudah — kolom target `NOT NULL` bisa
   mencatat kegagalan lookup sebagai `constraint` dengan sebab yang menyesatkan (§25).

**Yang perlu diputuskan sebelum langkah 2:** `owned_rows` sasaran induk fidusia adalah
`all` (`pendaftaran.yml:424`), jadi tak ada gerbang kepemilikan yang menyaring
`RETURNING` — seluruh baris yang diproses masuk bayangan. Itu yang dikehendaki di sana,
tapi periksa sekali lagi sebelum menjalankan, sebab perilakunya berbeda dari fixture
(yang memakai `tracked` dan karena itu menahan baris asing).

**Sisi tajam yang belum diputuskan:** `ON CONFLICT … DO NOTHING` lahir saat sasaran tak
punya kolom non-kunci (`compile/compile.go:1063`); baris yang bertabrakan tak di-RETURNING,
jadi induk yang SUDAH ADA tak pernah masuk bayangan — selamanya, tanpa gejala (bentuk §56).
Fidusia tak menabraknya (sasaran induknya punya banyak kolom nilai), tapi "kebetulan tak
menabrak" bukan jawaban. Pilihannya: tolak kombinasinya di validator, atau buktikan
perilakunya di skrip.

## Catatan lingkungan

Repo ini sedang dipakai **sesi lain** (plugin `DataTracert`, berkas tak ter-commit di
`docs/`, `app/Plugins/`, `daemons/`). Seluruh commit sesi ini memakai pathspec eksplisit
`daemons/dmigrasi`, dan tiap `git checkout` pemulihan sabotase menyebut berkasnya satu per
satu — jangan pernah `git checkout -- .` di repo ini.
