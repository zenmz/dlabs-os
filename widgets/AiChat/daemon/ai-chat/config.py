"""Konfigurasi aichatd: load env (.env di folder ini) + resolve path binary `claude`."""
from __future__ import annotations

import logging
import os
import shutil
from pathlib import Path

logger = logging.getLogger("aichatd.config")

from dotenv import load_dotenv

BASE_DIR = Path(__file__).resolve().parent
load_dotenv(BASE_DIR / ".env")

# cwd untuk sesi Claude Agent SDK — root repo Laravel (server.test), bukan daemons/ai-chat/ sendiri.
# Konsisten dengan Process::path(base_path()) yang dipakai AiChatService lama: asisten ini
# "hidup" di root DLabsOS, bukan di-scope ke project tertentu.
#
# Daemon kini tinggal di daemons/ai-chat/ (dua level di bawah root), jadi BASE_DIR.parent saja
# akan menunjuk ke daemons/ — salah. Utamakan env LARAVEL_ROOT yang di-set plist launchd
# (eksplisit, tahan pindah folder), fallback ke dua level naik.
LARAVEL_ROOT = Path(os.environ.get("LARAVEL_ROOT") or BASE_DIR.parent.parent)

# Folder "rumah" asisten — SATU workspace khusus yang jadi cwd sesi Claude Agent SDK
# (bukan lagi root repo Laravel). Di sini asisten menyimpan MEMORY.md/IDENTITY.md + scratch
# file miliknya sendiri, terpisah dari kode repo.
#
# HARUS di luar repo server.test (bukan storage/app/...) — Claude Code CLI meresolve
# "project" untuk AutoMem/CLAUDE.md dengan jalan ke atas dari cwd sampai ketemu root git
# terdekat, BUKAN dari cwd literal. Kalau workspace ini masih nested di dalam repo, CLI
# selalu ketemu .git server.test dan menarik CLAUDE.md + AutoMem repo ini (punya sesi coding
# lain, tidak relevan) ke SETIAP giliran chat asisten. Flag --setting-sources=user tidak
# mencegah ini — itu bukan yang mengontrol resolusi project root.
# Overridable lewat env AICHAT_WORKSPACE bila mau taruh di lokasi lain (tetap harus di luar
# repo mana pun demi konsistensi perilaku ini).
WORKSPACE_DIR = Path(
    os.environ.get("AICHAT_WORKSPACE") or (Path.home() / ".dlabsos/ai-chat/workspace")
)
WORKSPACE_DIR.mkdir(parents=True, exist_ok=True)

# Path DB Laravel — dipakai tool `recall` (dlabsos MCP) untuk cari transcript lintas sesi
# langsung dari SQLite (read-only), tanpa callback ke Laravel (hindari worker Octane kedua).
DATABASE_PATH = Path(
    os.environ.get("AICHAT_DATABASE") or (LARAVEL_ROOT / "database/database.sqlite")
)

CLAUDE_CODE_OAUTH_TOKEN = os.environ.get("CLAUDE_CODE_OAUTH_TOKEN", "")

# Idle TTL untuk eviction sesi. Env kosong/tidak diset → pakai default 1800s (bukan 0,
# yang diam-diam mematikan eviction — footgun lama `... or "0"`). Env harus di-set eksplisit
# ke "0" untuk sengaja menonaktifkan eviction; kalau begitu, log warning supaya jelas.
_IDLE_TTL_DEFAULT = 1800
_raw_idle_ttl = os.environ.get("AICHATD_IDLE_TTL_SECONDS", "").strip()
if _raw_idle_ttl == "":
    IDLE_TTL_SECONDS = _IDLE_TTL_DEFAULT
else:
    try:
        IDLE_TTL_SECONDS = int(_raw_idle_ttl)
    except ValueError:
        logger.warning(
            "AICHATD_IDLE_TTL_SECONDS=%r bukan integer valid — fallback ke default %ds.",
            _raw_idle_ttl,
            _IDLE_TTL_DEFAULT,
        )
        IDLE_TTL_SECONDS = _IDLE_TTL_DEFAULT
