// T103 acceptance: real headless Chrome + real knoblerd. The page's project picker
// opens a Git repository by path; a project created with `kn project create` on
// another repository is read back with the same id and revision; a non-repository
// path gets a Hebrew error. Run outside the agent seatbelt:
//   KNOBLERD=target/debug/knoblerd KN=target/debug/kn node --test picker.browser.test.js

import test, { before, after } from "node:test";
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

import { startBrowser } from "./browser.mjs";
import { startLink, unixCall } from "./src/link.js";

const repoRoot = fileURLToPath(new URL("../../", import.meta.url));
const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
async function until(fn, timeout = 10000, label = "condition") {
  const start = Date.now();
  for (;;) {
    let value;
    try { value = await fn(); } catch { value = false; }
    if (value) return value;
    if (Date.now() - start > timeout) throw new Error(`timeout waiting for ${label}`);
    await wait(40);
  }
}

function find(envName, name) {
  const env = process.env[envName];
  if (env) return existsSync(env) ? env : join(repoRoot, env);
  for (const dir of ["target/debug", "crates/target/debug"]) {
    const path = join(repoRoot, dir, name);
    if (existsSync(path)) return path;
  }
  throw new Error(`${name} not built; set ${envName}`);
}

function git(dir, args) {
  const r = spawnSync("git", ["-C", dir, "-c", "user.name=t", "-c", "user.email=t@t", ...args], { encoding: "utf8" });
  assert.equal(r.status, 0, `git ${args.join(" ")}: ${r.stderr}`);
}
function makeRepo(prefix) {
  const dir = realpathSync(mkdtempSync(join(tmpdir(), prefix)));
  writeFileSync(join(dir, "a.txt"), "x\n");
  git(dir, ["init", "-q"]); git(dir, ["add", "."]); git(dir, ["commit", "-q", "-m", "init"]);
  return dir;
}

const state = {};
const envelope = (opId, project, extra = {}) => ({ op_id: opId, project_id: project, expected_rev: 0, schema: "0.0", ...extra });

async function startDaemon() {
  const root = mkdtempSync(join(tmpdir(), "knobler-t103-daemon-"));
  chmodSync(root, 0o700);
  const child = spawn(find("KNOBLERD", "knoblerd"), ["--root", root, "--port", "0", "--adapter", "sim:success"], {
    stdio: ["ignore", "pipe", "inherit"],
  });
  const ready = new Promise((resolve, reject) => {
    let buffer = "";
    child.stdout.on("data", (d) => {
      buffer += d;
      const i = buffer.indexOf("\n");
      if (i !== -1) resolve(JSON.parse(buffer.slice(0, i)));
    });
    child.once("error", reject);
    child.once("exit", (code) => reject(new Error(`daemon exited ${code}`)));
  });
  return { child, root, ready: await ready };
}

async function openPage(project, workspace) {
  const session = await unixCall(state.socket, "local.web_session", envelope(`op-sess-${workspace}`, project));
  const link = await startLink({ socketPath: state.socket, token: session.token });
  const page = new URL("/web/app/index.html", link.origin);
  page.searchParams.set("endpoint", `ws://127.0.0.1:${link.port}/kcp`);
  page.searchParams.set("token", session.token);
  page.searchParams.set("project", project);
  page.searchParams.set("workspace", workspace);
  let browser;
  try {
    browser = await startBrowser(page.href);
    await until(() => browser.cdp.evaluate(`!!document.querySelector("#picker input[name=root]")`), 20000, "picker mounted");
  } catch (error) {
    await browser?.close();
    await link.close();
    throw error;
  }
  return { link, browser };
}

async function submitPath(browser, path) {
  await browser.cdp.evaluate(`(() => {
    const input = document.querySelector("#picker input[name=root]");
    const old = document.querySelector("#picker [role=status]");
    if (old) { old.textContent = ""; old.hidden = true; }
    input.value = ${JSON.stringify(path)};
    document.querySelector("#picker form").requestSubmit();
    return true;
  })()`);
  return until(() => browser.cdp.evaluate(`(() => {
    const s = document.querySelector("#picker [role=status]");
    return s && !s.hidden && s.textContent ? s.textContent : null;
  })()`), 15000, "picker status");
}

