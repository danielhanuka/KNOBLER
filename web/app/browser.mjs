// Minimal, dependency-free headless Chrome driver for the T59 acceptance suite.
// It talks to the browser over CDP; no DOM or editor implementation is stubbed.
// Run outside the agent seatbelt when Chrome is installed:
//   KNOBLERD=target/debug/knoblerd node --test web/app/ide.test.js

import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function executable() {
  const candidates = [
    process.env.KNOBLER_CHROME,
    process.env.CHROME,
    process.env.SURFACE_CHROME,
  ].filter(Boolean);
  // Playwright's headless shell runs inside the agent sandbox when Chrome cannot,
  // so it is tried before the installed browsers.
  const fallbacks = [
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/usr/bin/chromium",
    "/usr/bin/chromium-browser",
    "/usr/bin/google-chrome",
  ];
  const cache = join(process.env.HOME ?? "", "Library/Caches/ms-playwright");
  try {
    for (const dir of readdirSync(cache).filter((d) => d.startsWith("chromium_headless_shell-"))) {
      for (const arch of ["mac-arm64", "mac-x64"]) {
        candidates.push(join(cache, dir, `chrome-headless-shell-${arch}`, "chrome-headless-shell"));
      }
    }
  } catch { /* no Playwright cache */ }
  candidates.push(...fallbacks);
  const found = candidates.find((path) => existsSync(path));
  if (!found) throw new Error(`No Chrome/Chromium executable found; set KNOBLER_CHROME`);
  return found;
}

async function devtoolsPort(child, profile, diagnostics) {
  for (let attempt = 0; attempt < 200; attempt++) {
    if (child.exitCode !== null) {
      throw new Error(`Chrome exited ${child.exitCode}: ${diagnostics()}`);
    }
    try {
      const value = readFileSync(join(profile, "DevToolsActivePort"), "utf8").split("\n")[0];
      if (value) return value;
    } catch {
      // Chrome creates this file after its profile and DevTools socket are ready.
    }
    await wait(50);
  }
  throw new Error(`Chrome did not expose DevTools: ${diagnostics()}`);
}

async function pageTarget(port, child, diagnostics) {
  for (let attempt = 0; attempt < 100; attempt++) {
    if (child.exitCode !== null) throw new Error(`Chrome exited ${child.exitCode}: ${diagnostics()}`);
    try {
      const response = await fetch(`http://127.0.0.1:${port}/json/list`, {
        signal: AbortSignal.timeout(2000),
      });
      if (response.ok) {
        const tabs = await response.json();
        const target = tabs.find((tab) => tab.type === "page" && tab.webSocketDebuggerUrl);
        if (target) return target;
      }
    } catch {
      // The DevTools HTTP endpoint can trail the port file by a few milliseconds.
    }
    await wait(50);
  }
  throw new Error(`Chrome did not expose a page target: ${diagnostics()}`);
}

class Cdp {
  constructor(socket) {
    this.socket = socket;
    this.nextId = 0;
    this.pending = new Map();
    socket.addEventListener("message", (event) => {
      let message;
      try { message = JSON.parse(event.data); } catch { return; }
      if (!message.id || !this.pending.has(message.id)) return;
      const pending = this.pending.get(message.id);
      this.pending.delete(message.id);
      clearTimeout(pending.timer);
      if (message.error) pending.reject(new Error(`${pending.method}: ${message.error.message}`));
      else pending.resolve(message.result ?? {});
    });
    socket.addEventListener("close", () => {
      for (const pending of this.pending.values()) {
        clearTimeout(pending.timer);
        pending.reject(new Error("Chrome DevTools connection closed"));
      }
      this.pending.clear();
    });
  }

  static async connect(url) {
    const socket = new WebSocket(url);
    await new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error("Chrome DevTools WebSocket timed out")), 10000);
      socket.addEventListener("open", () => { clearTimeout(timer); resolve(); }, { once: true });
      socket.addEventListener("error", (error) => { clearTimeout(timer); reject(error); }, { once: true });
    });
    return new Cdp(socket);
  }

  send(method, params = {}) {
    if (this.socket.readyState !== 1) return Promise.reject(new Error(`DevTools is not open: ${method}`));
    const id = ++this.nextId;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(new Error(`DevTools timed out: ${method}`));
      }, 15000);
      this.pending.set(id, { resolve, reject, timer, method });
      this.socket.send(JSON.stringify({ id, method, params }));
    });
  }

  async evaluate(expression) {
    const response = await this.send("Runtime.evaluate", {
      expression, awaitPromise: true, returnByValue: true, userGesture: true,
    });
    const exception = response.exceptionDetails;
    if (exception) {
      const detail = exception.exception?.description ?? exception.text ?? "browser evaluation failed";
      throw new Error(detail);
    }
    return response.result?.value;
  }

  close() {
    if (this.socket.readyState === 1 || this.socket.readyState === 0) this.socket.close();
  }
}

/** Launch a disposable browser profile, navigate its real page, and return CDP. */
export async function startBrowser(url) {
  const profile = mkdtempSync(join(tmpdir(), "knobler-t59-chrome-"));
  const child = spawn(executable(), [
    "--headless=new",
    "--no-sandbox",
    "--disable-gpu",
    "--disable-dev-shm-usage",
    "--disable-background-networking",
    "--no-first-run",
    "--no-default-browser-check",
    "--remote-debugging-address=127.0.0.1",
    "--remote-debugging-port=0",
    `--user-data-dir=${profile}`,
    "--window-size=1440,1000",
    "about:blank",
  ], { stdio: ["ignore", "ignore", "pipe"] });
  let stderr = "";
  child.stderr.on("data", (data) => { stderr = (stderr + data).slice(-8000); });
  let spawnError = null;
  child.once("error", (error) => { spawnError = error; });
  const exited = new Promise((resolve) => child.once("exit", resolve));
  const diagnostics = () => spawnError?.message ?? stderr;
  let cdp;
  try {
    const port = await devtoolsPort(child, profile, diagnostics);
    const target = await pageTarget(port, child, diagnostics);
    cdp = await Cdp.connect(target.webSocketDebuggerUrl);
    await cdp.send("Page.enable");
    await cdp.send("Runtime.enable");
    await cdp.send("Page.navigate", { url });
    return {
      cdp,
      async close() {
        cdp.close();
        child.kill();
        await exited;
        rmSync(profile, { recursive: true, force: true });
      },
    };
  } catch (error) {
    cdp?.close();
    child.kill();
    await exited;
    rmSync(profile, { recursive: true, force: true });
    throw error;
  }
}