if IDLE_TTL_SECONDS <= 0:
    logger.warning("AICHATD_IDLE_TTL_SECONDS<=0 — eviction sesi idle DINONAKTIFKAN.")

# Cap jumlah sesi hidup bersamaan. Lewat batas → evict LRU (last_used terlama) sebelum
# menambah sesi baru. Env kosong/invalid → default.
_MAX_SESSIONS_DEFAULT = 20
_raw_max_sessions = os.environ.get("AICHATD_MAX_SESSIONS", "").strip()
if _raw_max_sessions == "":
    MAX_SESSIONS = _MAX_SESSIONS_DEFAULT
else:
    try:
        MAX_SESSIONS = int(_raw_max_sessions)
    except ValueError:
        logger.warning(
            "AICHATD_MAX_SESSIONS=%r bukan integer valid — fallback ke default %d.",
            _raw_max_sessions,
            _MAX_SESSIONS_DEFAULT,
        )
        MAX_SESSIONS = _MAX_SESSIONS_DEFAULT

def _env_float(name: str, default: float) -> float:
    raw = os.environ.get(name, "").strip()
    try:
        return float(raw) if raw else default
    except ValueError:
        logger.warning("%s=%r bukan angka valid — fallback ke default %s.", name, raw, default)
        return default


# Sesi isolated (penjawab kontak P2P): model & --max-budget-usd ditentukan daemon, bukan request.
ISOLATED_MODEL = os.environ.get("AICHATD_ISOLATED_MODEL", "").strip() or "haiku"
ISOLATED_MAX_BUDGET_USD = _env_float("AICHATD_ISOLATED_MAX_BUDGET_USD", 0.05)

_WINDOWS = os.name == "nt"

# Windows installs `claude` as a .cmd shim, so the bare name alone never matches.
_CLI_NAMES = ("claude.cmd", "claude.exe", "claude.bat", "claude") if _WINDOWS else ("claude",)

if _WINDOWS:
    _appdata = os.environ.get("APPDATA", "")
    _local_appdata = os.environ.get("LOCALAPPDATA", "")
    _CANDIDATE_DIRS = [
        d
        for d in (
            os.path.join(_appdata, "npm") if _appdata else "",
            str(Path.home() / ".volta/bin"),
            str(Path.home() / ".bun/bin"),
            os.path.join(_local_appdata, "Programs", "claude") if _local_appdata else "",
        )
        if d
    ]
else:
    _CANDIDATE_DIRS = [
        "/opt/homebrew/bin",
        "/usr/local/bin",
        str(Path.home() / ".local/bin"),
        str(Path.home() / ".volta/bin"),
        str(Path.home() / ".bun/bin"),
        str(Path.home() / ".asdf/shims"),
    ]


def _nvm_bin_dirs() -> list[str]:
    nvm_dir = Path.home() / ".nvm/versions/node"
    if not nvm_dir.is_dir():
        return []
    return [str(p / "bin") for p in nvm_dir.iterdir() if p.is_dir()]


def _fnm_bin_dirs() -> list[str]:
    fnm_dir = Path.home() / ".local/share/fnm/node-versions"
    if not fnm_dir.is_dir():
        return []
    return [str(p / "installation/bin") for p in fnm_dir.iterdir() if p.is_dir()]


def resolve_claude_cli_path() -> str | None:
    """Cari binary `claude` — replikasi ringan AiConfigService::binaryPath()/detectBinary()
    (app/Services/AiConfigService.php) di sisi Python."""
    override = os.environ.get("CLAUDE_CLI_PATH", "").strip()
    if override and Path(override).is_file() and os.access(override, os.X_OK):
        return override

    search_dirs = [*_CANDIDATE_DIRS, *_nvm_bin_dirs(), *_fnm_bin_dirs()]
    enriched_path = os.pathsep.join([*search_dirs, os.environ.get("PATH", "")])

    found = shutil.which("claude", path=enriched_path)
    if found:
        return found

    for directory in search_dirs:
        for nama in _CLI_NAMES:
            candidate = Path(directory) / nama
            if candidate.is_file() and os.access(candidate, os.X_OK):
                return str(candidate)

    return None


CLAUDE_CLI_PATH = resolve_claude_cli_path()
