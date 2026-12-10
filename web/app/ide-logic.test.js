// T59 fast regression suite: drives explorer, editor, diff, terminal, activity
// and Kanban against a real daemon (knoblerd). The client connects through the
// loopback link bridge with a WebSocket, exactly as a browser tab does, and the
// panes are mounted in a minimal DOM (web/app/ide-dom.mjs) with a string-holder
// editor engine. The real-browser acceptance suite is ide.test.js; layout,
// glyph order and caret behaviour remain the interactive G4 checks.

import test, { before, after } from "node:test";
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { once } from "node:events";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

import { createHost, find, click, submit } from "./ide-dom.mjs";
import { mountIde } from "./src/ide.js";
import { createKcpClient } from "./src/kcp-client.js";
import { startLink, unixCall } from "./src/link.js";
import catalog from "../../fixtures/hebrew/messages.json" with { type: "json" };

const repoRoot = fileURLToPath(new URL("../../", import.meta.url));
const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
async function until(fn, timeout = 6000, label = "condition") {
  const start = Date.now();
  for (;;) {
    let value;
    try { value = fn(); } catch { value = false; }
    if (value) return value;
    if (Date.now() - start > timeout) throw new Error(`timeout waiting for ${label}`);
    await wait(25);
  }
}

const PROJECT = "demo";
const envelope = (opId, extra = {}) => ({
  op_id: opId, project_id: PROJECT, expected_rev: 0, schema: "0.0", ...extra,
});

// A pseudo-terminal is an OS capability the review sandbox may forbid (the same
// limit T52 documented). Skip the terminal pane then, unless the reviewer sets
// KNOBLER_REQUIRE_PTY=1 to turn the skip into a failure.
function ptyAvailable() {
  const result = spawnSync("python3", ["-c", "import pty; pty.openpty()"], { stdio: "ignore" });
  return result.status === 0;
}

function findDaemon() {
  if (process.env.KNOBLERD) {
    if (existsSync(process.env.KNOBLERD)) return process.env.KNOBLERD;
    const fromRoot = join(repoRoot, process.env.KNOBLERD);
    if (existsSync(fromRoot)) return fromRoot;
    return process.env.KNOBLERD;
  }
  for (const dir of ["target/debug", "crates/target/debug"]) {
    const path = join(repoRoot, dir, "knoblerd");
    if (existsSync(path)) return path;
  }
  const target = join(tmpdir(), "knobler-t59-target");
  const result = spawnSync("cargo", ["build", "-p", "knoblerd", "--quiet",
    "--manifest-path", join(repoRoot, "Cargo.toml")], {
    env: { ...process.env, CARGO_TARGET_DIR: target },
    stdio: "inherit",
    timeout: 15 * 60_000,
  });
  if (result.status !== 0) throw new Error("cannot build knoblerd");
  return join(target, "debug", "knoblerd");
}

async function startDaemon(binary) {
  const root = mkdtempSync(join(tmpdir(), "knobler-t59-"));
  chmodSync(root, 0o700);
  const child = spawn(binary, ["--root", root, "--port", "0"], {
    stdio: ["ignore", "pipe", "inherit"],
  });
  const ready = new Promise((resolve, reject) => {
    let buffer = "";
    child.stdout.on("data", (data) => {
      buffer += data;
      const newline = buffer.indexOf("\n");
      if (newline === -1) return;
      const line = buffer.slice(0, newline);
      buffer = buffer.slice(newline + 1);
      resolve(JSON.parse(line));
    });
    child.once("error", reject);
    child.once("exit", (code) => reject(new Error(`daemon exited ${code}`)));
  });
  return { child, root, ready };
}

function git(dir, args) {
  const result = spawnSync("git", ["-C", dir, "-c", "user.name=t", "-c", "user.email=t@t", ...args], {
    encoding: "utf8",
  });
  assert.equal(result.status, 0, `git ${args.join(" ")}: ${result.stderr}`);
}

