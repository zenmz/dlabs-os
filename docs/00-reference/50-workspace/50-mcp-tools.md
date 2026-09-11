# MCP Tools — Laravel sebagai MCP server

> Bagian dari [Workspace & Sistem Plugin](README.md). Ini **kontrak platform**: bagaimana asisten AI (widget `ai-chat`) mendapat "tangan" untuk membaca & mengoperasikan desktop, dan bagaimana **plugin/widget menyumbang tool**-nya sendiri. Detail isi tool per-paket ada di paket masing-masing.

Asisten AI bukan cuma ngobrol — ia bisa **bertindak** (baca status server, jalankan aksi plugin) lewat tool MCP. Karena fitur plugin (mis. 12 service DWebEnv: Nginx/Supervisor/Health/…) ditulis dalam PHP dan tak bisa dijangkau dari luar, **Laravel sendiri yang jadi MCP server**, dan **tiap plugin/widget menyumbang tool-nya**, diagregasi satu server. Sejalan visi "kapabilitas = plugin".

## Arsitektur

```
browser → AiChatController → AiChatService::sendMessage
   (kirim append_prompt + mcp_servers[dlabs + eksternal], simpan snapshot browser ke Cache)
      → unix socket → aichatd (ClaudeSDKClient) → spawn claude CLI
         claude CLI ──MCP over HTTP (bearer)──▶ http://127.0.0.1:5758/mcp/dlabs  (DlabsServer)
                                                   tool eksekusi PHP plugin (READ sinkron / AKSI queued)
```

Laravel adalah **client sekaligus server** MCP: `AiChatService` (client) menyuntik server MCP-nya sendiri (`dlabs`) + endpoint MCP eksternal user ke daemon; daemon (lewat claude CLI) meng-connect balik ke endpoint `dlabs` itu.

## Server & endpoint

- Paket: **`laravel/mcp`** (resmi Laravel 13). Route di `routes/ai.php`: `Mcp::web('/mcp/dlabs', DlabsServer::class)->middleware('mcp.token')`. Di-serve Octane FrankenPHP di `http://127.0.0.1:5758/mcp/dlabs`.
- `app/Mcp/Servers/DlabsServer.php` — **agregator murni**, tanpa tool bawaan. `boot()` mengisi `$this->tools` dari registry, jadi daftar tool selalu segar per-request (plugin baru langsung ikut setelah `octane:reload`).
- **Auth**: `app/Http/Middleware/VerifyMcpToken.php` (alias `mcp.token` di `bootstrap/app.php`) — bearer `AICHAT_MCP_TOKEN` (`.env`; kalau kosong, proteksi di-skip untuk dev). Single-user localhost, bukan multi-tenant. Laravel menyuntik URL+token ke `mcp_servers` lewat `config('services.aichatd.mcp_url'|'mcp_token')` → `AiChatService::buildMcpServers()`.

## Kontrak: plugin/widget menyumbang tool

Titik agregasi = `app/Support/McpToolRegistry.php` (singleton, di-bind paling atas `AppServiceProvider::register()`). Paket mana pun mendaftarkan kelas tool-nya di `boot()`:

```php
// di {Nama}ServiceProvider::boot()
$this->app->make(McpToolRegistry::class)->register([
    Mcp\Tools\FooTool::class,
]);
```

Registry tak hard-depend ke paket mana pun (pola sama dengan loop provider di `AppServiceProvider` & [`ProjectDomainResolver`](../10-structure.md)). Kalau paket dicopot → dir hilang → provider tak boot → tool tak ke-register.

**Kelas tool** = `extends Laravel\Mcp\Server\Tool` (di `plugins/{Nama}/Mcp/Tools/` atau `widgets/{Nama}/Mcp/Tools/`):

```php
class FooTool extends Tool
{
    protected string $name = 'namespace.nama';         // mis. dwebenv.health_summary
    protected string $description = '...';              // dibaca model untuk memutuskan panggil
    public function schema(JsonSchema $schema): array { /* input, opsional */ }
    public function handle(Request $request, ServiceApaPun $svc): Response
    {
        // service di-inject via container (Container::call)
        return Response::json([...]);   // atau Response::text(...) / Response::error(...)
    }
}
```

## Guardrail di level PLUGIN, bukan AI

Keamanan aksi (konfirmasi/scope/async) tanggung jawab **tiap tool**, bukan disaring server/AI. Tool READ boleh sinkron. **Aksi yang bisa hang/berat WAJIB di-queue**, bukan dieksekusi sinkron di tengah turn (turn menahan worker Octane; aksi lama bisa memicu saturasi). Pola acuan: tool aksi men-`dispatch` Job `ShouldQueue`, balikin `action_id` seketika, hasil ditulis ke `Cache`, di-poll tool `action_status` — contoh konkret di [`plugins/DWebEnv/README.md`](../../../plugins/DWebEnv/README.md) (`Jobs/ProcessActionJob.php` + `DWebEnvOperationJob`). Queue = `database`, worker launchd `com.dlabs.server-test-queue` (lihat [`../30-runtime-paths.md`](../30-runtime-paths.md)).

