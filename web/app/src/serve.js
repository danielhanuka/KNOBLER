// Serves the web client and bridges it to a running daemon's Unix socket.
// Usage: node src/serve.js --socket PATH --token TOKEN --project ID --root DIR
import { startLink } from "./link.js";

const args = process.argv.slice(2);
function flag(name) {
  const index = args.indexOf(name);
  return index === -1 ? "" : args[index + 1] ?? "";
}

const socketPath = flag("--socket");
const token = flag("--token");
const project = flag("--project") || "demo";
const root = flag("--root");
const link = await startLink({ socketPath, token });
const page = new URL("/web/app/index.html", link.origin);
page.searchParams.set("endpoint", `ws://127.0.0.1:${link.port}/kcp`);
page.searchParams.set("token", token);
page.searchParams.set("project", project);
page.searchParams.set("workspace", "default");
if (root) page.searchParams.set("root", root);
console.log(page.href);
