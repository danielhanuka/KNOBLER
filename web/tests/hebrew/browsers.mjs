// T20 acceptance: cross-engine rendering comparison (Safari/WKWebView vs Chrome) for
// the Hebrew corpus. This is the owner-runnable driver behind T33's "Safari versus
// desktop-browser comparison is accepted in T20". It builds the offline surface bundle
// into a writable temporary directory (the review sandbox cannot write web/surface/dist),
// then loads that page in WKWebView and headless Chrome and compares the glyph-order,
// direction and copy payloads the corpus probe returns from each engine.
//
// Run from the repository root (outside the agent sandbox, where Chrome can start):
//   node web/tests/hebrew/browsers.mjs
//
// The agent sandbox cannot complete this run: headless Chrome cannot create its profile
// (crashpad settings.dat EPERM and the ProcessSingleton socket), so this is recorded as
// `unverified` in evidence/T20/REPORT.md with the exact owner command.

import assert from "node:assert/strict";
import { execFile, spawn } from "node:child_process";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { realpathSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { fileURLToPath, pathToFileURL } from "node:url";
import { promisify } from "node:util";

import { loadParts, createBundle, writeBundle } from "../../surface/build.mjs";

const read = (path) => readFile(new URL(path, import.meta.url), "utf8");
const { fixtures } = JSON.parse(await read("../../../fixtures/hebrew/corpus.json"));
const { errors } = JSON.parse(await read("../../../fixtures/hebrew/messages.json"));
const probe = await read("../../surface/test/probe.js");
const webkitSwift = fileURLToPath(new URL("../../surface/test/webkit.swift", import.meta.url));

const applicable = fixtures.filter((fixture) => fixture.surface !== "terminal");
const script = `JSON.stringify((${probe})(${JSON.stringify(applicable)}, ${JSON.stringify(errors)}))`;

// Build the offline page into a writable location (dist is not writable in a sandbox).
const built = createBundle(await loadParts());
const dir = await writeBundle({
  "index.html": built.html,
  "surface.js": built.moduleSource,
  "surface.css": built.css,
  "codemirror.js": built.codemirror,
});
const page = pathToFileURL(join(dir, "index.html"));

async function webKit() {
  const process = execFile("swift", [webkitSwift, fileURLToPath(page)], { timeout: 45_000 });
  const result = new Promise((resolve, reject) => {
    let output = "";
    let stderr = "";
    process.stdout.on("data", (data) => { output += data; });
    process.stderr.on("data", (data) => { stderr += data; });
    process.on("error", reject);
    process.on("close", (code) => {
      if (code === 0) resolve(output);
      else reject(new Error(`WKWebView exited ${code}: ${stderr}`));
    });
  });
  process.stdin.end(script);
  return JSON.parse(await result);
}

async function chrome() {
  const profile = await mkdtemp(join(tmpdir(), "surface-chrome-"));
  const executable = process.env.SURFACE_CHROME ??
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
  const browser = spawn(executable, [
    "--headless", "--disable-background-networking", "--no-first-run",
    "--remote-debugging-port=0", `--user-data-dir=${profile}`,
    "--window-size=800,600", page.href,
  ], { stdio: ["ignore", "ignore", "pipe"] });
  let diagnostics = "";
  browser.stderr.on("data", (data) => { diagnostics = (diagnostics + data).slice(-4000); });
  const exited = new Promise((resolve) => {
    browser.once("error", resolve);
    browser.once("close", resolve);
  });
  let socket;
  try {
    let port;
    for (let attempt = 0; attempt < 100 && !port; attempt++) {
      if (browser.exitCode !== null) break;
      port = await readFile(join(profile, "DevToolsActivePort"), "utf8")
        .then((value) => value.split("\n")[0], () => undefined);
      if (!port) await delay(100);
    }
    assert(port, `Chrome did not initialize its temporary profile: ${diagnostics}`);
    const tabs = await fetch(`http://127.0.0.1:${port}/json/list`, {
      signal: AbortSignal.timeout(5000),
    }).then((response) => response.json());
    const target = tabs.find((tab) => tab.url === page.href);
    assert(target, "Chrome did not load the offline page");
    socket = new WebSocket(target.webSocketDebuggerUrl);
    const result = await new Promise((resolve, reject) => {
      const timeout = setTimeout(() => reject(new Error("Chrome probe timed out")), 10000);
      socket.addEventListener("open", () => socket.send(JSON.stringify({
        id: 1, method: "Runtime.evaluate", params: {
          expression: `(async () => {
            if (!window.knoblerSurface) await new Promise(resolve =>
              window.addEventListener("knobler-surface-ready", resolve, { once: true }));
            return ${script};
          })()`,
          returnByValue: true, awaitPromise: true,
        },
      })));
      socket.addEventListener("error", (error) => { clearTimeout(timeout); reject(error); });
      socket.addEventListener("message", (event) => {
        const response = JSON.parse(event.data);
        if (response.id !== 1) return;
        clearTimeout(timeout);
        const exception = response.result?.exceptionDetails;
        if (exception || response.error) reject(new Error(JSON.stringify(exception ?? response.error)));
        else resolve(response.result.result.value);
      });
    });
    return JSON.parse(result);
  } finally {
    socket?.close();
    browser.kill();
    await exited;
    await rm(profile, { recursive: true, force: true });
  }
}

if (process.argv[1] && realpathSync(process.argv[1]) === realpathSync(fileURLToPath(import.meta.url))) {
  const outcomes = await Promise.allSettled([webKit(), chrome()]);
  for (const [index, engine] of ["WKWebView", "Chrome"].entries()) {
    const outcome = outcomes[index];
    if (outcome.status === "rejected") {
      console.error(engine, outcome.reason);
      process.exitCode = 1;
    } else {
      console.log(`${engine}: ${outcome.value.fixtures.length} fixture directions, glyph order and copy payloads; ${outcome.value.errors} Hebrew errors`);
    }
  }
  if (!process.exitCode) {
    const [webkit, chromium] = outcomes.map((outcome) => outcome.value);
    for (const [index, fixture] of webkit.fixtures.entries()) {
      assert.deepEqual(fixture, chromium.fixtures[index], fixture.id + ": cross-engine glyph order");
    }
    for (const [name, args] of [
      ["WebKit framework", ["/usr/libexec/PlistBuddy", "-c", "Print CFBundleShortVersionString",
        "/System/Library/Frameworks/WebKit.framework/Resources/Info.plist"]],
      ["Chrome", [process.env.SURFACE_CHROME ??
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", "--version"]],
    ]) {
      const [command, ...parameters] = args;
      const { stdout } = await promisify(execFile)(command, parameters);
      console.log(`${name}: ${stdout.trim()}`);
    }
    console.log("cross-engine glyph order matches");
  }
}
