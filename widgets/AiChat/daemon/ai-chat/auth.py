"""Credential source for the `claude` CLI: macOS login (Keychain) first, .env CLAUDE_CODE_OAUTH_TOKEN only as fallback.

The CLI ranks the token above the Keychain login, so config.py pops it from os.environ and
env() injects it per connection after activate_fallback().
"""
from __future__ import annotations

import getpass
import logging
import os
from pathlib import Path

import config

logger = logging.getLogger("aichatd.auth")

# CLI wording when it fails to READ credentials (e.g. Keychain ACL no longer lets the binary decrypt), as opposed to the server rejecting them
_CREDENTIAL_ERROR_MARKERS = ("not logged in", "login expired", "please run /login")

_fallback_active = False


def is_credential_error(message: str) -> bool:
    lowered = message.lower()
    return any(marker in lowered for marker in _CREDENTIAL_ERROR_MARKERS)


def token_configured() -> bool:
    return bool(config.CLAUDE_CODE_OAUTH_TOKEN)


def mode() -> str:
    if _fallback_active:
        return "fallback_token"
    # Windows has no Keychain; the CLI uses its own credential store there
    return "cli_login" if os.name == "nt" else "keychain"


def env() -> dict[str, str]:
    """Extra env for the CLI subprocess: user identity (always) plus the fallback token (when active)."""
    extra = _identity_env()
    if _fallback_active:
        extra["CLAUDE_CODE_OAUTH_TOKEN"] = config.CLAUDE_CODE_OAUTH_TOKEN
    return extra


def _identity_env() -> dict[str, str]:
    """`claude` looks up Keychain credentials by USER, so an empty USER makes it report "Not logged in".

    drunnerd builds the child env from scratch, so USER/HOME may genuinely be absent."""
    extra: dict[str, str] = {}
    # Windows uses different variable names; nothing there reads USER/HOME.
    user_var, home_var = ("USERNAME", "USERPROFILE") if os.name == "nt" else ("USER", "HOME")
    if not os.environ.get(user_var):
        extra[user_var] = _user_name()
    if not os.environ.get(home_var):
        extra[home_var] = str(Path.home())
    return extra


def _user_name() -> str:
    # getpass falls back to `pwd` when every user env var is empty, and `pwd` does not exist on Windows
    # (drunnerd children hit exactly that); the home folder name is the last resort
    try:
        return getpass.getuser()
    except Exception:
        return Path.home().name


def activate_fallback(reason: str) -> bool:
    """False = nothing to do: no fallback token configured, or already active."""
    global _fallback_active
    if _fallback_active or not token_configured():
        return False
    _fallback_active = True
    logger.warning(
        "CLI login credentials unreadable (%s); switching to CLAUDE_CODE_OAUTH_TOKEN from .env. "
        "The CLI login is unused while this is active; restore it with `claude login` in a terminal.",
        reason,
    )
    return True
