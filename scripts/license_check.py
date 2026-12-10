#!/usr/bin/env python3
"""Audit shipped dependency licenses, pins, notices, and the CycloneDX SBOM."""
import argparse
from dataclasses import dataclass
import json
import pathlib
import re
import subprocess
import sys
import tempfile
import tomllib
import urllib.parse

ALLOW = {"MIT", "BSD-2-Clause", "BSD-3-Clause", "ISC", "Apache-2.0", "CC0-1.0", "Zlib", "Unicode-3.0"}
ROOT = pathlib.Path(__file__).resolve().parent.parent
NOTICE_FILES = ("docs/THIRD_PARTY_NOTICES.md", "packaging/THIRD_PARTY_NOTICES.md")
ECOSYSTEMS = ("cargo", "npm", "swiftpm")


def satisfied(expression):
    """Return true only when an SPDX expression has a permitted alternative."""
    normalized = re.sub(r"\s*/\s*", " OR ", expression)
    tokens = iter(re.findall(r"\(|\)|[^\s()]+", normalized))
    token = next(tokens, None)

    def take():
        nonlocal token
        current = token
        token = next(tokens, None)
        return current

    def atom():
        current = take()
        if current == "(":
            allowed = alternatives()
            if take() != ")":
                raise ValueError("missing closing parenthesis")
            return allowed
        if current in {None, ")", "AND", "OR", "WITH"}:
            raise ValueError("expected a license identifier")
        if not re.fullmatch(r"[A-Za-z0-9.-]+\+?", current):
            raise ValueError("invalid license identifier")
        if token == "WITH":
            take()
            exception = take()
            if exception in {None, "AND", "OR", "WITH"} or not re.fullmatch(r"[A-Za-z0-9.-]+", exception):
                raise ValueError("invalid exception identifier")
            return False
        return current in ALLOW

    def conjunction():
        allowed = atom()
        while token == "AND":
            take()
            allowed = atom() and allowed
        return allowed

    def alternatives():
        allowed = conjunction()
        while token == "OR":
            take()
            allowed = conjunction() or allowed
        return allowed

    try:
        allowed = alternatives()
        return token is None and allowed
    except ValueError:
        return False


@dataclass(frozen=True, order=True)
class Component:
    ecosystem: str
    name: str
    version: str
    license: str


@dataclass(frozen=True)
class Pin:
    tag: str
    commit: str
    digest: str


def cargo_components(manifest):
    output = subprocess.check_output(
        # --offline made a clean CI worker fail before Cargo could populate its
        # cache. --locked is the reproducibility boundary; CI may fetch it.
        ["cargo", "metadata", "--locked", "--format-version", "1", "--manifest-path", str(manifest)],
        text=True,
    )
    metadata = json.loads(output)
    members = set(metadata["workspace_members"])
    for package in metadata["packages"]:
        component = Component("cargo", package["name"], package["version"], package.get("license") or "")
        yield component, package["id"] not in members


def npm_components(lock):
    packages = json.loads(lock.read_text())["packages"]
    for path, package in packages.items():
        if package.get("link"):
            continue  # The workspace target has its own entry in packages.
        license_id = package.get("license")
        third_party = "node_modules" in pathlib.PurePosixPath(path).parts
        name = package.get("name") or path.rsplit("node_modules/", 1)[-1]
        yield Component("npm", name, package.get("version", ""), license_id if isinstance(license_id, str) else ""), third_party


def load_pin_metadata(root):
    path = root / "packaging/dependency-pins.json"
    data = json.loads(path.read_text())
    if data.get("schemaVersion") != 1:
        raise ValueError("unsupported dependency-pins.json schema")
    for section in ("swiftpm", "vendoredNpm"):
        if not isinstance(data.get(section), dict):
            raise ValueError(f"dependency pins missing {section}")
        for name, pin in data[section].items():
            validate_pin(Pin(pin.get("tag", ""), pin.get("commit", ""), pin.get("digest", "")), section, name)
            notice_name = pin.get("notice", "")
            notice_relative = pathlib.PurePosixPath(notice_name)
            if (not notice_name or notice_relative.is_absolute() or ".." in notice_relative.parts
                    or notice_relative.parts[:2] != ("packaging", "licenses")):
                raise ValueError(f"unsafe license notice path for {section} {name}: {notice_name!r}")
            notice = root / notice_relative
            if not notice.is_file() or not notice.read_text().strip():
                raise ValueError(f"missing or empty license notice for {section} {name}: {notice}")
    return data


