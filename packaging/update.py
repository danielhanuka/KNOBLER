#!/usr/bin/env python3
"""Content-verified, atomic KNOBLER updates with one-step rollback.

User data is deliberately outside the release tree and is never opened, copied,
migrated, replaced, or deleted by this updater. Packages must declare unchanged
read/write data compatibility; schema migration needs a separate owner-approved
release design.
"""
import argparse
import hashlib
import json
import os
import pathlib
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import zipfile

SCHEMA = 1
RELEASE_RE = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]{0,127}")


class UpdateError(Exception):
    pass


def sha256_bytes(data):
    return "sha256:" + hashlib.sha256(data).hexdigest()


def sha256_file(path):
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return "sha256:" + digest.hexdigest()


def tree_digest(root):
    """Hash data paths, types, modes, symlink targets and contents for the test."""
    digest = hashlib.sha256()
    for path in sorted(root.rglob("*"), key=lambda item: item.relative_to(root).as_posix()):
        relative = path.relative_to(root).as_posix().encode()
        digest.update(len(relative).to_bytes(4, "big") + relative)
        if path.is_symlink():
            kind, payload, mode = b"L", os.readlink(path).encode(), 0o777
        elif path.is_dir():
            kind, payload, mode = b"D", b"", stat.S_IMODE(path.stat().st_mode)
        elif path.is_file():
            kind, payload, mode = b"F", path.read_bytes(), stat.S_IMODE(path.stat().st_mode)
        else:
            raise UpdateError(f"unsupported data file type: {path}")
        digest.update(kind + mode.to_bytes(4, "big") + len(payload).to_bytes(8, "big") + payload)
    return "sha256:" + digest.hexdigest()


def validate_release(release):
    if not RELEASE_RE.fullmatch(release or ""):
        raise UpdateError(f"unsafe or empty release name: {release!r}")


def safe_relative(name):
    if not isinstance(name, str) or not name or "\\" in name or name.startswith("/"):
        raise UpdateError(f"unsafe package path: {name!r}")
    parts = name.split("/")
    if any(part in {"", ".", ".."} for part in parts):
        raise UpdateError(f"unsafe package path: {name!r}")
    return pathlib.PurePosixPath(name)


def inside(path, root):
    try:
        path.relative_to(root)
        return True
    except ValueError:
        return False


def record_for(path, relative, payload_root):
    mode = stat.S_IMODE(path.lstat().st_mode)
    if mode & ~0o777:
        raise UpdateError(f"special permission bits are not allowed: {relative}")
    if path.is_symlink():
        target = os.readlink(path)
        if os.path.isabs(target):
            raise UpdateError(f"absolute payload symlink: {relative}")
        resolved = (path.parent / target).resolve()
        if not inside(resolved, payload_root.resolve()):
            raise UpdateError(f"escaping payload symlink: {relative}")
        return {"path": relative, "type": "symlink", "mode": 0o777, "sha256": sha256_bytes(target.encode())}
    if not path.is_file():
        raise UpdateError(f"unsupported payload file type: {relative}")
    return {"path": relative, "type": "file", "mode": mode, "sha256": sha256_file(path)}


def payload_records(payload):
    records = []
    for path in sorted(payload.rglob("*"), key=lambda item: item.relative_to(payload).as_posix()):
        relative = path.relative_to(payload).as_posix()
        if path.is_dir() and not path.is_symlink():
            continue
        record = record_for(path, relative, payload)
        record["path"] = "payload/" + relative
        records.append(record)
    if not records:
        raise UpdateError("payload is empty")
    return records


def validate_manifest(manifest):
    if manifest.get("schemaVersion") != SCHEMA:
        raise UpdateError("unsupported update manifest schema")
    validate_release(manifest.get("release"))
    if manifest.get("dataCompatibility") != "unchanged":
        raise UpdateError("update refused: data schema/compatibility is not declared unchanged")
    records = manifest.get("files")
    if not isinstance(records, list) or not records:
        raise UpdateError("update manifest has no payload files")
    paths = set()
    for record in records:
        relative = safe_relative(record.get("path")).as_posix()
        if not relative.startswith("payload/") or relative == "payload/":
            raise UpdateError(f"file is outside payload: {relative}")
        if relative in paths:
            raise UpdateError(f"duplicate manifest path: {relative}")
        paths.add(relative)
        if record.get("type") not in {"file", "symlink"}:
            raise UpdateError(f"unsupported manifest type: {relative}")
        if not isinstance(record.get("mode"), int) or record["mode"] & ~0o777:
            raise UpdateError(f"invalid mode: {relative}")
        if not re.fullmatch(r"sha256:[0-9a-f]{64}", record.get("sha256", "")):
            raise UpdateError(f"invalid SHA-256: {relative}")
    for relative in paths:
        parts = relative.split("/")
        for index in range(1, len(parts) - 1):
            parent = "/".join(parts[:index + 1])
            if parent in paths:
                raise UpdateError(f"payload file is also a parent directory: {parent}")
    return records


