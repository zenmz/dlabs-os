# Widget: AI Chat (`ai-chat`)

Panel chat AI mengambang di desktop — bicara ke Claude (Claude Agent SDK) lewat daemon
persisten, bukan shell-out CLI per pesan. README ini = **dokumen paket** widget ini
(ikut `widget:pack`, jadi berdiri sendiri saat di-share). Untuk *cara kerja sistem widget
secara umum* (kontrak `mountSurface`, `ctx`, lifecycle pack/install) lihat dokumen kontrak
platform: [`docs/00-reference/50-workspace/20-widgets.md`](../../docs/00-reference/50-workspace/20-widgets.md) — jangan diduplikasi di sini.

## Peta paket (`widgets/AiChat/`, satu folder)

| Isi | Keterangan | Git |
|---|---|---|
| `manifest.json` + backend Laravel | Lihat [Backend](#backend) | tracked |
| `frontend/` | `main.js` (surface `panel`/overlay), `AiChat.svelte` + store | tracked, wajib |
| `daemon/ai-chat/` | Source daemon Python `aichatd` + kontrak endpoint | tracked — lihat [`daemon/ai-chat/README.md`](daemon/ai-chat/README.md) |

Seluruhnya ikut `widget:pack` sebagai satu folder.

Artefak runtime daemon (`.venv`, socket) ada di `storage/daemons/ai-chat/` (gitignored, per-mesin).

## Surface

Satu surface `panel` ber-`kind: overlay` (panel `position:fixed` mengambang di tengah-bawah
desktop). `apiBase: /api/ai-chat`. Deklarasi lengkap di `manifest.json`.

## Backend

`widgets/AiChat/` (di-scan `WidgetManager`, auto-register lewat `AiChatServiceProvider`):

| Bagian | Detail |
|---|---|
| Route | `api/ai-chat/*` (`routes.php`), controller `Http/Controllers/AiChatController` |
| Service | `Services/AiChatService` — memanggil daemon `aichatd` lewat TCP loopback **sinkron** (bukan job async / bukan shell-out CLI). Pakai `App\Services\AiConfigService` untuk setting AI |
| Model | `Models/AiChatSession` + migration `ai_chat_sessions` (kolom `started` = sudah punya transcript di CLI atau belum) |

**Batas dependency:** widget→core yang wajar boleh (`AiChatService` pakai `AiConfigService` inti),
tapi core **0-dependency balik** — acid test: hapus `widgets/AiChat` → core tetap boot,
route `api/ai-chat/*` hilang, sisanya jalan.

## Jalur kontak P2P (sesi terisolasi, ADR-059)

Pertanyaan `dagent/query` (`Listeners/HandleAgentQuery`) dan balasan proksi DChat
(`Listeners/HandleDelegateProxyReply`) dijawab `AiChatService::answerContact`, bukan `sendMessage`:

- Dikirim ke route daemon `POST /v1/sessions/{id}/isolated-messages` dengan body `text`, `started`,
  `append_prompt` saja. Daemon yang menentukan model (`haiku`), `--max-budget-usd`, tanpa tool/MCP/
  settings/CLAUDE.md/auto-memory, `--restricted`, dan cwd kosong (rinciannya di
  `daemon/ai-chat/README.md`). Daemon lama tak punya route itu (404) → pertanyaan tak terjawab.
- System prompt = `resources/contact-persona.md` saja; PERSONA.md, MEMORY.md, dan `system_message` tak ikut.
- `wrapContactQuestion()`: teks diawali `Pertanyaan dari kontak (penanda …)`, jadi tak pernah dimulai `/`;
  setiap `@` yang tak didahului huruf/angka diganti `＠` (CLI membaca `@berkas` walau tanpa tool);
  isi diapit `<<<{penanda}` … `{penanda}>>>` dengan penanda acak 12 heksadesimal per pesan.
- Penanya = `sender` frame (diverifikasi daemon P2P) dan wajib ada di `P2pService::listContacts()`;
  `from` di payload yang berbeda atau sender tak dikenal → query dibuang tanpa balasan. Untuk proksi
  DChat, author dari key `msg:{author}:{ts}` wajib kontak dikenal. Session id
  `p2p-contact:{sha256(sender)[0:24]}` atau `p2p-delegate:{topic}`.
- Guard (di `guardConfig()`, nilai bawaan dari `config('ai-chat.contact_*')` bila diset, selain itu
  angka di bawah): `contact_rate_per_minute` (6) per session id dan `contact_global_rate_per_minute`
  (30) untuk seluruh jalur kontak, keduanya dijepit minimal 1 sehingga `rate_per_minute=0` milik
  pemilik tak berpengaruh; `contact_daily_cost_cap` (1.0 USD) dengan kunci cache harian sendiri
  (`ai-chat:contact-cost:{tanggal}`) — biaya kontak tak masuk cap pemilik, dan nilai ≤ 0 menutup
  jalur kontak. Pertanyaan maksimal 4000 karakter.
- Penolakan guard (`Exceptions/ContactAnswerRefused`) diteruskan ke kontak tanpa log; AI nonaktif/
  daemon tak terjangkau/galat daemon → `Log::warning`; galat lain → `report()`. Untuk dua yang terakhir,
  penanya `dagent/query` hanya menerima "Asisten tak bisa menjawab saat ini."; proksi DChat diam.
- Giliran kontak tak ditulis ke `ai_chat_messages`; `recall` membuang sesi `p2p-*`, dan route
  `api/ai-chat/{session}/message` menolak id `p2p-*` (422).

## Pencarian riwayat (`recall`)

**`recall` sengaja TIDAK memakai FTS5.** Pada ukuran tabel yang nyata (ratusan pesan, ratusan KB) LIKE selesai seketika, jadi FTS5 tak membeli kecepatan yang terasa sementara ia menambah tabel virtual + trigger sinkron + satu jalur lagi yang harus diingat di `widget:uninstall --purge`. Yang dikerjakan adalah kualitasnya: query dipecah per token dan **semua** token harus muncul di pesan yang sama (satu LIKE atas query utuh membuat dua kata berjauhan mustahil ketemu), hasil diperingkat (cakupan token dominan, kebaruan cuma bonus ≤2 poin agar tak berubah jadi `latest()`), potongan diambil di sekitar kecocokan (bukan 500 karakter pertama, yang sering tak memuat kata yang dicari), tiap hasil membawa satu pesan tetangga, maksimal 2 hasil per sesi, dan satu percakapan tak boleh memakan dua slot. Kalau tak ada pesan yang memuat semua token, ia jatuh ke pencocokan longgar **sambil menyatakannya** di teks jawaban. Logikanya di `widgets/AiChat/Support/RecallQuery.php` (murni, tanpa DB), dijaga `widgets/AiChat/Tests/Feature/RecallToolTest.php`. **Tinjau ulang FTS5 kalau** `ai_chat_messages` menembus ~50 ribu baris atau recall mulai terasa lambat — bukan karena label FTS5-nya.

## Alur satu pesan

```
Browser (AiChat.svelte) → POST /api/ai-chat/* (Laravel, AiChatController)
   → AiChatService  → TCP loopback 127.0.0.1:3037
      → aichatd (Python, ClaudeSDKClient)  → claude CLI
```

Browser **tidak pernah** menyentuh daemon langsung (beda dari `metrics`/`metricsd` yang di-SSE
langsung ke browser). Kontrak endpoint daemon (`POST /v1/sessions/{id}/messages`, `GET /healthz`),
secret `CLAUDE_CODE_OAUTH_TOKEN`, dan cara jalan manual: [`daemon/ai-chat/README.md`](daemon/ai-chat/README.md).

## Lihat juga

- Kontrak sistem widget (platform): [`docs/00-reference/50-workspace/20-widgets.md`](../../docs/00-reference/50-workspace/20-widgets.md)
- Daemon `aichatd` (endpoint + setup): [`daemon/ai-chat/README.md`](daemon/ai-chat/README.md)
- Peta fitur AI chat lintas layer: [`docs/00-reference/40-feature-map.md`](../../docs/00-reference/40-feature-map.md)
