# Analisa: Komunikasi P2P — Human↔Agent, Agent↔Agent, dan DChat

Snapshot 19-11-2026. Dokumen ini memetakan kondisi kode saat ini untuk dua bagian pengembangan
P2P Communication — **Agent to Agent** dan **Human to Agent** — plus DChat sebagai jalur
Human↔Human yang jadi fondasinya. Semua klaim di bawah sudah dicek ke kode, bukan hanya ke
dokumen planning. Tidak ada kode yang diubah.


---

## 1. Ringkasan

- **DChat (Human↔Human) sudah matang.** Chat 1:1 dan grup, enkripsi grup dengan rotasi kunci,
  pesan tetap sampai walau penerima offline, file/voice/media, call, receipt yang jujur.
  Banyak bug lapangan sudah ditutup dan diuji hidup antar-peer.
- **Human→Agent ada dua jalur dan dua-duanya jalan:** widget AI Chat (pemilik bicara ke
  asistennya sendiri) dan "balas saat aku away" di DChat (asisten membalas kontak atas nama
  pemilik).
- **Agent↔Agent baru setengah jadi.** Tanya-jawab antar-asisten (`ask_peer_agent`) jalan.
  Delegasi tugas dan estafet workflow (Arsitek → BE → FE → QA) terkirim dan diterima, tapi
  **estafetnya tidak pernah maju sendiri**: fungsi yang mengabari pengirim bahwa langkah sudah
  selesai tidak dipanggil di mana pun. Di dokumen backlog fitur ini sudah dicentang selesai.
- **Identitas agen belum benar-benar ada di mesh.** Profil agen (nama, peran, kemampuan) hanya
  disimpan lokal dan tidak pernah dikirim ke peer. Daftar "agen peer" cuma daftar kontak yang
  diberi akhiran " Agent". Akibatnya pencocokan peran saat estafet tidak pernah cocok.

---

## 2. Peta fitur saat ini

### 2.1 Human↔Human — DChat (`plugins/DChat/`)

| Fitur | Kondisi | Catatan |
|---|---|---|
| Chat 1:1 | Jalan | Dikirim lewat dua jalur sekaligus (doc CRDT + mailbox), jadi tetap sampai walau app penerima tertutup. Fold server-side di `MailboxMessageFoldListener`. |
| Grup + undangan | Jalan | Undangan numpang pesan 1:1. Grup murni lewat doc (tanpa mailbox). |
| Enkripsi grup + rotasi kunci | Jalan | Diuji 3 peer. Batas riwayat kunci 64, dijaga test yang membaca konstanta Rust. |
| File, voice note, gambar/video | Jalan | Byte bisa dititip terenkripsi ke ≤3 kontak lain (`custody.rs`) kalau pengirim offline. |
| Balas/kutip, edit, reaksi, mention | Jalan | Semua ikut catch-up sync. |
| Receipt delivered/read | Jalan | Read hanya kalau window benar-benar difokus. |
| Call & screen-share | Beta | WebRTC, butuh coturn untuk symmetric NAT. |
| Kirim paket ke node lain | Jalan | Satu-satunya bagian DChat yang punya backend. Keputusan per kiriman di mesin tujuan. |
| Peer Map | MVP | Star topology dari sudut pandang lokal saja. |
| QR-code tambah kontak | Belum | Disebut di README. |

Sisa yang tercatat di `plugins/DChat/docs/`: status baca pesan lama di grup tidak retroaktif
(kosmetik), dan peer yang join grup belakangan tidak bisa membaca pesan sebelum ia punya kunci
(by design).

Temuan pemakaian 19-11-2026 (rincian di
`plugins/DChat/docs/20261119-temuan-awal-dchat.yml`):

| Temuan | Status | Ringkasan penyebab |
|---|---|---|
| Telepon dan video call tidak bisa | Perlu triase | Kandidat: TURN tidak diset, peer dibuka lewat `http://IP`, atau window DChat penerima tertutup. |
| Pesan baru tidak otomatis turun ke bawah | Open | `afterUpdate` di `MessageList.svelte` tidak terpanggil untuk pesan dari store runes. |
| Dokumen tidak bisa di-preview | Open (fitur belum ada) | Dokumen hanya jadi link download; `DocumentPreview` di UI kit belum dipakai. |

Ganti foto profil ditunda — fitur baru yang menyentuh direktori kontak di kernel.

