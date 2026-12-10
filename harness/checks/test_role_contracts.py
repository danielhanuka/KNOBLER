"""Negative and lifecycle tests for the role-contract compiler."""

from __future__ import annotations

import contextlib
import io
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import role_contracts as contracts  # noqa: E402


class RoleContractCompilerTests(unittest.TestCase):
    def setUp(self) -> None:
        self.original_root = contracts.ROOT
        self.temporary = tempfile.TemporaryDirectory()
        self.root = Path(self.temporary.name) / "harness"
        self.root.mkdir()
        for directory in ("roles", "capabilities"):
            shutil.copytree(self.original_root / directory, self.root / directory)
        contracts.ROOT = self.root

    def tearDown(self) -> None:
        contracts.ROOT = self.original_root
        self.temporary.cleanup()

    def generate_and_check(self) -> dict[Path, str]:
        files = contracts.expected_files()
        contracts.generate(files)
        with contextlib.redirect_stdout(io.StringIO()):
            contracts.check_generated(files)
        return files

    def test_role_and_capability_versions_are_independent(self) -> None:
        (self.root / "roles" / "MGR.yaml").write_text(
            (self.root / "roles" / "MGR.yaml")
            .read_text(encoding="utf-8")
            .replace('version: "1.0.0"', 'version: "1.2.3"', 1),
            encoding="utf-8",
        )
        (self.root / "capabilities" / "MGR.yaml").write_text(
            (self.root / "capabilities" / "MGR.yaml")
            .read_text(encoding="utf-8")
            .replace('version: "1.0.0"', 'version: "2.0.0"', 1),
            encoding="utf-8",
        )

        files = self.generate_and_check()

        self.assertIn('version: "1.2.3"', files[self.root / "skills" / "mgr" / "SKILL.md"])
        self.assertIn('version: "1.2.3"', files[self.root / "tests" / "role-mgr-contract.yaml"])
        self.assertIn('version: "2.0.0"', files[self.root / "skills" / "mgr" / "capabilities.yaml"])
        self.assertIn('version: "1.0.0"', files[self.root / "skills" / "arc" / "SKILL.md"])

    def test_stale_projection_is_rejected(self) -> None:
        self.generate_and_check()
        role_path = self.root / "roles" / "MGR.yaml"
        role_path.write_text(
            role_path.read_text(encoding="utf-8").replace(
                'version: "1.0.0"', 'version: "1.0.1"', 1
            ),
            encoding="utf-8",
        )
        current = contracts.expected_files()
        with self.assertRaisesRegex(contracts.ContractError, "stale generated file"):
            with contextlib.redirect_stdout(io.StringIO()):
                contracts.check_generated(current)

    def test_generation_refuses_symlink_components(self) -> None:
        files = self.generate_and_check()
        protected = self.root / "roles" / "MGR.yaml"
        before = protected.read_bytes()
        shutil.rmtree(self.root / "skills" / "mgr")
        (self.root / "skills" / "mgr").symlink_to(
            self.root / "roles", target_is_directory=True
        )

        with self.assertRaisesRegex(contracts.ContractError, "symlink path component"):
            contracts.generate(files)
        self.assertEqual(protected.read_bytes(), before)


if __name__ == "__main__":
    unittest.main()
