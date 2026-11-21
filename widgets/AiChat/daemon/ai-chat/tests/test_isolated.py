"""Isolated mode: runs under pytest or as `python tests/test_isolated.py`."""
from __future__ import annotations

import atexit
import os
import shutil
import sys
import tempfile
from pathlib import Path

DAEMON_DIR = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(DAEMON_DIR))
# config.py creates WORKSPACE_DIR on import; point it at a temp dir so the real assistant home is untouched
_TMP = tempfile.mkdtemp(prefix="aichatd-isolated-")
atexit.register(shutil.rmtree, _TMP, ignore_errors=True)
os.environ["AICHAT_WORKSPACE"] = str(Path(_TMP) / "workspace")

import claude_client  # noqa: E402
import config  # noqa: E402
from claude_agent_sdk._internal.transport.subprocess_cli import SubprocessCLITransport  # noqa: E402


def _options(**overrides):
    kwargs = dict(
        started=False,
        claude_session_id="00000000-0000-0000-0000-000000000001",
        model=None,
        effort=None,
        append_prompt="contact persona",
        mcp_servers={"dlabs": {"type": "http", "url": "http://127.0.0.1/mcp"}},
        cwd=str(Path(_TMP) / "repo"),
        tools=["Read", "Bash"],
        auth_env={"CLAUDE_CODE_OAUTH_TOKEN": "x"},
    )
    kwargs.update(overrides)
    return claude_client.build_options(**kwargs)


def _argv(opts) -> list[str]:
    transport = SubprocessCLITransport(prompt="hello", options=opts)
    transport._cli_path = "claude"
    return transport._build_command()


def _value_after(argv: list[str], flag: str) -> str:
    return argv[argv.index(flag) + 1]


def test_isolated_options():
    contact = config.WORKSPACE_DIR.parent / "contact"
    (contact / "leftover").mkdir(parents=True, exist_ok=True)
    (contact / "leftover" / "secret.txt").write_text("x")
    (contact / "notes.md").write_text("x")

    opts = _options(isolated=True, model="opus", effort="max")

    assert opts.tools == []
    assert opts.strict_mcp_config is True
    assert opts.setting_sources == []
    assert opts.skills == []
    assert not opts.mcp_servers
    assert opts.model == config.ISOLATED_MODEL == "haiku"
    assert opts.effort is None
    assert opts.max_budget_usd == config.ISOLATED_MAX_BUDGET_USD
    assert opts.permission_mode == "default"
    assert opts.extra_args == {"restricted": None}
    assert opts.env["CLAUDE_CODE_DISABLE_AUTO_MEMORY"] == "1"
    assert opts.env["CLAUDE_CODE_DISABLE_CLAUDE_MDS"] == "1"
    assert opts.env["CLAUDE_CODE_OAUTH_TOKEN"] == "x"
    assert Path(opts.cwd) == contact
    assert list(contact.iterdir()) == []


def test_isolated_argv():
    argv = _argv(_options(isolated=True))

    assert _value_after(argv, "--tools") == ""
    assert "--strict-mcp-config" in argv
    assert "--setting-sources=" in argv
    assert "--restricted" in argv
    assert "--dangerously-skip-permissions" not in argv
    assert _value_after(argv, "--permission-mode") != "bypassPermissions"
    assert "bypassPermissions" not in argv
    assert _value_after(argv, "--model") == "haiku"
    assert float(_value_after(argv, "--max-budget-usd")) == config.ISOLATED_MAX_BUDGET_USD
    assert "--mcp-config" not in argv
    assert "--effort" not in argv
    assert not any(a.startswith("--setting-sources=") and a != "--setting-sources=" for a in argv)


def test_default_stays_user_assistant():
    opts = _options()
    argv = _argv(opts)

    assert opts.tools == ["Read", "Bash"]
    assert opts.setting_sources == ["user"]
    assert not opts.strict_mcp_config
    assert opts.max_budget_usd is None
    assert "CLAUDE_CODE_DISABLE_AUTO_MEMORY" not in opts.env
    assert "--strict-mcp-config" not in argv
    assert "--restricted" not in argv
    assert "--dangerously-skip-permissions" in argv
    assert "--setting-sources=user" in argv
    assert "--mcp-config" in argv


