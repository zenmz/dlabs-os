# Arsitektur Implementasi — Kalau Desain Ini Dikodekan, Bentuknya Apa

> Bagian dari klaster [`README.md`](README.md). Dokumen 00–55 menjawab **apa
> protokolnya**; dokumen ini menjawab **di mana kodenya hidup, proses apa yang
> berjalan, dan lewat pipa mana byte-nya menyeberang**. Ditulis 2026-08-21,
> sebelum satu baris kode DWallet pun ada — supaya keputusan-keputusan ini
> diambil dengan sadar, bukan mengendap jadi kebetulan implementasi.

Prinsip yang dipakai sepanjang dokumen: **jangan mengarang pola baru untuk
masalah yang sudah punya pola terbukti di repo ini.** Hampir semua kebutuhan
DWallet — chain signed append-only, root multisig, vault key, replikasi P2P,
idempotensi penerbitan — sudah pernah dijawab untuk DMarket/licensing dan
DChat. Yang benar-benar baru cuma domainnya (logam, reserve, cap/bond).

---

## 1. Peta paket

```text
app/Wallet/                       CORE — sisi VERIFIKASI, dipakai SEMUA node
  Canonical.php, DomainSeparation.php   encoding kanonik + domain separation
  Cert/                            PoolGenesis, IssuerQuorumCert, MonitorCert,
                                   FinalityMonitorQuorumCert, WalletBindingCert
  Ledger/                          PoolBlock, LedgerTransaction, state machine,
                                   validasi #1–#19, materialized state + Merkle
  Reserve/                         lot/allocation/checkpoint, invariant #2
  Store/                           ingest pipeline, fork-choice, SQLite store
  Runtime/                         keputusan yang dipakai UI (saldo, freshness)

packages/dwallet-issuer-kit/      BUKAN core — sisi PENERBIT (ADA sejak 2026-08-22)
  src/KeyVault/                    key ter-wrap machine-id + passphrase
  src/Issuance/                    account_open, binding, mint authorization
  src/Sequencer/                   append serial, journal idempotensi
  src/Settlement/                  settlement operator, SettlementCommit
  src/RootCa/                      genesis signing, renewal signer
  src/Console/Commands/            CLI ceremony & operasi

plugins/DWallet/              plugin holder (backend)
plugins/DWallet/frontend/     plugin holder (frontend)
plugins/DWallet{Issuer,Governance,Custody,Ops}/   console per-role, menyusul
```

**Terwujud di F2 (2026-08-22).** Package-nya sudah ada dan terpasang lewat path
repository di `composer.json` root, berisi `Issuance/` (penerbitan binding +
`account_open` atomic, rotasi key, freeze, kebijakan second factor), `Store/`
(jurnal idempotensi + chain lokal issuer), dan `Console/Commands/`
(`dwallet:register`). Yang belum ada dari peta di atas: `KeyVault/` sisi issuer
(masih memakai `--issuer-seed`, vault-nya menyusul), `Settlement/`, dan
`RootCa/`.

**Kenapa dipecah core vs package**, bukan semuanya di satu plugin: persis alasan
yang sudah terbukti di licensing (`docs/00-reference/60-licensing.md`) — sisi
verifikasi harus hidup di `app/` supaya **setiap** node bisa memverifikasi
sendiri tanpa memasang perkakas penerbit, sementara sisi penerbit tidak boleh
ikut hilang saat `plugin:uninstall` dan harus bisa dipanggil dari CLI saat
ceremony. Inti `app/` tetap **0-dependency ke plugin** (aturan repo); yang
dibutuhkan dari plugin diambil lewat interface di `app/Contracts/`, seperti
`App\Contracts\InstalledSurfaces` di licensing.

**Kenapa plugin per-role**, bukan satu plugin raksasa dengan mode: DMarket sudah
menempuh jalan itu (`DMarket`, `DMarketOps`, `DMarketGovernance`,
`DMarketReleasePublishing`, …) dan hasilnya bagus — tiap console punya route,
permission surface, dan siklus rilis sendiri, dan holder tidak perlu memasang
perkakas issuer di desktopnya. Ini sekaligus menjawab pertanyaan yang sengaja
digantung di [`65-ui-mockups/README.md`](65-ui-mockups/README.md) §Konteks
platform: **console operator adalah plugin terpisah**, bukan mode tersembunyi di
plugin holder. Urutan pembuatannya mengikuti fase di
[`70-next-steps.md`](70-next-steps.md), bukan dibuat semua di depan.