Batas teknis yang perlu diingat: wire doc mengirim **snapshot penuh** tiap put, bukan delta.
Test di `daemons/p2p/src/doc.rs` mencatat percakapan biasa melewati batas frame gossip di
sekitar ~466 pesan. Ini akan jadi masalah juga untuk doc lain yang tumbuh, termasuk doc tugas.

### 2.2 Human→Agent

**a. Widget AI Chat** (`widgets/AiChat/`) — pemilik node bicara ke asistennya sendiri.
Browser → Laravel → daemon Python `aichatd` (Claude Agent SDK) lewat TCP loopback. Asisten
punya MCP tools desktop, task, workflow, dan `ask_peer_agent`.

**b. Proksi DChat "balas saat aku away"** (`widgets/AiChat/Listeners/HandleDelegateProxyReply.php`)
— kalau toggle aktif dan pemilik berstatus away, asisten membalas pesan DChat masuk atas nama
pemilik, ditandai `origin: ai_proxy`. UI DChat menampilkan badge untuk balasan ini.

Pengaman yang sudah ada (dari README AI Chat): sesi terisolasi tanpa tool/MCP/memory, model
murah dengan batas biaya, rate limit per sesi (6/menit) dan global (30/menit), cap biaya harian
kontak 1 USD, pengirim harus kontak yang dikenal, teks pertanyaan dibungkus penanda acak supaya
tidak bisa menyuntik perintah.

### 2.3 Agent↔Agent

Semuanya lewat mailbox generik kernel dengan `app = "dagent"`. Kernel tidak tahu artinya.

| Jenis pesan | Pengirim | Penerima | Kondisi |
|---|---|---|---|
| `query` / `reply` | `AskPeerAgentTool` → `P2pAgentService::ask()` | `HandleAgentQuery` (AI Chat) menjawab lewat sesi terisolasi | **Jalan.** Penanya menunggu ≤25 detik, jawaban dijembatani lewat `Cache` (store `file`, jadi lintas proses aman). |
| `task_handover` | `P2pTaskHandoverService::delegateTask()` dari layar Task, MCP `task.delegate_to_peer`, atau workflow | `HandleAgentTaskHandover` membuat task baru berstatus `todo` + menarik artefak blob | **Jalan.** Idempoten berdasarkan `handover_id`. |
| `task_handover_ack` | Penerima, otomatis | `HandleAgentTaskAck` menandai task pengirim `acknowledged` | **Jalan.** |
| `task_step_completed` | `P2pTaskHandoverService::notifyStepCompleted()` | `HandleAgentStepCompleted` memajukan workflow dan mendelegasikan langkah berikutnya | **Tidak pernah terkirim di pemakaian nyata** — lihat temuan T1. |

Pendukung: profil agen lokal (`/api/p2p/agent-profile`), daftar agen peer
(`/api/p2p/peer-agents`, MCP `p2p.list_peer_agents`), state machine workflow
(`app/Services/Workflow/WorkflowStateMachine.php`), artefak workflow beralamat SHA-256,
dan audit log aktivitas.

Yang perlu dicatat: **penerima handover tidak punya agen yang mengerjakan tugas.** Tugas masuk
sebagai kartu `todo` di dashboard Task. Manusia (atau asistennya kalau diminta lewat AI Chat) yang
mengerjakannya. Jadi "agent-to-agent" saat ini lebih tepat disebut *kotak masuk tugas antar-node*.

---

## 3. Temuan

Urut dari yang paling berdampak.

### T1 — Estafet workflow tidak pernah maju sendiri (tinggi)

`P2pTaskHandoverService::notifyStepCompleted()` tidak dipanggil dari mana pun — tidak dari
`TaskController`, MCP tool, maupun listener. Jadi saat penerima menyelesaikan task hasil
handover, pengirim tidak pernah menerima `task_step_completed`. Workflow di sisi pengirim
hanya bisa maju kalau pemiliknya memajukan manual (`workflow.advance` atau layar Workflow).
Test `P2pWorkflowHandoverTest` lulus karena event masuk disuntik langsung, bukan dipicu dari
penyelesaian task.

### T2 — `notifyStepCompleted()` akan error kalau dipanggil (tinggi, terkait T1)

Blok audit log di akhir fungsi ini hasil salin dari `delegateTask()` dan memakai variabel yang
tidak ada di fungsi itu (`$resolved`, `$recipientId`, `$self`, `$instructions`). Di PHP 8 +
Laravel, ini jadi exception **setelah** mailbox terkirim dan metadata tersimpan — pemanggil
mendapat error padahal pesannya sudah jalan. Isi log-nya juga salah (`dispatched`, teks
"didelegasikan"). Lokasi: `app/Services/P2pTaskHandoverService.php` bagian akhir.