function initRepo(dir) {
  mkdirSync(join(dir, "src"), { recursive: true });
  mkdirSync(join(dir, "notes"), { recursive: true });
  writeFileSync(join(dir, "src", "lib.rs"), "pub fn compute() -> u8 { 1 }\n" +
    Array.from({ length: 40 }, (_, i) => `// filler ${i + 1}\n`).join(""));
  writeFileSync(join(dir, "src", "main.rs"), "fn main() {\n    compute();\n}\n");
  writeFileSync(join(dir, "notes", "hello.md"), HELLO);
  writeFileSync(join(dir, "notes", "large.txt"), LARGE);
  writeFileSync(join(dir, "notes", "a..b.md"), DOTFILE);
  git(dir, ["init", "-q"]);
  git(dir, ["add", "."]);
  git(dir, ["commit", "-q", "-m", "init"]);
  // Two edits far apart in lib.rs -> two unstaged hunks.
  const lib = readFileSync(join(dir, "src", "lib.rs"), "utf8")
    .replace("{ 1 }", "{ 2 }")
    .replace("// filler 40\n", "// filler 40 CHANGED\n");
  writeFileSync(join(dir, "src", "lib.rs"), lib);
}

// The editor engine is a string holder: layout and caret behaviour are device
// checks. `edit.text` is what the engine reports as the current document.
const edit = { text: "" };
// Hebrew, multi-byte (emoji, accents) and mixed CRLF/LF: a PTY `cat` rewrites LF.
const HELLO = "שלום עולם\r\ncafé ☕ 😀\nשורה שלישית\r\n\n";
// Large enough that base64 output exceeds the 48000-byte single PTY read chunk.
const LARGE = Array.from({ length: 1600 }, (_, i) => `שורה ${i + 1}: שלום עולם café\n`).join("");
const DOTFILE = "תוכן ראשוני\n";
const fakeEngine = {
  create(_parent, doc) {
    edit.text = doc;
    return {
      getText: () => edit.text,
      setText: (value) => { edit.text = value; },
      destroy() {},
    };
  },
};

const state = {};

before(async () => {
  const work = mkdtempSync(join(tmpdir(), "knobler-t59-work-"));
  initRepo(work);

  const daemon = await startDaemon(findDaemon());
  const ready = await daemon.ready;
  const socket = ready.socket;
  const session = await unixCall(socket, "local.web_session", envelope("op-session"));
  const token = session.token;
  const link = await startLink({ socketPath: socket, token });
  const endpoint = `ws://127.0.0.1:${link.port}/kcp`;

  let ide = null;
  const client = createKcpClient({
    endpoint, token, projectId: PROJECT,
    onEvent: (event) => ide?.applyEvent(event),
    backoffMs: () => 0,
  });
  client.connect();
  await until(() => client.state === "live", 6000, "client live");

  const host = createHost();
  ide = mountIde({
    document: host.document,
    container: host.main,
    request: (method, params) => client.request(method, params ?? {}),
    projectId: PROJECT,
    rootPath: work,
    engine: fakeEngine,
    catalog,
  });
  await until(() => host.main.dataset.ready === "workspace", 8000, "workspace ready");

  Object.assign(state, {
    work, socket, token, client, ide, host, daemon, link, ptyAvailable: ptyAvailable(),
    pane: (name) => find(host.main, (n) => n.dataset?.pane === name)[0],
    byData: (key, value) => find(host.main, (n) => n.dataset?.[key] === value),
  });
});

after(async () => {
  state.ide?.dispose();
  state.client?.close();
  await state.link?.close();
  state.daemon?.child.kill();
  await new Promise((resolve) => state.daemon?.child.once("exit", resolve));
  rmSync(state.work, { recursive: true, force: true });
  rmSync(join(state.socket, ".."), { recursive: true, force: true });
});

test("explorer lists, navigates and searches the project", async () => {
  const explorer = state.pane("explorer");
  const tree = () => find(explorer, (n) => n.dataset?.tree === "files")[0];
  await until(() => tree().childNodes.length >= 2, 6000, "root tree listed");

  // Root: directories first, then names in byte order.
  const rootEntries = find(tree(), (n) => n.localName === "button")
    .map((b) => ({ path: b.dataset.path, kind: b.dataset.kind }));
  assert.deepEqual(rootEntries, [
    { path: "notes", kind: "dir" },
    { path: "src", kind: "dir" },
  ]);

  // Navigate into src/.
  click(find(tree(), (n) => n.dataset?.path === "src")[0]);
  await until(() => tree().childNodes.length >= 2 && find(tree(), (n) => n.dataset?.path === "src/lib.rs").length, 6000, "src listed");
  const srcEntries = find(tree(), (n) => n.localName === "button").map((b) => b.dataset.path);
  assert.deepEqual(srcEntries, ["src/lib.rs", "src/main.rs"]);

  // Search finds compute() in both files.
  const form = find(explorer, (n) => n.dataset?.action === "search")[0];
  const input = find(form, (n) => n.localName === "input")[0];
  input.value = "compute";
  submit(form);
  const hits = () => find(explorer, (n) => n.dataset?.hits === "search")[0];
  await until(() => find(hits(), (n) => n.localName === "button").length === 2, 6000, "search hits");
  const hitButtons = find(hits(), (n) => n.localName === "button");
  assert.deepEqual(hitButtons.map((b) => b.textContent).sort(), ["src/lib.rs:1", "src/main.rs:2"]);
  assert.deepEqual(hitButtons.map((b) => b.dataset.hit).sort(), ["src/lib.rs", "src/main.rs"]);

  // Clicking a search hit opens that file in the editor.
  click(hitButtons[0]);
  await until(() => state.ide.snapshot().openPath === hitButtons[0].dataset.hit, 8000, "search hit opened");
});

