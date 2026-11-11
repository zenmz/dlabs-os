# Planning: P2P sebagai Mesh Fabric (north-star)

Dokumen ini mengunci **posisi** lapisan P2P untuk jangka panjang, bukan langkah implementasi
detail. Bentuk kode yang berjalan sekarang (endpoint, ALPN, skema doc/mailbox/feed) ada di
[`../00-reference/50-workspace/70-p2p/README.md`](../00-reference/50-workspace/70-p2p/README.md);
di sini yang tersisa adalah arah yang belum ditempuh dan aturan yang mengikat setiap
penambahan kode kernel.

Konsumen yang dituju: DChat (sudah jadi profil di atas fabric), DCode (kolaborasi
task/handover), dan team-working AI (handover arsitek → BE → FE → QA).

---

## 1. Thesis: fabric milik kernel, semantik milik plugin

> **Plugin = domain logic. P2P = mesh property milik kernel.**

Plugin tidak "punya" jaringan; mereka *menumpang* mesh yang disediakan kernel. Chat, DCode,
team-working AI cuma aplikasi berbeda di atas fabric yang sama.

### Aturan batas kernel Rust (p2pd)

Konsekuensi langsung untuk `daemons/p2p/src/`: kode di sana **tidak boleh** tahu semantik
domain plugin (nama app, format payload, business rule). Butuh channel point-to-point baru?
Pakai `ctx.p2p.mailbox` (§8, payload opaque) — jangan tambah endpoint/ALPN baru yang
menginterpretasi isi pesan. Contoh yang harus ditiru: `mailbox.rs` sengaja **tidak pernah**
membaca arti `app`/`msg_type`, memperlakukannya sebagai label routing opaque.

Sebelum menambah kode Rust baru, cek kolom kernel-generic/domain-built-in di
[`10-transport-api.md`](../00-reference/50-workspace/70-p2p/10-transport-api.md) — kalau yang
dibutuhkan sudah tercakup primitif generik yang ada (`doc()`, `topic()`, `feed()`,
`mailbox()`), jangan bikin yang baru.

## 2. Tiga lapis yang tegas

```
┌─ Plugin (domain logic + UI) ──────────────────────────────┐
│  DChat: conversation    DCode: task/handover doc           │
│  team-working AI: workflow state-machine (arsitek→BE→…)    │
├─ Kernel MESH FABRIC (generik, milik kernel) ──────────────┤
│  identity/directory · rooms/topics · generic CRDT doc      │
│  events/presence · blobs · signaling · mailbox             │
├─ Daemon Rust p2pd (iroh + Automerge) ─────────────────────┤
│  transport dial-by-key · sync · persist atomik · NAT       │
└────────────────────────────────────────────────────────────┘
```

Chat berstatus **satu profil** di atas fabric, bukan *the* fabric. Tiap plugin/fitur boleh
punya ruang CRDT paralel sendiri (satu file `*.automerge` per topic) dengan skema sendiri —
mis. `task:{id}` dan `handover:{id}` untuk DCode — tanpa menumpang skema pesan chat.

## 3. Identity — manusia vs agent

Keputusan: **agent = warga tiap desktop, mewakili pemiliknya.** Setiap node single-user
menjalankan asisten AI-nya sendiri; agent muncul di mesh sebagai peer atas nama pemilik node
itu. Chat/handover antar-asisten = antar-node. **Tidak ada** "bot mandiri" yang jadi node
lepas (mis. QA-bot always-on terpisah) — satu node = satu manusia + satu agent-nya.

Metadata directory lokal untuk ini sudah ada (`kind` `"human"|"agent"` + `role` per kontak di
`ContactStore`). Diimplementasikan (Fase 6): agent bergabung ke mesh sebagai peer melalui
`P2pAgentService`, identitas profil agen lokal (`/api/p2p/agent-profile`), query agen peer
(`/api/p2p/peer-agents`), serta MCP tools `task.delegate_to_peer` dan `p2p.list_peer_agents`.

## 4. Trust & provenance

### 4.1 Rekonsiliasi dengan "single-user, localhost"

Visi kolaborasi ini **tidak melanggar** aturan repo kalau dibingkai benar: ini bukan
multi-tenant-dalam-satu-server, melainkan **banyak desktop single-user yang saling mesh** —
federasi node. Asumsi single-user *per-node* tetap utuh, jadi bukan RBAC terpusat. Sumbu yang
benar adalah **peer trust + room membership**: key mana yang kuterima, siapa yang kuizinkan
masuk room.

### 4.2 Trust model minimal (keputusan)

- **Per-peer trust + join room.** Cukup "key mana yang kuterima" + "siapa boleh masuk room".
  CRDT bebas merge di dalam room. Cocok untuk tim kecil tepercaya — kondisi awal DLabs.
- **Open question (belum diputuskan):** izin per-dokumen/per-peran — mis. marketing tak boleh
  ubah task engineering. CRDT default merge-apa-saja tak punya konsep izin tulis. Ini gap
  desain terbesar saat mesh melebar ke pihak yang tak sepenuhnya tepercaya. **Ditandai
  sebagai risiko**, diputuskan saat DCode/AI-team benar-benar mulai — tidak menghambat
  pembangunan fabric generik.

