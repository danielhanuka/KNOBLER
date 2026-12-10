// Loopback host for the browser. The page cannot open the daemon's Unix socket,
// and the web gateway does not route workspace.* (T52). This process checks the
// session token, serves the client, and copies each socket frame to that socket
// as one JSON line. Workspace commands and the event log share the connection.

import { createHash, timingSafeEqual } from "node:crypto";
import { readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { createConnection } from "node:net";
import { extname, join, sep } from "node:path";
import { fileURLToPath } from "node:url";

const GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

const TYPES = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".json": "application/json; charset=utf-8",
};

export function repoRoot() {
  return fileURLToPath(new URL("../../../", import.meta.url));
}

function sameToken(given, expected) {
  if (typeof given !== "string" || typeof expected !== "string" || !given || given.length !== expected.length) {
    return false;
  }
  return timingSafeEqual(Buffer.from(given), Buffer.from(expected));
}

function localFile(root, urlPath) {
  let decoded;
  try {
    decoded = decodeURIComponent(urlPath.split("?")[0]);
  } catch {
    return null;
  }
  if (decoded.includes("\0") || decoded.includes("\\")) return null;
  const relative = decoded.replace(/^\/+/u, "");
  if (!relative || relative.split("/").some((part) => part === "" || part === "." || part === "..")) return null;
  const allowed = relative.startsWith("web/app/")
    || relative.startsWith("web/surface/src/")
    || relative === "web/surface/academy/academy.js"
    || relative === "web/surface/vendor/codemirror.js"
    || relative === "fixtures/hebrew/messages.json";
  if (!allowed) return null;
  const full = join(root, relative);
  if (!full.startsWith(root.endsWith(sep) ? root : root + sep)) return null;
  return full;
}

function acceptKey(key) {
  return createHash("sha1").update(key + GUID).digest("base64");
}

function encodeFrame(opcode, payload) {
  const body = Buffer.isBuffer(payload) ? payload : Buffer.from(payload);
  let header;
  if (body.length < 126) header = Buffer.from([0x80 | opcode, body.length]);
  else if (body.length < 65536) {
    header = Buffer.alloc(4);
    header[0] = 0x80 | opcode;
    header[1] = 126;
    header.writeUInt16BE(body.length, 2);
  } else {
    header = Buffer.alloc(10);
    header[0] = 0x80 | opcode;
    header[1] = 127;
    header.writeBigUInt64BE(BigInt(body.length), 2);
  }
  return Buffer.concat([header, body]);
}

function consumeFrames(buffer, state, onText, onPing, onClose) {
  while (buffer.length >= 2) {
    const opcode = buffer[0] & 0x0f;
    const fin = (buffer[0] & 0x80) !== 0;
    const masked = (buffer[1] & 0x80) !== 0;
    let length = buffer[1] & 0x7f;
    let offset = 2;
    if (length === 126) {
      if (buffer.length < 4) return buffer;
      length = buffer.readUInt16BE(2);
      offset = 4;
    } else if (length === 127) {
      if (buffer.length < 10) return buffer;
      const wide = buffer.readBigUInt64BE(2);
      if (wide > 1024n * 1024n) {
        onClose();
        return Buffer.alloc(0);
      }
      length = Number(wide);
      offset = 10;
    }
    if (length > 1024 * 1024) {
      onClose();
      return Buffer.alloc(0);
    }
    const maskLength = masked ? 4 : 0;
    if (buffer.length < offset + maskLength + length) return buffer;
    let payload = buffer.subarray(offset + maskLength, offset + maskLength + length);
    if (masked) {
      const mask = buffer.subarray(offset, offset + 4);
      const copy = Buffer.alloc(payload.length);
      for (let index = 0; index < payload.length; index++) copy[index] = payload[index] ^ mask[index & 3];
      payload = copy;
    }
    buffer = buffer.subarray(offset + maskLength + length);
    if (opcode === 0x9) onPing(payload);
    else if (opcode === 0x8) onClose();
    else if (opcode === 0x1 || opcode === 0x0) {
      if (opcode === 0x1) state.fragments = [payload];
      else (state.fragments ??= []).push(payload);
      if (fin && state.fragments) {
        onText(Buffer.concat(state.fragments).toString("utf8"));
        state.fragments = null;
      }
    }
  }
  return buffer;
}

