"""Sumber kredensial CLI `claude`: login macOS (Keychain) sebagai sumber utama, token
CLAUDE_CODE_OAUTH_TOKEN di .env hanya cadangan saat Keychain tak terbaca CLI.

Peran cadangan itu ditegakkan DI SINI, bukan oleh CLI: precedence bawaan CLI menaruh
CLAUDE_CODE_OAUTH_TOKEN di atas login Keychain, jadi token yang menempel di env proses akan
merebut peran sumber utama. Karena itu config.py mem-pop token dari os.environ, dan token
baru disuntikkan per-koneksi lewat env() setelah activate_fallback().
"""
from __future__ import annotations

import getpass
import logging
import os
from pathlib import Path

import config

logger = logging.getLogger("aichatd.auth")

# Kalimat yang dipakai CLI saat gagal MEMBACA kredensial — beda dari kredensial yang ditolak
# server. Kasus nyata: ACL item Keychain tak lagi mengizinkan binary CLI mendekripsinya.
_CREDENTIAL_ERROR_MARKERS = ("not logged in", "login expired", "please run /login")

_fallback_active = False


def is_credential_error(message: str) -> bool:
    lowered = message.lower()
    return any(marker in lowered for marker in _CREDENTIAL_ERROR_MARKERS)


def token_configured() -> bool:
    return bool(config.CLAUDE_CODE_OAUTH_TOKEN)


def mode() -> str:
    return "fallback_token" if _fallback_active else "keychain"


def env() -> dict[str, str]:
    """Env tambahan untuk subprocess CLI: identitas user (selalu) + token cadangan (kalau aktif)."""
    extra = _identity_env()
    if _fallback_active:
        extra["CLAUDE_CODE_OAUTH_TOKEN"] = config.CLAUDE_CODE_OAUTH_TOKEN
    return extra


def _identity_env() -> dict[str, str]:
    """`claude` mencari kredensial Keychain lewat `security find-generic-password -a <user>`,
    jadi USER yang kosong membuatnya melapor "Not logged in" walau login macOS-nya sehat.
    drunnerd membangun env anak dari nol (tanpa os.environ), jadi USER/HOME bisa memang absen."""
    extra: dict[str, str] = {}
    if not os.environ.get("USER"):
        extra["USER"] = getpass.getuser()
    if not os.environ.get("HOME"):
        extra["HOME"] = str(Path.home())
    return extra


def activate_fallback(reason: str) -> bool:
    """False = tak ada yang bisa dilakukan: token cadangan tak diisi, atau sudah aktif."""
    global _fallback_active
    if _fallback_active or not token_configured():
        return False
    _fallback_active = True
    logger.warning(
        "Kredensial Keychain tak terbaca CLI (%s) — pindah ke CLAUDE_CODE_OAUTH_TOKEN dari .env. "
        "Selama ini aktif, login macOS tidak dipakai; pulihkan dengan `claude login` di Terminal.",
        reason,
    )
    return True
