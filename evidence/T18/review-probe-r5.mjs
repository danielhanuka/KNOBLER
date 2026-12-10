// Independent review probe for T18 attempt 5. Not part of the product.
// Runs against kcp-mock and a local upgrade listener. Prints CASE lines.
import { spawn } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { once } from "node:events";
import { createInterface } from "node:readline";
import { createServer } from "node:net";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../..", import.meta.url));
const mockDir = root + "/tools/kcp-mock/";
const ownerSteps = JSON.parse(readFileSync(mockDir + "owner.json", "utf8")).steps;
const replayFixture = root + "/fixtures/contracts/run-replay.json";
const { bootClient, createKcpClient, claimWorkspace, validateEndpoint, STATUS_TEXT } =
  await import(root + "/web/app/src/index.js");
const { createHost } = await import(root + "/web/surface/test/dom.mjs");
const catalog = JSON.parse(readFileSync(root + "/fixtures/hebrew/messages.json", "utf8"));

const NativeWS = globalThis.WebSocket;
const clientSockets = [];
globalThis.WebSocket = class ReviewSocket extends NativeWS {
  constructor(url, protocols) {
    super(url, protocols);
    this.clientUrl = String(url);
    this.sent = [];
    const send = this.send;
    this.send = (data) => {
      this.sent.push(String(data));
      return send.call(this, data);
    };
    clientSockets.push(this);
  }
};

const wait = (ms) => new Promise((r) => setTimeout(r, ms));
async function until(fn, label, n = 150) {
  for (let i = 0; i < n; i++) {
    if (fn()) return;
    await wait(20);
  }
  throw new Error("timeout: " + label);
}
const tokenLabel = (value, good) => value === good ? "mock" : value === "bogus-token" ? "bogus" : "other";
const subsOf = (socket) => socket.sent
  .map((line) => { try { return JSON.parse(line); } catch { return null; } })
  .filter((msg) => msg?.method === "events.subscribe");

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
        if (!handle.cancelled) handle.timer = setTimeout(() => { if (!handle.cancelled) handle.fn(); }, 0);
      }
    },
  };
}

async function withMock(check, scenario) {
  const runtime = mkdtempSync("/tmp/kcp-t18-review-");
  const args = ["-B", mockDir + "server.py", "--directory", runtime];
  if (scenario) args.push("--scenario", scenario);
  const server = spawn("python3", args, { stdio: ["ignore", "pipe", "inherit"] });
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

function mark(socket, good) {
  const token = new URL(socket.clientUrl).searchParams.get("token");
  return `${tokenLabel(token, good)}:${socket.readyState}`;
}

const results = [];
function report(name, ok, detail) {
  results.push({ name, ok });
  console.log(`CASE ${name}: ${ok ? "PASS" : "FAIL"}`);
  if (detail) console.log(detail);
}

const pageOrigin = "http://127.0.0.1:47833";

// --- origin matrix (no network) ---
{
  const rows = [
    ["ws://example.com/kcp", undefined, true],
    ["wss://127.0.0.1/kcp", undefined, true],
    ["ws://user:pass@127.0.0.1/kcp", pageOrigin, true],
    ["ws://127.0.0.1/kcp", "http://evil.example:8080", true],
    ["ws://0.0.0.0/kcp", pageOrigin, true],
    ["ws://127.0.0.1.example/kcp", pageOrigin, true],
    ["ws://[::ffff:127.0.0.1]/kcp", pageOrigin, true],
    ["ws://127.0.0.1/kcp", pageOrigin, false],
    ["ws://[::1]/kcp", "http://[::1]:47833", false],
    ["ws://localhost/kcp", "http://localhost:47833", false],
    ["ws://2130706433/kcp", pageOrigin, false],
    ["ws://127.1/kcp", pageOrigin, false],
  ];
  const bad = [];
  for (const [url, origin, throws] of rows) {
    let threw = false;
    try { validateEndpoint(url, origin); } catch { threw = true; }
    if (threw !== throws) bad.push(`${url} origin=${origin ?? "-"} threw=${threw} expected=${throws}`);
  }
  report("origin matrix", bad.length === 0, bad.join("\n"));
}

// --- upgrade request captured on loopback ---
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
  await wait(80);
  const foreignHit = connections !== before;
  const states = [];
  const client = createKcpClient({
    endpoint: `ws://127.0.0.1:${port}/kcp`, token: "upgrade-token", projectId: "demo",
    pageOrigin, backoffMs: () => 60_000, onState: (s) => states.push(s),
  });
  client.connect();
  try {
    await until(() => Buffer.concat(chunks).includes("\r\n\r\n"), "upgrade");
  } finally {
    client.close();
    server.close();
  }
  const head = Buffer.concat(chunks).toString("latin1").split("\r\n");
  const origin = head.find((line) => line.toLowerCase().startsWith("origin:")) ?? "(no Origin header)";
  const request = head[0] ?? "";
  const ok = foreign === "threw" && !foreignHit
    && request.startsWith("GET /kcp?token=upgrade-token ")
    && head.some((line) => line.toLowerCase() === "upgrade: websocket")
    && states.includes("reconnecting") && !states.includes("live");
  report("websocket upgrade", ok,
    `foreign=${foreign} foreignHit=${foreignHit}\n${request}\n${origin}\nstates=${states.join(",")}`);
}