### 4.3 Provenance (Diimplementasikan di Fase 6)

Saat peer (manusia + agent) mendelegasikan tugas atau handover ke node lain, payload mailbox
menyertakan `handover_id` unik dan metadata provenance (`origin_endpoint_id`, `origin_agent_name`,
`origin_agent_role`, `instructions`, `delegated_at`). Penerima menyimpannya di `metadata.p2p_provenance`
pada `WorkspaceTask` lokal dan membalas `task_handover_ack` ke pengirim.

## 5. Implementasi Multi-Agent Workflow State Machine (Diimplementasikan)

Team-working AI estafet (Arsitek $\to$ Backend Dev $\to$ Frontend Dev $\to$ QA Tester) telah
diimplementasikan di atas fabric mailbox generik (`app: "dagent"`):
- `WorkflowStateMachine`: Penggerak status langkah deterministik di `app/Services/Workflow/`.
- Protokol wire P2P: `task_handover` membawa context alur kerja, `task_handover_ack` mengonfirmasi penerimaan, dan `task_step_completed` memicu estafet otomatis ke peran berikutnya via `P2pTaskHandoverService`.
- MCP Tools: `workflow.create`, `workflow.status`, `workflow.advance`, dan `workflow.list`.
- Antarmuka visual: `WorkflowStepper.svelte`, `WorkflowDialog.svelte`, dan integrasi badge pipeline di `TaskDialog.svelte`.

## 8. Lapisan ketiga: `ctx.p2p.mailbox` — mailbox generik point-to-point (2026-07-25, DIIMPLEMENTASIKAN)

`doc(topic)` menutup kebutuhan **shared state ter-CRDT** (task board, handover) — tapi bukan
semua kebutuhan antar-plugin berbentuk itu. Sebagian butuh mengirim satu payload domain
(order, transaction intent) ke SATU recipient tertentu, idempoten, terenkripsi, TIDAK PERNAH
masuk riwayat DChat, dan TIDAK cocok dipaksakan ke `doc()` (yang asumsinya shared-state
banyak-pembaca, bukan kurir satu-ke-satu).

**Keputusan: `ctx.p2p.mailbox` adalah STANDAR KERNEL resmi, lapisan ketiga fabric generik
sejajar `doc()`.** Plugin P2P apa pun yang butuh kirim payload opaque point-to-point WAJIB
memakai kontrak ini, bukan mendefinisikan ALPN/wire sendiri (konsisten prinsip §1).

### Kontrak

```
ctx.p2p.mailbox(app).send(recipient, type, id, payload)
ctx.p2p.mailbox(app).on(cb)   // cb({type, id, payload})
```

- `app` — label routing pendek unik pemanggil (`"dmarket"`, `"dwallet"`, dst).
- `payload` — apa pun yang JSON-serializable; daemon **tidak pernah mem-parsingnya**.
- `id` — id korelasi milik pemanggil, dipakai idempotensi `(app,id)` sisi penerima.
- Konfirmasi kirim BUKAN return value `send()` (fire-and-forget) — dengarkan event
  `delivered` dgn topic berformat `mailbox:{app}:{id}`.

Detail kontrak HTTP + ALPN: [`40-mailbox.md`](../00-reference/50-workspace/70-p2p/40-mailbox.md).

### Prinsip inti — kernel BUTA domain

`daemons/p2p/src/mailbox.rs` **tidak pernah tahu arti `app`/`type`** — string itu label
routing opaque, TIDAK PERNAH jadi kondisi percabangan kode Rust. Modul ini **berdiri
sendiri**, sengaja TIDAK menyambung ke `relay.rs`/`ConversationStore` chat (ALPN, store, dan
struct wire semuanya terpisah total) — satu-satunya pemanggilan lintas-modul yang disengaja
adalah `messaging::receipt::send_receipt` (fungsi itu sendiri generik topic-based sejak awal,
bukan chat-content-aware). Ini mencegah kernel generik "bocor" jadi domain logic — pelajaran
yang sama yang mendasari §1 dan §2 (chat turun jadi profil, bukan pemilik fabric).

Enkripsi mengikuti prinsip yang sama: `app`/`type`/`id`/`payload` semuanya berada di DALAM
plaintext terenkripsi, jadi proxy relay TIDAK PERNAH tahu app apa yang lewat — cuma tahu ada
blob opaque tujuan `recipient`.

### Kontrak semantik — at-least-once, BUKAN exactly-once

Kernel **tidak menjamin exactly-once**: proxy relay yang masih menahan blob valid bisa
redeliver dan meng-emit ulang ke plugin. Konsekuensi yang wajib dipahami pemanggil: **`id`
wajib unik per event/state pesan, bukan per entitas** (mis. JANGAN pakai `id` yang sama untuk
transisi "created" lalu "paid" pada order yang sama — transisi kedua akan didrop sebagai
duplikat). **Plugin wajib idempoten sendiri berbasis `id`** di lapisan domainnya.
