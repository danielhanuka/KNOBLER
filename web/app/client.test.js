import test from "node:test";
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { once } from "node:events";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import {
  createKcpClient, validateEndpoint, claimWorkspace, startWorkspace,
  createProjection, bootClient, TAB_REUSE_UNSUPPORTED, STATUS_TEXT,
} from "./src/index.js";
import catalog from "../../fixtures/hebrew/messages.json" with { type: "json" };

const mockDir = fileURLToPath(new URL("../../tools/kcp-mock/", import.meta.url));
const replayFixture = fileURLToPath(new URL("../../fixtures/contracts/run-replay.json", import.meta.url));
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
async function until(fn) { for (let i = 0; i < 100; i++) { if (fn()) return; await wait(20); } assert.fail("timeout"); }

async function withMock(check, scenario) {
  const runtime = mkdtempSync("/tmp/kcp-app-");
  const args = ["-B", mockDir + "server.py", "--directory", runtime];
  if (scenario) args.push("--scenario", scenario);
  const server = spawn("python3", args, { stdio: ["ignore", "pipe", "inherit"] });
  const exited = once(server, "exit");
  try {
    const [line] = await once(createInterface({ input: server.stdout }), "line");
    const addr = JSON.parse(line);
    await check(addr.websocket, readFileSync(addr.token_file, "utf8").trim());
  } finally {
    server.kill();
    const finished = await Promise.race([
      exited.then(() => true),
      wait(1000).then(() => false),
    ]);
    if (!finished) server.kill("SIGKILL");
    await exited;
    rmSync(runtime, { recursive: true });
  }
}

function event(seq, entity, kind, payload = {}, extra = {}) {
  return {
    seq, project_id: "demo", entity, rev: seq, kind,
    at: "2026-12-06T00:00:00Z", causation_op_id: "op", prev_hash: "", payload, ...extra,
  };
}

function useFake() {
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
    deliverRaw(data) {
      this.dispatchEvent(new MessageEvent("message", { data }));
    }
  }
  return {
    Socket,
    opened,
    async next() {
      await Promise.resolve();
      const socket = opened.at(-1);
      await until(() => socket.readyState === 1 && socket.sent.some((m) => m.method === "events.subscribe"));
      return socket;
    },
  };
}

function clientOpts(Socket, extra = {}) {
  return {
    endpoint: "ws://127.0.0.1:9/kcp", token: "t", projectId: "demo",
    WebSocketImpl: Socket, backoffMs: () => 60_000, ...extra,
  };
}

test("forced disconnect resumes at the exact sequence", async () => {
  await withMock(async (endpoint, token) => {
    const events = [], states = [];
    let hold = true;
    const queued = [];
    const app = createKcpClient({
      endpoint, token, projectId: "demo",
      onEvent: (e) => events.push(e.seq), onState: (s) => states.push(s),
      backoffMs: () => 0,
      schedule: (fn) => {
        const handle = { fn, cancelled: false };
        if (hold) queued.push(handle);
        else fn();
        return handle;
      },
      cancelSchedule: (handle) => { handle.cancelled = true; },
    });
    app.connect();
    try {
      await until(() => states.includes("live"));
      const steps = JSON.parse(readFileSync(mockDir + "owner.json", "utf8")).steps;
      const run = async (s) => {
        const ws = new WebSocket(`${endpoint}?token=${token}`);
        await once(ws, "open");
        ws.send(JSON.stringify(s.command));
        await wait(150);
        ws.close();
      };
      for (const s of steps.slice(0, 5)) await run(s);
      await until(() => events.length === 5);
      assert.deepEqual(events, [1, 2, 3, 4, 5]);
      app.forceDisconnect();
      await until(() => states.includes("reconnecting") && queued.length === 1);
      await run(steps[5]);
      assert.deepEqual(events, [1, 2, 3, 4, 5]);
      hold = false;
      for (const handle of queued) if (!handle.cancelled) handle.fn();
      await until(() => events.length === 9);
      assert.deepEqual(events, [1, 2, 3, 4, 5, 6, 7, 8, 9]);
      assert.equal(app.lastSeq, 9);
    } finally { app.close(); }
  });
});