test("editor opens a file, edits it and saves through the daemon", async () => {
  const explorer = state.pane("explorer");
  const tree = () => find(explorer, (n) => n.dataset?.tree === "files")[0];
  // Return to the root (the previous test left the tree inside src/), then open notes/hello.md.
  click(find(explorer, (n) => n.dataset?.action === "up")[0]);
  await until(() => find(tree(), (n) => n.dataset?.path === "notes").length, 6000, "root tree listed");
  click(find(tree(), (n) => n.dataset?.path === "notes")[0]);
  await until(() => find(tree(), (n) => n.dataset?.path === "notes/hello.md").length, 6000, "notes listed");
  click(find(tree(), (n) => n.dataset?.path === "notes/hello.md")[0]);
  await until(() => state.ide.snapshot().openPath === "notes/hello.md", 8000, "file opened");

  const editor = state.pane("editor");
  const pathLine = () => find(editor, (n) => n.dataset?.editorPath === "true")[0];
  assert.equal(pathLine().textContent, "notes/hello.md");

  // Opening delivers the on-disk bytes to the editor, exactly.
  // Surface Kit's editor model splits lines (web/surface/src/editor.js), so the
  // document it hands the engine is compared with line endings normalised; the
  // Hebrew and multi-byte text must match exactly.
  const onDisk = readFileSync(join(state.work, "notes", "hello.md"), "utf8");
  assert.equal(onDisk, HELLO);
  assert.equal(edit.text.replace(/\r\n?/gu, "\n"), HELLO.replace(/\r\n?/gu, "\n"));

  // Edit and save.
  edit.text = "שלום עולם\nשורה חדשה\n";
  click(find(editor, (n) => n.dataset?.action === "save")[0]);
  await until(() => state.host.main.dataset.fileState === "saved", 8000, "file saved");
  // The editor keeps the file's own line-ending style (CRLF here) on save.
  const saved = readFileSync(join(state.work, "notes", "hello.md"), "utf8");
  assert.equal(saved.replace(/\r\n/gu, "\n"), "שלום עולם\nשורה חדשה\n");

  // Multi-chunk PTY read (> 48 KB base64) returns the full document without truncation.
  assert.ok(Buffer.byteLength(LARGE, "utf8") > 48000);
  click(find(tree(), (n) => n.dataset?.path === "notes/large.txt")[0]);
  await until(() => state.ide.snapshot().openPath === "notes/large.txt", 8000, "large file opened");
  assert.equal(edit.text, LARGE);

  // Filenames containing `..` inside the name open and save cleanly.
  click(find(tree(), (n) => n.dataset?.path === "notes/a..b.md")[0]);
  await until(() => state.ide.snapshot().openPath === "notes/a..b.md", 8000, "dotfile opened");
  assert.equal(edit.text, DOTFILE);
  edit.text = "תוכן מעודכן\n";
  click(find(editor, (n) => n.dataset?.action === "save")[0]);
  await until(() => state.host.main.dataset.fileState === "saved", 8000, "dotfile saved");
  assert.equal(readFileSync(join(state.work, "notes", "a..b.md"), "utf8"), "תוכן מעודכן\n");
});

