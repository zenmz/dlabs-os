# Planning: Fase 1 Lanjutan & Roadmap Pengembangan Core

Dokumen ini merinci rencana kerja lanjutan pasca-stabilisasi Fase 1 (bersih-bersih working tree, perbaikan proteksi CSRF/penjaga asal, dan hygiene sub-repo). Fokus dokumen ini adalah menyelesaikan sisa hutang teknis platform, menyelesaikan ketegangan arsitektur yang tertunda, dan memetakan langkah rilis native serta kapabilitas masa depan (MCP & P2P Fabric).

---

## 1. Konteks Terkini

Setelah Fase 1 selesai:
- Core berjalan pada **Kernel 1.5.0** dengan 1.074 tes lulus (100% green).
- Endpoint `/api/widget-layout` dan `/api/unsplash/track-download` sudah aman dari risiko HTTP 419 di origin non-trustworthy (IP LAN / `http://server.test:5758`).
- Baseline `:where(button)` inline `nowrap` dan prop `wrap` pada Design System `@dlabsos/ui` sudah terdokumentasi dan diintegrasikan ke katalog DKit.
- Seluruh 24 sub-repo di folder `plugins/` dan `widgets/` berstatus *clean working tree*.

---

## 2. Klaster Pekerjaan Lanjutan (Fase 1.5 & Fase 2)

```
┌─────────────────────────────────────────────────────────────┐
│ FASE 1.5: EFEK SAMPING & PENYELESAIAN KETEGANGAN ADR        │
│ 1. Migrasi rute GET berefek samping ke POST                 │
│ 2. Ketegangan ADR-902 (Presence KV vs Worker)               │
│ 3. Ketegangan ADR-904 (Status aktivasi licensing.core_gate) │
├─────────────────────────────────────────────────────────────┤
│ FASE 2: PORTABILITAS MULTI-OS & VERIFIKASI RILIS NATIVE     │
│ 1. Merge & review branch fix/windows-claude-code-integration│
│ 2. Uji coba artefak core:bundle --target=windows-amd64       │
│ 3. Evaluasi dependensi Python aichatd vs standalone binary   │
├─────────────────────────────────────────────────────────────┤
│ FASE 3: STRATEGIS NORTH-STAR                                │
│ 1. Platform MCP Manager (laravel/mcp)                       │
│ 2. P2P Mesh Fabric (Identity Human vs Agent + Automerge)    │
│ 3. Task / Planner Workspace Module                          │
└─────────────────────────────────────────────────────────────┘
```

### 2.1 Fase 1.5: Penegakan Prinsip REST & Resolusi ADR

#### A. Rute GET yang Mengubah Keadaan (Side Effects)
Prinsip arsitektur di dokumen kontrak plugin menetapkan bahwa **rute GET wajib bebas efek samping** karena browser tetap meloloskan navigasi/`<img>` lintas situs tanpa header `Origin` (ADR-125).
* **Di Core:** Endpoint `GET /api/licenses/status` saat ini menulis snapshot harian `GateReadiness::snapshotToday()` dan memperbarui jam *high-water mark*. Perlu dipisahkan: GET murni membaca status lisensi, pencatatan snapshot/tick dipindah ke trigger internal / POST terpisah.
* **Di Paket Terkait:** Koordinasi perubahan rute GET yang mengubah keadaan pada paket eksternal (mis. pencatatan status sesi terbaca, cek update git, dan pemanggilan AI berbayar).

#### B. Penegasan Ketegangan ADR-902 (Presence Transport)
* **Kondisi:** Repository masih menyimpan kode Cloudflare Worker presence, sementara jalur produksi riil dialihkan ke endpoint Redis KV self-hosted di `dietnyaman.co.id:8084` karena limit quota free-tier Worker.
* **Tindakan:** Memutuskan apakah Cloudflare Worker dihapus sepenuhnya dari repo atau diformalkan sebagai driver opsional/fallback, lalu memperbarui ADR-902 dari status "ketegangan" menjadi keputusan tetap.

