"""Model list from the CLI initialize result: runs under pytest or as `python tests/test_models.py`."""
from __future__ import annotations

import atexit
import os
import shutil
import sys
import tempfile
from pathlib import Path

DAEMON_DIR = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(DAEMON_DIR))
_TMP = tempfile.mkdtemp(prefix="aichatd-models-")
atexit.register(shutil.rmtree, _TMP, ignore_errors=True)
os.environ["AICHAT_WORKSPACE"] = str(Path(_TMP) / "workspace")

import claude_client  # noqa: E402

INFO = {
    "models": [
        {"value": "opus[1m]", "displayName": "Opus", "description": "Opus 4.8", "supportedEffortLevels": ["low", "max"]},
        {"value": "haiku", "displayName": "Haiku", "description": "Haiku 4.5"},
        {"displayName": "no value"},
    ]
}


def test_server_info_is_reshaped():
    assert claude_client.models_from_server_info(INFO) == [
        {"id": "opus[1m]", "name": "Opus", "desc": "Opus 4.8", "efforts": ["low", "max"]},
        {"id": "haiku", "name": "Haiku", "desc": "Haiku 4.5", "efforts": []},
    ]
    assert claude_client.models_from_server_info(None) == []
    assert claude_client.models_from_server_info({"commands": []}) == []


def test_route_caches_until_invalidate():
    from fastapi.testclient import TestClient

    import main

    calls = []

    async def fake_probe(auth_env=None):
        calls.append(1)
        return claude_client.models_from_server_info(INFO)

    saved = (main.config.CLAUDE_CLI_PATH, main.claude_client.probe_models)
    main.config.CLAUDE_CLI_PATH = "claude"
    main.claude_client.probe_models = fake_probe
    main._models = None
    main._models_empty_until = 0.0
    try:
        http = TestClient(main.app)
        first = http.get("/v1/models").json()["models"]
        assert [m["id"] for m in first] == ["opus[1m]", "haiku"]
        http.get("/v1/models")
        assert len(calls) == 1
        http.post("/v1/invalidate")
        http.get("/v1/models")
        assert len(calls) == 2
        assert "models" in http.get("/healthz").json()["features"]
    finally:
        main.config.CLAUDE_CLI_PATH, main.claude_client.probe_models = saved
        main._models = None


def test_empty_answer_is_held_until_invalidate():
    from fastapi.testclient import TestClient

    import main

    calls = []

    async def fake_probe(auth_env=None):
        calls.append(1)
        return []

    saved = (main.config.CLAUDE_CLI_PATH, main.claude_client.probe_models)
    main.config.CLAUDE_CLI_PATH = "claude"
    main.claude_client.probe_models = fake_probe
    main._models = None
    main._models_empty_until = 0.0
    try:
        http = TestClient(main.app)
        assert http.get("/v1/models").json() == {"models": []}
        http.get("/v1/models")
        # an empty answer is held for a minute; invalidate clears it
        assert len(calls) == 1
        http.post("/v1/invalidate")
        http.get("/v1/models")
        assert len(calls) == 2
    finally:
        main.config.CLAUDE_CLI_PATH, main.claude_client.probe_models = saved
        main._models = None


def test_probe_failure_is_502():
    from fastapi.testclient import TestClient

    import main

    async def boom(auth_env=None):
        raise RuntimeError("cli died")

    saved = (main.config.CLAUDE_CLI_PATH, main.claude_client.probe_models)
    main.config.CLAUDE_CLI_PATH = "claude"
    main.claude_client.probe_models = boom
    main._models = None
    main._models_empty_until = 0.0
    try:
        assert TestClient(main.app).get("/v1/models").status_code == 502
        assert TestClient(main.app).get("/v1/models").json() == {"models": []}
    finally:
        main.config.CLAUDE_CLI_PATH, main.claude_client.probe_models = saved
        main._models_empty_until = 0.0


if __name__ == "__main__":
    for name, fn in list(globals().items()):
        if name.startswith("test_") and callable(fn):
            fn()
            print(f"ok {name}")