def swiftpm_components(resolved_path, metadata):
    resolved = json.loads(resolved_path.read_text())
    if resolved.get("version") != 2:
        raise ValueError("unsupported Package.resolved schema")
    pins = {pin["identity"]: pin for pin in resolved.get("pins", [])}
    expected = metadata["swiftpm"]
    if set(pins) != set(expected):
        raise ValueError(f"SwiftPM pin metadata drift: resolved={sorted(pins)}, documented={sorted(expected)}")
    for identity, pin in sorted(pins.items()):
        state = pin.get("state", {})
        revision = state.get("revision", "")
        version = state.get("version", "")
        pin_meta = expected[identity]
        if not version or revision != pin_meta["commit"]:
            raise ValueError(f"SwiftPM revision drift for {identity}: {revision} != {pin_meta['commit']}")
        if not re.fullmatch(r"[0-9a-f]{40}", revision):
            raise ValueError(f"invalid SwiftPM revision for {identity}")
        yield Component("swiftpm", identity, version, pin_meta["license"]), True


def _entry_imports(entry_path):
    text = entry_path.read_text()
    names = set(re.findall(r"\bfrom\s*[\"']([^\"']+)[\"']", text))
    names.update(re.findall(r"\bimport\s*[\"']([^\"']+)[\"']", text))
    if not names:
        raise ValueError(f"no imports found in {entry_path}")
    for name in names:
        if name.startswith((".", "/", "node:")):
            raise ValueError(f"vendored entry must name its bundled packages: {name}")
    return names


def vendored_npm_components(lock_path, entry_path, metadata):
    """Resolve only runtime packages reachable from the bundle's entry imports."""
    packages = json.loads(lock_path.read_text())["packages"]
    pending = [f"node_modules/{name}" for name in sorted(_entry_imports(entry_path))]
    visited = set()
    while pending:
        path = pending.pop()
        if path in visited:
            continue
        package = packages.get(path)
        if package is None:
            raise ValueError(f"vendored bundle dependency missing from lockfile: {path}")
        visited.add(path)
        for dependency in package.get("dependencies", {}):
            nested = f"{path}/node_modules/{dependency}"
            flat = f"node_modules/{dependency}"
            pending.append(nested if nested in packages else flat)
    expected = metadata["vendoredNpm"]
    names = {path.rsplit("node_modules/", 1)[-1]: path for path in visited}
    if set(names) != set(expected):
        raise ValueError(f"vendored npm pin metadata drift: reachable={sorted(names)}, documented={sorted(expected)}")
    for name, path in sorted(names.items()):
        package = packages[path]
        pin = expected[name]
        if package.get("license") != pin["license"]:
            raise ValueError(f"vendored npm license drift for {name}")
        if package.get("resolved") != pin["artifact"] or package.get("integrity") != pin["lockIntegrity"]:
            raise ValueError(f"vendored npm artifact or lock integrity drift for {name}")
        if not package.get("version"):
            raise ValueError(f"vendored npm version missing for {name}")
        yield Component("npm", name, package["version"], package["license"]), True


def all_components(root):
    metadata = load_pin_metadata(root)
    groups = (
        ("cargo", cargo_components(root / "Cargo.toml")),
        ("rootNpm", npm_components(root / "web/package-lock.json")),
        ("swiftpm", swiftpm_components(root / "apps/mac/Package.resolved", metadata)),
        ("vendoredNpm", vendored_npm_components(
            root / "web/surface/vendor/package-lock.json",
            root / "web/surface/vendor/entry.js",
            metadata,
        )),
    )
    components = []
    origins = {}
    for origin, group in groups:
        for component, third_party in group:
            components.append((component, third_party))
            if third_party:
                origins.setdefault(component, set()).add(origin)
    return components, origins, metadata


def violations(components):
    return [
        f"{c.ecosystem} {c.name} {c.version}: {c.license or 'NO LICENSE'}"
        for c, _ in components if not satisfied(c.license)
    ]


def validate_pin(pin, ecosystem, name):
    if not pin.tag or not re.fullmatch(r"[0-9a-f]{40}", pin.commit) or not re.fullmatch(r"sha256:[0-9a-f]{64}", pin.digest):
        raise ValueError(f"missing or invalid tag, commit or SHA-256 for {ecosystem} {name}")


def documented_components(notice_paths):
    documented = {}
    for notices in notice_paths:
        in_inventory = False
        for line in notices.read_text().splitlines():
            if line.startswith("## "):
                in_inventory = line == "## Shipped dependencies (SBOM)"
            if not in_inventory or not line.startswith(tuple(f"| {ecosystem} |" for ecosystem in ECOSYSTEMS)):
                continue
            fields = [field.strip() for field in line.strip("|").split("|")]
            if len(fields) != 7:
                raise ValueError(f"invalid SBOM notice row in {notices}: {line}")
            ecosystem, name, version, license_id, tag, commit, digest = fields
            component = Component(ecosystem, name, version, license_id)
            pin = Pin(tag, commit, digest)
            validate_pin(pin, ecosystem, name)
            if component in documented:
                raise ValueError(f"duplicate notice for {ecosystem} {name} {version}")
            documented[component] = pin
    return documented


