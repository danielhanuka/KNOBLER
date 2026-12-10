// Independent review probe for T18 attempt 6. Not part of the product.
// Records every applied owner-log event. A refused handoff during reconnect
// must leave that sequence intact.
import { spawn } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { once } from "node:events";
import { createInterface } from "node:readline";
import { createServer } from "node:net";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../..", import.meta.url));
const mockDir = root + "/tools/kcp-mock/";
const ownerSteps = JSON.parse(readFileSync(mockDir + "owner.json", "utf8")).steps;
const expectedLines = ownerSteps.flatMap((step) => (step.committed ?? []).map(lineOf));
const { bootClient, createKcpClient, claimWorkspace, validateEndpoint } =
  await import(root + "/web/app/src/index.js");
const { createHost } = await import(root + "/web/surface/test/dom.mjs");

const NativeWS = globalThis.WebSocket;
const clientSockets = [];
globalThis.WebSocket = class ReviewSocket extends NativeWS {
  constructor(url, protocols) {
    super(url, protocols);
    this.clientUrl = String(url);
    this.sent = [];
    const send = this.send.bind(this);
    this.send = (data) => {
      this.sent.push(String(data));
      return send(data);
    };
    clientSockets.push(this);
  }
};

const wait = (ms) => new Promise((r) => setTimeout(r, ms));
async function until(fn, label, n = 200) {
  for (let i = 0; i < n; i++) {
    if (fn()) return;
    await wait(20);
  }
  throw new Error("timeout: " + label);
}

function lineOf(event) {
  return `${event.seq}|${event.entity}|${event.kind}|${JSON.stringify(event.payload ?? null)}`;
}

function memoryStorage() {
  const map = new Map();
  const applied = [];
  let prev = new Map();
  return {
    map,
    applied,
    getItem: (key) => map.get(key) ?? null,
    setItem: (key, value) => {
      map.set(key, String(value));
      const snap = JSON.parse(String(value));
      const next = new Map((snap.entities ?? []).map((entity) => [entity.id, entity]));
      const changed = [];
      for (const [id, entity] of next) {
        const old = prev.get(id);
        if (!old || old.seq !== entity.seq || old.kind !== entity.kind) changed.push(entity);
      }
      if (changed.length) applied.push(changed.map((entity) => `${entity.seq}|${entity.id}|${entity.kind}`).join("+"));
      prev = next;
    },
  };
}

function holdSchedule() {
  let hold = true;
  const queued = [];
  return {
    schedule(fn) {
      const handle = { fn, cancelled: false, timer: null };
      const run = () => { if (!handle.cancelled) fn(); };
      if (hold) queued.push(handle);
      else handle.timer = setTimeout(run, 0);
      return handle;
    },
    cancelSchedule(handle) {
      if (!handle) return;
      handle.cancelled = true;
      if (handle.timer) clearTimeout(handle.timer);
    },
    release() {
      hold = false;
      for (const handle of queued) {
        if (!handle.cancelled) {
          handle.timer = setTimeout(() => { if (!handle.cancelled) handle.fn(); }, 0);
        }
      }
    },
  };
}

async function withMock(check) {
  const runtime = mkdtempSync("/tmp/kcp-t18-r6-");
  const server = spawn("python3", ["-B", mockDir + "server.py", "--directory", runtime], {
    stdio: ["ignore", "pipe", "inherit"],
  });
  const exited = once(server, "exit");
  try {
    const [line] = await once(createInterface({ input: server.stdout }), "line");
    const addr = JSON.parse(line);
    const token = readFileSync(addr.token_file, "utf8").trim();
    await check(addr.websocket, token);
  } finally {
    server.kill();
    const finished = await Promise.race([exited.then(() => true), wait(1000).then(() => false)]);
    if (!finished) server.kill("SIGKILL");
    await exited;
    rmSync(runtime, { recursive: true, force: true });
  }
}

