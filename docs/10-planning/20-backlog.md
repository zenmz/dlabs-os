# Backlog & Catatan Arah Jangka Panjang

Daftar kebutuhan platform dan ide fitur masa depan yang belum dieksekusi menjadi rencana kerja bertahap:

- [x] **Platform MCP Manager:** Antarmuka pengelolaan MCP (Model Context Protocol) terpadu di core untuk mengekspos tools dan resources lokal kepada agen AI desktop (Claude Code, Antigravity, Cursor) dilengkapi generator konfigurasi 1-klik dan tool `desktop.list_installed_packages`.
- [x] **Modul Task Dashboard & Kalender Agenda:** Integrasi sistem pelacak tugas dan event kalender personal langsung ke dalam antarmuka desktop workspace (mengikuti konvensi modular `@dlabsos/ui`) dilengkapi List View, Kanban Board, Calendar, dan MCP Tools AI.
- [x] **P2P sebagai Mesh Fabric Generik:** Mengembangkan lapisan P2P menjadi substrate kolaborasi multi-agen dan tim (identitas manusia vs agen, audit trail provenance dan handover tugas antar-node via mailbox generik) sesuai dokumen [`30-p2p-mesh-fabric.md`](30-p2p-mesh-fabric.md).
- [x] **UX Manajemen CA & Multi-Komunitas:** Form pengelolaan trusted CA pubkey dan antarmuka keanggotaan room/komunitas terisolasi yang ramah pengguna (`P2pCaDialog.svelte`, `caStore.js`, MCP tool `p2p.ca_status`, dan integrasi menu desktop).
- [x] **Kompaksi & Sinkronisasi Incremental `RelayOutboxStore`:** Optimasi pengarsipan pesan titipan store-and-forward bila volume pesan antar-peer bertambah signifikan (`P2pService::mailboxDiagnostics` & `mailboxCompact`, artisan command `p2p:mailbox-compact`, MCP tool `p2p.mailbox_diagnostics`, dan tab Antrean & Mailbox di `P2pCaDialog.svelte`).
