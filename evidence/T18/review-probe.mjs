const R = new URL("../..", import.meta.url).pathname.replace(/\/$/, "");
const { bootClient, createKcpClient, claimWorkspace } = await import(R + "/web/app/src/index.js");
const { createHost } = await import(R + "/web/surface/test/dom.mjs");
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const opened = [];
class S extends EventTarget {
  constructor(url) { super(); this.url = url; this.readyState = 0; this.sent = []; opened.push(this);
    queueMicrotask(() => { if (this.readyState) return; this.readyState = 1; this.dispatchEvent(new Event("open")); }); }
  send(d) { this.sent.push(JSON.parse(d)); }
  close() { if (this.readyState === 3) return; this.readyState = 3; this.dispatchEvent(new Event("close")); }
  deliver(m) { this.dispatchEvent(new MessageEvent("message", { data: JSON.stringify(m) })); }
}
const ev = (seq) => ({ seq, project_id: "demo", entity: "run-1", rev: seq, kind: "run.started", payload: {} });
const base = { endpoint: "ws://127.0.0.1:9/kcp", token: "t", projectId: "demo", WebSocketImpl: S, timeoutMs: 20 };

// P1: boot errors (missing token / foreign endpoint) vs boot.js .then().catch()
for (const [label, o] of [["empty token", { token: "" }], ["remote endpoint", { endpoint: "ws://example.com/kcp" }]]) {
  let how;
  try { const p = bootClient({ ...base, ...o, root: createHost().main, storage: null, workspace: "p1" });
    p.catch(() => {}); how = "returned a promise"; } catch (e) { how = "SYNCHRONOUS throw: " + e.message; }
  console.log("P1", label, "->", how);
}

// P2: snapshot_required through the host, then a reload
const mem = new Map([["knobler-client:demo", JSON.stringify({ seq: 50, taskId: "run-1", entities: [] })]]);
const storage = { getItem: (k) => mem.get(k) ?? null, setItem: (k, v) => mem.set(k, v) };
for (let load = 1; load <= 3; load++) {
  const { main } = createHost();
  const app = await bootClient({ ...base, root: main, storage, workspace: "p2", backoffMs: () => 60000 });
  await wait(5);
  const s = opened.at(-1);
  s.deliver({ jsonrpc: "2.0", id: s.sent[0].id, error: { code: -32002, message: "snapshot_required", data: { kind: "snapshot_required" } } });
  await wait(20);
  console.log("P2 load", load, "from_seq", s.sent[0].params.from_seq, "state", app.client.state, "subscribes", s.sent.length, "stored seq", JSON.parse(mem.get("knobler-client:demo")).seq);
  app.client.close(); app.release(); app.surface.dispose();
}

// P3: expired session, then the owner opens a fresh URL
{
  opened.length = 0;
  const { main } = createHost();
  const one = await bootClient({ ...base, token: "old", root: main, storage: null, workspace: "p3", backoffMs: () => 5 });
  await wait(5);
  const refused = class extends S {};
  opened[0].close(); await wait(30);
  const n = opened.length;
  const two = await bootClient({ ...base, token: "new", root: createHost().main, storage: null, workspace: "p3" });
  await wait(30);
  console.log("P3 second.reused", two.reused, "second.client", two.client, "tokens used:", [...new Set(opened.map((s) => new URL(s.url).searchParams.get("token")))]);
  console.log("P3 first tab text while disconnected:", JSON.stringify(main.textContent), "state", one.client.state);
  one.client.close(); one.release();
}

// P4: consumer throws while applying an event, then reconnect
{
  opened.length = 0;
  const applied = [];
  const c = createKcpClient({ ...base, backoffMs: () => 0, onEvent: (e) => { if (e.seq === 2) throw new Error("render failed"); applied.push(e.seq); } });
  c.connect(); await wait(5);
  opened[0].deliver(ev(1)); opened[0].deliver(ev(2)); opened[0].close(); await wait(20);
  console.log("P4 applied", applied, "resubscribe from_seq", opened[1].sent[0].params.from_seq);
  c.close();
}

// P5: storage quota failure
{
  opened.length = 0;
  const { main } = createHost();
  const app = await bootClient({ ...base, root: main, workspace: "p5", storage: { getItem: () => null, setItem: () => { throw new Error("QuotaExceededError"); } } });
  await wait(5);
  opened[0].deliver(ev(1));
  console.log("P5 shown:", JSON.stringify(main.textContent));
  app.client.close(); app.release();
}

// P6: tab election stress, random start offsets
let bad = 0;
for (let r = 0; r < 60; r++) {
  const claims = await Promise.all(Array.from({ length: 5 }, async () => { await wait(Math.random() * 60); return claimWorkspace({ workspace: "p6-" + r, timeoutMs: 40 }); }));
  const owners = claims.filter((c) => !c.reused).length;
  if (owners !== 1) bad++;
  claims.forEach((c) => c.release());
}
console.log("P6 rounds without exactly one owner:", bad, "/ 60");
process.exit(0);
