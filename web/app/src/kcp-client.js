// Authenticated loopback KCP client. `seq` is monotonic per data root: events for
// other projects occupy numbers this subscription never sees, so the next event
// for this project may skip ahead. `from_seq` is the last applied sequence.
const LOOPBACK = new Set(["127.0.0.1", "[::1]", "localhost"]);
const ENVELOPE = new Set(["op_id", "project_id", "expected_rev", "schema", "from_seq"]);

// The daemon's workspace interceptor reads service fields from `params.payload`
// and drops anything else. Surface Kit puts path and content_base64 beside the
// envelope, so fold those into payload before the frame leaves the browser.
export function workspaceParams(params) {
  const payload = {
    ...(params.payload && typeof params.payload === "object" && !Array.isArray(params.payload)
      ? params.payload : {}),
  };
  const next = {};
  for (const [key, value] of Object.entries(params)) {
    if (ENVELOPE.has(key)) next[key] = value;
    else if (key !== "payload") payload[key] = value;
  }
  if (Object.keys(payload).length) next.payload = payload;
  return next;
}

function loopbackPage(pageOrigin) {
  if (!pageOrigin) return;
  let origin;
  try {
    origin = new URL(pageOrigin);
  } catch {
    throw new Error(`Refusing foreign page origin: ${pageOrigin}`);
  }
  const http = origin.protocol === "http:" || origin.protocol === "https:";
  if (!http || !LOOPBACK.has(origin.hostname)) {
    throw new Error(`Refusing foreign page origin: ${pageOrigin}`);
  }
}

/** Reject a non-loopback endpoint, and a browser page that is not loopback (WEB-01). */
export function validateEndpoint(endpoint, pageOrigin = globalThis.location?.origin) {
  const url = new URL(endpoint);
  if (url.protocol !== "ws:" || !LOOPBACK.has(url.hostname)) {
    throw new Error(`Refusing non-loopback endpoint: ${url.protocol}//${url.hostname}`);
  }
  if (url.username || url.password) throw new Error("Credentials in the endpoint URL are refused");
  loopbackPage(pageOrigin);
  return url;
}

function frameText(data) {
  if (typeof data === "string") return data;
  if (data instanceof ArrayBuffer) return new TextDecoder().decode(data);
  if (ArrayBuffer.isView(data)) return new TextDecoder().decode(data);
  return null;
}