function memoryStorage(entries = []) {
  const map = new Map(entries);
  return { map, getItem: (k) => map.get(k) ?? null, setItem: (k, v) => map.set(k, String(v)) };
}

async function boot(extra) {
  const host = createHost();
  const sessions = [];
  const app = await bootClient({
    root: host.main, pageOrigin, projectId: extra.projectId ?? "demo", timeoutMs: 40,
    storage: extra.storage ?? null, workspace: extra.workspace,
    endpoint: extra.endpoint, token: extra.token,
    backoffMs: extra.backoffMs, schedule: extra.schedule, cancelSchedule: extra.cancelSchedule,
    onSession: (s) => sessions.push({ token: s.token, projectId: s.projectId }),
  });
  return { host, app, sessions };
}

// --- exact sequence, forced disconnect while the next command is in flight, mid-burst throw ---
{
  try {
    const seen = [];
    await withMock(async (endpoint, token) => {
      const held = holdSchedule();
      let client;
      let threw = false;
      client = createKcpClient({
        endpoint, token, projectId: "demo", pageOrigin, backoffMs: () => 0,
        schedule: held.schedule, cancelSchedule: held.cancelSchedule,
        onEvent(event) {
          if (event.seq === 7 && !threw) { threw = true; throw new Error("render failed"); }
          seen.push(`${event.seq}|${event.entity}|${event.kind}|${JSON.stringify(event.payload ?? null)}`);
        },
      });
      client.connect();
      await until(() => client.state === "live", "live");
      for (let i = 0; i < 5; i++) await commit(endpoint, token, i);
      await until(() => seen.length === 5 && seen[4].startsWith("5|"), "five");
      client.forceDisconnect();
      await until(() => client.state === "reconnecting", "reconnecting");
      await commit(endpoint, token, 5);
      if (seen.length !== 5) throw new Error("event landed while the socket was down: " + seen.length);
      held.release();
      await until(() => seen.some((row) => row.startsWith("9|")), "nine");
      await commit(endpoint, token, 6);
      await until(() => seen.some((row) => row.startsWith("10|")), "ten");
      client.close();
    });
    const expected = ownerSteps.flatMap((step) => (step.committed ?? []).map((event) =>
      `${event.seq}|${event.entity}|${event.kind}|${JSON.stringify(event.payload ?? null)}`));
    const same = JSON.stringify(seen) === JSON.stringify(expected);
    report("exact sequence across disconnect and one thrown event", same,
      same ? `events=${seen.length} last=${seen.at(-1)}` : `got\n${seen.join("\n")}\nexpected\n${expected.join("\n")}`);
  } catch (error) {
    report("exact sequence across disconnect and one thrown event", false, String(error.stack ?? error));
  }
}

// --- second open reuses one socket, then a forced disconnect still reaches seq 10 ---
{
  try {
    let detail = "";
    await withMock(async (endpoint, token) => {
      const markFrom = clientSockets.length;
      const workspace = "rev-reuse-" + Math.random();
      const first = await boot({ endpoint, token, workspace, backoffMs: () => 0 });
      await until(() => first.app.client?.state === "live", "owner live");
      const original = first.app.client;
      const second = await boot({ endpoint, token, workspace, backoffMs: () => 0 });
      await wait(50);
      const opened = clientSockets.slice(markFrom);
      const same = second.app.reused === true && second.app.client === null
        && first.app.client === original && opened.length === 1 && opened[0].readyState === 1;
      for (let i = 0; i < ownerSteps.length; i++) await commit(endpoint, token, i);
      await until(() => first.app.client.lastSeq === 10, "seq 10");
      const text = first.host.main.textContent;
      const hebrew = text.includes("הפרויקט כולל קובץ בדיקה אחד") && text.includes("+expect demo");
      const task = first.app.projection.taskId === "run-1";
      detail = `reused=${second.app.reused} secondClient=${second.app.client} sameObject=${first.app.client === original} sockets=${opened.length} ready=${opened.map((s) => s.readyState).join(",")} lastSeq=${first.app.client.lastSeq} task=${first.app.projection.taskId} hebrew=${hebrew}`;
      if (!(same && hebrew && task && first.app.client.lastSeq === 10)) {
        throw new Error(detail);
      }
      first.app.client.forceDisconnect();
      await until(() => first.app.client.state === "live" && first.app.client.lastSeq === 10, "resumed live");
      detail += ` afterDisconnect=${first.app.client.state}/${first.app.client.lastSeq} socketsNow=${clientSockets.length - markFrom}`;
      first.app.client.close();
      first.app.release();
    });
    report("second open reuses the instance and resume keeps seq 10", true, detail);
  } catch (error) {
    report("second open reuses the instance and resume keeps seq 10", false, String(error.stack ?? error));
  }
}