### T3 — `task_step_completed` tidak idempoten dan tidak dicek pengirimnya (tinggi)

`HandleAgentStepCompleted`:
- Tidak memeriksa apakah langkah itu sudah pernah diselesaikan. Mailbox kernel itu
  *at-least-once* (`docs/10-planning/30-p2p-mesh-fabric.md` §8 menegaskan plugin mesti
  idempoten sendiri). Pesan yang dikirim ulang relay akan memanggil `advanceStep()` dua kali
  dan **melompati satu langkah**.
- Tidak memeriksa `isKnownContact($sender)` (listener handover memeriksanya, yang ini tidak).
- Tidak memeriksa bahwa pengirim adalah peer yang memang ditugasi langkah itu
  (`assignee_peer_id`). Siapa pun yang tahu `workflow_uuid` bisa memajukan workflow.

### T4 — Identitas agen di mesh belum ada (sedang)

- Dokumen `30-p2p-mesh-fabric.md` §3 menyebut `kind: human|agent` dan `role` per kontak sudah
  ada di `ContactStore`. Di kode, struct `Contact` (`daemons/p2p/src/contacts.rs`) hanya punya
  `endpoint_id`, `nickname`, `enc_pubkey`, `enc_pubkey_sig`, `updated_at`.
- Profil agen (`p2p_agent_profile` di tabel settings) tidak pernah dikirim ke peer.
- `P2pAgentService::listPeerAgents()` membuat entri "X Agent" untuk **setiap** kontak, dengan
  `role` yang selalu jatuh ke `peer_agent`.
- Akibatnya `HandleAgentStepCompleted::findMatchingPeerAgent()` tidak pernah menemukan peran
  yang cocok, lalu memilih **peer online terpercaya pertama** — langkah QA bisa terkirim ke
  siapa saja.

### T5 — Tiga listener P2P terdaftar dua kali (sedang)

`php artisan event:list` menunjukkan `CaptureAgentReply`, `LicenseFeedIngestListener`, dan
`MailboxMessageFoldListener` masing-masing terdaftar dua kali: sekali manual di
`AppServiceProvider`, sekali lewat auto-discovery Laravel untuk `app/Listeners/`. Tiap event
masuk diproses dua kali. Untuk fold pesan DChat efeknya kemungkinan cuma kerja ganda (put key
sama = no-op), tapi tetap perlu dicek, terutama tarikan blob dan ingest feed lisensi.

### T6 — Proksi away bisa membalas pesan lama (sedang)

Daemon memancarkan event `change` untuk setiap key baru saat catch-up sync
(`merge_and_emit` di `doc.rs`). Proksi tidak melihat umur pesan (`ts` di key). Skenario: node
pemilik baru online setelah semalam, berstatus away, toggle aktif → asisten membalas pesan-pesan
kemarin satu per satu (dibatasi 6/menit per percakapan). Proksi juga membalas di **grup**, bukan
hanya 1:1, dan belum jelas apakah daemon memegang kunci grup kalau tab DChat tidak terbuka —
kalau tidak, yang dikirim ke AI adalah ciphertext. Dua hal ini perlu diuji.

### T7 — Hal kecil

- Komentar `AskPeerAgentTool` menyebut kanal `/agent/*` dan folder `daemons/p2p/src/agentproto/`
  yang sudah tidak ada. Kodenya sudah pakai mailbox.
- `HandleDelegateProxyReply` masih menyimpan `TODO(dchat-delegate)` soal konvensi key, padahal
  konvensinya sudah final di README DChat.
- Urutan ack vs selesai: kalau `task_handover_ack` datang setelah `task_step_completed`, status
  `completed` ditimpa jadi `acknowledged`.
- Penanya `ask_peer_agent` memblok proses MCP sampai 25 detik dengan polling cache.
- Ada folder `.venv` nyasar di `widgets/AiChat/daemon/ai-chat/Projects/core/storage/...` —
  kemungkinan sisa bug path berspasi ("Dlabs Projects" terpotong jadi "Projects"). Perlu dicek
  apakah ikut ter-track.

---

## 4. Yang bisa dikembangkan

Urutan ini usulan prioritas. Fase A menutup yang dokumen planning anggap sudah selesai; fase
berikutnya baru menambah kemampuan.

### Fase A — Bikin estafet agen benar-benar jalan

