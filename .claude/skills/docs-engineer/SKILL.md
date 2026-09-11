---
name: docs-engineer
description: Menambah, memindah, atau merapikan dokumentasi di folder docs/ DLabsOS sesuai konvensi penomoran & kategori yang berlaku (00-reference, 10-planning, 20-research, 30-sessions). Gunakan skill ini setiap kali user minta "update docs", "catat ini di dokumentasi", "bikin dokumen riset/rencana baru", menyebut docs/ secara langsung, atau setelah perubahan arsitektur/struktur signifikan yang perlu tercatat — bahkan kalau mereka tidak menyebut nama file/folder docs secara spesifik.
---

# Docs Engineer — DLabsOS

Dokumentasi project ini terstruktur ketat sejak 2026-07-14, bukan sekadar kumpulan file markdown bebas. **Baca [`../../../docs/00-naming-convention.md`](../../../docs/00-naming-convention.md) dulu** kalau ragu — dokumen ini merangkum poin praktisnya untuk kerja sehari-hari.

## 1. Tentukan folder yang benar dulu

| Pertanyaan | Kalau ya → folder |
|---|---|
| Ini menjelaskan struktur/kode/arsitektur **SEKARANG** (akan di-update in-place seiring kode berubah)? | `docs/00-reference/` |
| Ini rencana/roadmap yang **belum** (atau sedang) dikerjakan? | `docs/10-planning/` |
| Ini hasil riset internet (perbandingan library, referensi arsitektur) — bahan pertimbangan, snapshot satu titik waktu? | `docs/20-research/` |
| Ini status operasional/entry-point buat mulai sesi kerja? | `docs/30-sessions/` |

Kalau ragu antara reference vs planning: reference = "begini kode sekarang", planning = "begini rencananya nanti". Jangan campur — kalau sebuah plan sudah selesai dieksekusi, isinya dipindah jadi update di `reference/` dan file plan lama boleh diarsipkan/dihapus (lihat riwayat `dhuta-planning.md` yang di-fold ke `10-planning/20-backlog.md` sebagai contoh).

## 2. Dua skema penomoran, jangan salah pakai

- **Ordinal kelipatan 10** (`00-`, `10-`, `20-`, …) — untuk file di `00-reference/` dan `10-planning/`. Isinya di-update in-place, angka cuma menandai urutan baca. Sisipkan file baru dengan angka di antara (mis. `15-....md`), jangan geser semua angka yang sudah ada.
- **Prefix tanggal `YYYYMMDD-`** — untuk `20-research/` (dan kelak `30-sessions/` kalau mulai ada log per sesi). File jenis ini snapshot waktu tertentu — kalau ada riset ulang dengan hasil beda, buat file baru, **jangan timpa** file lama.
- `README.md` di dalam folder (kalau ada) **tidak diberi angka** — dia index folder, bukan bagian urutan baca.

**Kapan pecah file vs pecah folder** (skala dokumen, 3 tingkat — detail di [`00-naming-convention.md`](../../../docs/00-naming-convention.md#skala-dokumen--kapan-pecah-file-kapan-pecah-folder)): tingkat 1 = satu file (default, < ±250 baris). Tingkat 2 = **pecah jadi file sibling** ber-ordinal di folder yang sama (`15-`, `25-`, …) kalau topik jadi beberapa sub-bagian yang masih terkait erat & ringan — tanpa README. Tingkat 3 = **promosi jadi folder** ber-ordinal + `README.md` index (mis. `50-workspace/`) kalau sudah jadi klaster ≥3–4 sub-topik mandiri. Jangan lompat ke folder cuma untuk 2 file kecil.

## 3. Hindari redundansi — prinsip "satu fakta, satu rumah"

Sebelum menulis penjelasan panjang tentang sesuatu, cek dulu apakah itu sudah dijelaskan lengkap di file lain. Kalau sudah, **link ke situ**, jangan copy-paste ulang penjelasannya. Contoh yang pernah terjadi dan harus dihindari lagi:

- `session-context.md` dulu menduplikasi seluruh tabel port PHP-FPM & sudoers dari `runtime-paths.md` — sekarang tinggal link.
- `handover.md` dulu menduplikasi seluruh index `README.md` dengan format berbeda — sekarang tinggal link ke index, tidak mengulang daftar.
- Command `composer run dev` dulu tertulis di 3 file berbeda — sekarang cuma di root `README.md`, yang lain link ke situ.

Kalau kamu merasa perlu menulis ulang sesuatu yang "mirip" dengan isi file lain, itu sinyal untuk berhenti dan link saja, atau pindahkan kontennya ke satu tempat kanonis.

## 4. Checklist setelah mengubah struktur docs/

1. Update **`docs/index.yml`** — tambah/hapus/ubah entry sesuai file yang berubah (title, summary, tanggal). Ini index mesin-terbaca, gampang basi kalau lupa.
2. Kalau ada file yang di-rename/pindah, **cek broken link** dengan snippet ini (dari root `docs/`):
   ```bash
   cd docs && for f in $(find . -name "*.md"); do dir=$(dirname "$f"); grep -oE '\]\([^)]+\)' "$f" | sed -E 's/^\]\(//; s/\)$//' | grep -v '^http' | while read -r link; do clean="${link%%#*}"; [ -f "$dir/$clean" ] || echo "BROKEN in $f -> $link"; done; done
   ```
3. Cek juga apakah root **`README.md`** atau **`CLAUDE.md`** menyebut path docs yang berubah — keduanya sering punya link ke `docs/*` dan gampang kelewat.
4. Kalau menambah dokumen arsitektur baru yang penting untuk sesi mendatang, pertimbangkan tambah pointer-nya di handover sesi ini (`.claude/handovers/YYYYMMDD-NN-topik.md`, lihat [`../handovers/README.md`](../../handovers/README.md)) juga, supaya sesi baru tidak melewatkannya (lihat kasus dokumen arsitektur workspace — kini `00-reference/50-workspace/` — yang awalnya cuma ada di memory Claude, tidak tercatat di repo sampai diperbaiki).

## 5. Riset internet (`20-research/`) — wajib ada sumber

Setiap file di `20-research/` **wajib** punya bagian `## Sumber` berisi link yang benar-benar dipakai (dari hasil `WebSearch`, bukan dikarang). Kalau hasil riset itu berujung ke keputusan arsitektur yang dipakai, keputusannya dicatat di `00-reference/` — file di `20-research/` cukup di-link dari sana sebagai bahan pertimbangan, bukan sebaliknya.
