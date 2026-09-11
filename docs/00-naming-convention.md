# Konvensi Penamaan Dokumentasi

Aturan main untuk penamaan folder & file di `docs/`, supaya urutan baca jelas buat manusia dan gampang di-parse AI. Baca ini sebelum menambah/memindah file docs.

---

## Dua skema penomoran, dipakai untuk tujuan berbeda

### 1. Prefix ordinal (`00-`, `10-`, `20-`, …) — untuk dokumen evergreen yang urutan bacanya penting

Dipakai di nama **folder top-level** dan **file di dalam `00-reference/` & `10-planning/`**.

- Kelipatan 10 (bukan 1, 2, 3, …) supaya ada slot kosong buat sisipan baru di kemudian hari tanpa perlu re-numbering semua file setelahnya. Mis. mau sisip dokumen baru di antara `10-structure.md` dan `20-database.md`? Namai `15-....md`, bukan geser semua angka.
- Angka **hanya menyatakan urutan baca**, bukan prioritas atau tanggal.
- Isi file di bawah skema ini **di-update in-place** — bukan dibuat file baru tiap kali berubah. Ini beda sifatnya dari skema tanggal di bawah.
- File `README.md` di dalam folder (kalau ada) **tidak diberi angka** — dia berperan sebagai index folder tersebut, bukan bagian dari urutan baca isi.

### 2. Prefix tanggal (`YYYYMMDD-`) — untuk dokumen historis/point-in-time

Dipakai di **`20-research/`**.

- Format: `YYYYMMDD-topik-singkat.md` (mis. `20260819-ahu-engine-sinkronisasi-existing.md`). Tanpa dash di dalam tanggalnya supaya sort alfabetis = sort kronologis, dan tetap gampang dibaca manusia.
- File jenis ini **snapshot pada tanggal itu** — kalau nanti riset ulang dengan hasil beda, buat file tanggal baru, jangan timpa file lama (biar histori keputusan tetap kebaca).
- Kalau hasil riset di file bertanggal ini berujung ke keputusan arsitektur yang dipakai, keputusannya dicatat permanen di `00-reference/` (bukan di file bertanggal ini) — lihat prinsip di [`README.md`](README.md).

### Kenapa dua skema, bukan satu

Ordinal untuk "ini kondisi SEKARANG, akan terus di-update" (reference, planning). Tanggal untuk "ini catatan pada satu titik waktu, tidak akan diubah lagi" (research, session log). Kalau dipaksa satu skema, salah satu kebutuhan itu jadi janggal — dokumen reference yang di-update terus-terusan jadi aneh kalau namanya bertanggal (tanggalnya jadi bohong begitu diedit), dan riset historis jadi kehilangan makna "titik waktu" kalau dipaksa pakai angka urutan.

---

## Skala dokumen — kapan pecah file, kapan pecah folder

Penomoran di atas mengatur *urutan*, bukan *kapan satu topik jadi terlalu besar*. Pertumbuhan docs punya **tiga tingkat**; naik ke tingkat berikut **hanya saat tingkat sekarang benar-benar sesak** — jangan over-struktur di awal (folder untuk 2 file kecil = navigasi berlebih).

| Tingkat | Bentuk | Dipakai saat |
|---|---|---|
| **1. Satu file** (default) | `NN-topik.md` datar di folder kategori | Topik muat nyaman dalam satu file yang masih enak di-skim (± < 250 baris, satu tema utuh). |
| **2. Pecah FILE** (sibling ber-ordinal) | beberapa `NN-topik-x.md` datar di folder yang sama, pakai slot ordinal (sisip `15-`, `25-`, … tanpa geser angka lain) | Topik pecah jadi beberapa sub-bagian yang **masih saling terkait erat** & relatif ringan; tiap bagian belum layak jadi klaster sendiri. **Tanpa README baru.** Contoh (hipotetis): memisah `20-database.md` jadi `20-database.md` + `25-migrations.md` kalau skema membengkak. |
| **3. Pecah FOLDER** (promosi ke folder ber-ordinal + README) | `NN-topik/` berisi `README.md` index + file ordinal datar sendiri (`00-`, `10-`, …) | Topik jadi **klaster ≥ 3–4 dokumen yang tiap-tiapnya sub-topik mandiri** (bisa dibaca lepas, punya kontrak/gotcha/audiens sendiri, sering dilink terpisah). Slot ordinal folder induk tetap dipakai untuk nama folder. README folder **tidak** ber-angka (dia index, lihat aturan README di atas). |

