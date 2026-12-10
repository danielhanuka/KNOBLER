// T103: the picker's openProject against a real knoblerd (no browser needed).
// Skips when the daemon binary is not built. `kn project create` is the reference.
import test, { before, after } from "node:test";
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { chmodSync, existsSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { unixCall } from "./src/link.js";
import { openProject } from "./src/project-picker.js";

const repoRoot = fileURLToPath(new URL("../../", import.meta.url));
const bin = (n) => ["target/debug", "crates/target/debug"].map((d) => join(repoRoot, d, n)).find(existsSync);
const KNOBLERD = process.env.KNOBLERD ?? bin("knoblerd");
const KN = process.env.KN ?? bin("kn");
const skip = !KNOBLERD || !KN || !existsSync(KNOBLERD);
const S = {};
const git = (d, a) => spawnSync("git", ["-C", d, "-c", "user.name=t", "-c", "user.email=t@t", ...a]);
const repo = () => {
  const p = realpathSync.native(mkdtempSync(join(tmpdir(), "t103-repo-")));
  writeFileSync(join(p, "a"), "x");
  git(p, ["init", "-q"]); git(p, ["add", "."]); git(p, ["commit", "-qm", "i"]);
  return p;
};
const request = (project) => (cmd, extra = {}, rev = 0) => unixCall(S.socket, cmd, {
  op_id: `op-${Math.random()}`, project_id: project, expected_rev: rev, schema: "0.0", ...extra });

before(async () => {
  if (skip) return;
  S.root = mkdtempSync(join(tmpdir(), "t103-daemon-")); chmodSync(S.root, 0o700);
  S.child = spawn(KNOBLERD, ["--root", S.root, "--port", "0", "--adapter", "sim:success"], { stdio: ["ignore", "pipe", "inherit"] });
  S.socket = (await new Promise((resolve, reject) => {
    let b = ""; S.child.stdout.on("data", (x) => { b += x; if (b.includes("\n")) resolve(JSON.parse(b.split("\n")[0])); });
    S.child.once("exit", (c) => reject(new Error(`daemon exited ${c}`)));
  })).socket;
  S.mac = repo(); S.web = repo(); S.plain = realpathSync.native(mkdtempSync(join(tmpdir(), "t103-plain-")));
});
after(() => {
  S.child?.kill();
  for (const d of [S.mac, S.web, S.plain, S.root]) if (d) rmSync(d, { recursive: true, force: true });
});

test("a repository opened by path becomes a project with the daemon's identity", { skip }, async () => {
  const r = await openProject({ request: request("web-proj"), projectId: "web-proj", root: S.web });
  assert.equal(r.ok, true);
  assert.equal(r.projectId, "web-proj");
  assert.equal(r.root, S.web);
});

test("a project made with kn project create has the same id and revision in the picker", { skip }, async () => {
  const made = spawnSync(KN, ["--root", S.root, "project", "create", "--project", "mac-proj",
    "--payload", JSON.stringify({ root: S.mac })], { encoding: "utf8" });
  assert.equal(made.status, 0, made.stderr);
  const ref = await request("mac-proj")("project.get");
  const r = await openProject({ request: request("mac-proj"), projectId: "mac-proj", root: S.mac });
  assert.equal(r.ok, true);
  assert.equal(r.rev, ref.project.rev);
  assert.equal(r.project.entity, "mac-proj");
});

test("a non-repository path gets a Hebrew error", { skip }, async () => {
  const r = await openProject({ request: request("plain-proj"), projectId: "plain-proj", root: S.plain });
  assert.equal(r.ok, false);
  assert.match(r.error.text, /אינו מאגר Git/);
});

test("an existing project is refused for a non-repository or different path", { skip }, async () => {
  const req = request("web-proj");
  for (const root of [S.plain, "/nonexistent/not-a-repo"]) {
    const r = await openProject({ request: req, projectId: "web-proj", root });
    assert.equal(r.ok, false);
    assert.match(r.error.text, /[֐-׿]/);
  }
});