#### C. Penegasan Ketegangan ADR-904 (`licensing.core_gate`) (Terverifikasi & Selesai)
* **Kondisi:** Simulasi masa coba 30 hari, penegakan gerbang restricted shell, dan mitigasi clock rollback telah diuji tuntas di `CoreGateEnforcementSimulationTest`. Perintah diagnostik `php artisan license:gate-check` siap digunakan untuk memantau kesiapan pengarmiran.
* **Status:** Terverifikasi aman; `licensing.core_gate` tetap default `false` untuk developer/personal workspace, dan siap disetel `true` via `.env` (`LICENSING_CORE_GATE=true`) untuk distribusi rilis bernomor.

---

### 2.2 Fase 2: Portabilitas Multi-OS & Rilis Native

#### A. Integrasi Branch Windows Claude Code
* **Kondisi:** Terdapat remote branch `origin/fix/windows-claude-code-integration` yang berisi perbaikan eksekusi helper terminal tanpa `cd` (kompatibilitas Windows `cmd.exe`) dan integrasi asisten lokal ke Claude Code di Windows.
* **Tindakan:** Review diff commit branch tersebut, jalankan `tests/Feature/CrossOsConventionTest.php`, dan lakukan merge ke `main`.

#### B. Pembuktian Artefak Bundle Windows
* **Kondisi:** Perintah `php artisan core:bundle --target=windows-amd64` sudah menghasilkan arsip lengkap (FrankenPHP, RoadRunner/Octane, Node.exe, shim .cmd, dan drunnerd). Namun belum terverifikasi di mesin Windows native.
* **Tindakan:** Eksekusi pengujian di VM/mesin Windows nyata:
  1. Validasi `install.ps1` dan inisialisasi `.env`.
  2. Pengujian `rr.exe` / FrankenPHP melayani permintaan sampai `/up`.
  3. Pendaftaran daemon ke Task Scheduler via `drunnerd`.

---

### 2.3 Fase 3: Rencana Strategis (Strategic Roadmaps)

1. **MCP Manager Terpadu:**
   * Memanfaatkan pustaka `laravel/mcp` yang sudah terpasang di Core.
   * Menyediakan interface manajemen MCP Server dan MCP Client agar Core dapat menjadi host perkakas bagi agent AI desktop (Claude Code, Antigravity, LLM lokal).
2. **P2P Mesh Fabric Generik:**
   * Mengacu pada roadmap [`30-p2p-mesh-fabric.md`](30-p2p-mesh-fabric.md).
   * Membangun lapisan identity (membedakan manusia vs agent AI sebagai peer mandiri) dan provenance audit trail di atas Automerge CRDT.
3. **Workspace Task & Calendar Dashboard:**
   * Mengintegrasikan kebutuhan pelacak tugas personal / tim kecil langsung ke dalam desktop workspace DLabsOS.

---

## 3. Checklist Eksekusi Sesi Berikutnya

- [x] Refactor `LicensingController::status`: jadikan GET murni read-only (snapshot harian via `POST /api/licenses/snapshot` dan server-side boot `DesktopController::index`).
- [x] Review branch `origin/fix/windows-claude-code-integration` (terkonfirmasi commit `d3b5bfe5` sudah terintegrasi penuh di `main`).
- [x] Formalkan keputusan ADR-902 (Presence KV) di `docs/ADR.md` (menjadi ADR-218; status `daemons/p2p/presence-worker/` diklarifikasi sebagai opsi alternatif).
- [x] Validasi dan simulasi ketahanan masa coba serta restricted shell `licensing.core_gate` (`CoreGateEnforcementSimulationTest` & `php artisan license:gate-check`).
- [ ] Validasi live rilis native `core:bundle --target=windows-amd64` di mesin Windows fisik/VM.