def zip_info(name, data, mode, file_type=stat.S_IFREG):
    info = zipfile.ZipInfo(name, (1980, 1, 1, 0, 0, 0))
    info.create_system = 3
    info.compress_type = zipfile.ZIP_DEFLATED
    info.external_attr = (file_type | mode) << 16
    return info, data


def make_package(payload, release, output, data_compatible):
    validate_release(release)
    if not data_compatible:
        raise UpdateError("pack requires explicit --data-compatible review; schema migrations are not auto-updatable")
    payload = payload.resolve()
    output = output.resolve()
    if not payload.is_dir() or inside(output, payload):
        raise UpdateError("payload must be a directory and output must be outside it")
    manifest = {"schemaVersion": SCHEMA, "release": release, "dataCompatibility": "unchanged", "files": payload_records(payload)}
    manifest_bytes = (json.dumps(manifest, indent=2, sort_keys=True) + "\n").encode()
    output.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(output, "w") as archive:
        archive.writestr(*zip_info("manifest.json", manifest_bytes, 0o644))
        for record in manifest["files"]:
            relative = pathlib.PurePosixPath(record["path"]).relative_to("payload")
            path = payload.joinpath(*relative.parts)
            data = os.readlink(path).encode() if record["type"] == "symlink" else path.read_bytes()
            kind = stat.S_IFLNK if record["type"] == "symlink" else stat.S_IFREG
            archive.writestr(*zip_info(record["path"], data, record["mode"], kind))
    return sha256_file(output)


def verify_extracted(manifest, destination):
    records = validate_manifest(manifest)
    expected = {record["path"] for record in records}
    actual = set()
    payload_root = destination / "payload"
    for path in payload_root.rglob("*"):
        if path.is_file() or path.is_symlink():
            actual.add("payload/" + path.relative_to(payload_root).as_posix())
    if actual != expected:
        raise UpdateError(f"installed payload file set differs from manifest: extra={sorted(actual - expected)}, missing={sorted(expected - actual)}")
    for record in records:
        relative = safe_relative(record["path"])
        path = destination.joinpath(*relative.parts)
        if path.is_symlink():
            if record["type"] != "symlink":
                raise UpdateError(f"unexpected symlink: {relative}")
            link = os.readlink(path)
            payload = link.encode()
            if os.path.isabs(link) or not inside((path.parent / link).resolve(), payload_root.resolve()):
                raise UpdateError(f"absolute or escaping installed symlink: {relative}")
        elif path.is_file():
            if record["type"] != "file":
                raise UpdateError(f"expected symlink: {relative}")
            payload = None
        else:
            raise UpdateError(f"missing installed payload file: {relative}")
        actual = sha256_file(path) if payload is None else sha256_bytes(payload)
        if actual != record["sha256"]:
            raise UpdateError(f"payload digest mismatch: {relative}")
        if record["type"] == "file" and stat.S_IMODE(path.lstat().st_mode) != record["mode"]:
            raise UpdateError(f"payload mode mismatch: {relative}")


def extract_package(package, destination):
    destination.mkdir()
    try:
        with zipfile.ZipFile(package) as archive:
            names = [info.filename for info in archive.infolist() if not info.is_dir()]
            if len(names) != len(set(names)) or "manifest.json" not in names:
                raise UpdateError("duplicate or missing update archive entries")
            for name in names:
                safe_relative(name)
            if archive.getinfo("manifest.json").file_size > 1024 * 1024:
                raise UpdateError("update manifest is too large")
            manifest_bytes = archive.read("manifest.json")
            manifest = json.loads(manifest_bytes)
            records = validate_manifest(manifest)
            if set(names) != {"manifest.json", *(record["path"] for record in records)}:
                raise UpdateError("archive and manifest file lists differ")
            (destination / "manifest.json").write_bytes(manifest_bytes)
            (destination / "manifest.json").chmod(0o644)
            # Regular files first; symlinks cannot become parent directories.
            for record in sorted(records, key=lambda item: item["type"] == "symlink"):
                relative = safe_relative(record["path"])
                target = destination.joinpath(*relative.parts)
                target.parent.mkdir(parents=True, exist_ok=True)
                info = archive.getinfo(record["path"])
                if info.flag_bits & 1:
                    raise UpdateError("encrypted update entries are not allowed")
                data = archive.read(record["path"])
                if record["type"] == "symlink":
                    link = data.decode()
                    if os.path.isabs(link):
                        raise UpdateError(f"absolute archive symlink: {relative}")
                    resolved = (target.parent / link).resolve()
                    if not inside(resolved, (destination / "payload").resolve()):
                        raise UpdateError(f"escaping archive symlink: {relative}")
                    target.symlink_to(link)
                else:
                    with target.open("xb") as handle:
                        handle.write(data)
                    target.chmod(record["mode"])
            verify_extracted(manifest, destination)
            verify_bundled_apps(destination / "payload")
            return manifest, sha256_bytes(manifest_bytes)
    except Exception:
        shutil.rmtree(destination)
        raise


