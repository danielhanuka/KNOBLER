// Mirror the EXACT explorer test helper sequence to find why search fails in
// the suite but works in the naive probe.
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
  const root = mkdtempSync(join(tmpdir(), "probe2-daemon-"));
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

const work = mkdtempSync(join(tmpdir(), "probe2-work-"));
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
page.searchParams.set("workspace", `probe2-${process.pid}`);
page.searchParams.set("root", work);

const browser = await startBrowser(page.href);
const cdp = browser.cdp;
const evaluate = (expr) => cdp.evaluate(expr);

async function until(fn, timeout, label) {
  const s = Date.now();
  for (;;) {
    let v; try { v = await fn(); } catch { v = false; }
    if (v) return v;
    if (Date.now() - s > timeout) throw new Error("timeout " + label);
    await wait(40);
  }
}

const dataSelector = (pane, key, value) => `[data-pane="${pane}"] [data-${key}=${JSON.stringify(String(value))}]`;
async function click(selector) {
  await evaluate(`(() => { const n = document.querySelector(${JSON.stringify(selector)}); if (!n) throw new Error("missing " + ${JSON.stringify(selector)}); n.click(); return true; })()`);
}
async function setValue(selector, value) {
  await evaluate(`(() => {
    const node = document.querySelector(${JSON.stringify(selector)});
    if (!node) throw new Error("missing " + ${JSON.stringify(selector)});
    node.focus();
    node.value = ${JSON.stringify(value)};
    node.dispatchEvent(new Event("input", { bubbles: true }));
    return true;
  })()`);
}
async function submit(selector) {
  await evaluate(`(() => {
    const node = document.querySelector(${JSON.stringify(selector)});
    if (!node) throw new Error("missing " + ${JSON.stringify(selector)});
    if (node.requestSubmit) node.requestSubmit();
    else node.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
    return true;
  })()`);
}

await until(() => evaluate(`document.querySelector("#ide")?.dataset.ready === "workspace"`), 20000, "ready");
console.log("READY");

// Replicate test explorer steps.
const tree = '[data-pane="explorer"] [data-tree="files"]';
await until(() => evaluate(`document.querySelectorAll(${JSON.stringify(`${tree} button[data-path]`)}).length`), 10000, "root entries");
console.log("root entries:", JSON.stringify(await evaluate(`[...document.querySelectorAll(${JSON.stringify(`${tree} button[data-path]`)} )].map(n=>n.dataset.path)`)));

await click(dataSelector("explorer", "path", "src"));
await until(() => evaluate(`document.querySelectorAll(${JSON.stringify(dataSelector("explorer","path","src/lib.rs"))}).length`), 10000, "src entries");
console.log("src entries:", JSON.stringify(await evaluate(`[...document.querySelectorAll(${JSON.stringify(`${tree} button[data-path]`)} )].map(n=>n.dataset.path)`)));

console.log("search input exists:", await evaluate(`!!document.querySelector('[data-pane="explorer"] [data-action="search"] input')`));
await setValue('[data-pane="explorer"] [data-action="search"] input', "compute");
console.log("input value after setValue:", JSON.stringify(await evaluate(`document.querySelector('[data-pane="explorer"] [data-action="search"] input')?.value`)));
await submit('[data-pane="explorer"] [data-action="search"]');
console.log("submitted");
await wait(2000);
console.log("hits count:", await evaluate(`document.querySelectorAll('[data-pane="explorer"] [data-hits="search"] button[data-hit]').length`));
console.log("hits text:", JSON.stringify(await evaluate(`document.querySelector('[data-pane="explorer"] [data-hits="search"]')?.textContent`)));

await browser.close();
await link.close();
daemon.child.kill();
await new Promise((r) => daemon.child.once("exit", r));
rmSync(work, { recursive: true, force: true });
rmSync(daemon.root, { recursive: true, force: true });