async function commit(endpoint, token, index) {
  const ws = new NativeWS(`${endpoint}?token=${encodeURIComponent(token)}`);
  await once(ws, "open");
  ws.send(JSON.stringify(ownerSteps[index].command));
  const [event] = await once(ws, "message");
  const payload = typeof event === "string" ? event : event.data;
  const text = typeof payload === "string" ? payload : Buffer.from(payload).toString("utf8");
  const msg = JSON.parse(text);
  ws.close();
  if (msg.error) throw new Error("owner step " + index + " failed: " + msg.error.message);
}

const pageOrigin = "http://127.0.0.1:47833";
async function boot(extra) {
  const host = createHost();
  const sessions = [];
  const app = await bootClient({
    root: host.main,
    pageOrigin,
    projectId: extra.projectId ?? "demo",
    timeoutMs: 40,
    storage: extra.storage ?? null,
    workspace: extra.workspace,
    endpoint: extra.endpoint,
    token: extra.token,
    backoffMs: extra.backoffMs,
    schedule: extra.schedule,
    cancelSchedule: extra.cancelSchedule,
    WebSocketImpl: extra.WebSocketImpl,
    onSession: (session) => sessions.push(session.token + "/" + session.projectId),
  });
  return { host, app, sessions };
}

function tokenOf(socket) {
  return new URL(socket.clientUrl ?? socket.url).searchParams.get("token");
}

const results = [];
function report(name, ok, detail) {
  results.push({ name, ok });
  console.log(`CASE ${name}: ${ok ? "PASS" : "FAIL"}`);
  if (detail) console.log(detail);
}

const appliedSeq = (storage) => storage.applied.map((row) => row.split("|")[0]).join(",");
const expectedIdentity = expectedLines.map((row) => row.split("|").slice(0, 3).join("|")).join(",");
const expectApplied = (storage) => storage.applied.join(",") === expectedIdentity;

// --- exact payload sequence, disconnect, one thrown event, then the rest ---
{
  try {
    const seen = [];
    await withMock(async (endpoint, token) => {
      const held = holdSchedule();
      let threw = false;
      const client = createKcpClient({
        endpoint, token, projectId: "demo", pageOrigin, backoffMs: () => 0,
        schedule: held.schedule, cancelSchedule: held.cancelSchedule,
        onEvent(event) {
          if (event.seq === 7 && !threw) {
            threw = true;
            throw new Error("render failed");
          }
          seen.push(lineOf(event));
        },
      });
      client.connect();
      await until(() => client.state === "live", "live");
      for (let i = 0; i < 5; i++) await commit(endpoint, token, i);
      await until(() => seen.length === 5, "five");
      client.forceDisconnect();
      await until(() => client.state === "reconnecting", "reconnecting");
      await commit(endpoint, token, 5);
      if (seen.length !== 5) throw new Error("event landed while down: " + seen.length);
      held.release();
      await until(() => seen.some((row) => row.startsWith("9|")), "nine");
      await commit(endpoint, token, 6);
      await until(() => seen.at(-1)?.startsWith("10|"), "ten");
      client.close();
    });
    const same = JSON.stringify(seen) === JSON.stringify(expectedLines);
    report("exact sequence across disconnect and one thrown event", same,
      same ? `events=${seen.length} last=${seen.at(-1)}` : `got\n${seen.join("\n")}\nexpected\n${expectedLines.join("\n")}`);
  } catch (error) {
    report("exact sequence across disconnect and one thrown event", false, String(error.stack ?? error));
  }
}