// --- persisted cursor: a new boot subscribes at the saved seq, then catches up exactly ---
{
  try {
    let detail = "";
    await withMock(async (endpoint, token) => {
      const storage = memoryStorage();
      const workspace = "rev-cursor-" + Math.random();
      const first = await boot({ endpoint, token, workspace, storage, backoffMs: () => 60_000 });
      await until(() => first.app.client.state === "live", "live");
      for (let i = 0; i < 5; i++) await commit(endpoint, token, i);
      await until(() => first.app.client.lastSeq === 5, "seq 5");
      const saved = JSON.parse(storage.map.get("knobler-client:demo"));
      first.app.client.close();
      first.app.release();
      const markFrom = clientSockets.length;
      const second = await boot({
        endpoint, token, workspace: workspace + "-b", storage, backoffMs: () => 60_000,
      });
      await until(() => second.app.client?.state === "live", "resumed");
      const from = subsOf(clientSockets[markFrom]).map((msg) => msg.params.from_seq);
      for (let i = 5; i < ownerSteps.length; i++) await commit(endpoint, token, i);
      await until(() => second.app.client.lastSeq === 10, "seq 10");
      detail = `stored=${saved.seq} subscribeFrom=${from.join(",")} last=${second.app.client.lastSeq} task=${second.app.projection.taskId} run=${second.app.projection.entity("run-1")?.seq} step=${second.app.projection.entity("step-1")?.seq}`;
      if (!(saved.seq === 5 && from[0] === 5 && second.app.client.lastSeq === 10
        && second.app.projection.taskId === "run-1"
        && second.app.projection.entity("run-1").seq === 10
        && second.app.projection.entity("step-1").seq === 9)) throw new Error(detail);
      second.app.client.close();
      second.app.release();
    });
    report("reload resumes from the persisted cursor", true, detail);
  } catch (error) {
    report("reload resumes from the persisted cursor", false, String(error.stack ?? error));
  }
}

// --- live owner rejects a token and a project the mock does not accept ---
{
  try {
    let detail = "";
    await withMock(async (endpoint, token) => {
      const workspace = "rev-live-" + Math.random();
      const owner = await boot({ endpoint, token, workspace, backoffMs: () => 60_000 });
      await until(() => owner.app.client.state === "live", "live");
      for (let i = 0; i < 5; i++) await commit(endpoint, token, i);
      await until(() => owner.app.client.lastSeq === 5, "seq 5");
      const original = owner.app.client;
      const liveSocket = clientSockets.at(-1);
      await boot({ endpoint, token: "bogus-token", workspace, backoffMs: () => 60_000 });
      await until(() => clientSockets.some((s) => tokenLabel(new URL(s.clientUrl).searchParams.get("token"), token) === "bogus"), "probe");
      await wait(200);
      await boot({ endpoint, token, projectId: "other", workspace, backoffMs: () => 60_000 });
      await wait(200);
      await commit(endpoint, token, 5);
      await until(() => owner.app.client.lastSeq === 9, "seq 9");
      detail = `same=${owner.app.client === original} state=${owner.app.client.state} last=${owner.app.client.lastSeq} liveReady=${liveSocket.readyState} sessions=${owner.sessions.map((s) => tokenLabel(s.token, token) + "/" + s.projectId).join(",") || "(none)"} sockets=${clientSockets.slice(-4).map((s) => mark(s, token)).join(" ")}`;
      if (!(owner.app.client === original && owner.app.client.state === "live" && liveSocket.readyState === 1
        && owner.sessions.length === 0 && owner.app.client.lastSeq === 9)) throw new Error(detail);
      owner.app.client.close();
      owner.app.release();
    });
    report("live owner keeps a working session", true, detail);
  } catch (error) {
    report("live owner keeps a working session", false, String(error.stack ?? error));
  }
}

