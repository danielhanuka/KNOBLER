#!/usr/bin/env python3
"""Build tagged, clean Apple releases and record signing/notarization evidence.

D-02/D-14 defaults: ad-hoc Mac signing and free Personal Team iOS development.
No Apple credential is read by this script. Notarization uses only an existing
notarytool keychain profile and requires a Developer ID Application identity.
"""
import argparse
import datetime
import hashlib
import json
import os
import pathlib
import platform
import plistlib
import re
import shlex
import shutil
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
XCODEGEN_VERSION = "Version: 2.46.0"


class ReleaseError(Exception):
    pass


def run(arguments, cwd=ROOT, capture=False, emit=True):
    print("+", " ".join(shlex.quote(str(argument)) for argument in arguments), flush=True)
    result = subprocess.run(
        [str(argument) for argument in arguments], cwd=cwd, text=True,
        stdout=subprocess.PIPE if capture else None,
        stderr=subprocess.PIPE if capture else None,
    )
    if emit and capture and result.stdout:
        print(result.stdout, end="")
    if emit and capture and result.stderr:
        print(result.stderr, end="", file=sys.stderr)
    if result.returncode:
        raise ReleaseError(f"command failed ({result.returncode}): {arguments[0]}")
    return result


def mac_signing_route(identity, notary_profile, require_notarization):
    identity = identity or "-"
    if require_notarization and not notary_profile:
        raise ReleaseError("--require-notarization needs an existing --notary-profile")
    if notary_profile and (identity == "-" or not identity.startswith("Developer ID Application")):
        raise ReleaseError("notarization requires a Developer ID Application identity; ad-hoc/development signing is not notarizable")
    if identity == "-":
        return {"route": "ad-hoc (D-14)", "notarization": "unavailable under unpaid D-02 route"}
    if notary_profile:
        return {"route": "Developer ID Application", "notarization": "requested"}
    return {"route": "Apple development signing (D-02)", "notarization": "not requested"}


def ios_signing_route(team):
    if not re.fullmatch(r"[A-Z0-9]{10}", team or ""):
        raise ReleaseError("iOS needs --team (or KNOBLER_APPLE_TEAM_ID) with the 10-character Personal Team ID")
    return {"route": "free Personal Team development (D-02)", "notarization": "not applicable to iOS"}


def ensure_tagged_clean(tag):
    commit = run(["git", "rev-parse", "HEAD"], capture=True).stdout.strip()
    tagged = run(["git", "rev-parse", f"{tag}^{{commit}}"], capture=True).stdout.strip()
    exact = run(["git", "describe", "--exact-match", "--tags", "HEAD"], capture=True).stdout.strip()
    status = run(["git", "status", "--porcelain"], capture=True).stdout.strip()
    if commit != tagged or exact != tag:
        raise ReleaseError(f"HEAD {commit} is not exactly tag {tag} ({tagged})")
    if status:
        raise ReleaseError("release tree is not clean:\n" + status)
    return commit


def prepare(tag, output):
    for tool in ("git", "python3", "xcodegen", "xcodebuild", "codesign", "ditto"):
        if not shutil.which(tool):
            raise ReleaseError(f"required release tool missing: {tool}")
    version = run(["xcodegen", "--version"], capture=True).stdout.strip()
    if version != XCODEGEN_VERSION:
        raise ReleaseError(f"xcodegen drift: expected {XCODEGEN_VERSION}, got {version}")
    commit = ensure_tagged_clean(tag)
    if output.exists() and any(output.iterdir()):
        raise ReleaseError(f"release output is not empty; preserve it and choose another path: {output}")
    work = output / "build"
    dist = output / "release"
    work.mkdir(parents=True, exist_ok=True)
    dist.mkdir(parents=True, exist_ok=True)
    return commit, work, dist


def safe_tag(tag):
    return re.sub(r"[^A-Za-z0-9._-]+", "-", tag)


