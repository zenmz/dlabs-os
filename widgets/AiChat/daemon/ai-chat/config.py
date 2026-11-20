"""aichatd configuration: loads .env from this folder and resolves the `claude` binary path."""
from __future__ import annotations

import logging
import os
import shutil
from pathlib import Path

logger = logging.getLogger("aichatd.config")

from dotenv import load_dotenv

BASE_DIR = Path(__file__).resolve().parent
load_dotenv(BASE_DIR / ".env")

# LARAVEL_ROOT (set by the runner) wins; the fallback walks two levels up from the daemon folder
LARAVEL_ROOT = Path(os.environ.get("LARAVEL_ROOT") or BASE_DIR.parent.parent)

# Assistant home (cwd of the SDK session, holds MEMORY.md/IDENTITY.md). Must live outside any git repo:
# the CLI resolves the project root by walking up from cwd to the nearest .git, which would pull that
# repo's CLAUDE.md + AutoMem into every chat turn; --setting-sources=user does not prevent it.
WORKSPACE_DIR = Path(
    os.environ.get("AICHAT_WORKSPACE") or (Path.home() / ".dlabsos/ai-chat/workspace")
)
WORKSPACE_DIR.mkdir(parents=True, exist_ok=True)

# read-only SQLite access for the `recall` tool, avoiding a callback into Laravel (a second Octane worker)
DATABASE_PATH = Path(
    os.environ.get("AICHAT_DATABASE") or (LARAVEL_ROOT / "database/database.sqlite")
)

CLAUDE_CODE_OAUTH_TOKEN = os.environ.get("CLAUDE_CODE_OAUTH_TOKEN", "")

# empty/unset uses the default; eviction is disabled only by setting "0" explicitly
_IDLE_TTL_DEFAULT = 1800
_raw_idle_ttl = os.environ.get("AICHATD_IDLE_TTL_SECONDS", "").strip()
if _raw_idle_ttl == "":
    IDLE_TTL_SECONDS = _IDLE_TTL_DEFAULT
else:
    try:
        IDLE_TTL_SECONDS = int(_raw_idle_ttl)
    except ValueError:
        logger.warning(
            "AICHATD_IDLE_TTL_SECONDS=%r is not a valid integer; falling back to default %ds.",
            _raw_idle_ttl,
            _IDLE_TTL_DEFAULT,
        )
        IDLE_TTL_SECONDS = _IDLE_TTL_DEFAULT
if IDLE_TTL_SECONDS <= 0:
    logger.warning("AICHATD_IDLE_TTL_SECONDS<=0: idle session eviction DISABLED.")

# cap on concurrent sessions; beyond it the LRU session is evicted first
_MAX_SESSIONS_DEFAULT = 20
_raw_max_sessions = os.environ.get("AICHATD_MAX_SESSIONS", "").strip()
if _raw_max_sessions == "":
    MAX_SESSIONS = _MAX_SESSIONS_DEFAULT
else:
    try:
        MAX_SESSIONS = int(_raw_max_sessions)
    except ValueError:
        logger.warning(
            "AICHATD_MAX_SESSIONS=%r is not a valid integer; falling back to default %d.",
            _raw_max_sessions,
            _MAX_SESSIONS_DEFAULT,
        )
        MAX_SESSIONS = _MAX_SESSIONS_DEFAULT

def _env_float(name: str, default: float) -> float:
    raw = os.environ.get(name, "").strip()
    try:
        return float(raw) if raw else default
    except ValueError:
        logger.warning("%s=%r is not a valid number; falling back to default %s.", name, raw, default)
        return default


# isolated sessions (P2P contact answerer): the daemon, not the request, picks model and --max-budget-usd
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
    """Find the `claude` binary; a light Python mirror of AiConfigService::binaryPath()/detectBinary()."""
    override = os.environ.get("CLAUDE_CLI_PATH", "").strip()
    if override and Path(override).is_file() and os.access(override, os.X_OK):
        return override

    search_dirs = [*_CANDIDATE_DIRS, *_nvm_bin_dirs(), *_fnm_bin_dirs()]
    enriched_path = os.pathsep.join([*search_dirs, os.environ.get("PATH", "")])

    found = shutil.which("claude", path=enriched_path)
    if found:
        return found

    for directory in search_dirs:
        for name in _CLI_NAMES:
            candidate = Path(directory) / name
            if candidate.is_file() and os.access(candidate, os.X_OK):
                return str(candidate)

    return None


CLAUDE_CLI_PATH = resolve_claude_cli_path()
