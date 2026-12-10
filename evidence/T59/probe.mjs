// Reviewer diagnostic probe: load the real page in a real Chromium (headless
// shell) and inspect search, git hunks, and daemon event delivery directly.
import { spawn, spawnSync } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

import { startBrowser } from "../../web/app/browser.mjs";
import { startLink, unixCall } from "../../web/app/src/link.js";

const repoRoot = fileURLToPath(new URL("../../", import.meta.url));
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const PROJECT = "demo";
const envelope = (opId, extra = {}) => ({ op_id: opId, project_id: PROJECT, expected_rev: 0, schema: "0.0", ...extra });

async function startDaemon(binary) {
  const root = mkdtempSync(join(tmpdir(), "probe-daemon-"));
  chmodSync(root, 0o700);
  const child = spawn(binary, ["--root", root, "--port", "0"], { stdio: ["ignore", "pipe", "inherit"] });
  const ready = new Promise((resolve, reject) => {
    let b = "";
    child.stdout.on("data", (d) => {
      b += d;
      const i = b.indexOf("\n");
      if (i === -1) return;
      resolve(JSON.parse(b.slice(0, i)));
    });
    child.once("error", reject);
    child.once("exit", (c) => reject(new Error(`daemon exited ${c}`)));
  });
  return { child, root, ready };
}

const work = mkdtempSync(join(tmpdir(), "probe-work-"));
mkdirSync(join(work, "src"), { recursive: true });
mkdirSync(join(work, "notes"), { recursive: true });
writeFileSync(join(work, "src", "lib.rs"), "pub fn compute() -> u8 { 1 }\n" + Array.from({ length: 40 }, (_, i) => `// filler ${i + 1}\n`).join(""));
writeFileSync(join(work, "src", "main.rs"), "fn main() {\n    compute();\n}\n");
writeFileSync(join(work, "notes", "hello.md"), "שלום עולם\n");
spawnSync("git", ["-C", work, "init", "-q"]);
spawnSync("git", ["-C", work, "add", "."]);
spawnSync("git", ["-C", work, "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "init"]);
const lib = readFileSync(join(work, "src", "lib.rs"), "utf8").replace("{ 1 }", "{ 2 }").replace("// filler 40\n", "// filler 40 CHANGED\n");
writeFileSync(join(work, "src", "lib.rs"), lib);

const daemon = await startDaemon(join(repoRoot, "target/debug/knoblerd"));
const ready = await daemon.ready;
const session = await unixCall(ready.socket, "local.web_session", envelope("op-session"));
const link = await startLink({ socketPath: ready.socket, token: session.token });
const page = new URL("/web/app/index.html", link.origin);
page.searchParams.set("endpoint", `ws://127.0.0.1:${link.port}/kcp`);
page.searchParams.set("token", session.token);
page.searchParams.set("project", PROJECT);
page.searchParams.set("workspace", `probe-${process.pid}`);
page.searchParams.set("root", work);

const browser = await startBrowser(page.href);
const cdp = browser.cdp;
const evaluate = (expr) => cdp.evaluate(expr);

// Capture console + exceptions.
await cdp.send("Runtime.enable");
const consoleLogs = [];
cdp.socket.addEventListener("message", (ev) => {
  try {
    const m = JSON.parse(ev.data);
    if (m.method === "Runtime.consoleAPICalled") consoleLogs.push(JSON.stringify(m.params.args?.map((a) => a.value ?? a.description)));
    if (m.method === "Runtime.exceptionThrown") consoleLogs.push("EXCEPTION: " + (m.params.exceptionDetails?.exception?.description ?? m.params.exceptionDetails?.text));
  } catch {}
});

async function until(fn, timeout, label) {
  const s = Date.now();
  for (;;) {
    let v; try { v = await fn(); } catch { v = false; }
    if (v) return v;
    if (Date.now() - s > timeout) throw new Error("timeout " + label);
    await wait(40);
  }
}

await until(() => evaluate(`document.querySelector("#ide")?.dataset.ready === "workspace"`), 20000, "ready");
console.log("READY. dataset.ready =", await evaluate(`document.querySelector("#ide")?.dataset.ready`));

// 1. Search directly through the page's client request path.
const searchResult = await evaluate(`(async () => {
  const w = window;
  // find the mounted ide's request — not exposed; drive the real form instead.
  return "skip";
})()`);

// Drive the real search form and wait, then inspect hits.
await evaluate(`(() => {
  const input = document.querySelector('[data-pane="explorer"] [data-action="search"] input');
  input.value = "compute";
  input.dispatchEvent(new Event("input", { bubbles: true }));
  const form = document.querySelector('[data-pane="explorer"] [data-action="search"]');
  form.requestSubmit();
  return true;
})()`);
await wait(1500);
const hits = await evaluate(`[...document.querySelectorAll('[data-pane="explorer"] [data-hits="search"] button[data-hit]')].map(n => n.dataset.hit + ':' + n.textContent)`);
console.log("SEARCH HITS:", JSON.stringify(hits));
const hitsHtml = await evaluate(`document.querySelector('[data-pane="explorer"] [data-hits="search"]')?.textContent`);
console.log("SEARCH HITS RAW TEXT:", JSON.stringify(hitsHtml));

// 2. Git status + hunks.
await wait(500);
const gitFiles = await evaluate(`[...document.querySelectorAll('[data-pane="diff"] [data-git="status"] button[data-path]')].map(n => n.dataset.path)`);
console.log("GIT STATUS FILES:", JSON.stringify(gitFiles));
if (gitFiles.includes("src/lib.rs")) {
  await evaluate(`(() => { const b = document.querySelector('[data-pane="diff"] [data-git="status"] button[data-path="src/lib.rs"]'); b.click(); return true; })()`);
  await wait(1500);
  const hunks = await evaluate(`[...document.querySelectorAll('[data-pane="diff"] [data-hunks="git"] [data-hunk]')].map(n => n.dataset.hunk)`);
  console.log("GIT HUNKS:", JSON.stringify(hunks));
  const hunksText = await evaluate(`document.querySelector('[data-pane="diff"] [data-hunks="git"]')?.textContent`);
  console.log("GIT HUNKS RAW:", JSON.stringify(hunksText));
}

// 3. Activity: real project.create through unix socket.
const created = await unixCall(ready.socket, "project.create", envelope("op-create", { payload: { name: "demo" } }));
console.log("project.create seq =", created.seq);
await wait(1500);
const activity = await evaluate(`[...document.querySelectorAll('[data-pane="activity"] [data-activity="log"] li')].map(n => n.dataset.seq + ':' + n.dataset.entity + ':' + n.textContent)`);
console.log("ACTIVITY:", JSON.stringify(activity));

console.log("CONSOLE LOGS:", JSON.stringify(consoleLogs.slice(-20)));

await browser.close();
await link.close();
daemon.child.kill();
await new Promise((r) => daemon.child.once("exit", r));
rmSync(work, { recursive: true, force: true });
rmSync(daemon.root, { recursive: true, force: true });