function bridge(browser, socketPath, head) {
  const unix = createConnection(socketPath);
  let browserBuffer = Buffer.from(head ?? []);
  let unixBuffer = Buffer.alloc(0);
  const frameState = { fragments: null };
  const queue = [];
  let ready = false;
  let stopped = false;
  const stop = () => {
    if (stopped) return;
    stopped = true;
    browser.destroy();
    unix.destroy();
  };
  const writeLine = (text) => {
    const line = Buffer.from(text.endsWith("\n") ? text : `${text}\n`);
    if (ready) unix.write(line);
    else queue.push(line);
  };
  unix.on("connect", () => {
    ready = true;
    for (const line of queue) unix.write(line);
    queue.length = 0;
  });
  unix.on("data", (chunk) => {
    unixBuffer = Buffer.concat([unixBuffer, chunk]);
    let newline;
    while ((newline = unixBuffer.indexOf(0x0a)) !== -1) {
      const line = unixBuffer.subarray(0, newline).toString("utf8");
      unixBuffer = unixBuffer.subarray(newline + 1);
      if (line && !stopped) browser.write(encodeFrame(0x1, line));
    }
  });
  const take = (chunk) => {
    browserBuffer = consumeFrames(
      Buffer.concat([browserBuffer, chunk]),
      frameState,
      writeLine,
      (payload) => { if (!stopped) browser.write(encodeFrame(0xa, payload)); },
      stop,
    );
  };
  if (head?.length) take(Buffer.alloc(0));
  browser.on("data", take);
  browser.on("close", stop);
  browser.on("error", stop);
  unix.on("close", stop);
  unix.on("error", stop);
}

export function startLink({ socketPath, token, root = repoRoot(), host = "127.0.0.1" } = {}) {
  if (!socketPath || !token) throw new Error("socket and token are required");
  const server = createServer(async (request, response) => {
    if (request.method !== "GET" || !request.url) {
      response.writeHead(405).end();
      return;
    }
    const path = localFile(root, request.url);
    if (!path) {
      response.writeHead(404, { "content-type": "text/plain; charset=utf-8" }).end("הנתיב אינו קיים.\n");
      return;
    }
    try {
      const body = await readFile(path);
      response.writeHead(200, {
        "content-type": TYPES[extname(path)] ?? "application/octet-stream",
        "content-length": body.length,
        "cache-control": "no-store",
        "x-content-type-options": "nosniff",
      });
      response.end(body);
    } catch {
      response.writeHead(404).end();
    }
  });
  server.on("upgrade", (request, socket, head) => {
    let url;
    try {
      url = new URL(request.url ?? "/", "http://127.0.0.1");
    } catch {
      socket.destroy();
      return;
    }
    const key = request.headers["sec-websocket-key"];
    if (url.pathname !== "/kcp" || request.headers["sec-websocket-version"] !== "13" || !key
        || !sameToken(url.searchParams.get("token") ?? "", token)) {
      socket.write("HTTP/1.1 401 Unauthorized\r\nConnection: close\r\nContent-Length: 0\r\n\r\n");
      socket.destroy();
      return;
    }
    socket.write(
      "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n" +
      `Sec-WebSocket-Accept: ${acceptKey(key)}\r\n\r\n`,
    );
    bridge(socket, socketPath, head);
  });
  return new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(0, host, () => {
      const { port } = server.address();
      resolve({
        port,
        origin: `http://${host}:${port}`,
        close() {
          return new Promise((done) => server.close(() => done()));
        },
      });
    });
  });
}

export function unixCall(socketPath, method, params, timeoutMs = 10000) {
  const id = `unix-${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
  return new Promise((resolve, reject) => {
    const socket = createConnection(socketPath);
    let buffer = Buffer.alloc(0);
    let settled = false;
    const finish = (error, result) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      socket.destroy();
      if (error) reject(error);
      else resolve(result);
    };
    const timer = setTimeout(() => finish(new Error(`timeout ${method}`)), timeoutMs);
    socket.on("error", (error) => finish(error));
    socket.on("connect", () => {
      socket.write(`${JSON.stringify({ jsonrpc: "2.0", id, method, params })}\n`);
    });
    socket.on("data", (chunk) => {
      buffer = Buffer.concat([buffer, chunk]);
      let newline;
      while ((newline = buffer.indexOf(0x0a)) !== -1) {
        const line = buffer.subarray(0, newline).toString("utf8");
        buffer = buffer.subarray(newline + 1);
        if (!line) continue;
        let message;
        try {
          message = JSON.parse(line);
        } catch (error) {
          finish(error);
          return;
        }
        if (message.id !== id) continue;
        if (message.error) {
          finish(Object.assign(new Error(message.error.message ?? "error"), { data: message.error.data }));
        } else finish(null, message.result ?? {});
        return;
      }
    });
  });
}