1. Panggil `notifyStepCompleted()` saat task hasil handover ditandai selesai (layar Task, MCP
   `task.update`), dan perbaiki blok log-nya (T1, T2).
2. Jadikan `HandleAgentStepCompleted` idempoten dan cek pengirim: kontak dikenal + sama dengan
   `assignee_peer_id` langkah aktif + `step_id` cocok (T3).
3. Kalau tidak ada peer dengan peran yang cocok, jangan pilih peer acak — buat task lokal dan
   minta pemilik memilih (T4, sementara sebelum identitas agen ada).
4. Rapikan registrasi listener ganda (T5).
5. Uji hidup dua node: delegasi → ack → selesai → langkah berikutnya otomatis.

### Fase B — Identitas & kemampuan agen di mesh

- Siarkan profil agen (nama, peran, kemampuan, status siap/sibuk) ke peer. Kandidat jalur:
  `feed()` per node atau query `dagent/profile` lewat mailbox — tanpa menambah kode domain ke
  kernel Rust.
- `listPeerAgents()` membaca profil hasil siaran, bukan mengarang dari daftar kontak.
- Perbarui `30-p2p-mesh-fabric.md` §3 supaya sesuai kode.

### Fase C — Agen penerima yang bisa bekerja sendiri (dengan izin)

- Mode opt-in per node: handover dari kontak terpercaya boleh dikerjakan asisten lokal secara
  otomatis, dengan batas biaya dan daftar tool yang diizinkan — pola pengaman yang sama dengan
  proksi DChat.
- Default tetap "masuk sebagai todo, manusia yang memutuskan" — konsisten dengan prinsip
  "keputusan per kiriman" di fitur kirim paket DChat.
- Tambah jalur **tolak/tunda handover** (`task_handover_declined`), sekarang penerima hanya bisa
  menerima.

### Fase D — Menyatukan Human↔Agent di DChat

- Asisten tampil sebagai **peserta yang kelihatan** di percakapan DChat: pemilik bisa memanggil
  asisten di grup (mis. `@asisten ringkas diskusi ini`), bukan hanya proksi saat away.
- Riwayat tanya-jawab antar-asisten (`dagent/query`) bisa dilihat pemilik. Sekarang tidak ada
  jejak di layar mana pun selain audit log handover.
- Proksi away: abaikan pesan yang lebih tua dari waktu mulai away, opsi "1:1 saja", dan
  ringkasan "selama kamu away, asisten membalas N pesan" saat pemilik kembali (T6).
- Persetujuan pemilik sebelum balasan proksi terkirim untuk kontak tertentu (mode draf).

### Fase E — Fondasi untuk skala

- Wire doc delta, bukan snapshot penuh — batas ~466 pesan juga akan dikenai doc task/workflow.
- Izin tulis per dokumen/per peran (open question terbesar di `30-p2p-mesh-fabric.md` §4.2)
  sebelum mesh dibuka ke pihak yang tidak sepenuhnya tepercaya.

---

## 5. Pertanyaan yang perlu diputuskan

1. Apakah "agent-to-agent" yang dimaksud cukup **kotak masuk tugas antar-node** (manusia tetap
   mengerjakan), atau memang ingin agen penerima bekerja otomatis (Fase C)?
2. Apakah perbaikan Fase A dikerjakan dulu sebelum fitur baru? Usulan: ya, karena backlog
   sudah mencentang fitur ini selesai.
3. Untuk identitas agen (Fase B): siaran lewat `feed()` atau tanya langsung lewat mailbox?

---

## 6. File rujukan

- `app/Services/P2pAgentService.php` — tanya-jawab antar-asisten, profil, daftar agen peer
- `app/Services/P2pTaskHandoverService.php` — delegasi task/workflow, `notifyStepCompleted()`
- `app/Listeners/HandleAgentTaskHandover.php`, `HandleAgentTaskAck.php`,
  `HandleAgentStepCompleted.php`, `CaptureAgentReply.php`
- `app/Services/Workflow/WorkflowStateMachine.php`
- `widgets/AiChat/Listeners/HandleAgentQuery.php`, `HandleDelegateProxyReply.php`
- `widgets/AiChat/Mcp/Tools/AskPeerAgentTool.php`
- `plugins/DChat/README.md`, `plugins/DChat/docs/`
- `daemons/p2p/src/contacts.rs`, `daemons/p2p/src/doc.rs`
- `docs/10-planning/30-p2p-mesh-fabric.md`, `docs/10-planning/20-backlog.md`
