# Dokumentasi — DLabsOS

Index dokumentasi proyek. **Mulai di sini.**

---

## Struktur folder `docs/`

```
docs/
├── README.md            # index ini
├── ADR.md               # SEMUA keputusan arsitektur yang masih berlaku, + alasannya
├── index.yml            # index mesin-terbaca (wajib diperbarui tiap file docs berubah)
├── 00-naming-convention.md  # aturan penamaan + skala dokumen (kapan pecah file/folder)
├── 00-reference/        # struktur/skema/arsitektur SAAT INI — cocok dengan kode di repo
├── 10-planning/         # rencana yang BELUM (atau sedang) dikerjakan
├── 20-research/         # catatan riset point-in-time — bahan pertimbangan, bukan keputusan
└── 30-sessions/         # konteks operasional untuk memulai sesi kerja
```

Registri temuan uji manual browser **tidak** tinggal di sini: ia milik paket yang diuji,
jadi tempatnya `plugins/{Nama}/docs/` dan ia ikut ke mana paketnya dipasang.

Aturan pemisahan: "begini struktur/kode sekarang" → `00-reference/`. "Begini rencana ke depan, belum jalan" → `10-planning/`. "Ini hasil googling buat pertimbangan" → `20-research/`. "Begini cara mulai sesi kerja" → `30-sessions/`. "Bug yang ketemu pas nyoba manual di browser" → `plugins/{Nama}/docs/` paket yang diuji (YAML). **"Kami memutuskan X, dan ini alasannya"** → [`ADR.md`](ADR.md), bukan tersebar di dokumen klaster. Detail penomoran: [`00-naming-convention.md`](00-naming-convention.md).

---

## Untuk AI agent / sesi baru

Baca dua ini dulu — cukup untuk paham proyek tanpa crawling kode:

1. [`ADR.md`](ADR.md) — seluruh keputusan arsitektur yang masih berlaku, beserta alternatif yang sudah ditolak. Baca ini **sebelum** mengusulkan perubahan arsitektur apa pun; sebagian besar usulan yang terlintas sudah pernah dipertimbangkan dan ditolak dengan alasan.
2. [`00-reference/00-architecture.md`](00-reference/00-architecture.md) — overview komponen + flow request.

Lalu sesuai tugasnya:

- [`00-reference/10-structure.md`](00-reference/10-structure.md) — struktur folder + konvensi naming.
- [`00-reference/40-feature-map.md`](00-reference/40-feature-map.md) — fitur → route → controller → service → model → view.
- [`00-reference/20-database.md`](00-reference/20-database.md) — skema DB + 4 lokasi migration.
- [`00-reference/30-runtime-paths.md`](00-reference/30-runtime-paths.md) — lokasi file runtime di host.
- [`00-reference/35-process-runner.md`](00-reference/35-process-runner.md) — `drunnerd`, kontrak blok `daemon` di manifest.

**Workspace / plugin / widget** → [`00-reference/50-workspace/`](00-reference/50-workspace/README.md): desktop kernel, sistem plugin, sistem widget, design system `@dlabsos/ui`, skin, MCP tools, lock & onboarding, reaktivitas Svelte legacy-mode, dan folder [`70-p2p/`](00-reference/50-workspace/70-p2p/README.md) untuk kernel P2P (`p2pd`).

**Lisensi, katalog, order, marketplace** → [`00-reference/60-licensing.md`](00-reference/60-licensing.md). Ini subsistem **core**, bukan plugin.

**Uji multi-instalasi** (P2P, DMarket lintas-node, DWallet) → [`00-reference/70-docker-test-harness.md`](00-reference/70-docker-test-harness.md).

Lookup cepat tanpa membuka semua file: [`index.yml`](index.yml) — satu baris ringkasan per dokumen.

---

## Untuk manusia

- [`../.claude/handovers/pending-work.yml`](../.claude/handovers/pending-work.yml) — daftar pekerjaan yang masih terbuka. Handover per sesi hanya dibuat kalau kerja perlu diteruskan sesi lain; konvensinya di [`../.claude/handovers/README.md`](../.claude/handovers/README.md).
- [`30-sessions/10-session-context.md`](30-sessions/10-session-context.md) — konteks operasional (.env, port, sudoers).

## Yang sedang dirancang atau dikerjakan

Dokumen di `10-planning/` menjawab **"apa yang belum dikerjakan"**. Yang sudah jadi hidup di `00-reference/` dan di kode; keputusannya di [`ADR.md`](ADR.md).

