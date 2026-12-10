// T59 acceptance: a real headless Chrome page drives every IDE pane against a
// real knoblerd. There is no DOM shim, fake editor engine, or local event
// injection here. The page loads index.html, boot.js, Surface Kit and the real
// CodeMirror bundle through the same authenticated loopback link as a user tab.
// The visual/bidi/caret pass remains the separate interactive G4 gate.

import test, { before, after } from "node:test";
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

import { startBrowser } from "../../web/app/browser.mjs";
import { startLink, unixCall } from "../../web/app/src/link.js";

const repoRoot = fileURLToPath(new URL("../../", import.meta.url));
const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
async function until(fn, timeout = 8000, label = "condition") {
  const start = Date.now();
  for (;;) {
    let value;
    try { value = await fn(); } catch { value = false; }
    if (value) return value;
    if (Date.now() - start > timeout) throw new Error(`timeout waiting for ${label}`);
    await wait(40);
  }
}

const PROJECT = "demo";
const envelope = (opId, extra = {}) => ({
  op_id: opId, project_id: PROJECT, expected_rev: 0, schema: "0.0", ...extra,
});
const HELLO = "שלום עולם\r\ncafé ☕ 😀\nשורה שלישית\r\n\n";
const LARGE = Array.from({ length: 1600 }, (_, i) => `שורה ${i + 1}: שלום עולם café\n`).join("");
const DOTFILE = "תוכן ראשוני\n";

function ptyAvailable() {
  return spawnSync("python3", ["-c", "import pty; pty.openpty()"], { stdio: "ignore" }).status === 0;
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
    env: { ...process.env, CARGO_TARGET_DIR: target }, stdio: "inherit", timeout: 15 * 60_000,
  });
  if (result.status !== 0) throw new Error("cannot build knoblerd");
  return join(target, "debug", "knoblerd");
}

async function startDaemon(binary) {
  const root = mkdtempSync(join(tmpdir(), "knobler-t59-browser-daemon-"));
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
  const lib = readFileSync(join(dir, "src", "lib.rs"), "utf8")
    .replace("{ 1 }", "{ 2 }")
    .replace("// filler 40\n", "// filler 40 CHANGED\n");
  writeFileSync(join(dir, "src", "lib.rs"), lib);
}

const state = {};

before(async () => {
  state.work = mkdtempSync(join(tmpdir(), "knobler-t59-browser-work-"));
  initRepo(state.work);
  state.daemon = await startDaemon(findDaemon());
  const ready = await state.daemon.ready;
  state.socket = ready.socket;
  const session = await unixCall(state.socket, "local.web_session", envelope("op-browser-session"));
  state.link = await startLink({ socketPath: state.socket, token: session.token });
  const page = new URL("/web/app/index.html", state.link.origin);
  page.searchParams.set("endpoint", `ws://127.0.0.1:${state.link.port}/kcp`);
  page.searchParams.set("token", session.token);
  page.searchParams.set("project", PROJECT);
  page.searchParams.set("workspace", `t59-${process.pid}`);
  page.searchParams.set("root", state.work);
  state.browser = await startBrowser(page.href);
  state.cdp = state.browser.cdp;
  state.ptyAvailable = ptyAvailable();
  await until(() => evaluate(`document.querySelector("#ide")?.dataset.ready === "workspace"`),
    20000, "real browser workspace ready");
});

after(async () => {
  await state.browser?.close();
  await state.link?.close();
  if (state.daemon?.child && state.daemon.child.exitCode === null) {
    const exited = new Promise((resolve) => state.daemon.child.once("exit", resolve));
    state.daemon.child.kill();
    await exited;
  }
  if (state.work) rmSync(state.work, { recursive: true, force: true });
  if (state.daemon?.root) rmSync(state.daemon.root, { recursive: true, force: true });
});

function evaluate(expression) {
  return state.cdp.evaluate(expression);
}

function dataSelector(pane, key, value) {
  return `[data-pane="${pane}"] [data-${key}=${JSON.stringify(String(value))}]`;
}

async function click(selector) {
  await evaluate(`(() => {
    const node = document.querySelector(${JSON.stringify(selector)});
    if (!node) throw new Error("missing browser control: " + ${JSON.stringify(selector)});
    node.click();
    return true;
  })()`);
}

async function setValue(selector, value) {
  await evaluate(`(() => {
    const node = document.querySelector(${JSON.stringify(selector)});
    if (!node) throw new Error("missing browser input: " + ${JSON.stringify(selector)});
    node.focus();
    node.value = ${JSON.stringify(value)};
    node.dispatchEvent(new Event("input", { bubbles: true }));
    return true;
  })()`);
}

async function submit(selector) {
  await evaluate(`(() => {
    const node = document.querySelector(${JSON.stringify(selector)});
    if (!node) throw new Error("missing browser form: " + ${JSON.stringify(selector)});
    if (node.requestSubmit) node.requestSubmit();
    else node.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
    return true;
  })()`);
}

async function text(selector) {
  return evaluate(`document.querySelector(${JSON.stringify(selector)})?.textContent ?? null`);
}