// --- second open reuses one instance; a later disconnect still applies every event once ---
{
  try {
    let detail = "";
    await withMock(async (endpoint, token) => {
      const storage = memoryStorage();
      const workspace = "r6-reuse-" + Math.random();
      const mark = clientSockets.length;
      const first = await boot({ endpoint, token, workspace, storage, backoffMs: () => 0 });
      await until(() => first.app.client?.state === "live", "owner live");
      const original = first.app.client;
      const second = await boot({ endpoint, token, workspace, storage, backoffMs: () => 0 });
      await wait(40);
      const opened = clientSockets.slice(mark);
      const openReady = opened.length === 1 && opened[0].readyState === 1;
      for (let i = 0; i < ownerSteps.length; i++) await commit(endpoint, token, i);
      await until(() => expectApplied(storage), "applied");
      const text = first.host.main.textContent;
      first.app.client.forceDisconnect();
      await until(() => first.app.client.state === "live" && first.app.client.lastSeq === 10, "resumed");
      const hebrew = first.host.main.textContent.includes("הפרויקט כולל קובץ בדיקה אחד")
        && first.host.main.textContent.includes("+expect demo");
      const ok = second.app.reused === true && second.app.client === null
        && first.app.client === original && openReady
        && hebrew && first.app.projection.taskId === "run-1"
        && first.app.projection.entity("run-1").seq === 10
        && first.app.projection.entity("step-1").seq === 9
        && expectApplied(storage);
      detail = `reused=${second.app.reused} sameObject=${first.app.client === original} sockets=${opened.length} ready=${opened[0]?.readyState} applied=${appliedSeq(storage)} hebrew=${hebrew} after=${first.app.client.state}/${first.app.client.lastSeq}`;
      first.app.client.close();
      first.app.release();
      if (!ok) throw new Error(detail);
    });
    report("second open reuses the instance and the full sequence is applied once", true, detail);
  } catch (error) {
    report("second open reuses the instance and the full sequence is applied once", false, String(error.stack ?? error));
  }
}

// --- the attempt-5 defect: a bad token during reconnect must not stop the resume ---
{
  try {
    let detail = "";
    await withMock(async (endpoint, token) => {
      const held = holdSchedule();
      const storage = memoryStorage();
      const workspace = "r6-bogus-" + Math.random();
      const owner = await boot({
        endpoint, token, workspace, storage, backoffMs: () => 0,
        schedule: held.schedule, cancelSchedule: held.cancelSchedule,
      });
      await until(() => owner.app.client.state === "live", "live");
      for (let i = 0; i < 5; i++) await commit(endpoint, token, i);
      await until(() => owner.app.client.lastSeq === 5, "seq 5");
      const original = owner.app.client;
      original.forceDisconnect();
      await until(() => original.state === "reconnecting", "reconnecting");
      const mark = clientSockets.length;
      const stale = await boot({
        endpoint, token: "bogus-token", workspace, storage, backoffMs: () => 0,
        schedule: held.schedule, cancelSchedule: held.cancelSchedule,
      });
      await until(() => clientSockets.slice(mark).some((s) => tokenOf(s) === "bogus-token"), "probe");
      await commit(endpoint, token, 5);
      held.release();
      await until(() => owner.app.client?.lastSeq === 9, "seq 9");
      await commit(endpoint, token, 6);
      await until(() => expectApplied(storage), "applied");
      const bogusOpen = clientSockets.filter((s) => tokenOf(s) === "bogus-token" && (s.readyState === 0 || s.readyState === 1));
      const ok = stale.app.reused === true && owner.app.client === original
        && owner.sessions.length === 0 && owner.app.client.state === "live"
        && expectApplied(storage) && bogusOpen.length === 0
        && owner.host.main.textContent.includes("הפרויקט כולל קובץ בדיקה אחד");
      detail = `reused=${stale.app.reused} same=${owner.app.client === original} sessions=${owner.sessions.join(",") || "(none)"} state=${owner.app.client.state} last=${owner.app.client.lastSeq} applied=${appliedSeq(storage)} bogusOpen=${bogusOpen.length}`;
      owner.app.client.close();
      owner.app.release();
      if (!ok) throw new Error(detail);
    });
    report("refused token during reconnect resumes the exact sequence", true, detail);
  } catch (error) {
    report("refused token during reconnect resumes the exact sequence", false, String(error.stack ?? error));
  }
}