def cargo_lock_digests(lock_path):
    lock = tomllib.loads(lock_path.read_text())
    result = {}
    for package in lock.get("package", []):
        checksum = package.get("checksum")
        if checksum:
            key = (package["name"], package["version"])
            digest = f"sha256:{checksum}"
            if key in result and result[key] != digest:
                raise ValueError(f"conflicting Cargo.lock checksums for {key[0]} {key[1]}")
            result[key] = digest
    return result


def audit_errors(root, components, origins, metadata, documented):
    inventory = {component for component, third_party in components if third_party}
    errors = [f"LICENSE VIOLATION: {line}" for line in violations(components)]
    errors.extend(f"MISSING NOTICE: {component}" for component in sorted(inventory - documented.keys()))
    errors.extend(f"STALE NOTICE: {component}" for component in sorted(documented.keys() - inventory))
    if errors:
        return errors

    cargo_digests = cargo_lock_digests(root / "Cargo.lock")
    for component in sorted(inventory):
        pin = documented[component]
        if component.ecosystem == "cargo":
            expected = cargo_digests.get((component.name, component.version))
            if expected is None:
                errors.append(f"PIN ERROR: no Cargo.lock checksum for {component.name} {component.version}")
            elif pin.digest != expected:
                errors.append(f"PIN ERROR: Cargo.lock checksum differs from notice for {component.name} {component.version}")
            continue
        for origin in sorted(origins[component]):
            if origin == "swiftpm":
                source = metadata["swiftpm"].get(component.name)
            elif origin == "vendoredNpm":
                source = metadata["vendoredNpm"].get(component.name)
            elif origin == "rootNpm":
                source = metadata.get("rootNpm", {}).get(component.name)
            else:
                source = None
            if source is None:
                errors.append(f"PIN ERROR: no {origin} artifact metadata for {component.name} {component.version}")
                continue
            expected = Pin(source["tag"], source["commit"], source["digest"])
            if pin != expected:
                errors.append(f"PIN ERROR: {origin} notice differs from checked-in artifact metadata for {component.name} {component.version}")
            if source.get("license") != component.license:
                errors.append(f"PIN ERROR: {origin} license metadata differs for {component.name} {component.version}")
    return errors


def normalized_expression(expression):
    return re.sub(r"\s*/\s*", " OR ", expression)


def purl(component):
    version = urllib.parse.quote(component.version, safe="")
    if component.ecosystem == "npm" and component.name.startswith("@") and "/" in component.name:
        namespace, name = component.name.split("/", 1)
        path = urllib.parse.quote(namespace, safe="") + "/" + urllib.parse.quote(name, safe="")
    else:
        path = urllib.parse.quote(component.name, safe="")
    purl_type = "swift" if component.ecosystem == "swiftpm" else component.ecosystem
    return f"pkg:{purl_type}/{path}@{version}"


def build_sbom(inventory, documented, origins, metadata):
    components = []
    for component in sorted(inventory):
        pin = documented[component]
        source = None
        if component.ecosystem == "swiftpm":
            source = metadata["swiftpm"][component.name].get("source")
        elif "vendoredNpm" in origins[component]:
            source = metadata["vendoredNpm"][component.name].get("source")
        elif "rootNpm" in origins[component]:
            source = metadata.get("rootNpm", {}).get(component.name, {}).get("source")
        entry = {
            # Keep the original four fields for existing local release tooling.
            "ecosystem": component.ecosystem,
            "name": component.name,
            "version": component.version,
            "license": component.license,
            "type": "library",
            "bom-ref": purl(component),
            "purl": purl(component),
            "scope": "required",
            "licenses": [{"expression": normalized_expression(component.license)}],
            "hashes": [{"alg": "SHA-256", "content": pin.digest.removeprefix("sha256:")}],
            "tag": pin.tag,
            "commit": pin.commit,
            "digest": pin.digest,
            "properties": [
                {"name": "knobler:tag", "value": pin.tag},
                {"name": "knobler:commit", "value": pin.commit},
                {"name": "knobler:origin", "value": ",".join(sorted(origins[component]))},
            ],
        }
        if source:
            entry["externalReferences"] = [{"type": "vcs", "url": source}]
        components.append(entry)
    return {
        "bomFormat": "CycloneDX",
        "specVersion": "1.6",
        "version": 1,
        "metadata": {
            "component": {
                "type": "application",
                "bom-ref": "pkg:generic/knobler@0.0.0",
                "name": "KNOBLER",
                "version": "0.0.0",
            },
        },
        "components": components,
    }


