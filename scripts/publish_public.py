#!/usr/bin/env python3
"""Build, scan and (optionally) publish the public snapshot of KNOBLER.

The private development repository keeps the full history. The public repository
(github.com/danielhanuka/KNOBLER, D-18) receives a cleaned snapshot of one revision as a new
commit on top of its own history; nothing is force-pushed.

    python3 scripts/publish_public.py                 # export HEAD and scan; changes nothing
    python3 scripts/publish_public.py --rev phase2-rc8
    python3 scripts/publish_public.py --commit DIR    # also commit the snapshot into a clone DIR of the public repo
                                                      # (pushing that clone stays a separate, deliberate step)

What is left out: private research and strategy, binaries of any kind (their debug info holds local
paths), supervisor state. What is scanned: the local user name and home path, this Mac's host
names, the committer's own e-mail, hardware ids, signing team ids and certificate hashes, private
keys and common token shapes. Private values are read from this machine at run time and never
written into the repository. Any hit stops the run.
"""
import argparse
import getpass
import hashlib
import os
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

EXCLUDE_PREFIXES = (
    "research/",
    "KNOBLER-BREAKTHROUGH-INNOVATION.md",
    "KNOBLER-NEXT-PRODUCT-STRATEGY.md",
    ".knobler-dev/",
)
# Lead operations memory (LAN addresses, executor quirks, dated notes) stays private; its rules
# (README.md) and index are published because the skills name them.
MEMORY_PUBLIC = (".agents/memory/README.md", ".agents/memory/INDEX.md")
# Screenshots and recordings can show local paths in their pixels, which no text scan sees
# (an audit found the user's home path in Mac captures under evidence/). Evidence media stays
# private; public product images live under docs/assets/ and are reviewed by eye.
MEDIA_SUFFIXES = (".png", ".jpg", ".jpeg", ".gif", ".heic", ".mov", ".mp4", ".webm")
BINARY_SUFFIXES = (
    ".zip", ".tar", ".gz", ".tgz", ".dylib", ".a", ".o", ".so", ".dSYM", ".swiftmodule",
    ".ipa", ".app", ".mobileprovision", ".p12", ".p8", ".cer",
    ".swiftdoc", ".swiftsourceinfo", ".abi.json",
)
PUBLIC_AUTHOR = "danielhanuka <365316766+danielhanuka@users.noreply.github.com>"

GENERIC_PATTERNS = {
    "private key": re.compile(r"-----BEGIN [A-Z ]*PRIVATE KEY-----"),
    "OpenAI-style key": re.compile(r"\bsk-[A-Za-z0-9_-]{20,}"),
    "GitHub token": re.compile(r"\bgh[pousr]_[A-Za-z0-9]{30,}"),
    "AWS access key": re.compile(r"\bAKIA[0-9A-Z]{16}\b"),
    "Slack token": re.compile(r"\bxox[abpr]-[A-Za-z0-9-]{10,}"),
    "Apple hardware id": re.compile(r"\b0000[0-9A-F]{4}-[0-9A-F]{16}\b"),
    "Apple team id": re.compile(r"(?:TeamIdentifier|DEVELOPMENT_TEAM|team[ _-]?id)\W{0,4}(?!<)[A-Z0-9]{10}\b", re.I),
    "certificate hash": re.compile(r"(?:certificate|cert)[^\n]{0,40}(?:SHA-?1|fingerprint)\W{0,4}[0-9A-Fa-f:]{40,59}\b", re.I),
}
# Deliberate fixtures that tests feed to the secret guard: fake by construction, safe to publish.
FIXTURE_MARKERS = ("EXAMPLE", "FAKE", "0123456789", "must-not", "12345678901234567890", "abcdef0123")


def sh(args, **kw):
    return subprocess.run(args, check=True, text=True, capture_output=True, **kw).stdout.strip()


def local_identifiers():
    """Values that must never appear publicly, read from this machine."""
    values = {"user name": getpass.getuser(), "home path": os.path.expanduser("~")}
    for key in ("LocalHostName", "ComputerName", "HostName"):
        try:
            v = sh(["scutil", "--get", key])
            if v:
                values["host " + key] = v
        except (subprocess.CalledProcessError, FileNotFoundError):
            pass
    try:
        email = sh(["git", "-C", ROOT, "config", "user.email"])
        if email and "noreply" not in email:
            values["committer e-mail"] = email
    except subprocess.CalledProcessError:
        pass
    for iface in ("en0", "en1"):  # this Mac's current LAN addresses (evidence once held one)
        try:
            v = sh(["ipconfig", "getifaddr", iface])
            if v:
                values["LAN address " + iface] = v
        except (subprocess.CalledProcessError, FileNotFoundError):
            pass
    # Short or generic values would match ordinary words; keep only distinctive ones.
    return {k: v for k, v in values.items() if len(v) >= 5}


def excluded(path):
    if path.startswith(".agents/memory/") and path not in MEMORY_PUBLIC:
        return True
    if path.startswith("evidence/") and path.lower().endswith(MEDIA_SUFFIXES):
        return True
    # Build caches committed by older revisions (now ignored in .gitignore) hold local paths.
    if path.startswith("evidence/") and ("/.review-target/" in path or "/target/" in path):
        return True
    return path.startswith(EXCLUDE_PREFIXES) or any(
        part.endswith(BINARY_SUFFIXES) for part in path.split("/"))