test("origin and session validation", async () => {
  assert.throws(() => validateEndpoint("ws://example.com/kcp"), /non-loopback/);
  assert.throws(() => validateEndpoint("wss://127.0.0.1/kcp"), /non-loopback/);
  assert.throws(() => validateEndpoint("ws://127.0.0.1/kcp", "http://evil.example:8080"), /foreign page origin/);
  assert.throws(() => createKcpClient({ endpoint: "ws://127.0.0.1:1/kcp", token: "t", projectId: "x", pageOrigin: "http://evil.example" }), /foreign page origin/);
  validateEndpoint("ws://[::1]/kcp", "http://127.0.0.1:47833");
  validateEndpoint("ws://localhost/kcp", "http://localhost:47833");
  assert.throws(() => createKcpClient({ endpoint: "ws://127.0.0.1:1/kcp", projectId: "x" }), /token/);
  await withMock(async (endpoint) => {
    const states = [];
    const bad = createKcpClient({ endpoint, token: "wrong", projectId: "demo",
      onState: (s) => states.push(s), backoffMs: () => 10_000 });
    bad.connect();
    await until(() => states.includes("reconnecting"));
    assert.ok(!states.includes("live"));
    bad.close();
  });
});

test("a second open reuses the running client instance", async () => {
  const workspace = "t18-" + Math.random();
  let focused = 0;
  let started = 0;
  const first = await startWorkspace(async () => ({ id: ++started }), { workspace, onFocusRequest: () => focused++ });
  assert.equal(first.reused, false);
  const second = await startWorkspace(async () => ({ id: ++started }), { workspace });
  assert.equal(second.reused, true);
  assert.equal(started, 1);
  assert.equal(focused, 1);
  first.release();
  const third = await claimWorkspace({ workspace });
  assert.equal(third.reused, false);
  third.release();
});

test("concurrent opens start one client and a missing channel is reported", async () => {
  const workspace = "t18-race-" + Math.random();
  let started = 0;
  const start = async () => ({ id: ++started });
  const [a, b] = await Promise.all([
    startWorkspace(start, { workspace, timeoutMs: 40 }),
    startWorkspace(start, { workspace, timeoutMs: 40 }),
  ]);
  assert.equal(started, 1);
  assert.equal(Number(a.reused) + Number(b.reused), 1);
  (a.reused ? b : a).release();

  let fallback = 0;
  const lone = await startWorkspace(async () => ({ id: ++fallback }), { workspace: "t18-no-channel", Channel: null });
  assert.equal(lone.reused, false);
  assert.equal(fallback, 1);
  assert.equal(lone.limitation, TAB_REUSE_UNSUPPORTED);
  lone.release();
});

test("non-contiguous data-root seq is applied once", async () => {
  const fake = useFake();
  const seen = [];
  const subs = [];
  const app = createKcpClient(clientOpts(fake.Socket, { onEvent: (e) => seen.push(e.seq) }));
  app.connect();
  const socket = await fake.next();
  const first = socket.sent.filter((m) => m.method === "events.subscribe");
  assert.equal(first.length, 1);
  assert.equal(first[0].params.from_seq, 0);
  socket.deliver({ jsonrpc: "2.0", id: first[0].id, result: {} });
  socket.deliver(event(1, "run-1", "run.started"));
  socket.deliver(event(3, "run-1", "run.stopped", { state: "stopped" }));
  socket.deliver(event(1, "run-1", "run.started"));
  assert.deepEqual(seen, [1, 3]);
  assert.equal(app.lastSeq, 3);
  subs.push(...socket.sent.filter((m) => m.method === "events.subscribe"));
  assert.equal(subs.length, 1);
  app.close();
});