## Dynamic load (plugin install/uninstall langsung kepakai)

- **Sesi baru**: install/uninstall memicu `octane:reload` (langkah existing di `app/Support/PluginLifecycle.php::steps()`) → provider boot ulang → registry ter-refresh → tool baru langsung terekspos.
- **Sesi live**: `PluginLifecycle::rebuild()` men-`dispatch(App\Events\PluginChanged)` di akhir sukses → listener `widgets/AiChat/Listeners/InvalidateSessionsOnPluginChange` memanggil aichatd `POST /v1/invalidate` → daemon men-disconnect client cached → turn berikut rebuild (pakai `resume`, transcript aman) → reconnect → daftar tool fresh. Event = core, listener = widget (jaga core 0-dependency ke widget).

## Daftar tool aktif — derivasi runtime, bukan enumerasi docs

Dokumen ini **tidak** mengenumerasi tool konkret (daftar tool = derivasi runtime dari paket
terpasang; server `DlabsServer` membangunnya fresh tiap request dari `McpToolRegistry` — enumerasi
manual = sumber drift). Untuk melihat tool yang disumbang satu paket:

- **Per paket:** scan `plugins/{Nama}/Mcp/Tools/` atau `widgets/{Nama}/Mcp/Tools/`; ringkasannya di **README paket** masing-masing (mis. cakupan penuh DWebEnv + guardrail 3-tingkat konkret ada di [`plugins/DWebEnv/README.md`](../../../plugins/DWebEnv/README.md)).
- **Tool CORE** (bukan milik paket) di `app/Mcp/Tools/` — mis. `desktop.*` (preferensi desktop kernel: `get_preferences` READ, `set_theme`/`set_background` AKSI-RINGAN sync ke `Setting`). Desktop = kernel, jadi tool-nya dimiliki CORE langsung (didaftarkan `AppServiceProvider::boot()`), bukan plugin/widget.

> **Desktop background/tema** tinggal di `Setting` (sumber kebenaran) + endpoint `GET/PUT /api/desktop-preferences/{background,theme}` (exempt CSRF, pola sama `dock-order`) — bukan localStorage, yang tak terjangkau MCP karena server tak membacanya; `backgroundStore.js`/`themeStore.js` fetch saat load (localStorage jadi cache anti-flash) & PUT balik saat berubah. Efek `set_theme`/`set_background` baru terlihat setelah tab reload (tak ada push live).

### Guardrail 3 tingkat (kontrak)

Berlaku untuk semua paket yang menyumbang tool aksi (angka/daftar konkret per paket → README paketnya):

- **READ** — sinkron langsung (list/status/info).
- **AKSI-BERAT** — via **queue** (dispatch Job `ShouldQueue`, balikin `action_id` seketika, hasil ke `Cache`, dipoll tool `*.action_status`). Pola generik: satu Job untuk banyak operasi, dibedakan `operation` key + `params`, supaya semua mutasi lewat SATU titik yang gampang diaudit (contoh: `DWebEnv/Jobs/DWebEnvOperationJob`).
- **AKSI-DESTRUKTIF** — **wajib field schema `confirm:true`**, digerbang di `handle()` SEBELUM dispatch (kalau bukan `true`, balikin error tanpa efek samping). Secret (mis. private key CA) **tak pernah** diekspos sebagai tool.