def copy_notices(dist):
    for relative in (
        "docs/THIRD_PARTY_NOTICES.md",
        "packaging/THIRD_PARTY_NOTICES.md",
        "packaging/dependency-pins.json",
    ):
        destination = dist / relative
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(ROOT / relative, destination)
    shutil.copytree(ROOT / "packaging/licenses", dist / "packaging/licenses", dirs_exist_ok=True)
    # docs/THIRD_PARTY_NOTICES.md links to docs/licenses/*: ship those texts beside it.
    shutil.copytree(ROOT / "docs/licenses", dist / "docs/licenses", dirs_exist_ok=True)
    # Preserve the pre-existing supplemental notice sources as well.
    legacy = dist / "licenses"
    legacy.mkdir(exist_ok=True)
    shutil.copy2(ROOT / "apps/mac/licenses/SwiftTerm.md", legacy / "SwiftTerm.md")
    shutil.copy2(ROOT / "web/surface/vendor/THIRD-PARTY-NOTICES.txt", legacy / "codemirror-THIRD-PARTY-NOTICES.txt")


def write_sbom(dist):
    result = run(["python3", "scripts/license_check.py", "--sbom"], capture=True, emit=False)
    (dist / "sbom.json").write_text(result.stdout)


def write_toolchain(dist):
    commands = {
        "macOS": ["sw_vers"],
        "Xcode": ["xcodebuild", "-version"],
        "Swift": ["swift", "--version"],
        "Rust": ["rustc", "--version"],
        "Cargo": ["cargo", "--version"],
        "Node": ["node", "--version"],
        "XcodeGen": ["xcodegen", "--version"],
    }
    text = []
    for name, command in commands.items():
        if shutil.which(command[0]):
            result = run(command, capture=True)
            text.append(f"## {name}\n{result.stdout.strip()}\n")
    (dist / "toolchain.txt").write_text("\n".join(text))


def write_release_json(dist, tag, commit, platform_name, route):
    value = {
        "schemaVersion": 1,
        "tag": tag,
        "commit": commit,
        "platform": platform_name,
        "signingRoute": route["route"],
        "sourceRevisionIsTaggedAndClean": True,
    }
    (dist / "release.json").write_text(json.dumps(value, indent=2, sort_keys=True) + "\n")


def write_sha256sums(dist):
    lines = []
    for path in sorted(dist.rglob("*")):
        if path.is_file() and path.name != "SHA256SUMS":
            digest = hashlib.sha256(path.read_bytes()).hexdigest()
            lines.append(f"{digest}  {path.relative_to(dist).as_posix()}")
    (dist / "SHA256SUMS").write_text("\n".join(lines) + "\n")


def certificate_details(bundle, work):
    with tempfile.TemporaryDirectory(prefix="signing-cert-", dir=work) as directory:
        prefix = pathlib.Path(directory) / "leaf"
        run(["codesign", "-d", f"--extract-certificates={prefix}", str(bundle)], capture=True)
        certificate = pathlib.Path(str(prefix) + "0")
        if not certificate.exists():
            return {"expiresAt": None, "sha256": None}
        expiry = run(["openssl", "x509", "-inform", "DER", "-in", str(certificate), "-noout", "-enddate"], capture=True).stdout.strip()
        fingerprint = run(["openssl", "x509", "-inform", "DER", "-in", str(certificate), "-noout", "-fingerprint", "-sha256"], capture=True).stdout.strip()
        return {
            "expiresAt": expiry.removeprefix("notAfter=") or None,
            "sha256": fingerprint.removeprefix("sha256 Fingerprint=").removeprefix("SHA256 Fingerprint=") or None,
        }


def provisioning_expiry(bundle, platform_name):
    relative = "embedded.mobileprovision" if platform_name == "ios" else "Contents/embedded.provisionprofile"
    profile = bundle / relative
    if not profile.exists():
        return None
    # The decoded profile can contain device UDIDs and personal team metadata.
    # Never echo it; retain only ExpirationDate in signing.json.
    result = run(["security", "cms", "-D", "-i", str(profile)], capture=True, emit=False)
    plist = plistlib.loads(result.stdout.encode())
    expiry = plist.get("ExpirationDate")
    return expiry.isoformat() if isinstance(expiry, datetime.datetime) else None