// --- upgrade succeeds, subscribe is not_authorized: still do not switch ---
{
  try {
    let detail = "";
    await withMock(async (endpoint, token) => {
      const held = holdSchedule();
      const storage = memoryStorage();
      const workspace = "r6-other-" + Math.random();
      const owner = await boot({
        endpoint, token, workspace, storage, backoffMs: () => 0,
        schedule: held.schedule, cancelSchedule: held.cancelSchedule,
      });
      await until(() => owner.app.client.state === "live", "live");
      for (let i = 0; i < 5; i++) await commit(endpoint, token, i);
      await until(() => owner.app.client.lastSeq === 5, "seq 5");
      const original = owner.app.client;
      original.forceDisconnect();
      await until(() => original.state === "reconnecting", "reconnecting");
      const mark = clientSockets.length;
      await boot({
        endpoint, token, projectId: "other", workspace, storage, backoffMs: () => 0,
        schedule: held.schedule, cancelSchedule: held.cancelSchedule,
      });
      await until(() => clientSockets.length > mark, "probe socket");
      await wait(150);
      const showed = owner.host.main.textContent.includes("אין הרשאה");
      await commit(endpoint, token, 5);
      held.release();
      await until(() => owner.app.client?.lastSeq === 9, "seq 9");
      await commit(endpoint, token, 6);
      await until(() => expectApplied(storage), "applied");
      const ok = owner.app.client === original && owner.sessions.length === 0
        && !showed && expectApplied(storage) && owner.app.client.state === "live";
      detail = `same=${owner.app.client === original} sessions=${owner.sessions.join(",") || "(none)"} showedUnauthorized=${showed} applied=${appliedSeq(storage)} state=${owner.app.client.state}`;
      owner.app.client.close();
      owner.app.release();
      if (!ok) throw new Error(detail);
    });
    report("not_authorized handoff during reconnect keeps the sequence", true, detail);
  } catch (error) {
    report("not_authorized handoff during reconnect keeps the sequence", false, String(error.stack ?? error));
  }
}

// --- same token while reconnecting still applies every event once ---
{
  try {
    let detail = "";
    await withMock(async (endpoint, token) => {
      const held = holdSchedule();
      const storage = memoryStorage();
      const workspace = "r6-same-" + Math.random();
      const owner = await boot({
        endpoint, token, workspace, storage, backoffMs: () => 0,
        schedule: held.schedule, cancelSchedule: held.cancelSchedule,
      });
      await until(() => owner.app.client.state === "live", "live");
      for (let i = 0; i < 5; i++) await commit(endpoint, token, i);
      await until(() => storage.applied.length === 5, "five stored");
      owner.app.client.forceDisconnect();
      await until(() => owner.app.client.state === "reconnecting", "reconnecting");
      const second = await boot({
        endpoint, token, workspace, storage, backoffMs: () => 0,
        schedule: held.schedule, cancelSchedule: held.cancelSchedule,
      });
      await until(() => owner.app.client.state === "live", "live again");
      for (let i = 5; i < ownerSteps.length; i++) await commit(endpoint, token, i);
      await until(() => expectApplied(storage), "applied");
      const ok = second.app.reused === true && expectApplied(storage)
        && owner.app.projection.taskId === "run-1"
        && owner.app.projection.entity("step-1").seq === 9;
      detail = `reused=${second.app.reused} applied=${appliedSeq(storage)} task=${owner.app.projection.taskId}`;
      owner.app.client.close();
      owner.app.release();
      if (!ok) throw new Error(detail);
    });
    report("same token during reconnect applies the exact sequence", true, detail);
  } catch (error) {
    report("same token during reconnect applies the exact sequence", false, String(error.stack ?? error));
  }
}