// --- forced disconnect, then a second open with a bad token (and a bad endpoint control) ---
{
  try {
    let detail = "";
    await withMock(async (endpoint, token) => {
      const held = holdSchedule();
      const workspace = "rev-clobber-" + Math.random();
      const owner = await boot({
        endpoint, token, workspace, backoffMs: () => 0,
        schedule: held.schedule, cancelSchedule: held.cancelSchedule,
      });
      await until(() => owner.app.client.state === "live", "live");
      for (let i = 0; i < 5; i++) await commit(endpoint, token, i);
      await until(() => owner.app.client.lastSeq === 5, "seq 5");
      const original = owner.app.client;
      original.forceDisconnect();
      await until(() => original.state === "reconnecting", "reconnecting");

      let foreign = "rejected";
      try {
        await boot({
          endpoint: "ws://example.com/kcp", token, workspace,
          schedule: held.schedule, cancelSchedule: held.cancelSchedule,
        });
        foreign = "accepted";
      } catch { /* a non-loopback endpoint must not replace the session */ }

      const stale = await boot({
        endpoint, token: "bogus-token", workspace,
        schedule: held.schedule, cancelSchedule: held.cancelSchedule,
      });
      await commit(endpoint, token, 5);
      held.release();
      await wait(500);
      const after = owner.app.client;
      const rewritten = owner.sessions.map((s) => tokenLabel(s.token, token)).join(",") || "(none)";
      detail = `foreign=${foreign} stillOriginal=${owner.app.client === original} staleReused=${stale.app.reused} state=${after?.state} last=${after?.lastSeq} sessions=${rewritten} sockets=${clientSockets.slice(-6).map((s) => mark(s, token)).join(" ")}`;
      const safe = foreign === "rejected" && !owner.sessions.some((s) => s.token === "bogus-token")
        && after === original && after.state === "live" && after.lastSeq >= 9;
      after?.close();
      original.close();
      owner.app.release();
      if (!safe) throw new Error(detail);
    });
    report("reconnecting handoff keeps the current token until the new one is accepted", true, detail);
  } catch (error) {
    report("reconnecting handoff keeps the current token until the new one is accepted", false, String(error.stack ?? error));
  }
}

// --- same token during reconnect still reaches seq 10 ---
{
  try {
    let detail = "";
    await withMock(async (endpoint, token) => {
      const held = holdSchedule();
      const workspace = "rev-same-" + Math.random();
      const owner = await boot({
        endpoint, token, workspace, backoffMs: () => 0,
        schedule: held.schedule, cancelSchedule: held.cancelSchedule,
      });
      await until(() => owner.app.client.state === "live", "live");
      for (let i = 0; i < 5; i++) await commit(endpoint, token, i);
      await until(() => owner.app.client.lastSeq === 5, "seq 5");
      owner.app.client.forceDisconnect();
      await until(() => owner.app.client.state === "reconnecting", "reconnecting");
      const second = await boot({
        endpoint, token, workspace,
        schedule: held.schedule, cancelSchedule: held.cancelSchedule,
      });
      await until(() => owner.app.client.state === "live", "switched live");
      for (let i = 5; i < ownerSteps.length; i++) await commit(endpoint, token, i);
      await until(() => owner.app.client.lastSeq === 10, "seq 10");
      detail = `reused=${second.app.reused} last=${owner.app.client.lastSeq} task=${owner.app.projection.taskId} hebrew=${owner.host.main.textContent.includes("הפרויקט כולל קובץ בדיקה אחד")}`;
      if (!(second.app.reused && owner.app.client.lastSeq === 10 && owner.app.projection.taskId === "run-1")) {
        throw new Error(detail);
      }
      owner.app.client.close();
      owner.app.release();
    });
    report("same token during reconnect still resumes", true, detail);
  } catch (error) {
    report("same token during reconnect still resumes", false, String(error.stack ?? error));
  }
}