test("subscribe errors, snapshot cursor, malformed frames and one socket", async () => {
  const fake = useFake();
  const states = [], faults = [], snaps = [];
  const app = createKcpClient(clientOpts(fake.Socket, {
    onState: (s) => states.push(s),
    onError: (e) => faults.push(e),
    onSnapshotRequired: (seq) => snaps.push(seq),
  }));
  await assert.rejects(app.request("project.get"), /not connected/);
  app.connect();
  app.connect();
  const socket = await fake.next();
  assert.equal(fake.opened.length, 1);
  const sub = socket.sent.find((m) => m.method === "events.subscribe");
  socket.deliver({ jsonrpc: "2.0", id: sub.id, error: { code: -32003, message: "not_authorized", data: { kind: "not_authorized" } } });
  assert.equal(app.state, "error");
  assert.equal(faults[0].data.kind, "not_authorized");
  assert.equal(socket.sent.filter((m) => m.method === "events.subscribe").length, 1);

  socket.deliverRaw("not-json{");
  assert.equal(faults.length, 2);
  assert.equal(app.state, "error");

  const pending = app.request("project.get", { op_id: "same-op" });
  const command = socket.sent.find((m) => m.method === "project.get");
  assert.equal(command.params.op_id, "same-op");
  assert.equal(command.params.project_id, "demo");
  socket.deliver({ jsonrpc: "2.0", id: command.id, result: { rev: 4 } });
  assert.deepEqual(await pending, { rev: 4 });
  app.close();

  const again = [];
  const snap = createKcpClient(clientOpts(fake.Socket, {
    onState: (s) => again.push(s),
    onSnapshotRequired: (seq) => snaps.push(seq),
    onEvent: (e) => again.push(e.seq),
  }));
  snap.connect();
  const second = await fake.next();
  const id = second.sent[0].id;
  second.deliver({ jsonrpc: "2.0", id, error: { code: -32002, message: "snapshot_required", data: { kind: "snapshot_required" } } });
  assert.equal(snap.state, "snapshot_required");
  assert.deepEqual(snaps, [0]);
  snap.adoptSeq(1);
  const next = second.sent.filter((m) => m.method === "events.subscribe").at(-1);
  assert.equal(next.params.from_seq, 1);
  second.deliver({ jsonrpc: "2.0", id: next.id, result: {} });
  second.deliver(event(3, "run-1", "run.stopped"));
  assert.equal(snap.state, "live");
  assert.equal(snap.lastSeq, 3);
  snap.close();
});

test("unauthorized subscribe and snapshot_required against kcp-mock", async () => {
  await withMock(async (endpoint, token) => {
    const states = [], faults = [];
    const app = createKcpClient({
      endpoint, token, projectId: "wrong-project",
      onState: (s) => states.push(s), onError: (e) => faults.push(e), backoffMs: () => 10_000,
    });
    app.connect();
    try {
      await until(() => states.includes("error"));
      assert.equal(faults[0].data.kind, "not_authorized");
      assert.ok(!states.includes("live"));
    } finally { app.close(); }
  });

  await withMock(async (endpoint, token) => {
    const fixture = JSON.parse(readFileSync(replayFixture, "utf8"));
    const ws = new WebSocket(`${endpoint}?token=${token}`);
    try {
    await once(ws, "open");
    const roundtrip = async (command) => {
      ws.send(JSON.stringify(command));
      for (;;) {
        const [event] = await once(ws, "message");
        const payload = Buffer.isBuffer(event) ? event.toString("utf8") : (typeof event === "string" ? event : event.data);
        const text = typeof payload === "string" ? payload : await payload.text();
        const msg = JSON.parse(text);
        if (msg.jsonrpc) return msg;
      }
    };
    await roundtrip(fixture.steps[0].command);
    await roundtrip(fixture.steps[1].command);
    } finally { ws.close(); }

    const states = [], snaps = [], seen = [];
    const app = createKcpClient({
      endpoint, token, projectId: "demo",
      onState: (s) => states.push(s),
      onSnapshotRequired: (seq) => snaps.push(seq),
      onEvent: (e) => seen.push(e.seq),
      backoffMs: () => 10_000,
    });
    app.connect();
    try {
      await until(() => states.includes("snapshot_required"));
      assert.deepEqual(snaps, [0]);
      app.adoptSeq(1);
      await until(() => states.includes("live") && seen.includes(2));
      assert.equal(app.lastSeq, 2);
    } finally { app.close(); }
  }, replayFixture);
});

