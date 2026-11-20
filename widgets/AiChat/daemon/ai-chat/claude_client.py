"""Bangun ClaudeAgentOptions dan jalankan satu giliran chat lewat ClaudeSDKClient."""
from __future__ import annotations

import shutil
from pathlib import Path

from claude_agent_sdk import ClaudeAgentOptions, ClaudeSDKClient, ResultMessage

import config


class ClaudeTurnError(Exception):
    """Claude CLI melaporkan error saat memproses giliran chat ini."""


ISOLATED_ENV = {
    "CLAUDE_CODE_DISABLE_AUTO_MEMORY": "1",
    "CLAUDE_CODE_DISABLE_CLAUDE_MDS": "1",
}


def contact_dir() -> Path:
    """Folder kerja sesi isolated, dikosongkan tiap dipakai karena `@berkas` di cwd tetap terbaca."""
    path = config.WORKSPACE_DIR.parent / "contact"
    path.mkdir(parents=True, exist_ok=True)
    for child in path.iterdir():
        if child.is_dir() and not child.is_symlink():
            shutil.rmtree(child)
        else:
            child.unlink()
    if any(path.iterdir()):
        raise RuntimeError(f"Folder kontak {path} tak bisa dikosongkan.")
    return path


def build_options(
    *,
    started: bool,
    claude_session_id: str,
    model: str | None,
    effort: str | None,
    append_prompt: str | None,
    mcp_servers: dict | None = None,
    cwd: str | None = None,
    tools: list[str] | None = None,
    isolated: bool = False,
    auth_env: dict | None = None,
) -> ClaudeAgentOptions:
    if isolated:
        cwd = str(contact_dir())
        tools = []
        mcp_servers = None
        model = config.ISOLATED_MODEL
        effort = None
    kwargs: dict = {
        # cwd default = workspace "rumah" asisten (bukan root repo) — kesadaran atas
        # repo/kerjaan lewat tool dlabsos + MCP, bukan cwd. Caller boleh override (mis.
        # Planner DCode kirim cwd project/worktree supaya Claude bisa baca codebase-nya
        # langsung lewat tool Read/Glob/Grep).
        "cwd": cwd or str(config.WORKSPACE_DIR),
        "permission_mode": "bypassPermissions",
        # "project"/"local" dikecualikan (cuma "user" yang dimuat) — mencegah .claude/
        # settings*.json PROJECT ikut termuat kalau suatu saat WORKSPACE_DIR balik nested di
        # repo manapun. CATATAN: ini TIDAK mencegah CLAUDE.md/AutoMem ikut ke-load — itu
        # diresolve CLI dari root git terdekat ke cwd, bukan dari setting_sources. Fix
        # sebenarnya utk itu = WORKSPACE_DIR di luar git repo mana pun (lihat config.py).
        "setting_sources": ["user"],
        # Skill koleksi USER (punya akun Claude Code pribadi — frontend-design, skill-creator,
        # dataviz, dll) tidak relevan buat asisten personal ini & ikut kebawa via
        # setting_sources=["user"]. [] = sembunyikan semua dari listing (~2.4k token/giliran),
        # skill tetap ada di disk kalau nanti mau diaktifkan lagi.
        "skills": [],
        # Set dasar tool bawaan — default (tanpa opsi ini) ngasih SEMUA tool CLI termasuk
        # Agent/Workflow/ReportFindings/ScheduleWakeup (orkestrasi multi-agent & code-review),
        # Bash/Skill/ToolSearch (belum kepakai — kerja asisten ini kebanyakan lewat MCP
        # `dlabs`/dwebenv + baca-tulis file .md). Disempitkan ke minimum: Read/Write/Edit
        # untuk MEMORY.md + scratch file di workspace. Longgarkan lagi kalau kebutuhan
        # asisten berubah (mis. butuh Bash atau Skill tertentu).
        "tools": tools if tools is not None else ["Read", "Write", "Edit"],
        # SDK menambahkan prefix "--" sendiri ke key extra_args (lihat
        # subprocess_cli.py::f"--{flag}") — key di sini TIDAK boleh sudah pakai "--".
        "extra_args": {"dangerously-skip-permissions": None},
    }
    if config.CLAUDE_CLI_PATH:
        kwargs["cli_path"] = config.CLAUDE_CLI_PATH
    if model:
        kwargs["model"] = model
    if effort:
        kwargs["effort"] = effort
    if append_prompt:
        # String mentah MENIMPA TOTAL system prompt Claude Code (termasuk semua panduan
        # bawaan soal cara pakai tools/skills) — dipilih demi hemat token, karena preset
        # "claude_code" itu sendiri besar. Konsekuensinya: asisten bisa salah pakai
        # tools/MCP dibanding kalau preset penuh dipakai; itu tradeoff yang diketahui.
        kwargs["system_prompt"] = append_prompt
    if mcp_servers:
        kwargs["mcp_servers"] = mcp_servers
    if auth_env:
        # Disuntik per-koneksi, bukan lewat env proses — lihat auth.py soal kenapa.
        kwargs["env"] = dict(auth_env)
    if isolated:
        # Tanpa strict CLI tetap memuat MCP tingkat user (~/.claude.json, konektor claude.ai).
        kwargs["strict_mcp_config"] = True
        kwargs["setting_sources"] = []
        kwargs["env"] = {**kwargs.get("env", {}), **ISOLATED_ENV}
        # --restricted menolak `@berkas` di luar cwd, dan CLI menolaknya bila digabung bypassPermissions.
        kwargs["permission_mode"] = "default"
        kwargs["extra_args"] = {"restricted": None}
        kwargs["max_budget_usd"] = config.ISOLATED_MAX_BUDGET_USD

    # started=True → sesi sudah pernah jalan sebelumnya (di proses aichatd manapun, termasuk
    # sebelum restart) → resume transcript yang tersimpan CLI. started=False → sesi baru,
    # assign claude_session_id eksplisit supaya baris berikutnya bisa di-resume.
    if started:
        kwargs["resume"] = claude_session_id
    else:
        kwargs["session_id"] = claude_session_id

    return ClaudeAgentOptions(**kwargs)


