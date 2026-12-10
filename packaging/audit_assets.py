#!/usr/bin/env python3
"""Reject unprovenanced assets and upstream branding in shipped Apple/web surfaces."""
import argparse
import hashlib
import json
import pathlib
import plistlib
import re
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
SHIPPED_ROOTS = ("apps/mac", "apps/ios", "apps/KnoblerKit", "web/surface", "web/app")
ASSET_SUFFIXES = {".png", ".jpg", ".jpeg", ".gif", ".webp", ".icns", ".ico", ".svg", ".pdf", ".mp3", ".wav", ".m4a", ".mp4", ".mov"}
SKIPPED_PARTS = {".build", ".git", "node_modules", "Tests", "tests", "dist"}
ALLOWED_ASSET_LICENSES = {"MIT", "BSD-2-Clause", "BSD-3-Clause", "ISC", "Apache-2.0", "CC0-1.0", "Zlib", "Unicode-3.0"}
# Provider names may occur in functional adapter code and attribution notices.
# They may not become release icon artwork, release asset names, or app branding.
PROHIBITED_MARKS = {
    "ghostty", "swiftterm", "xterm", "openai", "chatgpt", "codex", "claude", "anthropic",
    "gemini", "copilot", "vscode", "visual-studio", "monaco", "codemirror", "github", "google",
    "apple-logo", "apple-icon",
}
ALLOWED_BRAND_VALUES = {"knobler", "knoblerios", "knobler mac", "knobler iphone", "קנובלר"}


def compact(value):
    return re.sub(r"[^a-z0-9]+", "-", value.lower()).strip("-")


def brand_key(value):
    # Preserve Hebrew: compact() intentionally handles ASCII trademark tokens,
    # but must not turn every non-Latin product name into an allowed empty key.
    return re.sub(r"[\s_-]+", "", value.casefold())


def is_asset(path):
    if path.suffix.lower() in ASSET_SUFFIXES:
        return True
    parts = {part.lower() for part in path.parts}
    if any(part.endswith((".xcassets", ".iconset")) for part in parts) and path.name != "Contents.json":
        return True
    return compact(path.stem) in {"icon", "logo", "appicon"}


def shipped_assets(root):
    for relative in SHIPPED_ROOTS:
        base = root / relative
        if not base.exists():
            continue
        for path in base.rglob("*"):
            try:
                relative_path = path.relative_to(root)
            except ValueError:
                continue
            if any(part in SKIPPED_PARTS for part in relative_path.parts):
                continue
            if path.is_symlink():
                if is_asset(path):
                    yield path
                continue
            if path.is_file() and is_asset(path):
                yield path


def load_manifest(path):
    data = json.loads(path.read_text())
    if data.get("schemaVersion") != 1 or not isinstance(data.get("assets"), list):
        raise ValueError("asset manifest must use schemaVersion 1 and an assets list")
    entries = {}
    for entry in data["assets"]:
        name = entry.get("path", "")
        if (not name or name.startswith("/") or "\\" in name
                or ".." in pathlib.PurePosixPath(name).parts or name in entries):
            raise ValueError(f"invalid or duplicate asset manifest path: {name!r}")
        entries[name] = entry
    extra = data.get("additionalProhibitedMarks", [])
    if not isinstance(extra, list) or not all(isinstance(mark, str) for mark in extra):
        raise ValueError("additionalProhibitedMarks must be a string list")
    return entries, PROHIBITED_MARKS | {compact(mark) for mark in extra if compact(mark)}


def brand_errors(root, marks):
    errors = []
    for app in ("mac", "ios"):
        spec = root / "apps" / app / "project.yml"
        if spec.is_file():
            for number, line in enumerate(spec.read_text().splitlines(), 1):
                # Only target/display names are branding. Package dependency names
                # such as SwiftTerm are functional identifiers, not release branding.
                match = re.match(r"^\s*(?:name|PRODUCT_NAME|CFBundleDisplayName|CFBundleName):\s*([^,}#]+)", line)
                if not match:
                    continue
                value = match.group(1).strip().strip("'\"")
                if "$(" in value:
                    continue
                normalized = compact(value)
                if brand_key(value) not in {brand_key(item) for item in ALLOWED_BRAND_VALUES}:
                    errors.append(f"BRAND: {spec.relative_to(root)}:{number}: non-KNOBLER product name {value!r}")
                if any(mark and mark in normalized for mark in marks):
                    errors.append(f"TRADEMARK: {spec.relative_to(root)}:{number}: upstream mark in product name {value!r}")
    info = root / "apps/ios/Support/Info.plist"
    if info.is_file():
        with info.open("rb") as handle:
            plist = plistlib.load(handle)
        for key in ("CFBundleDisplayName", "CFBundleName"):
            value = plist.get(key)
            if value is None or "$(" in str(value):
                continue
            normalized = compact(str(value))
            if brand_key(str(value)) not in {brand_key(item) for item in ALLOWED_BRAND_VALUES}:
                errors.append(f"BRAND: apps/ios/Support/Info.plist: {key} is not KNOBLER branding: {value!r}")
            if any(mark and mark in normalized for mark in marks):
                errors.append(f"TRADEMARK: apps/ios/Support/Info.plist: {key} contains an upstream mark")
    return errors


