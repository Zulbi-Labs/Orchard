// Guards nothing
import assert from "node:assert/strict";
import { execFile, spawnSync } from "node:child_process";
import { EventEmitter } from "node:events";
import { cpSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, symlinkSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { delimiter, join } from "node:path";
import { test, type TestContext } from "node:test";
import { pathToFileURL } from "node:url";
import { promisify } from "node:util";

function checkout(t: TestContext) {
  const root = mkdtempSync(join(tmpdir(), "page-contract-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const path = (file: string) => join(root, file);
  const contract = "web/scripts/contract.ts", output = path("web/src/api/generated.ts");
  const types = "crates/host/src/types/rollouts.rs", limit = "crates/store/src/threads/limit.rs";
  for (const file of [contract, "Cargo.toml", "Cargo.lock", "mise.toml", "crates/page", "crates/host/src/types.rs",
    "crates/host/src/types", limit, "contracts/worker-tools/finish_phase.schema.json", "contracts/artifact/answer.schema.json"]) {
    cpSync(new URL("../../../" + file, import.meta.url), path(file), { recursive: true });
  }
  mkdirSync(path("web/src/api"), { recursive: true });
  writeFileSync(path("cargo"), `#!/bin/sh
set -eu
echo run >> calls
if [ -f slow ]; then sleep 0.4; fi
if [ -f broken ]; then echo "partial" > "$ORCHARD_TYPES_OUTPUT"; exit 1; fi
if [ -f silent ]; then exit 0; fi
cat ${types} ${limit} > "$ORCHARD_TYPES_OUTPUT"
if [ -f changing ]; then echo changed > ${limit}; fi
`, { mode: 0o755 });
  const options = { cwd: root, env: { ...process.env, PATH: root + delimiter + process.env.PATH } };
  const run = (ok = true) => {
    const { status, stderr } = spawnSync(process.execPath, [contract], { ...options, encoding: "utf8" });
    if (ok) assert.equal(status, 0, stderr);
    else {
      assert.notEqual(status, 0);
      assert.match(stderr, /Could not generate/);
    }
  };
  const read = () => readFileSync(output, "utf8");
  writeFileSync(path(types), "first");
  writeFileSync(path(limit), "one");
  return { path, contract, types, limit, output, run, read, options };
}

test("only a successful export of these inputs and these exact bytes can be reused", t => {
  const { path, types, limit, output, run, read } = checkout(t);
  run();
  assert.equal(read(), "firstone");
  const before = statSync(output).mtimeMs;
  run();
  assert.equal(statSync(output).mtimeMs, before);
  assert.equal(readFileSync(path("calls"), "utf8"), "run\n");

  writeFileSync(path(types), "other");
  utimesSync(path(types), 1, 1);
  run();
  assert.equal(read(), "otherone");
  writeFileSync(path(limit), "two");
  run();
  assert.equal(read(), "othertwo");
  writeFileSync(output, "stale");
  run();
  assert.equal(read(), "othertwo");
  rmSync(output);
  run();
  assert.equal(read(), "othertwo");

  for (const failure of ["broken", "silent", "changing"]) {
    writeFileSync(output, "stale");
    writeFileSync(path(failure), "");
    run(false);
    assert.equal(read(), "stale");
    assert.deepEqual(readdirSync(path("web/.generated")).filter(name => name.startsWith("types-")), []);
    rmSync(path(failure));
    run();
    assert.notEqual(read(), "stale");
  }
  const good = read();
  rmSync(path(limit));
  run(false);
  assert.equal(read(), good);
});

test("two readers of a fresh checkout share one export", async t => {
  const { path, contract, options, read } = checkout(t);
  writeFileSync(path("slow"), "");
  const start = () => promisify(execFile)(process.execPath, [contract], options);
  await Promise.all([start(), start()]);
  assert.equal(read(), "firstone");
  assert.equal(readFileSync(path("calls"), "utf8"), "run\n");
});

async function watch(t: TestContext) {
  const files = checkout(t);
  const { path, run } = files;
  for (const file of ["vite.config.ts", "scripts/look.ts", "scripts/tailwind.ts"]) {
    cpSync(new URL("../../" + file, import.meta.url), path("web/" + file));
  }
  symlinkSync(new URL("../../node_modules", import.meta.url), path("web/node_modules"));
  run();
  const config = await import(pathToFileURL(path("web/vite.config.ts")).href);
  const { plugins } = await config.default({ mode: "development", command: "serve" });
  const watcher = Object.assign(new EventEmitter(), { add() {} });
  let restarts = 0;
  plugins.find((plugin: { name: string }) => plugin.name === "orchard-contract")
    .configureServer({ watcher, restart: () => restarts++ });
  return { ...files, watcher, restarts: () => restarts };
}

test("Vite restarts if another process has already published the change", async t => {
  const { path, limit, output, run, watcher, restarts } = await watch(t);
  watcher.emit("all", "change", output);
  assert.equal(restarts(), 0);
  writeFileSync(path(limit), "two");
  run();
  watcher.emit("all", "change", path(limit));
  watcher.emit("all", "change", output);
  assert.equal(restarts(), 1);
});

test("Vite regenerates changed inputs and missing output through a symlinked checkout", async t => {
  const { path, types, output, options, read, watcher, restarts } = await watch(t);
  symlinkSync(path("."), path("alias"), "dir");
  const before = process.env.PATH;
  t.after(() => { process.env.PATH = before; });
  process.env.PATH = options.env.PATH;

  writeFileSync(path(types), "other");
  watcher.emit("all", "change", path("alias/" + types));
  assert.equal(read(), "otherone");
  assert.equal(restarts(), 1);
  rmSync(output);
  watcher.emit("all", "unlink", path("alias/web/src/api/generated.ts"));
  assert.equal(read(), "otherone");
  assert.equal(restarts(), 1);
});