// --- events land while the same-token replacement is connecting; none are skipped or doubled ---
{
  try {
    let detail = "";
    await withMock(async (endpoint, token) => {
      const held = holdSchedule();
      const storage = memoryStorage();
      const workspace = "r6-race-" + Math.random();
      const owner = await boot({
        endpoint, token, workspace, storage, backoffMs: () => 0,
        schedule: held.schedule, cancelSchedule: held.cancelSchedule,
      });
      await until(() => owner.app.client.state === "live", "live");
      for (let i = 0; i < 5; i++) await commit(endpoint, token, i);
      await until(() => storage.applied.length === 5, "five");
      owner.app.client.forceDisconnect();
      await until(() => owner.app.client.state === "reconnecting", "reconnecting");
      const second = await boot({
        endpoint, token, workspace, storage, backoffMs: () => 0,
        schedule: held.schedule, cancelSchedule: held.cancelSchedule,
      });
      for (let i = 5; i < ownerSteps.length; i++) await commit(endpoint, token, i);
      await until(() => expectApplied(storage) && owner.app.client.state === "live", "applied");
      held.release();
      await wait(250);
      const ok = second.app.reused === true && expectApplied(storage) && owner.app.client.lastSeq === 10;
      detail = `reused=${second.app.reused} last=${owner.app.client.lastSeq} applied=${storage.applied.join(",")}`;
      owner.app.client.close();
      owner.app.release();
      if (!ok) throw new Error(detail);
    });
    report("events committed during a same-token handoff are applied once", true, detail);
  } catch (error) {
    report("events committed during a same-token handoff are applied once", false, String(error.stack ?? error));
  }
}

// --- a new process resumes from the persisted cursor and does not replay earlier events ---
{
  try {
    let detail = "";
    await withMock(async (endpoint, token) => {
      const storage = memoryStorage();
      const workspace = "r6-disk-" + Math.random();
      const first = await boot({ endpoint, token, workspace, storage, backoffMs: () => 60_000 });
      await until(() => first.app.client.state === "live", "live");
      for (let i = 0; i < 5; i++) await commit(endpoint, token, i);
      await until(() => first.app.client.lastSeq === 5, "seq 5");
      first.app.client.close();
      first.app.release();
      const mark = clientSockets.length;
      const second = await boot({
        endpoint, token, workspace: workspace + "-b", storage, backoffMs: () => 60_000,
      });
      await until(() => second.app.client?.state === "live", "reloaded");
      const from = clientSockets[mark].sent
        .map((line) => { try { return JSON.parse(line); } catch { return null; } })
        .filter((msg) => msg?.method === "events.subscribe")
        .map((msg) => msg.params.from_seq);
      for (let i = 5; i < ownerSteps.length; i++) await commit(endpoint, token, i);
      await until(() => expectApplied(storage), "applied");
      const ok = from[0] === 5 && expectApplied(storage)
        && second.app.projection.entity("run-1").seq === 10
        && second.app.projection.entity("step-1").seq === 9
        && second.app.projection.taskId === "run-1";
      detail = `from=${from.join(",")} applied=${appliedSeq(storage)} task=${second.app.projection.taskId}`;
      second.app.client.close();
      second.app.release();
      if (!ok) throw new Error(detail);
    });
    report("reload from the persisted cursor continues the exact sequence", true, detail);
  } catch (error) {
    report("reload from the persisted cursor continues the exact sequence", false, String(error.stack ?? error));
  }
}