def _rejects(request_cls, **fields) -> bool:
    import pydantic

    try:
        request_cls(**fields)
    except pydantic.ValidationError:
        return True
    return False


def test_request_rejects_unknown_fields():
    from main import IsolatedMessageRequest, MessageRequest

    assert _rejects(MessageRequest, text="x", isolated=True)
    assert _rejects(MessageRequest, text="x", strict_mcp=True)
    assert IsolatedMessageRequest(text="x", started=True, append_prompt="p").started is True
    for field in ("model", "effort", "tools", "cwd", "mcp_servers", "isolated"):
        assert _rejects(IsolatedMessageRequest, text="x", **{field: "value"}), field


def test_session_cannot_switch_mode():
    import asyncio

    import session_manager

    class FakeClient:
        async def disconnect(self):
            pass

    async def fake_new_client(**kwargs):
        return FakeClient()

    async def scenario():
        original = session_manager.claude_client.new_client
        session_manager.claude_client.new_client = fake_new_client
        try:
            manager = session_manager.SessionManager()
            common = dict(started=False, model=None, effort=None, append_prompt=None)
            await manager.get_or_create("session-1", isolated=True, **common)
            try:
                await manager.get_or_create("session-1", isolated=False, **common)
            except session_manager.SessionModeConflict:
                return True
            return False
        finally:
            session_manager.claude_client.new_client = original

    assert asyncio.run(scenario())


def test_isolated_route_and_409_on_mode_mismatch():
    from fastapi.testclient import TestClient

    import main

    captured = []

    class FakeClient:
        async def disconnect(self):
            pass

    async def fake_new_client(**kwargs):
        captured.append(kwargs)
        return FakeClient()

    async def fake_run_turn(client, text):
        return "answer", 0.0, {}

    saved = (main.config.CLAUDE_CLI_PATH, main.claude_client.new_client, main.claude_client.run_turn)
    main.config.CLAUDE_CLI_PATH = "claude"
    main.claude_client.new_client = fake_new_client
    main.claude_client.run_turn = fake_run_turn
    try:
        http = TestClient(main.app)
        assert http.post("/v1/sessions/s-x/messages", json={"text": "x", "isolated": True}).status_code == 422
        assert http.post("/v1/sessions/s-x/isolated-messages", json={"text": "x", "model": "opus"}).status_code == 422

        ok = http.post("/v1/sessions/s-iso/isolated-messages", json={"text": "x", "append_prompt": "p"})
        assert ok.status_code == 200 and ok.json()["reply"] == "answer"
        assert captured[-1]["isolated"] is True
        assert captured[-1]["mcp_servers"] is None and captured[-1]["tools"] is None

        assert http.post("/v1/sessions/s-iso/messages", json={"text": "x"}).status_code == 409
        assert "isolated" in http.get("/healthz").json()["features"]
    finally:
        main.config.CLAUDE_CLI_PATH, main.claude_client.new_client, main.claude_client.run_turn = saved


def test_isolated_keeps_only_the_scoped_agent_server():
    scoped = claude_client.scoped_mcp_server("http://127.0.0.1:5758/mcp/agent", "tok")
    opts = _options(isolated=True, mcp_servers=scoped)
    assert list(opts.mcp_servers) == ["scope"]
    assert opts.mcp_servers["scope"]["headers"]["Authorization"] == "Bearer tok"
    assert opts.allowed_tools == ["mcp__scope"]
    assert opts.tools == []

    mixed = _options(isolated=True, mcp_servers={**scoped, "dlabs": {"type": "http", "url": "http://127.0.0.1/mcp/dlabs"}})
    assert not mixed.mcp_servers and not mixed.allowed_tools