def verify_bundled_apps(payload):
    if sys.platform != "darwin" or not payload.exists():
        return
    for path in payload.rglob("*.app"):
        if path.is_dir():
            subprocess.run(["codesign", "--verify", "--deep", "--strict", str(path)], check=True)


def atomic_link(install_root, name, target):
    destination = install_root / name
    if (destination.exists() or destination.is_symlink()) and not destination.is_symlink():
        raise UpdateError(f"refusing to replace non-symlink {name}; preserve it and choose an empty install root")
    temporary = install_root / f".{name}-{os.getpid()}.tmp"
    if temporary.exists() or temporary.is_symlink():
        raise UpdateError(f"stale updater temporary path: {temporary}")
    temporary.symlink_to(target)
    os.replace(temporary, destination)


def read_release_link(install_root, name):
    link = install_root / name
    if not link.is_symlink():
        raise UpdateError(f"missing or non-symlink {name}")
    target = os.readlink(link)
    parts = pathlib.PurePosixPath(target).parts
    if os.path.isabs(target) or not parts or parts[0] != "releases":
        raise UpdateError(f"unsafe {name} link")
    resolved = link.resolve()
    releases = (install_root / "releases").resolve()
    if not inside(resolved, releases) or not resolved.is_dir():
        raise UpdateError(f"escaping or missing {name} target")
    return target, resolved


def validate_layout(install_root, data_dir):
    install_root = install_root.resolve()
    data_dir = data_dir.resolve()
    if not data_dir.is_dir():
        raise UpdateError(f"data directory does not exist: {data_dir}")
    if inside(install_root, data_dir) or inside(data_dir, install_root):
        raise UpdateError("data and release trees must be disjoint")
    return install_root, data_dir


def apply(package, install_root, data_dir):
    install_root, _ = validate_layout(install_root, data_dir)
    install_root.mkdir(parents=True, exist_ok=True)
    (install_root / "releases").mkdir(exist_ok=True)
    old_current = read_release_link(install_root, "current")[0] if (install_root / "current").is_symlink() else None
    stage = pathlib.Path(tempfile.mkdtemp(prefix=".staging-", dir=install_root))
    stage.rmdir()  # extract_package creates the directory and owns cleanup on failure.
    final = None
    try:
        manifest, manifest_digest = extract_package(package, stage)
        release_dir_name = f"{manifest['release']}-{manifest_digest.removeprefix('sha256:')[:16]}"
        final = install_root / "releases" / release_dir_name
        if final.is_symlink():
            raise UpdateError(f"release directory must not be a symlink: {final}")
        if final.exists():
            with (final / "manifest.json").open("rb") as handle:
                if hashlib.sha256(handle.read()).hexdigest() != manifest_digest.removeprefix("sha256:"):
                    raise UpdateError("existing release identity has a different manifest")
            verify_extracted(manifest, final)
            shutil.rmtree(stage)
        else:
            os.replace(stage, final)
        relative_target = f"releases/{release_dir_name}/payload"
        if old_current and old_current != relative_target:
            atomic_link(install_root, "previous", old_current)
        atomic_link(install_root, "current", relative_target)
    except Exception:
        if stage.exists():
            shutil.rmtree(stage)
        raise
    return manifest["release"], relative_target


def rollback(install_root, data_dir):
    install_root, _ = validate_layout(install_root, data_dir)
    current_target, _ = read_release_link(install_root, "current")
    previous_target, previous_path = read_release_link(install_root, "previous")
    manifest = json.loads((previous_path.parent / "manifest.json").read_text())
    verify_extracted(manifest, previous_path.parent)
    verify_bundled_apps(previous_path)
    # Prepare rollback first, then change the active link atomically. A crash
    # before the second operation leaves the active release untouched.
    atomic_link(install_root, "previous", current_target)
    atomic_link(install_root, "current", previous_target)
    return manifest["release"], previous_target