def export(rev, dest):
    """Write the tracked files of `rev` into dest, minus exclusions. Returns (kept, dropped)."""
    archive = subprocess.run(["git", "-C", ROOT, "archive", "--format=tar", rev], check=True,
                             capture_output=True).stdout
    kept, dropped = [], []
    with tempfile.TemporaryFile() as tmp:
        tmp.write(archive)
        tmp.seek(0)
        with tarfile.open(fileobj=tmp) as tar:
            for member in tar.getmembers():
                if not member.isfile():
                    continue
                if excluded(member.name):
                    dropped.append(member.name)
                    continue
                handle = tar.extractfile(member)
                if handle is None:
                    continue
                data = handle.read()
                if data[:4] in (b"\xcf\xfa\xed\xfe", b"\xca\xfe\xba\xbe", b"\x7fELF"):  # Mach-O, fat, ELF
                    dropped.append(member.name)
                    continue
                out = os.path.join(dest, member.name)
                os.makedirs(os.path.dirname(out), exist_ok=True)
                with open(out, "wb") as f:
                    f.write(data)
                os.chmod(out, member.mode & 0o777)
                kept.append(member.name)
    return kept, dropped


REVIEWED_MEDIA = "docs/assets/REVIEWED_MEDIA.sha256"


def reviewed_media(dest):
    """sha256 -> path of the images a person looked at before publication (`shasum -a 256` lines)."""
    path = os.path.join(dest, REVIEWED_MEDIA)
    if not os.path.exists(path):
        return {}
    return {line.split()[0]: line.split()[-1] for line in open(path, encoding="utf-8")
            if line.strip() and not line.startswith("#")}


def scan(dest, files):
    private = local_identifiers()
    hits = []
    reviewed = reviewed_media(dest)
    for rel in files:
        if rel.lower().endswith(MEDIA_SUFFIXES):
            # Pixels can show a home path or a name that no text scan sees: an image is
            # published only if its exact bytes were reviewed by eye and recorded.
            digest = hashlib.sha256(open(os.path.join(dest, rel), "rb").read()).hexdigest()
            if reviewed.get(digest) != rel:
                hits.append((rel, "image not in %s (view it, then add `shasum -a 256 %s`)" % (REVIEWED_MEDIA, rel)))
            continue
        try:
            text = open(os.path.join(dest, rel), encoding="utf-8").read()
        except (UnicodeDecodeError, OSError):
            text = open(os.path.join(dest, rel), "rb").read().decode("latin-1")
        for label, value in private.items():
            if value.lower() in text.lower():
                hits.append((rel, label))
        for label, pattern in GENERIC_PATTERNS.items():
            for m in pattern.finditer(text):
                if not any(marker in m.group(0) for marker in FIXTURE_MARKERS):
                    hits.append((rel, "%s: %s" % (label, m.group(0)[:24] + "…")))
                    break
    return hits, sorted(private)


def commit(dest, clone, rev):
    if not os.path.isdir(os.path.join(clone, ".git")):
        sys.exit("%s is not a git clone of the public repository" % clone)
    for name in os.listdir(clone):
        if name != ".git":
            p = os.path.join(clone, name)
            shutil.rmtree(p) if os.path.isdir(p) and not os.path.islink(p) else os.remove(p)
    for name in os.listdir(dest):
        s, d = os.path.join(dest, name), os.path.join(clone, name)
        shutil.copytree(s, d, symlinks=True) if os.path.isdir(s) else shutil.copy2(s, d)
    sh(["git", "-C", clone, "add", "-A"])
    if subprocess.run(["git", "-C", clone, "diff", "--cached", "--quiet"]).returncode == 0:
        print("public snapshot unchanged: nothing to commit")
        return
    short = sh(["git", "-C", ROOT, "rev-parse", "--short", rev])
    name, email = PUBLIC_AUTHOR.rsplit(" <", 1)
    env = dict(os.environ, GIT_AUTHOR_NAME=name, GIT_AUTHOR_EMAIL=email[:-1],
               GIT_COMMITTER_NAME=name, GIT_COMMITTER_EMAIL=email[:-1])
    sh(["git", "-C", clone, "commit", "-q", "-m", "KNOBLER: public snapshot of %s" % short], env=env)
    print("committed in %s: %s (not pushed)" % (clone, sh(["git", "-C", clone, "log", "--oneline", "-1"])))


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--rev", default="HEAD")
    ap.add_argument("--commit", metavar="CLONE", help="commit the scanned snapshot into this clone")
    ap.add_argument("--keep", action="store_true", help="keep the export directory")
    a = ap.parse_args()
    dest = tempfile.mkdtemp(prefix="knobler-public-")
    try:
        kept, dropped = export(a.rev, dest)
        hits, checked = scan(dest, kept)
        print("revision %s: %d files kept, %d left out" % (
            sh(["git", "-C", ROOT, "rev-parse", "--short", a.rev]), len(kept), len(dropped)))
        print("private values checked: %s" % ", ".join(checked))
        if hits:
            print("SCAN FAILED: %d hit(s); nothing published" % len(hits))
            for rel, what in hits[:50]:
                print("  %s: %s" % (rel, what))
            return 1
        # The snapshot must pass the repository's own plan checks on its own (a file it
        # leaves out may still be named by one it keeps).
        check = subprocess.run([sys.executable, "-B", os.path.join(dest, "scripts", "plan.py"), "validate"],
                               cwd=dest, capture_output=True, text=True)
        if check.returncode != 0:
            print("SNAPSHOT VALIDATE FAILED; nothing published")
            print("\n".join(line for line in check.stdout.splitlines() if line.startswith("ERROR"))[:4000])
            return 1
        print("snapshot validate: %s" % (check.stdout.strip().splitlines() or ["ok"])[-1])
        print("scan clean")
        if a.commit:
            commit(dest, os.path.abspath(a.commit), a.rev)
        if a.keep:
            print("export kept at %s" % dest)
        return 0
    finally:
        if not a.keep:
            shutil.rmtree(dest, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