test("replay keeps the same task id and Surface Kit shows Hebrew errors", async () => {
  const first = createProjection();
  assert.equal(first.apply(event(1, "plan-1", "plan.proposed", { text: "תוכנית" })), true);
  assert.equal(first.taskId, "plan-1");
  assert.equal(first.apply(event(1, "plan-1", "plan.proposed", { text: "תוכנית" })), false);
  assert.equal(first.apply(event(4, "run-1", "run.started", { state: "running" })), true);
  assert.equal(first.apply(event(6, "run-1", "step.reviewed", { diff: "+expect demo" })), true);
  assert.equal(first.taskId, "run-1");
  assert.equal(first.size, 2);
  const replay = createProjection();
  for (const item of [event(1, "plan-1", "plan.proposed", { text: "תוכנית" }), event(4, "run-1", "run.started"), event(6, "run-1", "step.reviewed", { diff: "+expect demo" })]) replay.apply(item);
  assert.equal(replay.taskId, first.taskId);
  assert.equal(replay.entity("run-1").id, "run-1");

  const { createHost } = await import("../surface/test/dom.mjs");
  const { main } = createHost();
  const storage = new Map();
  const memory = {
    getItem: (key) => storage.get(key) ?? null,
    setItem: (key, value) => storage.set(key, String(value)),
  };
  const fake = useFake();
  const workspace = "t18-host-" + Math.random();
  const openedApp = await bootClient({
    root: main, endpoint: "ws://127.0.0.1:9/kcp", token: "t", projectId: "demo",
    workspace, timeoutMs: 20, storage: memory, WebSocketImpl: fake.Socket, backoffMs: () => 60_000,
  });
  assert.equal(openedApp.reused, false);
  const socket = await fake.next();
  socket.deliver({ jsonrpc: "2.0", id: socket.sent[0].id, result: {} });
  socket.deliver(event(1, "run-1", "run.started", { state: "running" }));
  socket.deliver(event(3, "conversation-1", "conversation.answered", { text: "הפרויקט כולל קובץ בדיקה אחד." }));
  socket.deliver(event(5, "step-1", "step.reviewed", { diff: "+expect demo" }));
  assert.equal(openedApp.projection.taskId, "run-1");
  assert.match(main.textContent, /משימה/);
  assert.match(main.textContent, /run-1/);
  assert.match(main.textContent, /הפרויקט כולל קובץ בדיקה אחד/);
  assert.match(main.textContent, /\+expect demo/);

  const saved = JSON.parse(memory.getItem("knobler-client:demo"));
  assert.equal(saved.taskId, "run-1");
  assert.equal(saved.seq, 5);
  openedApp.client.forceDisconnect();

  const restored = createHost();
  const again = await bootClient({
    root: restored.main, endpoint: "ws://127.0.0.1:9/kcp", token: "t", projectId: "demo",
    workspace: workspace + "-b", timeoutMs: 20, storage: memory, WebSocketImpl: fake.Socket, backoffMs: () => 60_000,
  });
  assert.equal(again.projection.taskId, "run-1");
  assert.ok(restored.main.textContent.includes("run-1"));
  const resume = await fake.next();
  assert.equal(resume.sent[0].params.from_seq, 5);
  resume.deliver({ jsonrpc: "2.0", id: resume.sent[0].id, error: { code: -32003, message: "not_authorized", data: { kind: "not_authorized" } } });
  const shown = restored.main.textContent;
  assert.ok(shown.includes(catalog.errors.not_authorized.happened));
  assert.ok(shown.includes(catalog.errors.not_authorized.preserved));
  assert.ok(shown.includes(catalog.errors.not_authorized.next));
  openedApp.client.close();
  again.client.close();
  openedApp.release?.();
  again.release?.();
  openedApp.surface.dispose();
  again.surface.dispose();
});