- [`10-planning/20-backlog.md`](10-planning/20-backlog.md) — item mentah yang belum jadi rencana detail.
- [`10-planning/30-p2p-mesh-fabric.md`](10-planning/30-p2p-mesh-fabric.md) · [`45-p2p-global-directory-sync.md`](10-planning/45-p2p-global-directory-sync.md) — sisa pekerjaan P2P. Keadaan hidupnya di [`00-reference/50-workspace/70-p2p/`](00-reference/50-workspace/70-p2p/README.md).
- [`10-planning/60-drunner.md`](10-planning/60-drunner.md) — DRunner: yang belum ada.
- [`10-planning/00-platform.md`](../plugins/DProject/docs/00-platform.md) — platform manajemen multi-project (plugin DProject).
- [`10-planning/50-dmarket/`](10-planning/50-dmarket/README.md) — **DMarket**: ekosistem jual-beli P2P dengan kernel commerce bersama + dua vertikal, `50-license/` (lisensi offline-first) dan `52-marketplace/` (barang fisik antar peer). Mulai dari [`02-ecosystem-concept.md`](10-planning/50-dmarket/02-ecosystem-concept.md).
- [`10-planning/70-dwallet/`](10-planning/70-dwallet/README.md) — **DWallet**: ledger kepemilikan logam fisik dalam TrustNet identity-known. Layar-layarnya masih desain: [`65-ui-mockups/`](10-planning/70-dwallet/65-ui-mockups/README.md).
- [`10-planning/80-dlotte/`](10-planning/80-dlotte/README.md) — **DLotte**: arisan digital di atas DWallet. Desain, belum ada kode.
- [`plugins/DMigrasi/docs/`](../plugins/DMigrasi/docs/README.md) — **DMigrasi**: backfill + CDC antar database dengan mapping YAML, pola ELT dua langkah (extract-load ke staging → transform), daemon Go `dmigrasid`. Dokumennya tinggal **di dalam paketnya**, bukan di sini: ia mekanisme satu alat yang ikut ke mana alatnya dipasang. Kodenya di [`plugins/DMigrasi/daemon/dmigrasi/`](../plugins/DMigrasi/daemon/dmigrasi/); **baca [`CLAUDE.md`-nya](../plugins/DMigrasi/daemon/dmigrasi/CLAUDE.md) sebelum menyentuhnya** — kelas cacat di sana didominasi kegagalan senyap, jadi cara mengujinya berbeda dari bagian repo lain.

  Folder itu memuat **mekanisme alatnya saja**. Fakta lingkungan satu domain ada di [`.dlabs/dmigrasi/`](../.dlabs/dmigrasi/README.md); peta satu project migrasi di `storage/dmigrasi/{project}/README.md`. Batas itu ditegakkan — lihat ADR-501.

---

## Prinsip dokumentasi

- **Sumber kebenaran = kode di repo.** Kalau docs ↔ kode konflik, kode menang dan docs di-update.
- **Dokumen menulis keadaan, bukan riwayat.** Tidak ada tabel fase, tidak ada "dulu X sekarang Y", tidak ada "dikoreksi tanggal sekian". Riwayat tempatnya di git log dan commit message. Kalau sebuah perubahan meninggalkan jebakan nyata, tulis jebakannya sebagai batas yang berlaku sekarang — bukan sebagai cerita perubahan.
- **Satu fakta, satu rumah.** Kalau sesuatu sudah dijelaskan lengkap di file lain, link ke sana. Keputusan → `ADR.md`. Invariant → `05-design-invariants.md` klaster terkait. Detail paket → README paket.
- **Kernel/platform docs dilarang mengenumerasi plugin/widget/tool konkret** — katalog = filesystem (`manifest.json`) + README paket. Ditegakkan `tests/Feature/DocsBoundaryTest.php`.
- **Rencana yang sudah dieksekusi tidak diceritakan lagi** — isinya pindah jadi update di `00-reference/`, dan bagian rencananya dihapus.
- Riset di `20-research/` adalah bahan pertimbangan, bukan keputusan. Wajib ada bagian Sumber. Kalau berujung keputusan, keputusannya dicatat di `ADR.md`.
- Jangan biarkan catatan mentah nangkring sebagai file sendiri di root `docs/` — masukkan ke [`10-planning/20-backlog.md`](10-planning/20-backlog.md) sampai matang jadi rencana sendiri.