// --- two disconnects, plus a duplicated, foreign, and stale frame ---
{
  try {
    const seen = [];
    await withMock(async (endpoint, token) => {
      const client = createKcpClient({
        endpoint, token, projectId: "demo", pageOrigin, backoffMs: () => 30,
        onEvent: (event) => seen.push(lineOf(event)),
      });
      client.connect();
      await until(() => client.state === "live", "live");
      const socket = clientSockets.at(-1);
      for (let i = 0; i < 5; i++) await commit(endpoint, token, i);
      await until(() => seen.length === 5, "five");
      socket.dispatchEvent(new MessageEvent("message", {
        data: JSON.stringify({ seq: 5, project_id: "demo", entity: "plan-1", rev: 5, kind: "plan.approved", payload: { again: true } }),
      }));
      socket.dispatchEvent(new MessageEvent("message", {
        data: JSON.stringify({ seq: 4, project_id: "demo", entity: "plan-1", rev: 4, kind: "plan.proposed", payload: { late: true } }),
      }));
      socket.dispatchEvent(new MessageEvent("message", {
        data: JSON.stringify({ seq: 100, project_id: "foreign", entity: "x", rev: 100, kind: "run.started", payload: {} }),
      }));
      await wait(30);
      if (seen.length !== 5 || client.lastSeq !== 5) throw new Error("injected frame changed the cursor " + client.lastSeq + " " + seen.length);
      client.forceDisconnect();
      await until(() => client.state === "live" && clientSockets.at(-1) !== socket, "first resume");
      client.forceDisconnect();
      await until(() => client.state === "reconnecting" || client.state === "live", "second drop");
      for (let i = 5; i < ownerSteps.length; i++) await commit(endpoint, token, i);
      await until(() => seen.length === expectedLines.length && client.lastSeq === 10, "done");
      client.close();
    });
    const same = JSON.stringify(seen) === JSON.stringify(expectedLines);
    report("two disconnects ignore duplicate, stale, and foreign frames", same,
      same ? `events=${seen.length}` : `got\n${seen.join("\n")}`);
  } catch (error) {
    report("two disconnects ignore duplicate, stale, and foreign frames", false, String(error.stack ?? error));
  }
}