test("every catalog error is rendered in Hebrew through Surface Kit", async () => {
  const { createHost } = await import("../surface/test/dom.mjs");
  const { mount } = await import("../surface/src/index.js");
  const { main } = createHost();
  const surface = mount(main, { catalog });
  for (const [kind, entry] of Object.entries(catalog.errors)) {
    main.replaceChildren();
    surface.receive({ error: { message: kind, data: { kind } } });
    const text = main.textContent;
    assert.ok(text.includes(entry.happened), kind);
    assert.ok(text.includes(entry.preserved), kind);
    assert.ok(text.includes(entry.next), kind);
  }
  surface.dispose();
});

test("a second boot reuses the running client socket", async () => {
  const fake = useFake();
  const workspace = "t18-boot-" + Math.random();
  const mount = () => ({ render() {}, receive() {}, dispose() {} });
  const opts = {
    root: {}, endpoint: "ws://127.0.0.1:9/kcp", token: "t", projectId: "demo",
    workspace, timeoutMs: 30, storage: null, WebSocketImpl: fake.Socket, mount, backoffMs: () => 60_000,
  };
  const first = await bootClient(opts);
  const second = await bootClient(opts);
  assert.equal(first.reused, false);
  assert.equal(second.reused, true);
  assert.equal(second.client, null);
  assert.equal(fake.opened.length, 1);
  first.release();
  first.client.close();
});

// Regression tests for the attempt 2 review (REVIEW.md defects 1-6).

async function bootFake(fake, extra = {}) {
  const { createHost } = await import("../surface/test/dom.mjs");
  const { main } = createHost();
  const app = await bootClient({
    root: main, endpoint: "ws://127.0.0.1:9/kcp", token: "t", projectId: "demo",
    workspace: "t18-" + Math.random(), timeoutMs: 20, storage: null,
    WebSocketImpl: fake.Socket, backoffMs: () => 60_000, ...extra,
  });
  return { app, main };
}

function memoryStorage(entries = []) {
  const map = new Map(entries);
  return {
    map,
    getItem: (key) => map.get(key) ?? null,
    setItem: (key, value) => map.set(key, String(value)),
  };
}

const tokenOf = (socket) => new URL(socket.url).searchParams.get("token");
const accept = (socket) => socket.deliver({ jsonrpc: "2.0", id: socket.sent.at(-1).id, result: {} });
const refuse = (socket, kind) => socket.deliver({
  jsonrpc: "2.0", id: socket.sent.at(-1).id, error: { code: -32003, message: kind, data: { kind } },
});

test("a second open hands a new session to a disconnected owner", async () => {
  const fake = useFake();
  const workspace = "t18-handoff-" + Math.random();
  const sessions = [];
  const one = await bootFake(fake, { workspace, token: "old", onSession: (s) => sessions.push(s) });
  (await fake.next()).close(); // expired or stopped: the owner is reconnecting
  const two = await bootFake(fake, { workspace, token: "new" });
  assert.equal(two.app.reused, true);
  assert.equal(two.app.client, null);
  await until(() => fake.opened.some((s) => tokenOf(s) === "new"));
  const socket = await fake.next();
  assert.equal(tokenOf(socket), "new");
  assert.equal(sessions.length, 0); // not committed before the daemon accepts
  accept(socket); // probe accepted
  const switched = await fake.next();
  assert.equal(tokenOf(switched), "new");
  accept(switched);
  assert.equal(one.app.client.state, "live");
  assert.equal(sessions.at(-1).token, "new");
  one.app.client.close();
  one.app.release();
});

