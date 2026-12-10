// Runs one npm script in every web package that defines it (no dependencies, no network).
import { readdirSync, readFileSync, existsSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const script = process.argv[2];
const dirs = ["surface", "app", "tests/hebrew", ...(existsSync(join(root, "spikes")) ? readdirSync(join(root, "spikes")).map((d) => join("spikes", d)) : [])];
let failed = false;
for (const d of dirs) {
  const pj = join(root, d, "package.json");
  if (!existsSync(pj)) continue;
  if (!JSON.parse(readFileSync(pj, "utf8")).scripts?.[script]) continue;
  const r = spawnSync("npm", ["run", "--silent", script], { cwd: join(root, d), stdio: "inherit" });
  if (r.status !== 0) failed = true;
}
process.exit(failed ? 1 : 0);