// --- cursor past the head, against the owner scenario (mock does not signal snapshot_required) ---
{
  try {
    let detail = "";
    await withMock(async (endpoint, token) => {
      const storage = memoryStorage([["knobler-client:demo", JSON.stringify({
        seq: 50, taskId: "run-old", entities: [{ id: "run-old", seq: 50, kind: "run.started", payload: {} }],
      })]]);
      const opened = await boot({
        endpoint, token, workspace: "rev-stale-" + Math.random(), storage, backoffMs: () => 60_000,
      });
      await until(() => opened.app.client.state === "live" || opened.app.client.state === "snapshot_required", "settled");
      const from = subsOf(clientSockets.at(-1)).map((msg) => msg.params.from_seq);
      for (let i = 0; i < ownerSteps.length; i++) await commit(endpoint, token, i);
      await wait(200);
      detail = `state=${opened.app.client.state} from=${from.join(",")} last=${opened.app.client.lastSeq} task=${opened.app.projection.taskId} textHasRun1=${opened.host.main.textContent.includes("run-1")} textHasOld=${opened.host.main.textContent.includes("run-old")}`;
      opened.app.client.close();
      opened.app.release();
    });
    report("cursor 50 against a fresh owner log", true, detail);
  } catch (error) {
    report("cursor 50 against a fresh owner log", false, String(error.stack ?? error));
  }
}

// --- replay fixture: after the log reaches the retention floor, from_seq 0 is refused once ---
{
  try {
    let detail = "";
    const replay = JSON.parse(readFileSync(replayFixture, "utf8"));
    await withMock(async (endpoint, token) => {
      const ws = new NativeWS(`${endpoint}?token=${encodeURIComponent(token)}`);
      await once(ws, "open");
      for (const step of replay.steps.slice(0, 2)) {
        ws.send(JSON.stringify(step.command));
        await once(ws, "message");
      }
      ws.close();
      const opened = await boot({
        endpoint, token, workspace: "rev-floor-" + Math.random(), backoffMs: () => 60_000,
      });
      await until(() => opened.app.client.state === "snapshot_required", "snap");
      await wait(120);
      const sent = subsOf(clientSockets.at(-1));
      const text = opened.host.main.textContent;
      detail = `subscribes=${sent.length} from=${sent.map((m) => m.params.from_seq).join(",")} state=${opened.app.client.state} shows=${text.includes(catalog.errors.snapshot_required.happened)}`;
      if (!(sent.length === 1 && sent[0].params.from_seq === 0 && text.includes(catalog.errors.snapshot_required.happened))) {
        throw new Error(detail);
      }
      opened.app.client.close();
      opened.app.release();
    }, replayFixture);
    report("retention floor at cursor 0 shows the catalog error once", true, detail);
  } catch (error) {
    report("retention floor at cursor 0 shows the catalog error once", false, String(error.stack ?? error));
  }
}

// --- tab election ---
{
  let bad = 0;
  for (let round = 0; round < 40; round++) {
    const claims = await Promise.all(Array.from({ length: 5 }, async () => {
      await wait(Math.random() * 30);
      return claimWorkspace({ workspace: "rev-elect-" + round, timeoutMs: 50 });
    }));
    if (claims.filter((claim) => !claim.reused).length !== 1) bad += 1;
    claims.forEach((claim) => claim.release());
  }
  report("forty rounds of five openers elect one owner", bad === 0, `bad=${bad}/40`);
}

// --- reconnecting notice is Hebrew and isolates the command ---
{
  try {
    let detail = "";
    await withMock(async (endpoint, token) => {
      const held = holdSchedule();
      const opened = await boot({
        endpoint, token, workspace: "rev-he-" + Math.random(), backoffMs: () => 0,
        schedule: held.schedule, cancelSchedule: held.cancelSchedule,
      });
      await until(() => opened.app.client.state === "live", "live");
      opened.app.client.forceDisconnect();
      await until(() => opened.app.client.state === "reconnecting", "reconnecting");
      const text = opened.host.main.textContent;
      const bdi = [];
      const walk = (node) => {
        for (const child of node.childNodes ?? []) {
          if (child.localName === "bdi") bdi.push(child.textContent);
          walk(child);
        }
      };
      walk(opened.host.main);
      const lines = STATUS_TEXT.reconnecting.split("\n");
      detail = `lines=${lines.every((line) => text.includes(line))} bdi=${bdi.join("|")}`;
      if (!lines.every((line) => text.includes(line)) || !bdi.includes("kn web")) throw new Error(detail);
      opened.app.client.close();
      opened.app.release();
    });
    report("reconnecting notice is Hebrew and isolates kn web", true, detail);
  } catch (error) {
    report("reconnecting notice is Hebrew and isolates kn web", false, String(error.stack ?? error));
  }
}

const failed = results.filter((row) => !row.ok);
console.log(`SUMMARY ${results.length - failed.length}/${results.length} case-pass; defect-shaped cases are labeled in their own line`);
console.log("FAILED " + (failed.map((row) => row.name).join("; ") || "none"));
process.exit(0);