test("a reconnecting owner keeps its token when a handed-over one is refused", async () => {
  const fake = useFake();
  const workspace = "t18-keep-" + Math.random();
  const sessions = [];
  const one = await bootFake(fake, { workspace, token: "good", onSession: (s) => sessions.push(s) });
  const first = await fake.next();
  accept(first);
  const original = one.app.client;
  first.close(); // reconnecting
  await bootFake(fake, { workspace, token: "bogus" });
  await until(() => fake.opened.some((s) => tokenOf(s) === "bogus"));
  const bad = fake.opened.find((s) => tokenOf(s) === "bogus");
  bad.close(); // refused upgrade
  assert.equal(one.app.client, original);
  assert.equal(sessions.length, 0);
  assert.ok(!fake.opened.some((s) => s !== bad && s !== first && tokenOf(s) === "bogus"));
  original.close();
  one.app.release();
});

test("a live owner switches only to a session the daemon accepts", async () => {
  const fake = useFake();
  const workspace = "t18-probe-" + Math.random();
  const one = await bootFake(fake, { workspace, token: "good" });
  const live = await fake.next();
  accept(live);
  live.deliver(event(2, "run-1", "run.started"));
  const original = one.app.client;

  await bootFake(fake, { workspace, token: "stale" });
  await until(() => fake.opened.length === 2);
  (await fake.next()).close(); // the daemon refuses the upgrade
  assert.equal(one.app.client, original);
  assert.equal(original.state, "live");
  assert.equal(live.readyState, 1);

  await bootFake(fake, { workspace, token: "fresh", projectId: "other" });
  await until(() => fake.opened.length === 3);
  accept(await fake.next()); // probe accepted
  const switched = await fake.next();
  assert.equal(tokenOf(switched), "fresh");
  assert.equal(switched.sent[0].params.project_id, "other");
  assert.equal(switched.sent[0].params.from_seq, 0);
  assert.equal(live.readyState, 3);
  assert.equal(one.app.projection.size, 0);
  assert.ok(!one.main.textContent.includes("run-1"));
  one.app.client.close();
  one.app.release();
});

test("a stale cursor is discarded and replayed from the start", async () => {
  const fake = useFake();
  const storage = memoryStorage([["knobler-client:demo", JSON.stringify({
    seq: 50, taskId: "run-old", entities: [{ id: "run-old", seq: 50, payload: {} }],
  })]]);
  const { app, main } = await bootFake(fake, { storage });
  const socket = await fake.next();
  assert.equal(socket.sent[0].params.from_seq, 50);
  refuse(socket, "snapshot_required");
  assert.equal(socket.sent.length, 2);
  assert.equal(socket.sent[1].params.from_seq, 0);
  assert.equal(JSON.parse(storage.map.get("knobler-client:demo")).seq, 0);
  assert.ok(!main.textContent.includes("run-old"));
  accept(socket);
  socket.deliver(event(1, "run-new", "run.started"));
  assert.ok(main.textContent.includes("run-new"));
  assert.equal(JSON.parse(storage.map.get("knobler-client:demo")).seq, 1);

  // Refused again from zero: shown to the user, no resubscribe loop.
  refuse((app.client.adoptSeq(0), socket), "snapshot_required");
  assert.equal(socket.sent.length, 3);
  assert.ok(main.textContent.includes(catalog.errors.snapshot_required.happened));
  app.client.close();
  app.release();
});

test("boot failures reject and the page shows a Hebrew notice", async () => {
  const base = { root: {}, endpoint: "ws://127.0.0.1:9/kcp", token: "", projectId: "demo" };
  await assert.rejects(bootClient(base), /token/);
  await assert.rejects(bootClient({ ...base, token: "t", endpoint: "ws://example.com/kcp" }), /non-loopback/);

  const notice = { hidden: true, textContent: "" };
  globalThis.location = { search: "", origin: "http://127.0.0.1:47833" };
  globalThis.document = { querySelector: (q) => (q === "#workspace" ? {} : q === "#notice" ? notice : null) };
  try {
    await import("./src/boot.js");
    await until(() => !notice.hidden);
    assert.match(notice.textContent, /kn web/);
  } finally {
    delete globalThis.location;
    delete globalThis.document;
  }
});