export function createKcpClient({
  endpoint, token, projectId, schema = "0.0", pageOrigin,
  WebSocketImpl = globalThis.WebSocket,
  initialSeq = 0, onEvent = () => {}, onState = () => {}, onError = () => {},
  onSnapshotRequired = () => {},
  backoffMs = (attempt) => Math.min(250 * 2 ** attempt, 5000),
  schedule = (fn, ms) => setTimeout(fn, ms),
  cancelSchedule = (handle) => clearTimeout(handle),
  persistSeq = () => {},
  onEventError,
  maxEventFailures = 3,
}) {
  const base = validateEndpoint(endpoint, pageOrigin);
  if (!token) throw new Error("A session token is required");
  if (!Number.isSafeInteger(initialSeq) || initialSeq < 0) throw new Error("invalid sequence");
  let socket = null, closed = false, attempt = 0, timer = null, seq = initialSeq, counter = 0;
  let subscribeId = null, state = "idle";
  // A frame handler that throws must not skip its event: drop the transport and
  // replay from the last applied seq, then stop after repeated failures.
  let failedSeq = null, failures = 0, poisoned = null, stalled = false;
  const pending = new Map();
  const target = () => { const u = new URL(base); u.searchParams.set("token", token); return u.href; };
  const op = (prefix) => `${prefix}-${Date.now().toString(36)}-${++counter}`;
  const setState = (next) => { state = next; onState(next); };
  const fail = (error) => {
    const wrapped = error instanceof Error ? error : new Error(String(error));
    onError(wrapped);
    return wrapped;
  };

  function subscribe(ws) {
    if (subscribeId || ws.readyState !== 1) return;
    const id = op("sub");
    subscribeId = id;
    pending.set(id, { subscribe: true });
    ws.send(JSON.stringify({ jsonrpc: "2.0", id, method: "events.subscribe",
      params: { op_id: id, project_id: projectId, expected_rev: 0, schema, from_seq: seq } }));
  }

  function onMessage(ws, data) {
    const text = frameText(data);
    if (text === null) return;
    let msg;
    try {
      msg = JSON.parse(text);
    } catch (error) {
      fail(error);
      return;
    }
    if (!msg || typeof msg !== "object") return;
    // Event frames have no JSON-RPC envelope. A gap is another project's seq, not a miss.
    if (msg.jsonrpc === undefined && msg.method === undefined && msg.seq !== undefined) {
      if (msg.project_id !== projectId) return;
      if (!Number.isSafeInteger(msg.seq) || msg.seq <= seq) return;
      try {
        onEvent(msg);
      } catch (error) {
        failures = msg.seq === failedSeq ? failures + 1 : 1;
        failedSeq = msg.seq;
        stalled = failures >= maxEventFailures;
        poisoned = ws;
        if (onEventError) onEventError(error, msg.seq);
        else fail(error);
        ws.close();
        return;
      }
      failedSeq = null;
      failures = 0;
      seq = msg.seq;
      persistSeq(seq);
      return;
    }
    const entry = pending.get(msg.id);
    if (!entry) return;
    pending.delete(msg.id);
    if (entry.subscribe) {
      if (msg.id === subscribeId) subscribeId = null;
      const kind = msg.error?.data?.kind ?? msg.error?.message;
      if (kind === "snapshot_required") {
        setState("snapshot_required");
        onSnapshotRequired(seq);
      } else if (msg.error) {
        setState("error");
        fail(Object.assign(new Error(msg.error.message ?? kind ?? "error"), { data: msg.error.data }));
      } else {
        attempt = 0;
        setState("live");
      }
      return;
    }
    if (msg.error) {
      entry.reject(Object.assign(new Error(msg.error.message ?? "error"), { data: msg.error.data }));
    } else entry.resolve(msg.result);
  }

  function open() {
    if (closed || stalled) return;
    if (socket && (socket.readyState === 0 || socket.readyState === 1)) return;
    if (timer) { cancelSchedule(timer); timer = null; }
    setState(attempt ? "reconnecting" : "connecting");
    let ws;
    try {
      ws = new WebSocketImpl(target());
    } catch (error) {
      fail(error);
      timer = schedule(() => { timer = null; open(); }, backoffMs(attempt++));
      setState("reconnecting");
      return;
    }
    socket = ws;
    ws.addEventListener("open", () => { if (socket === ws) subscribe(ws); });
    ws.addEventListener("message", (event) => {
      if (closed || socket !== ws || poisoned === ws) return;
      try { onMessage(ws, event.data); } catch (error) { fail(error); }
    });
    ws.addEventListener("close", () => {
      if (socket !== ws) return;
      socket = null;
      subscribeId = null;
      for (const [id, entry] of pending) {
        pending.delete(id);
        entry.reject?.(new Error("disconnected"));
      }
      if (closed) return setState("closed");
      if (stalled) return setState("stalled");
      timer = schedule(() => { timer = null; open(); }, backoffMs(attempt++));
      setState("reconnecting");
    });
    ws.addEventListener("error", () => {});
  }

  return {
    connect: open,
    get lastSeq() { return seq; },
    get state() { return state; },
    /** Move the cursor after a snapshot reload, then subscribe again on the open socket. */
    adoptSeq(next) {
      if (!Number.isSafeInteger(next) || next < 0) throw new Error("invalid sequence");
      seq = next;
      persistSeq(seq);
      subscribeId = null;
      if (socket && socket.readyState === 1) subscribe(socket);
    },
    /** Send a command. A caller-supplied `op_id` stays stable across retries. */
    request(method, params = {}, expectedRev = 0) {
      if (!socket || socket.readyState !== 1) return Promise.reject(new Error("not connected"));
      const id = op("op");
      const opId = params.op_id ?? id;
      let shaped = {
        ...params, op_id: opId,
        // Only a project.* command may name another project (the picker); every
        // other command stays bound to this client's project.
        project_id: String(method).startsWith("project.") && typeof params.project_id === "string" && params.project_id
          ? params.project_id : projectId,
        expected_rev: params.expected_rev ?? expectedRev, schema,
      };
      if (String(method).startsWith("workspace.")) shaped = workspaceParams(shaped);
      return new Promise((resolve, reject) => {
        pending.set(id, { resolve, reject });
        socket.send(JSON.stringify({ jsonrpc: "2.0", id, method, params: shaped }));
      });
    },
    /** Drop the transport. The client reconnects unless `close` was called. */
    forceDisconnect() { socket?.close(); },
    close() {
      closed = true;
      if (timer) { cancelSchedule(timer); timer = null; }
      if (socket) socket.close();
      else setState("closed");
    },
  };
}
