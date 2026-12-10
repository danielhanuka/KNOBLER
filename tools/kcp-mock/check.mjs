import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { connect } from "node:net";
import { once } from "node:events";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";

const dir = fileURLToPath(new URL(".", import.meta.url));
const owner = join(dir, "owner.json");
const replay = join(dir, "../../fixtures/contracts/run-replay.json");
const read = (path) => JSON.parse(readFileSync(path, "utf8"));
const command = (method, op, rev, extra = {}) => ({
  jsonrpc: "2.0", id: op, method,
  params: { op_id: op, project_id: "demo", expected_rev: rev, schema: "0.0", ...extra },
});

function inbox() {
  const messages = [];
  const ready = new EventTarget();
  return {
    push(text) {
      messages.push(JSON.parse(text));
      ready.dispatchEvent(new Event("message"));
    },
    async next() {
      if (!messages.length) {
        await once(ready, "message", { signal: AbortSignal.timeout(2000) });
      }
      return messages.shift();
    },
  };
}

async function unix(target) {
  const box = inbox();
  const socket = connect(target);
  createInterface({ input: socket }).on("line", (line) => box.push(line));
  await once(socket, "connect", { signal: AbortSignal.timeout(2000) });
  return {
    send: (value) => socket.write(JSON.stringify(value) + "\n"),
    next: box.next,
    async close() {
      const closed = once(socket, "close");
      socket.end();
      await closed;
    },
  };
}

async function websocket(target) {
  const box = inbox();
  const socket = new WebSocket(target);
  socket.addEventListener("message", (message) => box.push(message.data));
  await once(socket, "open", { signal: AbortSignal.timeout(2000) });
  return {
    send: (value) => socket.send(JSON.stringify(value)),
    next: box.next,
    async close() {
      const closed = once(socket, "close", { signal: AbortSignal.timeout(2000) });
      socket.close();
      await closed;
    },
  };
}

async function withServer(fixture, check) {
  const runtime = mkdtempSync("/tmp/kcp-mock-");
  // An empty PATH prevents the server from invoking any daemon or provider by name.
  const server = spawn(process.env.KCP_MOCK_PYTHON ?? "python3",
    ["-B", join(dir, "server.py"), "--directory", runtime, "--scenario", fixture], {
      env: { ...process.env, PATH: "" }, stdio: ["ignore", "pipe", "inherit"],
    });
  const exited = once(server, "exit");
  try {
    const lines = createInterface({ input: server.stdout });
    const [line] = await Promise.race([
      once(lines, "line", { signal: AbortSignal.timeout(3000) }),
      exited.then(([code]) => { throw new Error(`Mock exited during startup (${code})`); }),
    ]);
    const address = JSON.parse(line);
    const token = readFileSync(address.token_file, "utf8").trim();
    await check(address, `${address.websocket}?token=${token}`);
  } finally {
    server.kill();
    await exited;
    rmSync(runtime, { recursive: true });
  }
}

async function play(client, step) {
  client.send(step.command);
  assert.deepEqual(await client.next(), step.response);
  for (const event of step.committed ?? step.replayed) {
    assert.deepEqual(await client.next(), event);
  }
}

async function subscribe(client, cursor, expected, rev) {
  await play(client, {
    command: command("events.subscribe", "resume", rev, { from_seq: cursor }),
    response: { jsonrpc: "2.0", id: "resume", result: {} },
    replayed: expected,
  });
}

async function expectError(client, request, kind, currentRev) {
  client.send(request);
  const response = await client.next();
  assert.equal(response.id, request.id);
  assert.equal(response.error.data.kind, kind);
  assert.equal(response.error.data.current_rev, currentRev);
}

await withServer(owner, async (address, wsURL) => {
  const unauthorized = await fetch(address.websocket.replace("ws:", "http:"));
  assert.equal(unauthorized.status, 401);
  const { steps } = read(owner);
  const desktop = await unix(address.unix);
  for (const step of steps.slice(0, 5)) await play(desktop, step);
  const browser = await websocket(wsURL);
  await subscribe(browser, 5, [], 5);
  try {
    await play(desktop, steps[5]);
    for (const event of steps[5].committed) assert.deepEqual(await browser.next(), event);
  } finally {
    await desktop.close();
    await browser.close();
  }
  const reconnected = await websocket(wsURL);
  const controller = await unix(address.unix);
  try {
    await subscribe(reconnected, 8, steps[5].committed.slice(-1), 9);
    await expectError(controller, command("run.stop", "stale", 8), "stale_revision", 9);
    await expectError(controller, command("run.stop", "wrong-project", 9, { project_id: "other" }),
      "not_authorized");
    await expectError(controller, command("run.stop", "wrong-version", 9, { schema: "1.0" }),
      "invalid");
    await play(controller, steps[6]);
    assert.deepEqual(await reconnected.next(), steps[6].committed[0]);
    await subscribe(reconnected, 10, [], 10);
  } finally {
    await controller.close();
    await reconnected.close();
  }
});
console.log("PASS owner scenario: Unix commands, authenticated WebSocket live events, reconnect, exact replay, stale revision and STOP");

for (const transport of ["unix", "websocket"]) {
  await withServer(replay, async (address, wsURL) => {
    const open = () => transport === "unix" ? unix(address.unix) : websocket(wsURL);
    const { steps } = read(replay);
    const first = await open();
    try {
      for (const step of steps.slice(0, 4)) await play(first, step);
    } finally {
      await first.close();
    }
    const second = await open();
    try {
      for (const step of steps.slice(4)) await play(second, step);
    } finally {
      await second.close();
    }
  });
  console.log(`PASS shared replay fixture over ${transport}: stale revision, idempotency, exclusive replay and snapshot_required`);
}
console.log("PASS mock acceptance with an empty server PATH");