test("diff shows git status and hunks and stages a hunk", async () => {
  const diff = state.pane("diff");
  const gitList = () => find(diff, (n) => n.dataset?.git === "status")[0];
  await until(() => find(gitList(), (n) => n.dataset?.path === "src/lib.rs").length, 6000, "git status listed");

  click(find(gitList(), (n) => n.dataset?.path === "src/lib.rs")[0]);
  const hunksBox = () => find(diff, (n) => n.dataset?.hunks === "git")[0];
  await until(() => find(hunksBox(), (n) => n.dataset?.hunk !== undefined).length === 2, 6000, "two hunks shown");

  const pre = find(hunksBox(), (n) => n.localName === "pre");
  assert.equal(pre.length, 2);
  assert.ok(pre[0].textContent.includes("+pub fn compute() -> u8 { 2 }"));
  assert.ok(pre[1].textContent.includes("+// filler 40 CHANGED"));

  // Stage the second hunk.
  click(find(hunksBox(), (n) => n.dataset?.action === "stage" && n.dataset?.index === "1")[0]);
  await until(() => state.host.main.dataset.gitState === "staged", 6000, "hunk staged");
  // The unstaged diff now has one hunk left, and git's index holds hunk 2.
  await until(() => find(hunksBox(), (n) => n.dataset?.hunk !== undefined).length === 1, 6000, "one hunk remains");
  const staged = spawnSync("git", ["-C", state.work, "diff", "--cached", "--", "src/lib.rs"], { encoding: "utf8" });
  assert.equal(staged.status, 0);
  assert.ok(staged.stdout.includes("+// filler 40 CHANGED"));
  assert.ok(!staged.stdout.includes("+pub fn compute() -> u8 { 2 }"));
});

test("terminal starts a PTY, runs a command and streams its output", async (t) => {
  if (!state.ptyAvailable) {
    if (process.env.KNOBLER_REQUIRE_PTY) assert.fail("KNOBLER_REQUIRE_PTY set but no pseudo-terminal can be allocated");
    t.skip("no pseudo-terminal can be allocated in this sandbox");
    return;
  }
  const terminal = state.pane("terminal");
  click(find(terminal, (n) => n.dataset?.action === "terminal-start")[0]);
  await until(() => state.host.main.dataset.terminalState === "live", 8000, "terminal started");

  const output = () => find(terminal, (n) => n.dataset?.terminal === "output")[0];
  const form = find(terminal, (n) => n.dataset?.action === "terminal-send")[0];
  const input = find(form, (n) => n.localName === "input")[0];
  input.value = "echo T59MARK-42\n";
  submit(form);
  await until(() => output().textContent.includes("T59MARK-42"), 10000, "terminal echoed the marker");
});

test("activity renders the applied daemon event log", async () => {
  const activity = state.pane("activity");
  const list = () => find(activity, (n) => n.dataset?.activity === "log")[0];

  // A real project.create event flows back through the client's subscription.
  const created = await unixCall(state.socket, "project.create", envelope("op-create", {
    payload: { name: "demo" },
  }));
  assert.equal(Number(created.seq), 1);

  await until(() => find(list(), (n) => n.dataset?.seq === "1" && n.dataset?.entity === PROJECT).length, 8000, "activity entry rendered");
  const entry = find(list(), (n) => n.dataset?.seq === "1")[0];
  assert.equal(entry.dataset.entity, PROJECT);
});

test("kanban places cards by daemon-delivered task state", async () => {
  // The daemon's project commands are wired even though run./plan./step. are
  // not. Their payload is a contracted object, so use payload.state to drive
  // the same board projection through the real subscription. No local event
  // injection is involved in this acceptance check.
  const current = await unixCall(state.socket, "project.get", envelope("op-board-get"));
  const started = await unixCall(state.socket, "project.update", envelope("op-board-start", {
    expected_rev: current.project.rev,
    payload: { name: "demo", state: "running", title: "הרצה 1" },
  }));
  assert.ok(Number.isSafeInteger(started.seq));
  const kanban = state.pane("kanban");
  await until(() => find(kanban, (n) => n.dataset?.entity === PROJECT && n.dataset?.state === "running").length === 1,
    8000, "running card delivered by daemon");
  assert.equal(find(kanban, (n) => n.dataset?.entity === PROJECT)[0].textContent, "הרצה 1");

  const completed = await unixCall(state.socket, "project.update", envelope("op-board-done", {
    expected_rev: started.rev,
    payload: { state: "done" },
  }));
  assert.ok(completed.seq > started.seq);
  await until(() => find(kanban, (n) => n.dataset?.entity === PROJECT && n.dataset?.state === "done").length === 1,
    8000, "done card delivered by daemon");
  assert.equal(find(kanban, (n) => n.dataset?.entity === PROJECT && n.dataset?.state === "running").length, 0);
  // An empty state-transition payload must not erase the previous title.
  assert.equal(find(kanban, (n) => n.dataset?.entity === PROJECT)[0].textContent, "הרצה 1");
  assert.deepEqual(state.ide.snapshot().cards.map((c) => [c.id, c.state, c.title]), [[PROJECT, "done", "הרצה 1"]]);
});
