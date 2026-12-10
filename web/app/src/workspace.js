// File bytes over the daemon. `workspace.file.read` and `workspace.file.write`
// are what Surface Kit and this client send. T52's daemon does not implement
// them yet and answers "unknown workspace method". The fallback asks the same
// daemon to run `/usr/bin/base64` or a confined writer inside a project PTY, so
// the bytes still come from a process the daemon spawned with the project cwd.

import { fromBase64 } from "../../surface/src/editor.js";

const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

export function assertProjectPath(path) {
  if (typeof path !== "string" || path === "" || path.length > 4096
      || path.startsWith("/") || path.includes("\0") || path.includes("\\") || path.includes("\n") || path.includes("\r")) {
    throw Object.assign(new Error("path must be a relative project path"), { data: { kind: "invalid" } });
  }
  for (const part of path.split("/")) {
    if (part === "" || part === "." || part === "..") {
      throw Object.assign(new Error("path must be a relative project path"), { data: { kind: "invalid" } });
    }
  }
  return path;
}

export function unknownWorkspaceMethod(error) {
  return error?.data?.kind === "invalid" && String(error?.message ?? "").includes("unknown workspace method");
}

async function capture(request, argv) {
  const started = await request("workspace.pty.start", { argv, rows: 24, cols: 200 });
  const id = started?.id;
  if (typeof id !== "string" || !id) {
    throw Object.assign(new Error("terminal did not start"), { data: { kind: "invalid" } });
  }
  try {
    let text = "";
    let from = 0;
    for (let attempt = 0; attempt < 200; attempt++) {
      const chunk = await request("workspace.pty.read", { id, from, limit: 48000 });
      text += chunk?.text ?? "";
      const next = Number(chunk?.next ?? from);
      const advanced = next > from;
      from = next;
      if (chunk?.exit !== null && chunk?.exit !== undefined) {
        if (advanced) continue;
        if (Number(chunk.exit) !== 0) {
          throw Object.assign(new Error("terminal command failed"), { data: { kind: "invalid" } });
        }
        return text;
      }
      await wait(40);
    }
    throw Object.assign(new Error("terminal command timed out"), { data: { kind: "invalid" } });
  } finally {
    await request("workspace.pty.close", { id }).catch(() => {});
  }
}

export async function readFileBytes(request, path) {
  assertProjectPath(path);
  try {
    const result = await request("workspace.file.read", { path });
    if (typeof result?.content_base64 === "string") return fromBase64(result.content_base64);
    throw Object.assign(new Error("file read returned no content"), { data: { kind: "invalid" } });
  } catch (error) {
    if (!unknownWorkspaceMethod(error)) throw error;
  }
  // A PTY line discipline converts output LF to CRLF (ONLCR), so `cat` would
  // corrupt line endings and split multi-byte text is lossy too. base64 output
  // is pure ASCII; once every whitespace byte (the CRLF wrapping) is stripped
  // the decoded bytes are exactly the file's.
  const encoded = await capture(request, ["/usr/bin/base64", "-i", `./${path}`]);
  const clean = encoded.replace(/[\t\n\r ]/gu, "");
  return fromBase64(clean);
}

// Fixed script. The path and the base64 body are separate arguments, checked
// again here so a relative path cannot climb out of the daemon's cwd.
export const WRITE_SCRIPT = `case "/$1/" in *"/../"*|*"/./"*|*"//"*) exit 2 ;; esac
case "$1" in ""|/*) exit 2 ;; esac
printf '%s' "$2" | /usr/bin/base64 -D > "./$1"`;

export async function writeFileBase64(request, path, contentBase64) {
  assertProjectPath(path);
  if (typeof contentBase64 !== "string") {
    throw Object.assign(new Error("file write is missing content"), { data: { kind: "invalid" } });
  }
  try {
    return await request("workspace.file.write", { path, content_base64: contentBase64 });
  } catch (error) {
    if (!unknownWorkspaceMethod(error)) throw error;
  }
  if (contentBase64.length > 120000) {
    throw Object.assign(new Error("file write is too large for the terminal fallback"), { data: { kind: "invalid" } });
  }
  await capture(request, ["/bin/sh", "-c", WRITE_SCRIPT, "sh", path, contentBase64]);
  return { source: "pty" };
}