> `get_desktop_context` (milik widget AiChat) membaca window (dibuka plugin ATAU widget) langsung dari `Setting` (`window_layout`, lihat `App\Support\WindowLayout`, ditulis `windowStore.js` via `PUT /api/window-layout`) — server-authoritative, tak bergantung pada snapshot yang menumpang pesan chat, jadi tool ini bisa dipanggil kapan saja tanpa aktivitas chat baru-baru ini. Posisi/ukuran/z-index tiap window ikut dibawa (bukan cuma title/app/minimized) — murni read-only, belum ada kemampuan memanipulasi window (move/resize/focus/close) dari AI.
>
> **Layout grid widget (rail/overlay)** — sisi BACA-nya menyatu di `get_desktop_context` (key `widgets.grid` + `widgets.layout`, via `App\Support\WidgetLayout::resolveAll()`), bukan tool tersendiri, supaya tak ada dua tool "keadaan desktop" yang tumpang tindih secara konsep. Aksi TULIS (`widget.set_position`/`widget.set_size`, `app/Mcp/Tools/Widget{SetPosition,SetSize}Tool.php`) tetap CORE terpisah, konsisten dengan pola `desktop.set_theme`/`set_background` yang juga terpisah dari read-nya.
>
> **3 diagram ASCII** (key `diagrams`, dibangun `GetDesktopContextTool::buildDiagrams()` + `DesktopAsciiRenderer`) — tiap satu jawab pertanyaan spasial yang beda, bukan cuma satu gabungan: `diagrams.windows` (cuma window/plugin terbuka, `DesktopAsciiRenderer::render()`), `diagrams.widgets` (cuma widget rail/overlay grid 24×14, `renderFull()` dgn window kosong), `diagrams.full` (gabungan keduanya di kanvas sama, `renderFull()` penuh). Di `full`, koordinat grid widget dikonversi ke ruang piksel viewport yang sama dgn window supaya bisa dibandingkan langsung, dan widget SELALU di layer bawah (zIndex sentinel di bawah window manapun) meniru window sebagai app aktif yang menutupi permukaan desktop di baliknya. `full` ditutup baris `[dock, belum dibuka: ...]` berisi slug plugin terpasang yang belum punya window terbuka — sekadar daftar teks, BUKAN kotak berposisi, karena MCP tak punya data posisi dock/taskbar nyata (jangan mengarang koordinatnya). Key manapun yang kosong (mis. tak ada window terbuka) tak dikirim sama sekali, bukan string kosong.

## Peta file

| File | Peran |
|---|---|
| `routes/ai.php` | Registrasi endpoint MCP |
| `app/Mcp/Servers/DlabsServer.php` | Server agregator |
| `app/Support/McpToolRegistry.php` | Registry tool lintas paket |
| `app/Http/Middleware/VerifyMcpToken.php` | Auth bearer |
| `app/Events/PluginChanged.php` | Sinyal install/uninstall (core) |
| `plugins/{Nama}/Mcp/Tools/*` · `widgets/{Nama}/Mcp/Tools/*` | Tool yang disumbang tiap paket (+ Jobs/Concerns terkait) — didaftarkan lewat `{Nama}ServiceProvider::boot()`. Detail per paket di README-nya. |
| `app/Mcp/Tools/Desktop*Tool.php` | Tool preferensi desktop, dimiliki CORE (bukan plugin/widget) |
| `app/Http/Controllers/Workspace/DesktopPreferencesController.php` | Endpoint GET/PUT background/tema (dipakai frontend, dibaca/ditulis juga oleh tool `desktop.*`) |
| `widgets/AiChat/daemon/ai-chat/` (`main.py` `/v1/invalidate`, `session_manager.py` `invalidate_all`) | Daemon meng-consume MCP server Laravel; **tak ada lagi** MCP in-process Python |

## Catatan & batas

- **Worker Octane**: turn menahan 1 worker selama durasinya; tiap MCP tool-call minjam 1 worker lagi (nested, Laravel→aichatd→Laravel). FrankenPHP worker mode = pool **tetap** (tak ada autoscale) — di-set `--workers` di plist launchd (`com.dlabs.server-test.plist`), saat ini 8.
- **`recall` sengaja TIDAK memakai FTS5.** Pada ukuran tabel yang nyata (ratusan pesan, ratusan KB) LIKE selesai seketika, jadi FTS5 tak membeli kecepatan yang terasa sementara ia menambah tabel virtual + trigger sinkron + satu jalur lagi yang harus diingat di `widget:uninstall --purge`. Yang dikerjakan adalah kualitasnya: query dipecah per token dan **semua** token harus muncul di pesan yang sama (satu LIKE atas query utuh membuat dua kata berjauhan mustahil ketemu), hasil diperingkat (cakupan token dominan, kebaruan cuma bonus ≤2 poin agar tak berubah jadi `latest()`), potongan diambil di sekitar kecocokan (bukan 500 karakter pertama, yang sering tak memuat kata yang dicari), tiap hasil membawa satu pesan tetangga, maksimal 2 hasil per sesi, dan satu percakapan tak boleh memakan dua slot. Kalau tak ada pesan yang memuat semua token, ia jatuh ke pencocokan longgar **sambil menyatakannya** di teks jawaban. Logikanya di `widgets/AiChat/Support/RecallQuery.php` (murni, tanpa DB), dijaga `tests/Feature/AiChat/RecallToolTest.php`. **Tinjau ulang FTS5 kalau** `ai_chat_messages` menembus ~50 ribu baris atau recall mulai terasa lambat — bukan karena label FTS5-nya.
- Token MCP eksternal user dibaca via `env()` → tak jalan kalau `config:cache`.
- Riwayat sesi pembangunan (keputusan + apa yang belum diuji): `.claude/handovers/20260718-02-mcp-plugin-tools.md` (fondasi), `-03` (DWebEnv), `-04` (DTabula), `-06` (DWebEnv cakupan penuh), `-07` (DSystem + Metrics + Desktop preferences).