def record_signing(bundle, platform_name, dist, work, tag, commit, notarization):
    run(["codesign", "--verify", "--deep", "--strict", "--verbose=4", str(bundle)])
    details = run(["codesign", "-dvvv", str(bundle)], capture=True)
    text = details.stdout + details.stderr
    # Do not embed the owner's home directory in the redistributable evidence.
    text = re.sub(r"(?m)^Executable=.*$", f"Executable={bundle.name}", text)
    (dist / "codesign.txt").write_text(text)
    team = re.search(r"^TeamIdentifier=(.*)$", text, re.MULTILINE)
    ad_hoc = "Signature=adhoc" in text or "(adhoc)" in text
    certificate = {"expiresAt": None, "sha256": None} if ad_hoc else certificate_details(bundle, work)
    profile_expiry = provisioning_expiry(bundle, platform_name)
    record = {
        "schemaVersion": 1,
        "tag": tag,
        "commit": commit,
        "platform": platform_name,
        "bundleIdentifier": "app.knobler.ios" if platform_name == "ios" else "app.knobler.mac",
        "teamIdentifier": None if ad_hoc or not team or team.group(1) == "not set" else team.group(1),
        "signature": "ad-hoc" if ad_hoc else "certificate",
        "certificateSha256": certificate["sha256"],
        "certificateExpiresAt": certificate["expiresAt"],
        "provisioningProfileExpiresAt": profile_expiry,
        "signingExpiry": "not applicable (ad-hoc has no certificate expiry)" if ad_hoc else (profile_expiry or certificate["expiresAt"] or "unavailable"),
        "notarization": notarization,
        "recordedAt": datetime.datetime.now(datetime.timezone.utc).isoformat(),
    }
    (dist / "signing.json").write_text(json.dumps(record, indent=2, sort_keys=True) + "\n")


def notarize_mac(app, identity, profile, work):
    if not profile:
        return "not requested; unavailable without a paid Developer ID route (D-02)"
    mac_signing_route(identity, profile, True)
    archive = work / "Knobler-notarization.zip"
    run(["ditto", "-c", "-k", "--keepParent", str(app), str(archive)])
    submission = run([
        "xcrun", "notarytool", "submit", str(archive), "--keychain-profile", profile,
        "--wait", "--output-format", "json",
    ], capture=True)
    (work / "notarytool.json").write_text(submission.stdout)
    run(["xcrun", "stapler", "staple", str(app)])
    run(["xcrun", "stapler", "validate", str(app)])
    run(["spctl", "--assess", "--type", "execute", "--verbose=4", str(app)])
    return "notarized and stapled; Gatekeeper assessment passed"


def build_mac(args):
    route = mac_signing_route(args.identity, args.notary_profile, args.require_notarization)
    output = args.output.resolve()
    commit, work, dist = prepare(args.tag, output)
    write_sbom(dist)
    copy_notices(dist)
    write_toolchain(dist)
    write_release_json(dist, args.tag, commit, "macos", route)
    run(["bash", "scripts/ci.sh"])
    run(["xcodegen", "generate", "--quiet", "--spec", "apps/mac/project.yml"])
    architecture = platform.machine()
    if architecture not in {"arm64", "x86_64"}:
        raise ReleaseError(f"unsupported Mac release architecture: {architecture}")
    derived = work / "xcode"
    run([
        "xcodebuild", "-quiet", "-project", "apps/mac/Knobler.xcodeproj", "-scheme", "Knobler",
        "-configuration", "Release", "-destination", f"platform=macOS,arch={architecture}",
        "-derivedDataPath", str(derived), "CODE_SIGNING_ALLOWED=YES", "CODE_SIGN_STYLE=Manual",
        f"CODE_SIGN_IDENTITY={args.identity}", f"DEVELOPMENT_TEAM={args.team}",
        "-skipPackagePluginValidation", "build",
    ])
    app = derived / "Build/Products/Release/Knobler.app"
    if not app.is_dir():
        raise ReleaseError(f"Mac app was not produced: {app}")
    run(["bash", "scripts/ci.sh", "--scan-only", str(app)])
    notarization = notarize_mac(app, args.identity, args.notary_profile, work) if args.notary_profile else route["notarization"]
    record_signing(app, "macos", dist, work, args.tag, commit, notarization)
    archive = dist / f"Knobler-{safe_tag(args.tag)}-macos-{architecture}.zip"
    run(["ditto", "-c", "-k", "--keepParent", str(app), str(archive)])
    write_sha256sums(dist)
    print(f"Mac release: {archive}")
    print(f"Signing and expiry: {dist / 'signing.json'}")


