import test from "node:test";
import assert from "node:assert";
import { name } from "./src/index.js";
test("skeleton", () => assert.equal(name, "app"));
