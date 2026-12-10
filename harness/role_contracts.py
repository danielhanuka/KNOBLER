#!/usr/bin/env python3
"""Compile and check KNOBLER's D-06 role activation bundles.

The canonical inputs are roles/<ID>.yaml and capabilities/<ID>.yaml.  The
open Agent Skills bundles and T40 declarative tests are deterministic output.
Only Python's standard library is required.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent
SEMVER = re.compile(r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\Z")
TOKEN = re.compile(r"[a-z][a-z0-9_]*\Z")

# This is the test oracle for docs/ORGANIZATION.md (D-06), not compiler input.
ROLE_SPECS = {
    "MGR": ("Manager", "deep", "Hebrew goal intake, plan proposals, specialist dispatch, handoffs, routing", ("plan", "dispatch", "critique", "routing")),
    "ARC": ("Architect", "deep", "Architecture decisions, ADRs, tech stack, cross-cutting concerns", ("review", "decide", "document")),
    "COR": ("Core Engineer", "deep", "Daemon, engine, storage, policy, sandbox, workspace services", ("implement", "verify", "optimize")),
    "APL": ("Apple Platforms", "build", "macOS app, iOS app, KnoblerKit, terminal, preview, accessibility", ("implement", "test", "ship")),
    "WEB": ("Web & Surface", "build", "Web client, Surface Kit (chat, diff, editor, DAG, Academy)", ("implement", "test", "ship")),
    "HEB": ("Hebrew UX", "hebrew", "Corpus, audit, typography, accessibility, voice, BiDi rules", ("audit", "measure", "fix")),
    "SEC": ("Security", "deep", "Policy engine, pairing, taint, remote, confinement, emergency stop", ("design", "verify", "enforce")),
    "PRV": ("Providers", "build", "Adapter host, sim provider, capability reporting, zero-cost rules", ("wrap", "test", "fallback")),
    "ORC": ("Orchestration", "deep", "Manager internals, project intelligence, routines, standing objectives", ("schedule", "monitor", "propose")),
    "HAR": ("Harness", "build", "Registry, compilers, departments, skills, gates, versioning", ("register", "compile", "gate")),
    "QA": ("Quality", "build", "Gate runner, acceptance, e2e, chaos, benchmark, adversarial", ("test", "verify", "measure")),
    "REL": ("Release", "build", "Repo scaffold, CI, toolchain, SBOM, signing, packaging, perf smoke", ("build", "ship", "audit")),
    "INT": ("Integrations", "build", "Browser broker, GUI broker, MCP client/server, connectors", ("isolate", "grant", "verify")),
    "LRN": ("Learning", "build", "Compounding loop, evals, router stats, Academy, tech intelligence", ("evaluate", "propose", "promote")),
    "AUT": ("Automation", "build", "Browser and GUI automation brokers, sandbox backends", ("spawn", "confine", "stop")),
    "RNT": ("Runtime & Workspace", "deep", "PTYs, file tree, search, Git, LSP broker, project discovery", ("serve", "index", "watch")),
}

CONTRACT_FIELDS = {
    "schema", "id", "version", "name", "tier", "purpose", "capability_set",
    "activation_skill", "contract_test", "inputs", "outputs", "required_gates",
}
CAPABILITY_FIELDS = {"schema", "id", "role_id", "version", "capabilities"}
TEST_FIELDS = {
    "id", "version", "subject_kind", "subject_id", "contains",
    "requires_description", "requires_name",
}


class ContractError(ValueError):
    """A canonical or generated role artifact is invalid or stale."""


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ContractError(message)


def reject_symlink_components(path: Path) -> None:
    """Never read or write through a symlink inside the harness tree."""
    current = ROOT
    for part in path.relative_to(ROOT).parts:
        current = current / part
        require(not current.is_symlink(), f"symlink path component is not allowed: {current}")


def regular_file(path: Path) -> None:
    reject_symlink_components(path)
    require(path.is_file(), f"{path}: missing or not a regular file")


def valid_version(value: object) -> bool:
    return isinstance(value, str) and SEMVER.fullmatch(value) is not None


def read_text(path: Path) -> str:
    regular_file(path)
    text = path.read_text(encoding="utf-8")
    require(text.endswith("\n"), f"{path}: missing final newline")
    require("\t" not in text, f"{path}: tabs are not allowed")
    return text


def scalar(text: str) -> object:
    if text == "true":
        return True
    if text == "false":
        return False
    if text.startswith('"'):
        try:
            value = json.loads(text)
        except json.JSONDecodeError as error:
            raise ContractError(f"invalid quoted scalar {text}: {error}") from error
        require(isinstance(value, str), f"quoted scalar is not a string: {text}")
        return value
    require(text != "" and not text.startswith("["), f"unsupported scalar: {text!r}")
    return text


def without_comment(line: str) -> str:
    quoted = False
    escaped = False
    for index, char in enumerate(line):
        if quoted:
            if escaped:
                escaped = False
            elif char == "\\":
                escaped = True
            elif char == '"':
                quoted = False
        elif char == '"':
            quoted = True
        elif char == "#":
            return line[:index].rstrip()
    return line.rstrip()


def parse_flat_yaml(text: str) -> dict[str, object]:
    """Parse the deliberately flat YAML subset shared with the T40 registry."""
    result: dict[str, object] = {}
    current_list: str | None = None
    for raw in text.splitlines():
        if not raw.strip() or without_comment(raw).strip() == "":
            continue
        if raw.startswith(" "):
            require(current_list is not None, f"unexpected indentation: {raw!r}")
            item = without_comment(raw).strip()
            require(item.startswith("- ") and len(item) > 2, f"invalid list item: {raw!r}")
            value = scalar(item[2:].strip())
            require(isinstance(value, str) and value != "", f"invalid list value: {raw!r}")
            values = result[current_list]
            assert isinstance(values, list)
            values.append(value)
            continue
        current_list = None
        line = without_comment(raw)
        require(":" in line, f"expected key/value: {raw!r}")
        key, raw_value = line.split(":", 1)
        require(re.fullmatch(r"[a-z][a-z0-9_]*", key) is not None, f"invalid key: {key!r}")
        require(key not in result, f"duplicate key: {key}")
        raw_value = raw_value.strip()
        if raw_value == "":
            result[key] = []
            current_list = key
        else:
            result[key] = scalar(raw_value)
    return result


def string_list(fields: dict[str, object], key: str) -> list[str]:
    value = fields.get(key)
    require(isinstance(value, list) and len(value) > 0, f"{key} must be a non-empty list")
    assert isinstance(value, list)
    require(all(isinstance(item, str) and item for item in value), f"{key} contains a non-string")
    require(len(set(value)) == len(value), f"{key} contains duplicates")
    return value


def render_skill(role_id: str, contract: dict[str, object], capabilities: list[str]) -> str:
    name, _tier, purpose, _expected_capabilities = ROLE_SPECS[role_id]
    role_version = contract["version"]
    assert isinstance(role_version, str)
    description = f"{name} ({role_id}): {purpose}"
    inputs = string_list(contract, "inputs")
    outputs = string_list(contract, "outputs")
    gates = string_list(contract, "required_gates")
    lines = [
        "---",
        f"name: {role_id.lower()}",
        f"description: {json.dumps(description, ensure_ascii=False)}",
        f'version: "{role_version}"',
        "tests:",
        f"  - role-{role_id.lower()}-contract",
        "---",
        "",
        f"# {name} ({role_id})",
        "",
        "<!-- Generated by harness/role_contracts.py; edit canonical YAML instead. -->",
        "",
        "## Purpose",
        purpose,
        "",
        "## Contract inputs",
        *(f"- `{value}`" for value in inputs),
        "",
        "## Required outputs",
        *(f"- `{value}`" for value in outputs),
        "",
        "## Capability set",
        *(f"- `{value}`" for value in capabilities),
        "",
        "## Required gates",
        *(f"- `{value}`" for value in gates),
        "",
        "## Portable procedure",
        "1. Read `contract.yaml` and `capabilities.yaml`; their bytes are part of this skill's T40 identity.",
        "2. Accept only the declared inputs and keep work inside the role purpose and capability set.",
        "3. Produce every declared output with reproducible evidence; a model claim alone is not completion.",
        "4. Do not dispatch or hand off this role until its contract test and every applicable required gate pass.",
        "5. Report unsupported adapter constraints before dispatch. Capability labels never enable hooks, tools, spend or policy exceptions.",
        "",
    ]
    return "\n".join(lines)


def render_test(role_id: str, role_version: str, contract_text: str, capability_text: str) -> str:
    return (
        "# Generated by harness/role_contracts.py; edit canonical YAML instead.\n"
        f"id: role-{role_id.lower()}-contract\n"
        f'version: "{role_version}"\n'
        "subject_kind: skill\n"
        f"subject_id: {role_id.lower()}\n"
        "contains:\n"
        f"  - {json.dumps(contract_text, ensure_ascii=False)}\n"
        f"  - {json.dumps(capability_text, ensure_ascii=False)}\n"
        "requires_description: true\n"
        "requires_name: true\n"
    )


def generated_parts(role_id: str) -> tuple[str, str, str, str]:
    contract_path = ROOT / "roles" / f"{role_id}.yaml"
    capability_path = ROOT / "capabilities" / f"{role_id}.yaml"
    contract_text = read_text(contract_path)
    capability_text = read_text(capability_path)
    contract = parse_flat_yaml(contract_text)
    capability_set = parse_flat_yaml(capability_text)

    require(set(contract) == CONTRACT_FIELDS, f"{role_id}: wrong contract fields {set(contract) ^ CONTRACT_FIELDS}")
    require(set(capability_set) == CAPABILITY_FIELDS, f"{role_id}: wrong capability fields")
    name, tier, purpose, expected_capabilities = ROLE_SPECS[role_id]
    expected_contract = {
        "schema": "knobler-role/v1",
        "id": role_id,
        "name": name,
        "tier": tier,
        "purpose": purpose,
        "capability_set": f"capabilities/{role_id}.yaml",
        "activation_skill": role_id.lower(),
        "contract_test": f"role-{role_id.lower()}-contract",
    }
    for key, expected in expected_contract.items():
        require(contract.get(key) == expected, f"{role_id}: {key} must be {expected!r}")
    role_version = contract.get("version")
    require(valid_version(role_version), f"{role_id}: invalid role semantic version")
    assert isinstance(role_version, str)
    require(valid_version(capability_set.get("version")), f"{role_id}: invalid capability semantic version")
    require(capability_set.get("schema") == "knobler-capability-set/v1", f"{role_id}: wrong capability schema")
    require(capability_set.get("id") == role_id, f"{role_id}: capability id mismatch")
    require(capability_set.get("role_id") == role_id, f"{role_id}: capability role_id mismatch")
    capabilities = string_list(capability_set, "capabilities")
    require(tuple(capabilities) == expected_capabilities, f"{role_id}: capabilities differ from D-06")

    for key in ("inputs", "outputs", "required_gates"):
        values = string_list(contract, key)
        require(all(TOKEN.fullmatch(value) for value in values), f"{role_id}: invalid {key} token")
    require(len(string_list(contract, "inputs")) >= 3, f"{role_id}: too few inputs")
    require(len(string_list(contract, "outputs")) >= 3, f"{role_id}: too few outputs")
    gates = string_list(contract, "required_gates")
    require(gates[0] == "role_contract_test_passed" and len(gates) >= 3, f"{role_id}: incomplete required gates")

    skill_text = render_skill(role_id, contract, capabilities)
    test_text = render_test(role_id, role_version, contract_text, capability_text)
    return skill_text, test_text, contract_text, capability_text


def expected_files() -> dict[Path, str]:
    files: dict[Path, str] = {}
    for role_id in ROLE_SPECS:
        skill_text, test_text, contract_text, capability_text = generated_parts(role_id)
        skill_dir = ROOT / "skills" / role_id.lower()
        files[skill_dir / "SKILL.md"] = skill_text
        files[skill_dir / "contract.yaml"] = contract_text
        files[skill_dir / "capabilities.yaml"] = capability_text
        files[ROOT / "tests" / f"role-{role_id.lower()}-contract.yaml"] = test_text
    return files


def check_generated(files: dict[Path, str]) -> None:
    for path, expected in files.items():
        require(path.exists(), f"missing generated file: {path.relative_to(ROOT)}")
        actual = read_text(path)
        require(actual == expected, f"stale generated file: {path.relative_to(ROOT)}; run role_contracts.py generate")

    role_files = {path.name for path in (ROOT / "roles").glob("*.yaml")}
    capability_files = {path.name for path in (ROOT / "capabilities").glob("*.yaml")}
    expected_names = {f"{role_id}.yaml" for role_id in ROLE_SPECS}
    require(role_files == expected_names, f"role directory mismatch: {role_files ^ expected_names}")
    require(capability_files == expected_names, f"capability directory mismatch: {capability_files ^ expected_names}")
    skill_dirs = {path.name for path in (ROOT / "skills").iterdir() if path.is_dir()}
    require(skill_dirs == {role_id.lower() for role_id in ROLE_SPECS}, "skill directory set mismatch")
    test_files = {path.name for path in (ROOT / "tests").glob("role-*-contract.yaml")}
    expected_tests = {f"role-{role_id.lower()}-contract.yaml" for role_id in ROLE_SPECS}
    require(test_files == expected_tests, f"contract test set mismatch: {test_files ^ expected_tests}")

    for role_id in ROLE_SPECS:
        lower = role_id.lower()
        skill_dir = ROOT / "skills" / lower
        entries = {path.name for path in skill_dir.iterdir()}
        require(entries == {"SKILL.md", "contract.yaml", "capabilities.yaml"}, f"{role_id}: unexpected skill bundle files")
        role_version = parse_flat_yaml(read_text(ROOT / "roles" / f"{role_id}.yaml"))["version"]
        skill_text = read_text(skill_dir / "SKILL.md")
        require(skill_text.startswith("---\n"), f"{role_id}: missing skill front matter")
        parts = skill_text.split("---\n", 2)
        require(len(parts) == 3, f"{role_id}: malformed skill front matter")
        front = parse_flat_yaml(parts[1])
        require(front.get("name") == lower, f"{role_id}: skill name mismatch")
        require(isinstance(front.get("description"), str) and front.get("description"), f"{role_id}: missing description")
        require(front.get("version") == role_version, f"{role_id}: skill version mismatch")
        require(front.get("tests") == [f"role-{lower}-contract"], f"{role_id}: wrong test binding")

        test = parse_flat_yaml(read_text(ROOT / "tests" / f"role-{lower}-contract.yaml"))
        require(set(test) == TEST_FIELDS, f"{role_id}: wrong test fields")
        require(test.get("id") == f"role-{lower}-contract", f"{role_id}: test id mismatch")
        require(test.get("version") == role_version, f"{role_id}: test version mismatch")
        require(test.get("subject_kind") == "skill" and test.get("subject_id") == lower, f"{role_id}: wrong test subject")
        require(test.get("contains") == [read_text(ROOT / "roles" / f"{role_id}.yaml"), read_text(ROOT / "capabilities" / f"{role_id}.yaml")], f"{role_id}: test does not bind exact source bytes")
        require(test.get("requires_description") is True and test.get("requires_name") is True, f"{role_id}: incomplete front matter assertions")
        print(f"PASS {role_id}: contract + capability set + portable skill + contract test")


def generate(files: dict[Path, str]) -> None:
    for path, content in files.items():
        reject_symlink_components(path)
        path.parent.mkdir(parents=True, exist_ok=True)
        reject_symlink_components(path)
        if path.exists():
            regular_file(path)
        if not path.exists() or path.read_text(encoding="utf-8") != content:
            path.write_text(content, encoding="utf-8")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=("generate", "check"))
    args = parser.parse_args()
    try:
        files = expected_files()
        if args.command == "generate":
            generate(files)
        check_generated(files)
    except (ContractError, OSError, UnicodeError) as error:
        print(f"FAIL: {error}", file=sys.stderr)
        return 1
    print("OK: 16 roles, 16 capability sets, 16 portable skills and 16 exact-byte contract tests")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