// --- fake sockets: late accept of a closed probe must not clobber a newer handoff ---
{
  try {
    const opened = [];
    class Socket extends EventTarget {
      constructor(url) {
        super();
        this.url = url;
        this.readyState = 0;
        this.sent = [];
        opened.push(this);
        queueMicrotask(() => {
          if (this.readyState !== 0) return;
          this.readyState = 1;
          this.dispatchEvent(new Event("open"));
        });
      }
      send(data) { this.sent.push(JSON.parse(data)); }
      close() {
        if (this.readyState === 3) return;
        this.readyState = 3;
        this.dispatchEvent(new Event("close"));
      }
      deliver(message) {
        this.dispatchEvent(new MessageEvent("message", { data: JSON.stringify(message) }));
      }
    }
    const timers = [];
    const schedule = (fn) => {
      const handle = { fn, cancelled: false };
      timers.push(handle);
      return handle;
    };
    const cancelSchedule = (handle) => { if (handle) handle.cancelled = true; };
    const storage = memoryStorage();
    const workspace = "r6-late-" + Math.random();
    const sessions = [];
    const owner = await boot({
      endpoint: "ws://127.0.0.1:9/kcp", token: "good", workspace, storage,
      WebSocketImpl: Socket, schedule, cancelSchedule, backoffMs: () => 0,
      onSession: undefined,
    });
    // boot() already records sessions. Re-bind by wrapping was not available;
    // the boot helper pushes onSession. Use that.
    const live = opened.at(-1);
    await until(() => live.sent.some((m) => m.method === "events.subscribe"), "sub");
    live.deliver({ jsonrpc: "2.0", id: live.sent.at(-1).id, result: {} });
    for (let seq = 1; seq <= 5; seq++) {
      live.deliver({
        seq, project_id: "demo", entity: "run-1", rev: seq, kind: "run.started",
        payload: { n: seq },
      });
    }
    await until(() => storage.applied.length === 5, "five");
    live.close();
    await until(() => owner.app.client.state === "reconnecting", "reconnecting");
    const before = opened.length;
    await boot({
      endpoint: "ws://127.0.0.1:9/kcp", token: "bogus", workspace, storage,
      WebSocketImpl: Socket, schedule, cancelSchedule, backoffMs: () => 0,
    });
    await until(() => opened.length > before, "bogus socket");
    const bogus = opened.at(-1);
    await boot({
      endpoint: "ws://127.0.0.1:9/kcp", token: "fresh", workspace, storage,
      WebSocketImpl: Socket, schedule, cancelSchedule, backoffMs: () => 0,
    });
    await until(() => opened.at(-1) !== bogus && tokenOf(opened.at(-1)) === "fresh", "fresh socket");
    const fresh = opened.at(-1);
    await until(() => bogus.sent.some((m) => m.method === "events.subscribe") || bogus.readyState === 3, "bogus settled");
    if (bogus.readyState === 1 && bogus.sent.length) {
      bogus.deliver({ jsonrpc: "2.0", id: bogus.sent.at(-1).id, result: {} });
    }
    await until(() => fresh.sent.some((m) => m.method === "events.subscribe"), "fresh sub");
    if (owner.sessions.some((s) => s.startsWith("bogus"))) throw new Error("bogus committed before accept: " + owner.sessions.join(","));
    fresh.deliver({ jsonrpc: "2.0", id: fresh.sent.at(-1).id, result: {} });
    await until(() => opened.some((s) => s !== fresh && tokenOf(s) === "fresh" && s.readyState === 1), "switched");
    const switched = opened.filter((s) => tokenOf(s) === "fresh").at(-1);
    await until(() => switched.sent.some((m) => m.method === "events.subscribe"), "switched sub");
    switched.deliver({ jsonrpc: "2.0", id: switched.sent.at(-1).id, result: {} });
    for (let seq = 6; seq <= 10; seq++) {
      switched.deliver({
        seq, project_id: "demo", entity: seq < 10 ? "step-1" : "run-1", rev: seq,
        kind: seq < 10 ? "step.completed" : "run.stopped", payload: { n: seq },
      });
    }
    await until(() => storage.applied.length === 10, "ten");
    const pending = timers.filter((h) => !h.cancelled);
    for (const handle of pending) handle.fn();
    await wait(20);
    const extraGood = opened.filter((s) => tokenOf(s) === "good" && s !== live && s.readyState !== 3);
    const applied = appliedSeq(storage);
    const ok = owner.sessions.filter((s) => s.startsWith("bogus")).length === 0
      && owner.sessions.some((s) => s.startsWith("fresh"))
      && applied === "1,2,3,4,5,6,7,8,9,10"
      && extraGood.length === 0
      && owner.app.client.lastSeq === 10;
    const detail = `sessions=${owner.sessions.join(",") || "(none)"} applied=${applied} extraGood=${extraGood.length} last=${owner.app.client?.lastSeq}`;
    owner.app.client?.close();
    owner.app.release();
    report("a late accept of the old probe does not replace the newer session", ok, detail);
  } catch (error) {
    report("a late accept of the old probe does not replace the newer session", false, String(error.stack ?? error));
  }
}