def status(install_root):
    _, current = read_release_link(install_root.resolve(), "current")
    manifest = json.loads((current.parent / "manifest.json").read_text())
    return manifest["release"], current


def _rewrite_with_tampered_payload(source, destination):
    with zipfile.ZipFile(source) as original, zipfile.ZipFile(destination, "w") as changed:
        for info in original.infolist():
            data = original.read(info.filename)
            if info.filename == "payload/bin/Knobler":
                data = b"tampered"
            changed.writestr(info, data)


def selftest():
    with tempfile.TemporaryDirectory() as directory:
        root = pathlib.Path(directory)
        data = root / "user-data"
        (data / "journal").mkdir(parents=True)
        (data / "journal/events.sqlite").write_bytes(b"owner events\x00\xff")
        (data / "note.txt").write_text("keep me\n")
        before = tree_digest(data)
        install = root / "install"
        packages = []
        for version in ("v1", "v2"):
            payload = root / f"payload-{version}"
            (payload / "bin").mkdir(parents=True)
            executable = payload / "bin/Knobler"
            executable.write_text(f"#!/bin/sh\necho {version}\n")
            executable.chmod(0o755)
            (payload / "latest").symlink_to("bin/Knobler")
            package = root / f"{version}.knobler-update"
            make_package(payload, version, package, True)
            packages.append(package)
        apply(packages[0], install, data)
        apply(packages[1], install, data)
        apply(packages[1], install, data)
        active_after_update = (install / "current/bin/Knobler").read_text()
        rolled_back, _ = rollback(install, data)
        active_after_rollback = (install / "current/bin/Knobler").read_text()
        after = tree_digest(data)

        tampered = root / "tampered.knobler-update"
        _rewrite_with_tampered_payload(packages[1], tampered)
        rejected = False
        try:
            apply(tampered, install, data)
        except UpdateError as error:
            rejected = "digest mismatch" in str(error)
        after_tamper = tree_digest(data)
        (install / "previous/extra").write_text("not in manifest")
        extra_rejected = False
        try:
            rollback(install, data)
        except UpdateError as error:
            extra_rejected = "file set differs" in str(error)
        after_extra = tree_digest(data)
        still_v1 = "v1" in (install / "current/bin/Knobler").read_text()
    ok = (
        "v2" in active_after_update and rolled_back == "v1" and "v1" in active_after_rollback
        and before == after == after_tamper == after_extra and rejected and extra_rejected and still_v1
    )
    print("update selftest:", (
        f"PASS (v1 -> v2 -> rollback v1; data {before} unchanged; tampered archive and extra installed file rejected)" if ok
        else f"FAIL update={active_after_update!r} rollback={rolled_back} data={before}/{after}/{after_tamper}/{after_extra} rejected={rejected}/{extra_rejected}"
    ))
    return 0 if ok else 1


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    pack = commands.add_parser("pack", help="build a deterministic content-verified update archive")
    pack.add_argument("--payload", type=pathlib.Path, required=True)
    pack.add_argument("--release", required=True)
    pack.add_argument("--output", type=pathlib.Path, required=True)
    pack.add_argument("--data-compatible", action="store_true", help="assert no data schema or read/write compatibility change")
    for name in ("apply", "rollback"):
        command = commands.add_parser(name)
        command.add_argument("--install-root", type=pathlib.Path, required=True)
        command.add_argument("--data-dir", type=pathlib.Path, required=True)
        if name == "apply":
            command.add_argument("--package", type=pathlib.Path, required=True)
    status_command = commands.add_parser("status")
    status_command.add_argument("--install-root", type=pathlib.Path, required=True)
    commands.add_parser("selftest")
    args = parser.parse_args()
    try:
        if args.command == "selftest":
            return selftest()
        if args.command == "pack":
            digest = make_package(args.payload, args.release, args.output, args.data_compatible)
            print(f"update package: {args.output} {digest}")
        elif args.command == "apply":
            release, target = apply(args.package, args.install_root, args.data_dir)
            print(f"update active: {release} ({target}); data directory untouched")
        elif args.command == "rollback":
            release, target = rollback(args.install_root, args.data_dir)
            print(f"rollback active: {release} ({target}); data directory untouched")
        elif args.command == "status":
            release, target = status(args.install_root)
            print(f"update status: {release} ({target})")
    except (OSError, ValueError, KeyError, UpdateError, zipfile.BadZipFile, json.JSONDecodeError, subprocess.CalledProcessError) as error:
        print(f"update: FAIL: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