async function count(selector) {
  return evaluate(`document.querySelectorAll(${JSON.stringify(selector)}).length`);
}

async function editorLines() {
  return evaluate(`(() => {
    const host = document.querySelector('[data-pane="editor"] .cm-content');
    return host ? [...host.querySelectorAll(".cm-line")].map(line => line.textContent).join("\\n") : null;
  })()`);
}

async function replaceEditor(value) {
  await evaluate(`(() => {
    const host = document.querySelector('[data-pane="editor"] .cm-content');
    if (!host) throw new Error("CodeMirror content is not mounted");
    host.focus();
    return true;
  })()`);
  // Mod-A is a real browser key gesture (Meta on macOS, Control elsewhere),
  // followed by CDP text insertion, so CodeMirror's input pipeline is exercised.
  const modifiers = process.platform === "darwin" ? 4 : 2;
  await state.cdp.send("Input.dispatchKeyEvent", {
    type: "keyDown", key: "a", code: "KeyA", windowsVirtualKeyCode: 65, modifiers,
  });
  await state.cdp.send("Input.dispatchKeyEvent", {
    type: "keyUp", key: "a", code: "KeyA", windowsVirtualKeyCode: 65, modifiers,
  });
  await state.cdp.send("Input.insertText", { text: value });
}

async function openFromTree(path) {
  await click(dataSelector("explorer", "path", path));
  await until(() => evaluate(`document.querySelector("#ide")?.dataset.openPath === ${JSON.stringify(path)}`),
    10000, `${path} opened in CodeMirror`);
}

test("explorer lists, navigates and searches the project in the browser", async () => {
  const tree = '[data-pane="explorer"] [data-tree="files"]';
  await until(() => count(`${tree} button[data-path]`), 10000, "root explorer entries");
  assert.deepEqual(await evaluate(`[...document.querySelectorAll(${JSON.stringify(`${tree} button[data-path]`)})]
    .map(node => ({ path: node.dataset.path, kind: node.dataset.kind }))`), [
    { path: "notes", kind: "dir" }, { path: "src", kind: "dir" },
  ]);

  await click(dataSelector("explorer", "path", "src"));
  await until(() => count(dataSelector("explorer", "path", "src/lib.rs")), 10000, "src explorer entries");
  assert.deepEqual(await evaluate(`[...document.querySelectorAll(${JSON.stringify(`${tree} button[data-path]`)})]
    .map(node => node.dataset.path)`), ["src/lib.rs", "src/main.rs"]);

  await setValue('[data-pane="explorer"] [data-action="search"] input', "compute");
  await submit('[data-pane="explorer"] [data-action="search"]');
  await until(async () => (await count('[data-pane="explorer"] [data-hits="search"] button[data-hit]')) === 2,
    10000, "browser search hits");
  assert.deepEqual(await evaluate(`[...document.querySelectorAll('[data-pane="explorer"] [data-hits="search"] button[data-hit]')]
    .map(node => node.textContent).sort()`), ["src/lib.rs:1", "src/main.rs:2"]);
  await click(dataSelector("explorer", "hit", "src/lib.rs"));
  await until(() => evaluate(`document.querySelector("#ide")?.dataset.openPath === "src/lib.rs"`),
    10000, "search hit opened in browser editor");
});

test("editor opens real CodeMirror content, edits it and saves through the daemon", async () => {
  await click('[data-pane="explorer"] [data-action="up"]');
  await until(() => count(dataSelector("explorer", "path", "notes")), 10000, "root tree restored");
  await click(dataSelector("explorer", "path", "notes"));
  await until(() => count(dataSelector("explorer", "path", "notes/hello.md")), 10000, "notes tree listed");
  await openFromTree("notes/hello.md");
  assert.equal(await text('[data-pane="editor"] [data-editor-path="true"]'), "notes/hello.md");
  assert.equal(await evaluate(`document.querySelector('[data-pane="editor"] .cm-content')?.getAttribute("contenteditable")`), "true");
  const opened = await editorLines();
  assert.equal(opened.replace(/\r\n?/gu, "\n"), HELLO.replace(/\r\n?/gu, "\n"));
  assert.ok(opened.includes("café ☕ 😀"));

  const replacement = "שלום עולם\nשורה חדשה\n";
  await replaceEditor(replacement);
  await click('[data-pane="editor"] [data-action="save"]');
  await until(() => evaluate(`document.querySelector("#ide")?.dataset.fileState === "saved"`),
    10000, "CodeMirror edit saved");
  const saved = readFileSync(join(state.work, "notes", "hello.md"), "utf8");
  assert.equal(saved.replace(/\r\n/gu, "\n"), replacement);

  // Saving an unchanged large document verifies the complete CodeMirror state,
  // not only the lines currently rendered in its viewport.
  assert.ok(Buffer.byteLength(LARGE, "utf8") > 48000);
  await openFromTree("notes/large.txt");
  assert.ok((await editorLines()).includes("שורה 1:"));
  await click('[data-pane="editor"] [data-action="save"]');
  await until(() => evaluate(`document.querySelector("#ide")?.dataset.fileState === "saved"`),
    10000, "large CodeMirror document saved");
  assert.equal(readFileSync(join(state.work, "notes", "large.txt"), "utf8"), LARGE);

  await openFromTree("notes/a..b.md");
  assert.equal((await editorLines()).replace(/\r\n?/gu, "\n"), DOTFILE);
  await replaceEditor("תוכן מעודכן\n");
  await click('[data-pane="editor"] [data-action="save"]');
  await until(() => evaluate(`document.querySelector("#ide")?.dataset.fileState === "saved"`),
    10000, "dotfile saved from CodeMirror");
  assert.equal(readFileSync(join(state.work, "notes", "a..b.md"), "utf8"), "תוכן מעודכן\n");
});