def selftest():
    with tempfile.TemporaryDirectory() as directory:
        root = pathlib.Path(directory)
        (root / "Cargo.toml").write_text('[workspace]\nresolver = "2"\nmembers = ["crates/*"]\n')
        for name, license_id in [("app", "MIT"), ("gpl-dep", "GPL-3.0-only")]:
            crate = root / "crates" / name
            (crate / "src").mkdir(parents=True)
            (crate / "src/lib.rs").touch()
            manifest = f'[package]\nname = "{name}"\nversion = "1.0.0"\nedition = "2021"\nlicense = "{license_id}"\n'
            if name == "app":
                manifest += '[dependencies]\ngpl-dep = { path = "../gpl-dep" }\n'
            (crate / "Cargo.toml").write_text(manifest)
        subprocess.run(["cargo", "generate-lockfile", "--offline"], cwd=root, check=True)
        bad = violations(cargo_components(root / "Cargo.toml"))

        # A non-allowlisted transitive package reachable from the actual vendored
        # entry must fail too, even when it is not a root package.json dependency.
        entry = root / "entry.js"
        entry.write_text('export { x } from "allowed";\n')
        packages = {
            "": {"name": "fixture"},
            "node_modules/allowed": {"version": "1.0.0", "license": "MIT", "dependencies": {"gpl-js": "1.0.0"}},
            "node_modules/gpl-js": {"version": "1.0.0", "license": "GPL-3.0-only"},
            "node_modules/not-shipped": {"version": "1.0.0", "license": "GPL-3.0-only"},
        }
        lock = root / "package-lock.json"
        fixture_meta = {"vendoredNpm": {}}
        for name in ("allowed", "gpl-js"):
            package = packages[f"node_modules/{name}"]
            package["resolved"] = f"https://example.invalid/{name}.tgz"
            package["integrity"] = "sha512-fixture"
            fixture_meta["vendoredNpm"][name] = {
                "license": package["license"], "artifact": package["resolved"], "lockIntegrity": "sha512-fixture"
            }
        lock.write_text(json.dumps({"lockfileVersion": 3, "packages": packages}))
        vendored = list(vendored_npm_components(lock, entry, fixture_meta))
        vendored_bad = violations(vendored)
        vendored_names = {component.name for component, _ in vendored}

    valid = [
        "MIT", "(MIT OR GPL-3.0-only) AND Apache-2.0",
        "MIT OR GPL-2.0-only WITH Classpath-exception-2.0", "MIT/Apache-2.0", "Apache-2.0 / MIT",
        "(MIT OR Apache-2.0) AND Unicode-3.0",
    ]
    invalid = [
        "SSPL-1.0", "MIT/", "/MIT", "MIT trailing", "MIT AND GPL-3.0-only", "(MIT", "MIT OR",
        "MIT OR (GPL-3.0-only", "MIT OR )", "MIT OR GPL-2.0-only WITH OR",
    ]
    actual_vendor = list(vendored_npm_components(
        ROOT / "web/surface/vendor/package-lock.json", ROOT / "web/surface/vendor/entry.js", load_pin_metadata(ROOT)
    ))
    actual_names = {component.name for component, _ in actual_vendor}
    ok = (
        bad == ["cargo gpl-dep 1.0.0: GPL-3.0-only"]
        and vendored_bad == ["npm gpl-js 1.0.0: GPL-3.0-only"]
        and vendored_names == {"allowed", "gpl-js"}
        and len(actual_vendor) == 12
        and "monaco-editor" not in actual_names and "esbuild" not in actual_names
        and purl(Component("npm", "@codemirror/view", "6.38.6", "MIT")) == "pkg:npm/%40codemirror/view@6.38.6"
        and all(map(satisfied, valid)) and not any(map(satisfied, invalid))
    )
    print("license selftest:", "PASS (seeded GPL Cargo and transitive vendored npm dependencies rejected; 12 shipped npm modules)" if ok else f"FAIL cargo={bad} npm={vendored_bad}")
    return 0 if ok else 1


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--selftest", action="store_true")
    mode.add_argument("--sbom", action="store_true", help="emit a deterministic CycloneDX 1.6 JSON SBOM")
    args = parser.parse_args()

    try:
        if args.selftest:
            return selftest()
        components, origins, metadata = all_components(ROOT)
        inventory = {component for component, third_party in components if third_party}
        documented = documented_components(ROOT / path for path in NOTICE_FILES)
        errors = audit_errors(ROOT, components, origins, metadata, documented)
        if errors:
            for error in errors:
                print(error, file=sys.stderr if args.sbom else sys.stdout)
            return 1
        if args.sbom:
            print(json.dumps(build_sbom(inventory, documented, origins, metadata), indent=2, sort_keys=True))
            return 0
    except (OSError, ValueError, KeyError, subprocess.CalledProcessError, json.JSONDecodeError, tomllib.TOMLDecodeError) as error:
        print(f"license check: FAIL: {error}", file=sys.stderr)
        return 1
    print(f"license check: ok (allowlist, pins and notices match {len(inventory)} SBOM components)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
