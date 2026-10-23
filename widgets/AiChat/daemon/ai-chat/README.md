# aichatd

Daemon Python persisten untuk widget AI Chat (`app/Widgets/AiChat/`), pengganti shell-out
`claude` CLI per pesan. Pakai `claude_agent_sdk` (`ClaudeSDKClient`) — satu proses CLI tetap
hidup lintas beberapa giliran chat dalam satu sesi, alih-alih respawn tiap pesan.

Diakses HANYA dari Laravel (`AiChatService::sendMessage()`) lewat TCP loopback
`127.0.0.1:{PORT}` (lihat `port` di `widgets/AiChat/manifest.json`) — **tidak pernah
langsung dari browser**.

Auth: sumber utamanya **login Claude di macOS** (item Keychain `Claude Code-credentials`,
hasil `claude login` global di mesin ini), yang jalan normal selama daemon tetap proses yang
tidak fork() dan di-spawn dari rantai launchd (di sini: launchd → `drunnerd` → `aichatd`).
`CLAUDE_CODE_OAUTH_TOKEN` di `.env` (hasil `claude setup-token`, tagihan ke subscription
Pro/Max yang sudah dibayar, bukan API key billing terpisah) adalah **cadangan**: dipakai hanya
setelah CLI gagal MEMBACA kredensial Keychain, lalu giliran itu diulang sekali. Mekanisme +
kenapa token tidak boleh menempel di env proses: `auth.py`. Mode yang sedang berlaku dibaca
dari `GET /healthz` (`auth`), dan peralihan ke cadangan menulis `WARNING` ke log daemon.

Syarat jalur utama yang mudah terlewat: proses daemon wajib punya `USER` di env — `claude` mencari item Keychain lewat `security find-generic-password -a <account>`, sedangkan `drunnerd` membangun env anak dari nol. `auth.py` menyuntikkannya sendiri; gejala kalau hilang: `Not logged in · Please run /login` padahal login macOS sehat.

## Lokasi & lifecycle

Sejak refactor "daemon jadi milik widget", daemon ini = milik widget `ai-chat`:

- **Source** (folder ini): `widgets/AiChat/daemon/ai-chat/` (tracked, ikut `widget:pack`).
- **Artefak runtime**: `storage/daemons/ai-chat/` (gitignored) — virtualenv `.venv/`.
- **Dibangun** `php artisan daemon:sync`: membaca blok `"daemon"` di
  `widgets/AiChat/manifest.json` lalu membangun venv. Dipicu otomatis oleh
  `widget:install`, `bin/install.sh` STEP 9.6, dan `RebuildAssetsJob`.
- **Dijalankan** `drunnerd`, yang menemukan unit ini dari manifest yang sama —
  `drunnerd status|restart|logs ai-chat`. Log: `storage/logs/drunner/ai-chat*.log`.

## Setup secret

```bash
cd widgets/AiChat/daemon/ai-chat
cp .env.example .env
# CLAUDE_CODE_OAUTH_TOKEN opsional — kosong = murni ikut login macOS, tanpa cadangan.
# Isi dengan hasil `claude setup-token` kalau mau daemon tetap hidup saat Keychain bermasalah.
php artisan daemon:sync   # build venv; runner yang menjalankannya (dari root project)
```

## Jalan manual (dev, tanpa runner)

```bash
cd widgets/AiChat/daemon/ai-chat
python3 -m venv ../../../../storage/daemons/ai-chat/.venv
source ../../../../storage/daemons/ai-chat/.venv/bin/activate
pip install -r requirements.txt
uvicorn main:app --host 127.0.0.1 --port 3037 --reload
```

Tidak masuk `composer run dev`. Di produksi dijalankan `drunnerd`, sama seperti daemon
`metrics` (`metricsd`).

## Kontrak endpoint

### `POST /v1/sessions/{claude_session_id}/messages`

Request:
```json
{ "text": "isi pesan", "started": false, "model": "sonnet", "effort": "high",
  "append_prompt": null, "mcp_servers": null, "cwd": null, "tools": null }
```

- `started`: `false` untuk pesan pertama sesi ini (assign `claude_session_id` baru ke CLI),
  `true` untuk pesan lanjutan (resume transcript yang sudah ada). Sama makna dengan kolom
  `AiChatSession.started` di Laravel.
- `model`: alias pendek (`fable`/`opus`/`sonnet`/`haiku`) atau model ID penuh. Kosongkan/null
  untuk pakai default.
- `effort`: `low`/`medium`/`high`/`xhigh`/`max`, opsional.
- `append_prompt`: system prompt yang disusun Laravel (persona, instruksi, memori); `null` untuk
  pakai default preset CLI.
- `mcp_servers`: server MCP `{nama: {type, url, headers}}`; `null` = tanpa server dari Laravel.
- `cwd`, `tools`: override folder kerja dan set tool bawaan; `tools: []` = tanpa tool bawaan sama
  sekali, `null` = default asisten (Read/Write/Edit).
- Field di luar daftar ini (termasuk `isolated`) ditolak `422`.
- Perubahan `model`/`effort`/`cwd`/`tools` untuk sesi yang sudah hidup memicu reconnect;
  `append_prompt` dan `mcp_servers` hanya berlaku saat client dibuat.