**Aturan pemilih:** hitung *berapa dokumen calon* dan *seberapa mandiri* tiap bagian. "Satu section jadi kepanjangan tapi masih satu napas" → tingkat 2. "Beberapa subsistem berdiri sendiri, masing-masing butuh halaman penuh" → tingkat 3. Jangan lompat ke tingkat 3 hanya untuk 2 file.

Contoh nyata tingkat 3: `00-reference/50-workspace/` — `README.md` sebagai index plus satu file per subsistem mandiri (desktop kernel, plugin, widget, design system, skin, MCP tools, lock/onboarding), masing-masing dengan kontrak sendiri.

## Log handover sesi ada di `.claude/handovers/`, bukan `docs/`

Handover per sesi kerja (apa yang dikerjakan, keputusan, next step) **tidak** disimpan di `docs/30-sessions/` — itu bookkeeping proses kerja Claude Code, bukan dokumentasi produk, jadi tempatnya di `.claude/handovers/`. Skemanya varian dari prefix tanggal: **`YYYYMMDD-NN-topik-singkat.md`** (`NN` = urutan sesi di tanggal itu, mulai `01`). Sama seperti `20-research/`: file baru tiap sesi, tidak ditimpa. Konvensi lengkap ada di [`../.claude/handovers/README.md`](../.claude/handovers/README.md). `docs/30-sessions/` sekarang cuma isi dokumen operasional evergreen (mis. `10-session-context.md`), bukan log historis.

---

## Aturan tambahan

- **`README.md` di root `docs/`** tidak diberi angka — ini konvensi GitHub/editor yang me-render `README.md` secara khusus, jadi dibiarkan apa adanya.
- **`index.yml`** di root `docs/` — daftar semua file docs yang bisa dibaca mesin (dipakai untuk cek konsistensi & lookup cepat oleh tooling/AI). **Wajib diperbarui** setiap kali ada file docs ditambah, dipindah, atau dihapus.
- Setelah rename/pindah file apa pun di `docs/`, **selalu cek ulang link relatif** di file lain yang mengarah ke file itu (link tidak otomatis ikut berubah). Cara cepat cek broken link:
  ```bash
  cd docs && for f in $(find . -name "*.md"); do dir=$(dirname "$f"); grep -oE '\]\([^)]+\)' "$f" | sed -E 's/^\]\(//; s/\)$//' | grep -v '^http' | while read -r link; do clean="${link%%#*}"; [ -f "$dir/$clean" ] || echo "BROKEN in $f -> $link"; done; done
  ```
  (`${link%%#*}` membuang fragment `#anchor` sebelum cek file — tanpa ini tiap link ber-anchor jadi false-positive.)
- Nama file pakai `kebab-case`, bahasa Indonesia atau Inggris konsisten dengan isi filenya (dokumen ini & sebagian besar docs pakai bahasa Indonesia).
- **Kernel/platform docs DILARANG mengenumerasi plugin/widget/tool konkret.** Dokumen di `00-reference/50-workspace/` (kernel, plugin, widget, design-system, mcp) + `40-feature-map.md` = **kontrak platform** (cara sistem bekerja), **bukan katalog isi**. Karena inti `app/` 0-dependency ke plugin/widget (server MCP pun agregator murni yang men-discover tool dari paket saat runtime), daftar plugin/widget/tool **tidak** ditulis di docs — enumerasi manual = sumber drift, cepat basi (contoh nyata: plugin `dummy` fiktif sempat bertahan di tabel sementara `dchitchat`/`dkit` hilang). **Sumber kebenaran katalog = filesystem**: `plugins/*/manifest.json` (plugin, dikonsumsi `GET /api/plugins`), `widgets/{Nama}/frontend/*/manifest.json` (widget), `app/{Plugins,Widgets}/*/Mcp/Tools/` (tool). Detail tiap paket tinggal di **README paket** (`plugins/{Nama}/README.md`, `widgets/{Nama}/frontend/README.md`) yang ikut `plugin:pack`/`widget:pack`. Kernel docs cukup memberi **pointer** ke lokasi scan + README, bukan menyalin daftar. Gaya pointer: *"Daftar plugin terpasang = scan `plugins/*/manifest.json`; detail tiap paket di README-nya (`plugins/{Nama}/README.md`)."* Menambah plugin/widget baru → **buat README paketnya, JANGAN tambah baris ke docs kernel**. Aturan ini ditegakkan `tests/Feature/DocsBoundaryTest.php` (tiap paket wajib punya README + penanda tabel enumerasi lama tak boleh muncul lagi).
