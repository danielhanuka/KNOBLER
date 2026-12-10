// T59 review — adversarial path probe. Verifies the two project-path guards:
//   1. assertProjectPath (JS boundary before any daemon call)
//   2. WRITE_SCRIPT (shell boundary, defense-in-depth for the PTY fallback)
// It also round-trips a CRLF/multi-byte file through the real daemon's PTY
// fallback to confirm the guards do not reject legitimate content.

import test from "node:test";
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { chmodSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { assertProjectPath, readFileBytes, writeFileBase64, WRITE_SCRIPT } from "../../web/app/src/workspace.js";
import { workspaceParams } from "../../web/app/src/kcp-client.js";
import { unixCall } from "../../web/app/src/link.js";

const REJECTED = [
  "", ".", "..", "/abs", "//x", "./x", "../x", "a/../b", "a/./b", "a//b",
  "a\\b", "a\0b", "a\nb", "a\rb", "/", "a/", "/a", "notes/../../etc/passwd",
];

test("assertProjectPath rejects every traversal/absolute/empty form", () => {
  for (const path of REJECTED) {
    assert.throws(() => assertProjectPath(path), /relative project path/, `expected reject: ${JSON.stringify(path)}`);
  }
});

test("assertProjectPath accepts valid project paths", () => {
  assert.equal(assertProjectPath("notes/hello.md"), "notes/hello.md");
  assert.equal(assertProjectPath("a..b.md"), "a..b.md"); // dots inside a component are legal
  assert.equal(assertProjectPath("src/lib.rs"), "src/lib.rs");
  assert.equal(assertProjectPath("שלום/עולם.txt"), "שלום/עולם.txt"); // Hebrew components
});

test("WRITE_SCRIPT shell guard rejects traversal at the shell boundary", () => {
  const shellSafe = REJECTED.filter((p) => p.length && !p.includes("\0") && !p.includes("\n") && !p.includes("\r"));
  for (const path of shellSafe) {
    const r = spawnSync("/bin/sh", ["-c", WRITE_SCRIPT, "sh", path, "aGk="], { encoding: "utf8" });
    assert.notEqual(r.status, 0, `shell guard should reject: ${JSON.stringify(path)} (exit ${r.status})`);
  }
  const tmp = mkdtempSync(join(tmpdir(), "knobler-t59-writeguard-"));
  try {
    const ok = spawnSync("/bin/sh", ["-c", WRITE_SCRIPT, "sh", "a..b.md", "aGk="], { encoding: "utf8", cwd: tmp });
    assert.equal(ok.status, 0, ok.stderr);
    assert.equal(readFileSync(join(tmp, "a..b.md"), "utf8"), "hi");
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
});

test("round-trips CRLF/multi-byte bytes through the real daemon PTY fallback", async () => {
  const binary = process.env.KNOBLERD || "target/debug/knoblerd";
  const root = mkdtempSync(join(tmpdir(), "knobler-t59-paths-"));
  chmodSync(root, 0o700);
  const child = spawn(binary, ["--root", root, "--port", "0"], { stdio: ["ignore", "pipe", "inherit"] });
  try {
    const ready = await new Promise((resolve, reject) => {
      let buf = "";
      child.stdout.on("data", (d) => {
        buf += d;
        const i = buf.indexOf("\n");
        if (i !== -1) resolve(JSON.parse(buf.slice(0, i)));
      });
      child.once("error", reject);
      child.once("exit", (c) => reject(new Error(`daemon exited ${c}`)));
    });
    const envelope = (opId, extra = {}) => ({ op_id: opId, project_id: "demo", expected_rev: 0, schema: "0.0", ...extra });
    const session = await unixCall(ready.socket, "local.web_session", envelope("op-paths-session"));
    // Mirror the KCP client's workspaceParams folding exactly (production path).
    const request = (method, params) => unixCall(ready.socket, method,
      workspaceParams(envelope("op-paths", params)));

    const work = mkdtempSync(join(tmpdir(), "knobler-t59-paths-work-"));
    await request("workspace.open", { root: work });

    const content = "שלום\r\ncafé ☕\nline3\r\n";
    await writeFileBase64(request, "probe-rt.md", Buffer.from(content, "utf8").toString("base64"));
    const readBack = Buffer.from(await readFileBytes(request, "probe-rt.md"), "utf8").toString("utf8");
    assert.equal(readBack, content);

    await assert.rejects(() => readFileBytes(request, "../outside"), /relative project path/);
    await assert.rejects(() => writeFileBase64(request, "a/../../x", "aGk="), /relative project path/);
    assert.ok(session.token, "session token present");
    rmSync(work, { recursive: true, force: true });
  } finally {
    child.kill();
    await new Promise((resolve) => child.once("exit", resolve));
    rmSync(root, { recursive: true, force: true });
  }
});
