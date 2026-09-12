# aichatd

Daemon Python persisten untuk widget AI Chat (`app/Widgets/AiChat/`), pengganti shell-out
`claude` CLI per pesan. Pakai `claude_agent_sdk` (`ClaudeSDKClient`) — satu proses CLI tetap
hidup lintas beberapa giliran chat dalam satu sesi, alih-alih respawn tiap pesan.

Diakses HANYA dari Laravel (`AiChatService::sendMessage()`) lewat Unix domain socket
`storage/daemons/ai-chat/aichatd.sock` — **tidak pernah langsung dari browser**.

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
- **Artefak runtime**: `storage/daemons/ai-chat/` (gitignored) — virtualenv `.venv/` + socket `aichatd.sock`.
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
uvicorn main:app --uds ../../../../storage/daemons/ai-chat/aichatd.sock --reload
```

Tidak masuk `composer run dev`. Di produksi dijalankan `drunnerd`, sama seperti daemon
`metrics` (`metricsd`).

## Kontrak endpoint

### `POST /v1/sessions/{claude_session_id}/messages`

Request:
```json
{ "text": "isi pesan", "started": false, "model": "sonnet", "effort": "high", "system_prompt": null }
```

- `started`: `false` untuk pesan pertama sesi ini (assign `claude_session_id` baru ke CLI),
  `true` untuk pesan lanjutan (resume transcript yang sudah ada). Sama makna dengan kolom
  `AiChatSession.started` di Laravel.
- `model`: alias pendek (`fable`/`opus`/`sonnet`/`haiku`) atau model ID penuh. Kosongkan/null
  untuk pakai default.
- `effort`: `low`/`medium`/`high`/`xhigh`/`max`, opsional.
- `system_prompt`: override system prompt, `null` untuk pakai default preset CLI.

Response sukses (200):
```json
{ "reply": "teks balasan Claude", "cost_usd": 0.0123 }
```

Response gagal (non-2xx):
```json
{ "error": "pesan error yang jelas" }
```
- `422` — Claude CLI melaporkan error saat memproses giliran ini.
- `503` — binary `claude` tidak ditemukan di sistem.
- `500` — error tak terduga lainnya.

### `GET /healthz`
```json
{ "status": "ok", "claude_cli": "/opt/homebrew/bin/claude", "active_sessions": 2 }
```
`claude_cli` bernilai `null` kalau binary tidak ketemu saat startup — daemon tetap jalan,
tapi tiap POST pesan langsung balas `503`.

## Test manual via curl (Unix socket)

```bash
SOCK=../../../../storage/daemons/ai-chat/aichatd.sock   # dari widgets/AiChat/daemon/ai-chat/; sesuaikan kalau cwd beda
curl -s --unix-socket "$SOCK" http://localhost/healthz | jq

SID=$(uuidgen)
curl -s --unix-socket "$SOCK" -X POST \
  http://localhost/v1/sessions/$SID/messages \
  -H 'Content-Type: application/json' \
  -d '{"text":"Halo, ini test pertama","started":false,"model":"sonnet"}' | jq

# kirim pesan kedua ke SID YANG SAMA dengan "started": true — Claude harus "ingat" pesan pertama
curl -s --unix-socket "$SOCK" -X POST \
  http://localhost/v1/sessions/$SID/messages \
  -H 'Content-Type: application/json' \
  -d '{"text":"Apa pesan pertama saya tadi?","started":true,"model":"sonnet"}' | jq
```

## Kenapa Unix socket, bukan TCP port

`aichatd` cuma diakses dari Laravel (PHP), tidak pernah langsung dari browser — beda dari
`metricsd` yang sengaja pakai TCP karena browser connect langsung via SSE. Unix socket
menghindari risiko bentrok port di mesin yang sudah banyak service, dan akses dibatasi
permission filesystem.
