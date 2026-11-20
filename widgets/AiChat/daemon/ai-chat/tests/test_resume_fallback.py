"""Resume sesi yang transcript-nya hilang: jalan dengan pytest maupun `python tests/test_resume_fallback.py`."""
from __future__ import annotations

import asyncio
import atexit
import os
import shutil
import sys
import tempfile
from pathlib import Path

DAEMON_DIR = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(DAEMON_DIR))
_TMP = tempfile.mkdtemp(prefix="aichatd-resume-")
atexit.register(shutil.rmtree, _TMP, ignore_errors=True)
os.environ["AICHAT_WORKSPACE"] = str(Path(_TMP) / "workspace")

import claude_client  # noqa: E402

SESSION_ID = "dd578839-9dca-438b-9bdb-80f0f36009a7"


def _with_fake_connect(fake):
    saved = claude_client._connect
    claude_client._connect = fake
    return saved


def test_missing_transcript_starts_new_session_with_same_id():
    calls = []

    async def fake_connect(kwargs):
        calls.append(kwargs)
        if kwargs["started"]:
            raise RuntimeError(f"{claude_client.MISSING_TRANSCRIPT_MARKER}: {SESSION_ID}")
        return "client-baru"

    saved = _with_fake_connect(fake_connect)
    try:
        client = asyncio.run(claude_client.new_client(started=True, claude_session_id=SESSION_ID))
    finally:
        claude_client._connect = saved

    assert client == "client-baru"
    assert [c["started"] for c in calls] == [True, False]
    assert calls[-1]["claude_session_id"] == SESSION_ID


def test_other_connect_errors_are_not_swallowed():
    calls = []

    async def fake_connect(kwargs):
        calls.append(kwargs)
        raise RuntimeError("Command failed with exit code 1")

    saved = _with_fake_connect(fake_connect)
    try:
        try:
            asyncio.run(claude_client.new_client(started=True, claude_session_id=SESSION_ID))
            raise AssertionError("error harus diteruskan")
        except RuntimeError as exc:
            assert "exit code 1" in str(exc)
    finally:
        claude_client._connect = saved

    assert len(calls) == 1


def test_connect_failure_returns_error_key_to_laravel():
    from fastapi.testclient import TestClient

    import main

    async def failing_new_client(**kwargs):
        raise RuntimeError("CLI tidak bisa start")

    saved = (main.config.CLAUDE_CLI_PATH, main.claude_client.new_client)
    main.config.CLAUDE_CLI_PATH = "claude"
    main.claude_client.new_client = failing_new_client
    try:
        response = TestClient(main.app).post("/v1/sessions/s-gagal/messages", json={"text": "x"})
    finally:
        main.config.CLAUDE_CLI_PATH, main.claude_client.new_client = saved

    assert response.status_code == 500
    assert "CLI tidak bisa start" in response.json()["error"]


if __name__ == "__main__":
    for name, fn in list(globals().items()):
        if name.startswith("test_") and callable(fn):
            fn()
            print(f"ok {name}")