### `POST /v1/sessions/{claude_session_id}/isolated-messages`

Sesi penjawab kontak P2P (ADR-059). Request hanya:
```json
{ "text": "isi pesan", "started": false, "append_prompt": "persona kontak" }
```
Field lain apa pun (`model`, `effort`, `tools`, `cwd`, `mcp_servers`, …) ditolak `422`. Yang
ditegakkan daemon (`claude_client.build_options(isolated=True)`, dijaga `tests/test_isolated.py`):

- `--tools ""` (tanpa tool bawaan) dan `--strict-mcp-config` tanpa `--mcp-config`, jadi MCP tingkat
  user (`~/.claude.json`, konektor claude.ai) tak dimuat.
- `--setting-sources=` kosong dan skill kosong.
- `--restricted` + `--permission-mode default`; tanpa `--dangerously-skip-permissions` dan tanpa
  `bypassPermissions` (CLI menolak gabungan restricted + bypass). `--restricted` membuat CLI
  menolak `@berkas` di luar cwd.
- cwd = folder `contact/` di sebelah `WORKSPACE_DIR` (bukan workspace yang memuat
  `MEMORY.md`/`PERSONA.md`), dikosongkan setiap client dibuat; pembuatan client gagal bila
  folder itu tak bisa dikosongkan.
- env `CLAUDE_CODE_DISABLE_AUTO_MEMORY=1` dan `CLAUDE_CODE_DISABLE_CLAUDE_MDS=1`.
- Model = `AICHATD_ISOLATED_MODEL` (bawaan `haiku`), tanpa effort, `--max-budget-usd` =
  `AICHATD_ISOLATED_MAX_BUDGET_USD` (bawaan `0.05`) — keduanya hanya dari `.env` daemon, request
  tak bisa mengubahnya. Cakupan `--max-budget-usd` (per giliran atau per proses client persisten)
  ditentukan CLI; lewat batas, CLI melapor error yang diteruskan sebagai `422`.
- Satu `claude_session_id` terikat ke satu mode selama entri sesinya hidup di proses ini (sampai
  dievict/restart): memakai sesi isolated lewat `/messages` atau sebaliknya dijawab `409`.

Daemon lama tak punya route ini dan menjawab `404`, sehingga Laravel tak pernah mengirim
pertanyaan kontak ke jalur bertool. Teks yang sampai ke sini sudah dibungkus Laravel (lihat
`widgets/AiChat/README.md`); daemon tidak menyaring isi `text`.

Response sukses (200):
```json
{ "reply": "teks balasan Claude", "cost_usd": 0.0123 }
```

Response gagal (non-2xx):
```json
{ "error": "pesan error yang jelas" }
```
- `422` — body tak valid, atau Claude CLI melaporkan error saat memproses giliran ini.
- `409` — sesi sudah hidup dalam mode lain (isolated vs biasa).
- `503` — binary `claude` tidak ditemukan di sistem.
- `500` — error tak terduga lainnya.

### `GET /healthz`
```json
{ "status": "ok", "claude_cli": "/opt/homebrew/bin/claude", "active_sessions": 2,
  "auth": "keychain", "fallback_token_configured": false, "features": ["isolated"] }
```
`features` informatif saja; gerbang jalur kontak adalah keberadaan route `isolated-messages`.
`claude_cli` bernilai `null` kalau binary tidak ketemu saat startup — daemon tetap jalan,
tapi tiap POST pesan langsung balas `503`.

## Test otomatis

```bash
storage/daemons/ai-chat/.venv/bin/python widgets/AiChat/daemon/ai-chat/tests/test_isolated.py
```
Memeriksa opsi & argv CLI mode isolated, skema kedua route, dan konflik mode `409` dengan client
palsu — tanpa menjalankan `claude`. Juga jalan di bawah `pytest` bila terpasang.

## Test manual via curl (TCP loopback)

```bash
BASE=http://127.0.0.1:3037   # sesuaikan port dengan widgets/AiChat/manifest.json
curl -s "$BASE/healthz" | jq

SID=$(uuidgen)
curl -s -X POST \
  "$BASE/v1/sessions/$SID/messages" \
  -H 'Content-Type: application/json' \
  -d '{"text":"Halo, ini test pertama","started":false,"model":"sonnet"}' | jq

# kirim pesan kedua ke SID YANG SAMA dengan "started": true — Claude harus "ingat" pesan pertama
curl -s -X POST \
  "$BASE/v1/sessions/$SID/messages" \
  -H 'Content-Type: application/json' \
  -d '{"text":"Apa pesan pertama saya tadi?","started":true,"model":"sonnet"}' | jq
```

## Kenapa TCP loopback, bukan Unix socket

`127.0.0.1:{PORT}` bisa dijangkau dari service-manager OS mana pun (launchd, systemd,
Task Scheduler) tanpa perbedaan kode — Unix domain socket tak punya padanan native di
Windows. Diikat ke loopback (bukan `0.0.0.0`) + tetap diakses hanya dari Laravel
(`AiChatService`), sejalan dengan `metricsd` yang juga TCP.