---

## 2. Key vault, ceremony, dan hubungannya dengan DMarket

DWallet punya **dua** lapisan key privileged (Root CA DLabs, governance root
pool) plus key operasional (issuer, monitor, allocation, settlement) dan key
holder (master/spend/recovery). Semuanya butuh: penyimpanan ter-wrap, ceremony
M-of-N, dan pemisahan peran.

- **Kode dipakai ulang**: `App\Licensing\Cert\RootPolicy` (M-of-N +
  `verifyThresholdSignatures()`), `App\Licensing\SignedStruct`,
  `App\Licensing\Canonical`, `App\Licensing\DomainSeparation`, dan
  `DLabs\DMarketLicensingKit\KeyVault\*` (wrap machine-id + passphrase, sudah
  lintas-OS) adalah engine yang sama persis kebutuhannya. Menulis ulang dari nol
  berarti mengulang bug yang sudah diperbaiki di sana.
- **Kunci TIDAK dipakai ulang.** Keputusan 2026-07-25 tetap berlaku tanpa
  perubahan: root of trust DWallet dan DMarket adalah **dua ceremony terpisah,
  tanpa berbagi materi kunci sama sekali** — `network_id`/domain separation
  sendiri, vault path sendiri (`dwallet-root/`, `dwallet-issuer/{pool_id}`,
  dst), cadence rotasi sendiri (lihat
  [`60-open-questions.md`](60-open-questions.md#a-keputusan-yang-sudah-dikunci)
  baris "Root of trust DWallet vs DMarket"). Alasannya beda kelas risiko:
  kompromi root DWallet dapat mengesahkan pool custody palsu masuk settlement
  network.
- Konsekuensi praktis yang harus ditulis di kode sejak awal: **domain separator
  DWallet berbeda di setiap objek signed** (`dlabsos-dwallet-account-v1`,
  `…-block-v1`, `…-settlement-v1`, …), dan tidak boleh ada satu pun struct yang
  memakai separator DMarket.

---

## 3. Transport — pemetaan ke kernel P2P yang benar-benar ada

Ini bagian yang paling absen dari dokumen protokol dan paling menentukan apakah
desainnya bisa jalan di atas kernel yang sudah kita punya.

| Objek DWallet | Pipa kernel | Kenapa |
|---|---|---|
| `TransactionIntent` (holder → issuer) | `ctx.p2p.mailbox` | point-to-point, terenkripsi, idempoten `(app,id)`, fallback relay saat issuer offline — sudah ditetapkan di [`35-transaction-protocol.md`](35-transaction-protocol.md#transfer-flow) |
| `PoolBlock`, `PoolCheckpoint` | `feed()` | append-only, content-addressed, **fork terdeteksi & KEDUA cabang disimpan** |
| `TrustDirectory` (member/binding/status/succession) | `feed()` | histori tak boleh dihapus (invariant #8) = persis semantik feed |
| `SettlementStore` (proposal/lock/approval/commit/abort) | `feed()`, topic per `custody_network_id` | replikasi terbatas operator, canonicality dari signature bukan LWW |
| dokumen bukti fisik (foto/assay) | blob `dlabsos/p2p/blob/0`, on-demand | besar, tidak direplikasi otomatis — sudah ditetapkan di [`25-physical-verification.md`](25-physical-verification.md#objek-reserve) |

**Yang berubah setelah F3 benar-benar dijalankan (2026-08-22)** — tiga hal di
tabel di atas ternyata tidak seperti yang tertulis, dan ketiganya baru terlihat
di kabel:

- **`feed_id` bukan nama literal melainkan `sha256` dari nama itu.** Kernel
  menolak topic yang bukan 32-byte hex. Nama di tabel tetap benar sebagai
  NAMA (dan disimpan di `WalletTopic::label()` supaya log bisa dibaca), tapi
  yang dikirim ke daemon adalah hash-nya.
- **Block DWallet praktis tidak pernah lewat siaran gossip langsung.**
  `FeedEvent.payload` bertipe `Vec<u8>` dan disiarkan sebagai array angka, jadi
  anggaran frame 3584 byte tinggal ~770 byte payload — lebih kecil dari satu
  `LedgerTransaction`. Yang terjadi: kernel mengirim colekan sentinel + mendorong
  lewat ALPN feed-sync. Itu jalur yang memang disediakan, bukan kegagalan — tapi
  ia mengubah asumsi latensi (antaran bergantung pada peer yang bisa didial,
  bukan pada siaran yang merambat), dan karena itu `catch-up` bukan pelengkap
  melainkan jalur utama.
- **Kerahasiaan directory harus mencakup daftar penerima kunci epoch**, bukan
  cuma isi event. Lihat `60-open-questions.md` §A.

Pipa `feed()` (`docs/00-reference/50-workspace/70-p2p/50-feed.md`) memang
dibangun dengan DWallet sebagai konsumen yang dibayangkan: kernel menyimpan,
men-dedupe by-hash, mengarantina event yang `refs`-nya belum lengkap, dan
**menolak memilih cabang canonical** — fork-choice diserahkan ke plugin. Itu
persis pembagian kerja yang dituntut
[`30-asset-chain-schema.md`](30-asset-chain-schema.md#keputusan-storage)
("`head` di DocStore hanya hint; LWW/CRDT tidak memilih chain sah").

**Lima konsekuensi kernel yang wajib dihitung sejak desain, bukan ditemukan saat
implementasi** — semuanya sudah pernah menggigit di DChat:

1. **`FeedEvent` signed tapi TIDAK terenkripsi.** Kernel sengaja begitu (shared
   state multi-reader). Karena itu `TrustDirectory` — yang isinya nama, foto,
   contact, relasi introducer — **wajib dienkripsi di lapisan plugin** ke
   anggota pool, bukan mengandalkan pembatasan topic. Syarat ini sudah ada untuk
   `SettlementStore` ([`47-pool-exchange-store.md`](47-pool-exchange-store.md#scope-replikasi));
   di sini ia diperluas ke directory, konsisten dengan invariant #8 ("data
   directory tidak perlu dipublikasikan di luar pool").
2. **Gerbang trust kernel: pengirim wajib kontak yang dikenal.** Feed menolak
   event dari peer yang bukan kontak. Artinya penerbitan `MembershipCert`
   **harus disertai langkah nyata**: endpoint member baru masuk daftar kontak
   issuer dan sesama member (dan sebaliknya). Ini langkah operasional yang tidak
   pernah disebut di alur join — tanpa itu, member baru tidak akan pernah
   menerima satu pun event directory, dan gejalanya "diam total", bukan error.
3. **`seq` feed ≠ `PoolBlock.sequence`.** Yang satu urutan kernel per
   `feed_id`, yang satu urutan domain per `(issuer, ledger_epoch)`. Keduanya
   boleh berjalan seiring, tapi **fork-choice tetap menghitung dari field signed
   domain**, bukan dari `seq` kernel. `feed_fork` kernel adalah *sinyal untuk
   menyelidiki*, dan sekaligus **bukti equivocation yang tersimpan** — yang
   dibutuhkan `fork_evidence` untuk slash. Pemetaan `feed_id`:
   `dwallet:pool:{pool_id}:ledger`, `dwallet:pool:{pool_id}:directory`,
   `dwallet:settlement:{custody_network_id}`.
4. **Event valid tidak pernah di-evict; over-cap → backpressure `feed_full`.**
   Bagus untuk ledger (memang tak boleh hilang), tapi berarti pertumbuhan disk
   itu nyata dan harus punya kebijakan archive/compaction sejak awal — bukan
   ditemukan saat disk penuh.
5. **Ukuran.** Kernel tidak menegakkan batas ukuran value, tapi batas frame
   gossip pernah memutus koneksi ke tetangga secara permanen ketika satu tulisan
   kelewat besar (`plugins/DChat/docs/20260815-06`). Karena itu `PoolBlock` punya
   **batas jumlah transaksi per block** yang dinyatakan policy, dan blok besar
   dipecah — jangan mengandalkan "kernel tidak membatasi".

---

## 4. Penyimpanan, determinisme, dan angka

- **Materialized state di SQLite plugin**, dibangun ulang dari feed + settlement
  commit kapan saja (`30-…` §Materialized state). Snapshot bukan sumber
  kebenaran; test kelulusan fase adalah **rebuild menghasilkan root yang sama**.
- **`account_state_root`/`liability_root`/`transactions_root`/`settlement_root`
  adalah Merkle tree sungguhan**, bukan hash agregat — kalau tidak,
  `ReserveInclusionProof`/`TransactionInclusionProof` yang sudah dijanjikan ke
  holder mustahil dibuat. Ini keputusan struktur data, bukan detail.
- **`fine_mg` integer, tanpa float, di semua lapisan** — termasuk kolom SQLite
  (INTEGER, 63-bit; kapasitasnya jauh di atas kebutuhan: 1 ton emas = 10⁹ mg)
  dan JSON wire (string desimal atau integer, tidak pernah `float`). Perhitungan
  fee memakai integer + `rounding` eksplisit dari policy
  ([`40-network-and-issuer-fees.md`](40-network-and-issuer-fees.md#dlabsfeepolicy--publikasi-dan-wewenang)).
  PHP `int` 64-bit aman; yang berbahaya justru jalur JS di frontend — angka
  `fine_mg` **tidak boleh** melewati `Number` sebelum ditampilkan (pakai
  `BigInt`/string), karena presisi ganda hilang di atas 2⁵³.
- **Canonical encoding + domain separation** dipakai ulang dari
  `App\Licensing\Canonical`/`DomainSeparation` — satu rumusan, bukan dua.

---

## 5. Append serial issuer

`28-pool-boundary.md` §Concurrency sudah menuntut "durable transaction lock,
bukan sekadar mutex process". Bentuk konkretnya:

- transaksi DB immediate + `App\Services\LockService` untuk fencing (pola yang
  sudah dipakai di repo);
- **journal write-ahead idempotensi** per `intent_id` sebelum apa pun di-append —
  pola `license_approval_journal` yang sudah terbukti di licensing: menutup
  "request diproses dua kali karena jawaban pertama tidak sampai";
- `account_seq` dicek dan dinaikkan di dalam transaksi yang sama dengan append,
  supaya tidak ada celah antara validasi dan penulisan.

---

## 6. Proses yang hidup — dan keterbatasan lingkungan ini

Repo ini **single-user, macOS, tanpa cron** (DMarket sengaja tidak punya
auto-expire karena itu). Desain DWallet sudah cocok dengan keterbatasan itu di
satu titik penting: **lease/heartbeat berbasis sequence**
(`lease_expires_at_sequence`, `heartbeat_interval_sequence`), bukan wall-clock —
jadi tidak butuh timer yang selalu hidup untuk kebenarannya.

| Peran | Bentuk proses | Kapan diputuskan |
|---|---|---|
| Ingest feed → SQLite | jembatan `php artisan p2p:listen` → listener (`WalletFeedIngestListener`) + `dwallet:catch-up` sbg pemicu kedua ke pipeline yang SAMA | **selesai F3** |
| Holder wallet | plugin, on-demand | F2 |
| Issuer sequencer | service + CLI, dipanggil saat ada intent | F5 |
| Finality-monitor | butuh proses hidup (heartbeat + tanda tangan checkpoint) → kandidat daemon `daemons/dwallet-monitor/` via `daemon:sync` | F6 |
| Settlement operator | butuh proses hidup (leader lease lintas-network) → kandidat daemon | F8 |

Aturannya: **daemon hanya dibuat saat fase yang membutuhkannya**, bukan
disiapkan di depan. Daemon tanpa konsumen = artefak yang basi diam-diam.

---

## 7. Batas uji

- Satu instalasi DLabsOS = **satu node**. Peran issuer/monitor/holder dijalankan
  mesin berbeda milik komunitas.
- Uji multi-peer **wajib** lewat harness VPS Linux (`docker context p2ptest`,
  `docker-compose.yml` + `.deploy/docker/`). Di satu Mac, mDNS membuat semua
  daemon lokal saling kenal, sehingga topologi "tak saling kenal" — justru yang
  perlu diuji untuk gerbang trust dan catch-up — **mustahil direproduksi**.
- Bukti waktu apa pun yang diambil lewat alat browser tidak sah (tab melaporkan
  diri `hidden`); ukur di sisi daemon/PHP.

---

## 8. Yang sengaja belum diputuskan di sini

- Skema tabel SQLite konkret (menunggu F1 — bentuk state machine dulu).
- Apakah console issuer/governance jadi satu plugin atau beberapa (menunggu
  jumlah layar nyatanya jelas; keputusan "terpisah dari plugin holder" sudah
  diambil, granularitasnya belum).
- Format archive/compaction feed (menunggu angka pertumbuhan nyata dari F3).