def test_scoped_server_must_be_loopback_agent_endpoint():
    for url in ("http://evil.test/mcp/agent", "https://127.0.0.1/mcp/agent", "http://127.0.0.1:5758/mcp/dlabs"):
        try:
            claude_client.scoped_mcp_server(url, "tok")
        except ValueError:
            continue
        raise AssertionError(f"{url} was accepted")


def test_failed_turn_reports_its_cost_and_budget_flag():
    import asyncio

    from claude_agent_sdk import ResultMessage
    from fastapi.testclient import TestClient

    import main

    class FakeClient:
        async def query(self, text):
            pass

        async def receive_response(self):
            yield ResultMessage(subtype="error_max_budget_usd", duration_ms=1, duration_api_ms=1, is_error=False,
                                num_turns=1, session_id="s", total_cost_usd=0.06)

        async def disconnect(self):
            pass

    try:
        asyncio.run(claude_client.run_turn(FakeClient(), "x"))
        raise AssertionError("budget result was accepted")
    except claude_client.ClaudeTurnError as exc:
        assert exc.cost_usd == 0.06 and exc.budget_exceeded

    async def fake_new_client(**kwargs):
        return FakeClient()

    saved = (main.config.CLAUDE_CLI_PATH, main.claude_client.new_client)
    main.config.CLAUDE_CLI_PATH = "claude"
    main.claude_client.new_client = fake_new_client
    try:
        res = TestClient(main.app).post("/v1/sessions/s-budget/isolated-messages", json={"text": "x"})
        assert res.status_code == 422
        assert res.json()["cost_usd"] == 0.06 and res.json()["budget_exceeded"] is True
    finally:
        main.config.CLAUDE_CLI_PATH, main.claude_client.new_client = saved


def test_owner_session_gets_the_write_guard_only_with_a_loopback_state_url():
    url = claude_client.peer_state_url("http://127.0.0.1:5758/api/ai-chat/chat-1/state")
    opts = _options(peer_state=url)
    matchers = opts.hooks["PreToolUse"]
    assert matchers[0].matcher == claude_client.WRITE_TOOLS
    assert "MultiEdit" in matchers[0].matcher and "NotebookEdit" in matchers[0].matcher
    assert not _options().hooks
    assert not _options(isolated=True, peer_state=url).hooks
    for bad in ("http://evil.test/api/ai-chat/x/state", "https://127.0.0.1/api/ai-chat/x/state", "http://127.0.0.1/api/ai-chat/x/state/../../memory"):
        try:
            claude_client.peer_state_url(bad)
        except ValueError:
            continue
        raise AssertionError(f"{bad} was accepted")


def test_write_guard_denies_when_the_chat_holds_member_data_or_the_state_is_unknown():
    import asyncio

    saved = claude_client.fetch_peer_data
    try:
        for answer, denied in ((False, False), (True, True), (RuntimeError("down"), True)):
            def fake(url, answer=answer):
                if isinstance(answer, Exception):
                    raise answer
                return answer

            claude_client.fetch_peer_data = fake
            out = asyncio.run(claude_client.write_guard("http://127.0.0.1/api/ai-chat/c/state")({"tool_name": "Write"}, "t-1", None))
            decision = out.get("hookSpecificOutput", {}).get("permissionDecision")
            assert (decision == "deny") is denied, (answer, out)
    finally:
        claude_client.fetch_peer_data = saved


def test_messages_route_rejects_a_non_loopback_state_url():
    from fastapi.testclient import TestClient

    import main

    saved = main.config.CLAUDE_CLI_PATH
    main.config.CLAUDE_CLI_PATH = "claude"
    try:
        res = TestClient(main.app).post("/v1/sessions/s-own/messages", json={"text": "x", "peer_state_url": "http://evil.test/api/ai-chat/x/state"})
        assert res.status_code == 422
    finally:
        main.config.CLAUDE_CLI_PATH = saved


if __name__ == "__main__":
    for name, fn in list(globals().items()):
        if name.startswith("test_") and callable(fn):
            fn()
            print(f"ok {name}")