function kn(args) {
  const r = spawnSync(find("KN", "kn"), ["--root", state.daemon.root, ...args], { encoding: "utf8" });
  return { status: r.status, out: r.stdout, err: r.stderr };
}

before(async () => {
  state.daemon = await startDaemon();
  state.socket = state.daemon.ready.socket;
  state.macRepo = makeRepo("knobler-t103-mac-");
  state.webRepo = makeRepo("knobler-t103-web-");
  state.notRepo = realpathSync(mkdtempSync(join(tmpdir(), "knobler-t103-plain-")));
  state.pages = [];
});

after(async () => {
  for (const p of state.pages) { await p.browser.close(); await p.link.close(); }
  if (state.daemon?.child.exitCode === null) {
    const exited = new Promise((r) => state.daemon.child.once("exit", r));
    state.daemon.child.kill(); await exited;
  }
  for (const d of [state.macRepo, state.webRepo, state.notRepo, state.daemon?.root]) if (d) rmSync(d, { recursive: true, force: true });
});

test("a repository opened by path in the browser becomes a daemon project", async () => {
  const p = await openPage("web-proj", `t103-a-${process.pid}`); state.pages.push(p);
  const status = await submitPath(p.browser, state.webRepo);
  assert.match(status, /הפרויקט נפתח/);
  const got = await unixCall(state.socket, "project.get", envelope("op-get-web", "web-proj"));
  assert.equal(got.project.payload.root, state.webRepo);
  assert.match(status, new RegExp(`גרסת פרויקט: ${got.project.rev}`));
});

test("a project created with kn on the same repository shows the same identity and plan revision", async () => {
  const created = kn(["project", "create", "--project", "mac-proj", "--repo", state.macRepo]);
  assert.equal(created.status, 0, created.err + created.out);
  const proposed = kn(["conversation", "message", "--project", "mac-proj", "--text", "בדיקת תוכנית"]);
  assert.equal(proposed.status, 0, proposed.err + proposed.out);
  // Reference values come from the daemon's own log, not from the web client.
  const events = kn(["events", "--project", "mac-proj"]).out.split("\n").filter((l) => l.startsWith("{")).map((l) => JSON.parse(l));
  const plan = events.filter((e) => e.kind === "plan.proposed").at(-1);
  assert.ok(plan, "daemon recorded a plan proposal");
  const got = await unixCall(state.socket, "project.get", envelope("op-get-mac", "mac-proj"));
  const p = await openPage("mac-proj", `t103-b-${process.pid}`); state.pages.push(p);
  const status = await submitPath(p.browser, state.macRepo);
  assert.match(status, /הפרויקט נפתח/);
  assert.match(status, new RegExp(`גרסת פרויקט: ${got.project.rev}`));
  const identity = await p.browser.cdp.evaluate(`[...document.querySelectorAll("#picker [role=status] bdi")].map((b) => b.textContent).join("|")`);
  assert.match(identity, /^mac-proj\|/);
  assert.ok(identity.endsWith(state.macRepo));
  const shown = await until(() => p.browser.cdp.evaluate(`document.querySelector("#workspace").textContent.includes(${JSON.stringify(`גרסת תוכנית: ${plan.rev}`)})`), 15000, "plan revision in the web client");
  assert.equal(shown, true);
  const after = await unixCall(state.socket, "project.get", envelope("op-get-mac2", "mac-proj"));
  assert.equal(after.project.rev, got.project.rev, "opening from the web must not bump the revision");
});

test("an existing project is not opened with a different or non-repository path", async () => {
  const p = await openPage("mac-proj", `t103-d-${process.pid}`); state.pages.push(p);
  for (const path of [state.notRepo, "/nonexistent/not-a-repo"]) {
    const status = await submitPath(p.browser, path);
    assert.doesNotMatch(status, /הפרויקט נפתח/);
    assert.match(status, /[֐-׿]/);
  }
});

test("a non-repository path gets a Hebrew error and no project is created", async () => {
  const p = await openPage("plain-proj", `t103-c-${process.pid}`); state.pages.push(p);
  const status = await submitPath(p.browser, state.notRepo);
  assert.match(status, /אינו מאגר Git/);
  assert.match(status, /[֐-׿]/);
  await assert.rejects(unixCall(state.socket, "project.get", envelope("op-get-plain", "plain-proj")));
});