def build_ios(args):
    route = ios_signing_route(args.team)
    output = args.output.resolve()
    commit, work, dist = prepare(args.tag, output)
    write_sbom(dist)
    copy_notices(dist)
    write_toolchain(dist)
    write_release_json(dist, args.tag, commit, "ios", route)
    run(["bash", "scripts/ci.sh"])
    run(["xcodegen", "generate", "--quiet", "--spec", "apps/ios/project.yml"])
    derived = work / "xcode"
    archive_path = work / "Knobler.xcarchive"
    run([
        "xcodebuild", "-quiet", "-project", "apps/ios/KnoblerIOS.xcodeproj", "-scheme", "KnoblerIOS",
        "-configuration", "Release", "-destination", "generic/platform=iOS", "-derivedDataPath", str(derived),
        "-archivePath", str(archive_path), f"DEVELOPMENT_TEAM={args.team}", "CODE_SIGN_STYLE=Automatic",
        "-allowProvisioningUpdates", "-skipPackagePluginValidation", "archive",
    ])
    applications = archive_path / "Products/Applications"
    apps = list(applications.glob("*.app")) if applications.is_dir() else []
    if len(apps) != 1:
        raise ReleaseError(f"expected one archived iOS .app, found {len(apps)}")
    app = apps[0]
    run(["bash", "scripts/ci.sh", "--scan-only", str(app)])
    export_options = work / "ExportOptions.plist"
    with export_options.open("wb") as handle:
        plistlib.dump({
            "method": "development", "destination": "export", "signingStyle": "automatic",
            "teamID": args.team, "compileBitcode": False, "stripSwiftSymbols": True,
        }, handle)
    export = work / "export"
    run([
        "xcodebuild", "-exportArchive", "-archivePath", str(archive_path), "-exportPath", str(export),
        "-exportOptionsPlist", str(export_options), "-allowProvisioningUpdates",
    ])
    ipas = list(export.glob("*.ipa"))
    if len(ipas) != 1:
        raise ReleaseError(f"expected one development IPA, found {len(ipas)}")
    artifact = dist / f"Knobler-{safe_tag(args.tag)}-ios-development.ipa"
    shutil.copy2(ipas[0], artifact)
    record_signing(app, "ios", dist, work, args.tag, commit, route["notarization"])
    write_sha256sums(dist)
    print(f"iOS development release: {artifact}")
    print(f"Signing and provisioning expiry: {dist / 'signing.json'}")


def selftest():
    ad_hoc = mac_signing_route("-", None, False)
    development = ios_signing_route("ABCDE12345")
    notary = mac_signing_route("Developer ID Application: Example", "existing-profile", True)
    rejected = []
    for call in (
        lambda: mac_signing_route("-", "existing-profile", True),
        lambda: mac_signing_route("Apple Development: Example", None, True),
        lambda: ios_signing_route(""),
    ):
        try:
            call()
        except ReleaseError:
            rejected.append(True)
    ok = (
        ad_hoc["route"] == "ad-hoc (D-14)" and "Personal Team" in development["route"]
        and notary["notarization"] == "requested" and len(rejected) == 3
    )
    print("Apple signing route selftest:", "PASS (D-02/D-14 defaults; unsafe notarization and missing team rejected)" if ok else "FAIL")
    return 0 if ok else 1


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    mac = commands.add_parser("mac", help="build, sign, optionally notarize, and package a tagged clean Mac release")
    mac.add_argument("--tag", required=True)
    mac.add_argument("--output", type=pathlib.Path, required=True)
    mac.add_argument("--identity", default=os.environ.get("KNOBLER_MAC_SIGN_IDENTITY", "-"))
    mac.add_argument("--team", default=os.environ.get("KNOBLER_APPLE_TEAM_ID", ""))
    mac.add_argument("--notary-profile", default=os.environ.get("KNOBLER_NOTARY_PROFILE"))
    mac.add_argument("--require-notarization", action="store_true")
    ios = commands.add_parser("ios", help="archive and export a tagged clean Personal Team iOS development release")
    ios.add_argument("--tag", required=True)
    ios.add_argument("--output", type=pathlib.Path, required=True)
    ios.add_argument("--team", default=os.environ.get("KNOBLER_APPLE_TEAM_ID", ""))
    commands.add_parser("selftest")
    args = parser.parse_args()
    try:
        if args.command == "selftest":
            return selftest()
        if args.command == "mac":
            build_mac(args)
        elif args.command == "ios":
            build_ios(args)
    except (OSError, ValueError, ReleaseError, subprocess.CalledProcessError, plistlib.InvalidFileException) as error:
        print(f"Apple release: FAIL: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