MISSING_TRANSCRIPT_MARKER = "No conversation found with session ID"


async def _connect(options_kwargs: dict) -> ClaudeSDKClient:
    client = ClaudeSDKClient(options=build_options(**options_kwargs))
    try:
        await client.connect()
    except Exception:
        try:
            await client.disconnect()
        except Exception:
            pass
        raise
    return client


async def new_client(**options_kwargs) -> ClaudeSDKClient:
    try:
        return await _connect(options_kwargs)
    except Exception as exc:
        # Transcript bisa hilang (dibersihkan CLI atau sesi dibuat di mesin lain); mulai sesi baru dengan id yang sama.
        if not options_kwargs.get("started") or MISSING_TRANSCRIPT_MARKER not in str(exc):
            raise
    return await _connect({**options_kwargs, "started": False})


async def run_turn(client: ClaudeSDKClient, text: str) -> tuple[str, float, dict]:
    """Kirim satu pesan, kembalikan (reply, cost_usd, usage). `usage` = dict token
    input/output giliran ini (ResultMessage.usage, format asli Anthropic API — lihat
    main.py utk field yang diambil). Lempar ClaudeTurnError kalau is_error."""
    await client.query(text)

    reply = ""
    cost_usd = 0.0
    usage: dict = {}
    got_result = False

    # Sengaja TIDAK `break` di tengah iterasi — dokumentasi resmi claude_agent_sdk warning
    # ini bisa menyebabkan masalah cleanup asyncio. Biarkan iterasi selesai natural
    # (ResultMessage adalah event terakhir per giliran chat).
    async for message in client.receive_response():
        if isinstance(message, ResultMessage):
            got_result = True
            if message.is_error:
                raise ClaudeTurnError(message.result or "Claude Code CLI melaporkan error.")
            reply = message.result or ""
            cost_usd = float(message.total_cost_usd or 0)
            usage = message.usage or {}

    if not got_result:
        raise ClaudeTurnError("Tidak ada balasan dari Claude Code CLI.")

    return reply, cost_usd, usage
