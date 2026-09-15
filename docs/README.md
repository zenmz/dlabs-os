# Dokumentasi — DLabsOS core

Isi `docs/` **hanya platform**: kernel desktop, sistem paket, kernel P2P, runner,
dan gerbang lisensi. Domain milik paket tinggal di repo paketnya
(`plugins/{Nama}/docs/`), bukan di sini.

```
docs/
├── ADR.md                  # keputusan platform yang masih berlaku + alternatif yang ditolak
├── 00-naming-convention.md # aturan penamaan file docs
├── index.yml               # lookup mesin-terbaca, satu baris per dokumen core
├── 00-reference/           # keadaan sekarang — cocok dengan kode di repo
├── 10-planning/            # yang belum (atau sedang) dikerjakan
└── 30-sessions/            # konteks operasional memulai sesi kerja
```

## Mulai dari mana

1. [`ADR.md`](ADR.md) — baca sebelum mengusulkan perubahan arsitektur.
2. [`00-reference/00-architecture.md`](00-reference/00-architecture.md) — komponen + alur request.

Lalu sesuai tugasnya: [`10-structure.md`](00-reference/10-structure.md) (struktur
folder), [`20-database.md`](00-reference/20-database.md) (skema tabel inti + lokasi migration),
[`30-runtime-paths.md`](00-reference/30-runtime-paths.md),
[`35-process-runner.md`](00-reference/35-process-runner.md) (`drunnerd` + blok
`daemon` di manifest), [`40-feature-map.md`](00-reference/40-feature-map.md).

- **Workspace / plugin / widget** → [`00-reference/50-workspace/`](00-reference/50-workspace/README.md),
  termasuk [`70-p2p/`](00-reference/50-workspace/70-p2p/README.md) untuk kernel `p2pd`.
- **Lisensi & rantai kepercayaan** → [`00-reference/60-licensing/`](00-reference/60-licensing/README.md).
  Ini subsistem core; pasarnya ada di `plugins/DMarket/docs/`.
- **Uji multi-instalasi** → [`00-reference/70-docker-test-harness.md`](00-reference/70-docker-test-harness.md).
- **Memasang di mesin lain** → [`00-reference/75-rilis-native.md`](00-reference/75-rilis-native.md).
- **Memperbarui node yang sudah terpasang** → [`00-reference/80-pembaruan.md`](00-reference/80-pembaruan.md).
- **Konteks operasional mesin ini** → [`30-sessions/10-session-context.md`](30-sessions/10-session-context.md).

## Pekerjaan terbuka

Register pekerjaan **tidak** ada di `docs/`: milik paket ada di
`plugins/{Nama}/docs/pending-work.yml`, milik core dan paket bawaan ada di
`.dlabs/handovers/pending-work.yml` (lokal mesin, tak berversi).

## Prinsip

- **Sumber kebenaran = kode.** Kalau docs ↔ kode konflik, kode menang dan docs diperbarui di commit yang sama.
- **Dokumen menulis keadaan, bukan riwayat.** Tanpa tabel fase, tanpa "dulu X sekarang Y", tanpa "dikoreksi tanggal sekian". Jebakan yang nyata ditulis sebagai batas yang berlaku sekarang.
- **Satu fakta, satu rumah.** Keputusan platform → [`ADR.md`](ADR.md); keputusan paket → README paketnya; detail paket → `plugins/{Nama}/docs/`.
- **Docs platform dilarang mengenumerasi plugin/widget konkret** — katalognya filesystem (`manifest.json`). Ditegakkan `tests/Feature/DocsBoundaryTest.php`.
- Rencana yang sudah dieksekusi tidak diceritakan lagi: isinya pindah ke `00-reference/`, bagian rencananya dihapus.