def audit(root, manifest_path):
    entries, marks = load_manifest(manifest_path)
    errors = brand_errors(root, marks)
    actual = {}
    for path in shipped_assets(root):
        relative = path.relative_to(root).as_posix()
        normalized = compact(relative)
        if path.is_symlink():
            errors.append(f"ASSET SYMLINK: {relative} (ship a regular reviewed file)")
            continue
        actual[relative] = path
        if any(mark and mark in normalized for mark in marks):
            errors.append(f"TRADEMARK: upstream mark in shipped asset path: {relative}")
        entry = entries.get(relative)
        if entry is None:
            errors.append(f"UNPROVENANCED ASSET: {relative} (add first-party provenance and SHA-256 to packaging/assets.json)")
            continue
        if entry.get("source") != "first-party":
            errors.append(f"ASSET ORIGIN: {relative}: source must be first-party")
        if not entry.get("creator") or not entry.get("reviewedBy"):
            errors.append(f"ASSET PROVENANCE: {relative}: creator and reviewedBy are required")
        if entry.get("license") not in ALLOWED_ASSET_LICENSES:
            errors.append(f"ASSET LICENSE: {relative}: missing or non-allowlisted license")
        digest = "sha256:" + hashlib.sha256(path.read_bytes()).hexdigest()
        if entry.get("sha256") != digest:
            errors.append(f"ASSET DIGEST: {relative}: expected {entry.get('sha256')}, actual {digest}")
    for relative in sorted(entries.keys() - actual.keys()):
        errors.append(f"STALE ASSET NOTICE: {relative}")
    return errors, len(actual)


def selftest():
    with tempfile.TemporaryDirectory() as directory:
        root = pathlib.Path(directory)
        resources = root / "apps/mac/Resources"
        resources.mkdir(parents=True)
        manifest = root / "assets.json"
        manifest.write_text(json.dumps({"schemaVersion": 1, "assets": []}))
        clean_errors, _ = audit(root, manifest)
        spec = root / "apps/mac/project.yml"
        spec.write_text("name: שם אחר\n")
        non_latin_brand_errors, _ = audit(root, manifest)
        spec.write_text("name: קנובלר\n")
        hebrew_brand_errors, _ = audit(root, manifest)
        spec.unlink()

        (resources / "Ghostty.icns").write_bytes(b"not-an-upstream-icon-but-branded-like-one")
        branded_errors, _ = audit(root, manifest)
        (resources / "Ghostty.icns").unlink()
        (resources / "icon.png").write_bytes(b"first-party-but-unregistered")
        unprovenanced_errors, _ = audit(root, manifest)

        payload = b"reviewed-first-party-pixels"
        asset = resources / "knobler.png"
        asset.write_bytes(payload)
        (resources / "icon.png").unlink()
        entry = {
            "path": "apps/mac/Resources/knobler.png", "source": "first-party", "creator": "fixture",
            "reviewedBy": "fixture-review", "license": "Apache-2.0",
            "sha256": "sha256:" + hashlib.sha256(payload).hexdigest(),
        }
        manifest.write_text(json.dumps({"schemaVersion": 1, "assets": [entry]}))
        valid_errors, count = audit(root, manifest)
        asset.write_bytes(b"tampered")
        digest_errors, _ = audit(root, manifest)
    ok = (
        not clean_errors and not hebrew_brand_errors
        and any("BRAND" in error for error in non_latin_brand_errors)
        and any("TRADEMARK" in error for error in branded_errors)
        and any("UNPROVENANCED ASSET" in error for error in unprovenanced_errors)
        and not valid_errors and count == 1
        and any("ASSET DIGEST" in error for error in digest_errors)
    )
    print("asset selftest:", "PASS (upstream branding, missing provenance and digest drift rejected)" if ok else
          f"FAIL clean={clean_errors} branded={branded_errors} missing={unprovenanced_errors} valid={valid_errors} digest={digest_errors}")
    return 0 if ok else 1


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--selftest", action="store_true")
    parser.add_argument("--root", type=pathlib.Path, default=ROOT, help=argparse.SUPPRESS)
    parser.add_argument("--manifest", type=pathlib.Path, default=ROOT / "packaging/assets.json", help=argparse.SUPPRESS)
    args = parser.parse_args()
    try:
        if args.selftest:
            return selftest()
        errors, count = audit(args.root, args.manifest)
    except (OSError, ValueError, KeyError, json.JSONDecodeError, plistlib.InvalidFileException) as error:
        print(f"asset audit: FAIL: {error}", file=sys.stderr)
        return 1
    for error in errors:
        print(error)
    if errors:
        print(f"asset audit: FAIL ({len(errors)} findings, {count} shipped assets)")
        return 1
    print(f"asset audit: ok ({count} shipped assets; product branding clean)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