// --- origin matrix and upgrade request ---
{
  const rows = [
    ["ws://example.com/kcp", pageOrigin, true],
    ["ws://127.0.0.1.evil.com/kcp", pageOrigin, true],
    ["ws://user:pass@127.0.0.1/kcp", pageOrigin, true],
    ["ws://0.0.0.0/kcp", pageOrigin, true],
    ["ws://[::ffff:127.0.0.1]/kcp", pageOrigin, true],
    ["ws://127.0.0.1/kcp", "http://evil.example", true],
    ["ws://127.0.0.1/kcp", "http://127.0.0.1.evil.com", true],
    ["ws://localhost%2eevil.com/kcp", pageOrigin, true],
    ["wss://127.0.0.1/kcp", pageOrigin, true],
    ["ws://127.0.0.1/kcp", pageOrigin, false],
    ["ws://localhost/kcp", "http://localhost:47833", false],
    ["ws://[::1]/kcp", "http://[::1]:47833", false],
    ["ws://2130706433/kcp", pageOrigin, false],
    ["ws://127.1/kcp", pageOrigin, false],
  ];
  const bad = [];
  for (const [url, origin, throws] of rows) {
    let threw = false;
    try { validateEndpoint(url, origin); } catch { threw = true; }
    if (threw !== throws) {
      let host = "?";
      try { host = new URL(url).hostname; } catch { host = "unparseable"; }
      bad.push(`${url} origin=${origin} threw=${threw} expectedThrow=${throws} host=${host}`);
    }
  }
  report("origin matrix", bad.length === 0, bad.join("\n") || "loopback forms that normalize to 127.0.0.1 are allowed");
}

{
  const chunks = [];
  let connections = 0;
  const server = createServer((socket) => {
    connections += 1;
    socket.on("data", (buf) => {
      chunks.push(buf);
      if (Buffer.concat(chunks).includes("\r\n\r\n")) {
        socket.end("HTTP/1.1 401 Unauthorized\r\nConnection: close\r\nContent-Length: 0\r\n\r\n");
      }
    });
  });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  const port = server.address().port;
  const before = connections;
  let foreign = "threw";
  try {
    createKcpClient({
      endpoint: `ws://127.0.0.1:${port}/kcp`, token: "t", projectId: "demo",
      pageOrigin: "http://evil.example",
    });
    foreign = "did not throw";
  } catch { /* expected */ }
  await wait(50);
  const foreignHit = connections !== before;
  const mark = clientSockets.length;
  const states = [];
  const client = createKcpClient({
    endpoint: `ws://127.0.0.1:${port}/kcp`, token: "upgrade-token", projectId: "demo",
    pageOrigin, backoffMs: () => 60_000, onState: (s) => states.push(s),
  });
  client.connect();
  try {
    await until(() => Buffer.concat(chunks).includes("Upgrade: websocket") || Buffer.concat(chunks).includes("upgrade: websocket"), "upgrade");
  } finally {
    client.close();
    server.close();
  }
  const raw = Buffer.concat(chunks).toString("latin1");
  const requests = raw.split(/GET /).slice(1).map((part) => "GET " + part.split("\r\n")[0]);
  const origin = raw.split("\r\n").find((line) => line.toLowerCase().startsWith("origin:")) ?? "(no Origin header)";
  const upgrade = raw.toLowerCase().includes("\r\nupgrade: websocket");
  const oneClient = clientSockets.length - mark === 1;
  const ok = foreign === "threw" && !foreignHit && oneClient && upgrade
    && requests.every((line) => line.startsWith("GET /kcp?token=upgrade-token "))
    && states.includes("reconnecting") && !states.includes("live");
  report("websocket upgrade carries the token and a foreign origin never connects", ok,
    `foreign=${foreign} foreignHit=${foreignHit} clientSockets=${clientSockets.length - mark} tcp=${connections - before}\n${requests.join("\n")}\n${origin}\nstates=${states.join(",")}`);
}

{
  let bad = 0;
  for (let round = 0; round < 20; round++) {
    const claims = await Promise.all(Array.from({ length: 5 }, async () => {
      await wait(Math.random() * 15);
      return claimWorkspace({ workspace: "r6-elect-" + round, timeoutMs: 50 });
    }));
    if (claims.filter((claim) => !claim.reused).length !== 1) bad += 1;
    claims.forEach((claim) => claim.release());
  }
  report("twenty rounds of five openers elect one owner", bad === 0, `bad=${bad}/20`);
}

const failed = results.filter((item) => !item.ok);
console.log(failed.length ? "FAILED " + failed.map((item) => item.name).join("; ") : "FAILED none");
process.exit(failed.length ? 1 : 0);