test("diff shows real git hunks and stages one in the browser", async () => {
  const list = '[data-pane="diff"] [data-git="status"]';
  await until(() => count(dataSelector("diff", "path", "src/lib.rs")), 10000, "browser git status");
  await click(dataSelector("diff", "path", "src/lib.rs"));
  const hunks = '[data-pane="diff"] [data-hunks="git"]';
  await until(async () => (await count(`${hunks} [data-hunk]`)) === 2, 10000, "browser git hunks");
  const contents = await evaluate(`[...document.querySelectorAll(${JSON.stringify(`${hunks} pre`)})].map(node => node.textContent)`);
  assert.ok(contents[0].includes("+pub fn compute() -> u8 { 2 }"));
  assert.ok(contents[1].includes("+// filler 40 CHANGED"));
  await click(`${hunks} [data-action="stage"][data-index="1"]`);
  await until(() => evaluate(`document.querySelector("#ide")?.dataset.gitState === "staged"`),
    10000, "browser hunk staged");
  await until(async () => (await count(`${hunks} [data-hunk]`)) === 1, 10000, "remaining browser hunk");
  const staged = spawnSync("git", ["-C", state.work, "diff", "--cached", "--", "src/lib.rs"], { encoding: "utf8" });
  assert.equal(staged.status, 0);
  assert.ok(staged.stdout.includes("+// filler 40 CHANGED"));
  assert.ok(!staged.stdout.includes("+pub fn compute() -> u8 { 2 }"));
  await count(list); // retain the real status pane in this end-to-end path
});

test("terminal starts a real PTY and streams browser output", async (t) => {
  if (!state.ptyAvailable) {
    if (process.env.KNOBLER_REQUIRE_PTY) assert.fail("KNOBLER_REQUIRE_PTY set but no pseudo-terminal can be allocated");
    t.skip("no pseudo-terminal can be allocated in this sandbox");
    return;
  }
  await click('[data-pane="terminal"] [data-action="terminal-start"]');
  await until(() => evaluate(`document.querySelector("#ide")?.dataset.terminalState === "live"`),
    10000, "browser terminal live");
  await setValue('[data-pane="terminal"] [data-action="terminal-send"] input', "echo T59MARK-42\n");
  await submit('[data-pane="terminal"] [data-action="terminal-send"]');
  await until(async () => (await text('[data-pane="terminal"] [data-terminal="output"]'))?.includes("T59MARK-42"),
    12000, "terminal marker rendered in browser");
});

test("activity renders an event delivered by the daemon subscription", async () => {
  const created = await unixCall(state.socket, "project.create", envelope("op-browser-create", {
    payload: { name: "demo" },
  }));
  const entry = `[data-pane="activity"] [data-activity="log"] [data-seq=${JSON.stringify(String(created.seq))}]`;
  await until(async () => (await count(entry)) === 1, 10000, "daemon event rendered in browser activity");
  assert.equal(await evaluate(`document.querySelector(${JSON.stringify(entry)})?.dataset.entity`), PROJECT);
});

test("kanban places cards by daemon-delivered task state", async () => {
  // run./plan./step. are not wired in this daemon. project.update is wired and
  // its payload is the contracted event object, so payload.state gives us a
  // genuine daemon -> WebSocket -> projection -> Kanban path without fabrication.
  const current = await unixCall(state.socket, "project.get", envelope("op-browser-board-get"));
  const started = await unixCall(state.socket, "project.update", envelope("op-browser-board-start", {
    expected_rev: current.project.rev,
    payload: { name: "demo", state: "running", title: "הרצה 1" },
  }));
  const running = dataSelector("kanban", "entity", PROJECT) + '[data-state="running"]';
  await until(async () => (await count(running)) === 1, 10000, "daemon running card in browser");
  assert.equal(await text(running), "הרצה 1");

  const completed = await unixCall(state.socket, "project.update", envelope("op-browser-board-done", {
    expected_rev: started.rev,
    payload: { state: "done" },
  }));
  assert.ok(completed.seq > started.seq);
  const done = dataSelector("kanban", "entity", PROJECT) + '[data-state="done"]';
  await until(async () => (await count(done)) === 1, 10000, "daemon done card in browser");
  assert.equal(await count(running), 0);
  assert.equal(await text(done), "הרצה 1");
});
