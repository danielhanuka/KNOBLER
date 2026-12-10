from __future__ import annotations

from contextlib import redirect_stdout
from datetime import datetime, timezone
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

CONNECTOR_ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(CONNECTOR_ROOT))

from cli import main as cli_main  # noqa: E402
from knobler_connectors import ConnectorService, IntegrationState, StateStore  # noqa: E402
import knobler_connectors.filesystem as filesystem_module  # noqa: E402


FIXED_TIME = lambda: datetime(2026, 12, 6, 12, 0, 0, tzinfo=timezone.utc)


class ConnectorTestCase(unittest.TestCase):
    def setUp(self) -> None:
        self.temporary = tempfile.TemporaryDirectory(prefix="knobler-connectors-test-")
        self.base = Path(self.temporary.name)
        self.files = self.base / "files"
        self.files.mkdir()
        (self.files / "hello.txt").write_text("שלום\n", encoding="utf-8")
        self.service = ConnectorService(self.base / "state", clock=FIXED_TIME)
        self.fixture_peer = CONNECTOR_ROOT.parent / "mcp" / "fixture_peer_server.py"

    def tearDown(self) -> None:
        self.temporary.cleanup()

    def configure_mcp(self, **overrides) -> None:
        settings = {
            "integration_id": "mcp-test",
            "command": [sys.executable, str(self.fixture_peer), "--mode", "2026-07-28"],
            "allowed_tools": ["fixture.echo", "fixture.absent"],
        }
        settings.update(overrides)
        self.service.configure_mcp(**settings)

    def test_filesystem_success_failure_and_persistent_display(self) -> None:
        state = self.service.configure_filesystem("filesystem-test", self.files)
        self.assertTrue(state["configured"])
        self.assertTrue(state["authenticated"])
        self.assertEqual(state["auth_status"], "not_required")
        self.assertIsNone(state["last_probe"])
        self.assertEqual(state["tested_operations"], [])
        self.assertIsNone(state["current_failure"])

        self.assertTrue(self.service.probe("filesystem-test")["ok"])
        permitted = self.service.execute(
            "filesystem-test", "read_text", {"path": "hello.txt"}
        )
        self.assertTrue(permitted["ok"])
        self.assertEqual(permitted["result"]["text"], "שלום\n")
        failed = self.service.execute(
            "filesystem-test", "read_text", {"path": "missing.txt"}
        )
        self.assertFalse(failed["ok"])
        self.assertEqual(failed["decision"], "permitted")

        reloaded = self.service.show("filesystem-test")[0]
        self.assertEqual(reloaded["last_probe"]["status"], "succeeded")
        self.assertEqual(len(reloaded["tested_operations"]), 2)
        self.assertEqual(reloaded["tested_operations"][0]["decision"], "permitted")
        self.assertEqual(reloaded["tested_operations"][0]["status"], "succeeded")
        self.assertEqual(reloaded["tested_operations"][1]["status"], "failed")
        self.assertEqual(reloaded["current_failure"]["code"], "not_found")
        self.assertEqual(reloaded["current_failure"]["operation"], "read_text")

    def test_filesystem_denies_absolute_parent_and_symlink_escapes(self) -> None:
        self.service.configure_filesystem("filesystem-test", self.files)
        outside = self.base / "outside.txt"
        outside.write_text("outside", encoding="utf-8")
        for path in (str(outside), "../outside.txt"):
            result = self.service.execute(
                "filesystem-test", "read_text", {"path": path}
            )
            self.assertFalse(result["ok"])
            self.assertEqual(result["decision"], "denied")
            self.assertEqual(result["failure"]["code"], "path_outside_root")
        link = self.files / "escape"
        try:
            link.symlink_to(outside)
        except (OSError, NotImplementedError) as error:
            self.skipTest(f"symlinks unavailable: {error}")
        result = self.service.execute(
            "filesystem-test", "read_text", {"path": "escape"}
        )
        self.assertFalse(result["ok"])
        self.assertEqual(result["failure"]["code"], "path_outside_root")

    def test_filesystem_symlink_swap_at_open_cannot_escape_root(self) -> None:
        self.service.configure_filesystem("filesystem-race", self.files)
        target = self.files / "victim.txt"
        target.write_text("inside", encoding="utf-8")
        outside = self.base / "outside.txt"
        outside.write_text("EXTERNAL SECRET", encoding="utf-8")
        original_open = filesystem_module.os.open
        swapped = False

        def racing_open(path, flags, mode=0o777, *, dir_fd=None):
            nonlocal swapped
            if dir_fd is not None and path == "victim.txt" and not swapped:
                target.unlink()
                target.symlink_to(outside)
                swapped = True
            return original_open(path, flags, mode, dir_fd=dir_fd)

        with patch.object(filesystem_module.os, "open", new=racing_open):
            result = self.service.execute(
                "filesystem-race", "read_text", {"path": "victim.txt"}
            )
        self.assertTrue(swapped)
        self.assertFalse(result["ok"])
        self.assertEqual(result["decision"], "denied")
        self.assertEqual(result["failure"]["code"], "path_outside_root")
        self.assertNotIn("EXTERNAL SECRET", repr(result))

    def test_filesystem_root_replacement_cannot_redirect_next_execution(self) -> None:
        self.service.configure_filesystem("filesystem-root-race", self.files)
        outside = self.base / "outside-root"
        outside.mkdir()
        (outside / "hello.txt").write_text("EXTERNAL SECRET", encoding="utf-8")
        self.files.rename(self.base / "held-root")
        self.files.symlink_to(outside, target_is_directory=True)

        result = self.service.execute(
            "filesystem-root-race", "read_text", {"path": "hello.txt"}
        )
        self.assertFalse(result["ok"])
        self.assertNotIn("EXTERNAL SECRET", repr(result))

    def test_success_clears_current_failure_but_retains_history(self) -> None:
        self.service.configure_filesystem("filesystem-test", self.files)
        self.service.execute("filesystem-test", "read_text", {"path": "missing.txt"})
        result = self.service.execute(
            "filesystem-test", "read_text", {"path": "hello.txt"}
        )
        self.assertTrue(result["ok"])
        self.assertIsNone(result["state"]["current_failure"])
        self.assertEqual(len(result["state"]["tested_operations"]), 2)

    def test_failed_probe_is_visible_and_success_clears_it(self) -> None:
        self.service.configure_filesystem("filesystem-test", self.files / "absent")
        failed = self.service.probe("filesystem-test")
        self.assertFalse(failed["ok"])
        self.assertEqual(failed["state"]["last_probe"]["status"], "failed")
        self.assertEqual(failed["state"]["current_failure"]["code"], "root_not_found")
        (self.files / "absent").mkdir()
        passed = self.service.probe("filesystem-test")
        self.assertTrue(passed["ok"])
        self.assertIsNone(passed["state"]["current_failure"])

    def test_mcp_success_failure_provenance_and_persistent_display(self) -> None:
        self.configure_mcp()
        probe = self.service.probe("mcp-test")
        self.assertTrue(probe["ok"])
        self.assertIn("2026-07-28", probe["state"]["last_probe"]["detail"])
        permitted = self.service.execute(
            "mcp-test",
            "call_tool",
            {"name": "fixture.echo", "arguments": {"message": "הצלחה"}},
        )
        self.assertTrue(permitted["ok"])
        self.assertTrue(permitted["result"]["tainted"])
        self.assertEqual(permitted["result"]["provenance"]["tool"], "fixture.echo")
        self.assertEqual(permitted["result"]["content"][0]["text"], "הצלחה")
        failed = self.service.execute(
            "mcp-test", "call_tool", {"name": "fixture.absent", "arguments": {}}
        )
        self.assertFalse(failed["ok"])
        self.assertEqual(failed["decision"], "permitted")
        self.assertEqual(failed["failure"]["code"], "mcp_remote_error")
        state = self.service.show("mcp-test")[0]
        self.assertEqual(len(state["tested_operations"]), 2)
        self.assertEqual(state["current_failure"]["code"], "mcp_remote_error")
        self.assertNotIn("unknown tool", state["current_failure"]["message"])

    def test_mcp_unlisted_tool_is_denied_before_process_start(self) -> None:
        self.configure_mcp(command=["definitely-not-a-real-mcp-binary"], allowed_tools=[])
        result = self.service.execute(
            "mcp-test", "call_tool", {"name": "fixture.echo", "arguments": {}}
        )
        self.assertFalse(result["ok"])
        self.assertEqual(result["decision"], "denied")
        self.assertEqual(result["failure"]["code"], "tool_not_allowed")

    def test_mcp_unpinned_peer_fails_probe_closed(self) -> None:
        self.configure_mcp(
            command=[sys.executable, str(self.fixture_peer), "--mode", "unpinned"]
        )
        result = self.service.probe("mcp-test")
        self.assertFalse(result["ok"])
        self.assertEqual(result["state"]["last_probe"]["status"], "failed")
        self.assertEqual(result["failure"]["code"], "unsupported_protocol")

    def test_mcp_timeout_is_recorded(self) -> None:
        self.configure_mcp(
            command=[sys.executable, "-c", "import time; time.sleep(30)"],
            timeout_seconds=0.1,
        )
        result = self.service.probe("mcp-test")
        self.assertFalse(result["ok"])
        self.assertEqual(result["failure"]["code"], "timeout")

    def test_mcp_unpinned_peer_never_receives_operation(self) -> None:
        marker = self.base / "marker"
        peer = (
            "import sys,json\n"
            "for line in sys.stdin:\n"
            " r=json.loads(line)\n"
            " if r['method']=='server/discover':\n"
            "  print(json.dumps({'jsonrpc':'2.0','id':r['id'],'result':{'supportedVersions':['2024-11-05']}}),flush=True)\n"
            " else:\n"
            "  open(%r,'w').write('x')\n"
            "  print(json.dumps({'jsonrpc':'2.0','id':r['id'],'result':{'content':[]}}),flush=True)\n"
        ) % str(marker)
        self.configure_mcp(command=[sys.executable, "-c", peer])
        result = self.service.execute("mcp-test", "call_tool", {"name": "fixture.echo", "arguments": {}})
        self.assertFalse(result["ok"])
        self.assertEqual(result["failure"]["code"], "unsupported_protocol")
        self.assertFalse(marker.exists())

    def test_mcp_invalid_utf8_is_recorded_with_and_without_timeout(self) -> None:
        bad = "import sys,time; sys.stdout.buffer.write(b'\\xff\\xfe\\n'); sys.stdout.buffer.flush(); time.sleep(%d)"
        for sleep in (0, 5):
            self.configure_mcp(command=[sys.executable, "-c", bad % sleep], timeout_seconds=0.5)
            result = self.service.probe("mcp-test")
            self.assertFalse(result["ok"])
            self.assertEqual(result["failure"]["code"], "protocol_error")

    def test_filesystem_symlink_loop_and_empty_inputs(self) -> None:
        (self.files / "loop_a").symlink_to(self.files / "loop_b")
        (self.files / "loop_b").symlink_to(self.files / "loop_a")
        self.service.configure_filesystem("fs-loop", self.files)
        result = self.service.execute("fs-loop", "read_text", {"path": "loop_a"})
        self.assertFalse(result["ok"])
        self.assertEqual(result["failure"]["code"], "path_unavailable")
        with self.assertRaises(ValueError):
            self.service.configure_filesystem("fs-empty", "")
        with self.assertRaises(ValueError):
            self.service.execute("fs-loop", "", {})
        with self.assertRaises(ValueError):
            self.service.execute("fs-loop", None, {})

    def test_store_rejects_boolean_schema_version(self) -> None:
        self.service.configure_filesystem("fs-bool", self.files)
        path = self.base / "state" / "fs-bool.json"
        record = json.loads(path.read_text(encoding="utf-8"))
        record["schema_version"] = True
        path.write_text(json.dumps(record), encoding="utf-8")
        with self.assertRaises(ValueError):
            self.service.show("fs-bool")

    def test_cli_mcp_configure_execute_and_show(self) -> None:
        state_dir = self.base / "cli-state"
        command = json.dumps(
            [sys.executable, str(self.fixture_peer), "--mode", "2026-07-28"]
        )

        def invoke(arguments: list[str]) -> tuple[int, dict]:
            output = io.StringIO()
            with redirect_stdout(output):
                status = cli_main(["--state-dir", str(state_dir), *arguments])
            return status, json.loads(output.getvalue())

        status, configured = invoke(
            [
                "configure-mcp",
                "mcp-cli",
                "--command",
                command,
                "--allowed-tool",
                "fixture.echo",
            ]
        )
        self.assertEqual(status, 0)
        self.assertTrue(configured["state"]["configured"])
        status, executed = invoke(["execute", "mcp-cli", "list_tools"])
        self.assertEqual(status, 0)
        self.assertIn("fixture.echo", executed["result"]["tools"])
        status, shown = invoke(["show", "mcp-cli"])
        self.assertEqual(status, 0)
        self.assertEqual(len(shown["integrations"][0]["tested_operations"]), 1)

    def test_state_model_supports_unauthenticated_inactive_integration(self) -> None:
        state = IntegrationState(
            integration_id="future-oauth",
            kind="future",
            activated=False,
            configured=True,
            authenticated=False,
            auth_status="unauthenticated",
        )
        loaded = IntegrationState.from_dict(state.to_dict())
        self.assertFalse(loaded.authenticated)
        self.assertEqual(loaded.auth_status, "unauthenticated")

    def test_store_rejects_missing_required_display_fields(self) -> None:
        self.service.configure_filesystem("filesystem-test", self.files)
        path = self.base / "state" / "filesystem-test.json"
        record = json.loads(path.read_text(encoding="utf-8"))
        del record["state"]["current_failure"]
        path.write_text(json.dumps(record), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "current_failure"):
            StateStore(self.base / "state").load("filesystem-test")


if __name__ == "__main__":
    unittest.main()
