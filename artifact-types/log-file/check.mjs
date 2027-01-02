// Guards data: a log that is too long says that it was cut, so that nobody takes it for whole
// What a recorded case would be too large for. `node artifact-types/log-file/check.mjs`
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";

const folder = mkdtempSync(join(realpathSync(tmpdir()), "orchard-log-file-"));
after(() => rmSync(folder, { recursive: true }));

function read(text, most) {
  const id = join(folder, "shop.log");
  writeFileSync(id, text);
  const logs = { from: "2026-12-25T08:00:00Z", until: "2026-12-25T08:05:00Z", most };
  const input = JSON.stringify({ question: "look", artifacts: [{ id, settings: { minutes_quiet: 60 }, logs }] }) + "\n";
  const said = execFileSync("node", [fileURLToPath(new URL("main.mjs", import.meta.url))], { input, encoding: "utf8" });
  return JSON.parse(said.split("\n")[0]).reading.logs;
}

test("a text that is too long keeps its newest entries whole and says that it was cut", () => {
  const begins = "2026-12-25T08:00:00Z start\n";
  const [first, second, third] = [1, 2, 3].map((minute) => `2026-12-25T08:0${minute}:00Z ${"é".repeat(100)}\n`);
  const size = Buffer.byteLength(second + third);
  assert.deepEqual(read(begins + first + second + third, size), { text: second + third, whole: false });
  assert.deepEqual(read(begins + first + second + third, size - 1), { text: third, whole: false }, "it counts bytes and not letters");
  assert.deepEqual(read(begins + second + third, size), { text: second + third, whole: true });
  assert.deepEqual(read(begins + first, 10), { text: "", whole: false });
});