test("connection state is shown in Hebrew and clears when live", async () => {
  const fake = useFake();
  const { app, main } = await bootFake(fake, { backoffMs: () => 0 });
  const shows = (text) => text.split("\n").every((line) => main.textContent.includes(line.split("kn web")[0]));
  assert.ok(shows(STATUS_TEXT.connecting));
  const first = await fake.next();
  accept(first);
  assert.ok(!shows(STATUS_TEXT.connecting));
  first.deliver(event(1, "run-1", "run.started"));
  first.close();
  assert.ok(shows(STATUS_TEXT.reconnecting));
  assert.ok(main.textContent.includes("run-1"));
  await until(() => fake.opened.length === 2);
  accept(await fake.next());
  assert.ok(!shows(STATUS_TEXT.reconnecting));
  assert.ok(main.textContent.includes("run-1"));
  app.client.close();
  app.release();
});

test("a failing event handler never skips the event", async () => {
  const fake = useFake();
  const applied = [], states = [];
  let broken = true;
  const app = createKcpClient(clientOpts(fake.Socket, {
    backoffMs: () => 0,
    onState: (s) => states.push(s),
    onEvent: (e) => { if (e.seq === 2 && broken) throw new Error("render failed"); applied.push(e.seq); },
  }));
  app.connect();
  const first = await fake.next();
  first.deliver(event(1, "run-1", "run.started"));
  first.deliver(event(2, "run-1", "run.started"));
  first.deliver(event(3, "run-1", "run.started"));
  assert.deepEqual(applied, [1]);
  assert.equal(app.lastSeq, 1);
  await until(() => fake.opened.length === 2);
  const second = await fake.next();
  assert.equal(second.sent[0].params.from_seq, 1);
  broken = false;
  second.deliver(event(2, "run-1", "run.started"));
  assert.deepEqual(applied, [1, 2]);

  // A permanent failure stops after three attempts, still at the last applied seq.
  broken = true;
  app.adoptSeq(1);
  for (let i = 0; i < 3; i++) {
    await until(() => fake.opened.at(-1).readyState === 1);
    const socket = await fake.next();
    socket.deliver(event(2, "run-1", "run.started"));
  }
  await wait(30);
  assert.equal(app.state, "stalled");
  assert.equal(app.lastSeq, 1);
  const count = fake.opened.length;
  app.connect();
  assert.equal(fake.opened.length, count);
  app.close();
});

test("a storage failure is not reported as an invalid request", async () => {
  const fake = useFake();
  const storage = { getItem: () => null, setItem: () => { throw new Error("QuotaExceededError"); } };
  const { app, main } = await bootFake(fake, { storage });
  const socket = await fake.next();
  accept(socket);
  socket.deliver(event(1, "run-1", "run.started"));
  assert.equal(app.client.lastSeq, 1);
  assert.ok(main.textContent.includes("run-1"));
  assert.ok(main.textContent.includes(STATUS_TEXT.storage.split("\n")[0]));
  assert.ok(!main.textContent.includes(catalog.errors.invalid.happened));
  app.client.close();
  app.release();
});

test("the page boot path asks the running tab to take focus", async () => {
  const fake = useFake();
  const workspace = "t18-focus-" + Math.random();
  const original = globalThis.focus;
  let focused = 0;
  globalThis.focus = () => { focused++; };
  try {
    const one = await bootFake(fake, { workspace });
    await bootFake(fake, { workspace });
    await until(() => focused === 1);
    one.app.client.close();
    one.app.release();
  } finally {
    globalThis.focus = original;
  }
});
