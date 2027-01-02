// Guards nothing
// node --test scripts/nearest.test.mjs
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { chmodSync, cpSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { delimiter, dirname, join } from "node:path";
import { after, before, test } from "node:test";
import { fileURLToPath } from "node:url";
import { nearest, touched } from "./nearest.mjs";
import { filesOf } from "./rust-files.mjs";

let root, packages;
const write = (name, text) => {
  mkdirSync(dirname(join(root, name)), { recursive: true });
  writeFileSync(join(root, name), text);
};
const git = (...args) => execFileSync("git", ["-c", "user.name=A", "-c", "user.email=a@example.com", "-c", "commit.gpgSign=false", "-c", "core.hooksPath=/dev/null", ...args], { cwd: root });
before(() => {
  root = mkdtempSync(join(tmpdir(), "orchard-nearest-"));
  write("crates/core/src/lib.rs", "mod wait;\npub mod host;\nmod r#override;\nmod inside {\n    mod deep;\n}\n");
  write("crates/core/src/wait.rs", "fn one() {}\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn holds() {}\n}\n");
  write("crates/core/src/override.rs", "");
  write("crates/core/src/host/mod.rs", "#[cfg(unix)]\nmod brief;\n");
  write("crates/core/src/host/brief.rs", "impl A {\n    pub async fn read(&self) {\n        1;\n    }\n\n    fn write() {\n        2;\n    }\n}\n");
  write("journeys/desk.rs", "pub struct Desk;\n");
  write("journeys/all.rs", "mod desk;\n#[path = \"ask-once.rs\"]\nmod ask_once;\nmod quiet;\n");
  write("journeys/ask-once.rs", "#[tokio::test]\nasync fn asks() { read(); a.read(); }\n");
  write("journeys/quiet.rs", "#[test]\nfn says_nothing() { spread(); read(); }\n");
  const target = (kind, name, path) => ({ kind: [kind], name, src_path: join(root, path) });
  packages = [{ name: "orchard-core", targets: [target("lib", "orchard_core", "crates/core/src/lib.rs"), target("test", "all", "journeys/all.rs")] }];
  git("init", "--quiet");
  git("add", ".");
  git("commit", "--quiet", "--message", "Before");
});
after(() => rmSync(root, { recursive: true }));

const commands = (file, names) => nearest(root, packages, [file], names).steps.map(({ command }) => command.join(" "));

test("a part that a path names and nobody finds is no part left out in silence", () => {
  write("crates/core/src/odd.rs", "mod tests {\n    #[path = \"../../far.rs\"]\n    mod far;\n}\n");
  assert.throws(() => filesOf(root, join(root, "crates/core/src/odd.rs")), /far\.rs/);
});

test("each file has the module that cargo calls it by, wherever it stands", () => {
  assert.deepEqual([...filesOf(root, join(root, "crates/core/src/lib.rs"))], [
    ["crates/core/src/lib.rs", ""], ["crates/core/src/wait.rs", "wait"], ["crates/core/src/host/mod.rs", "host"], ["crates/core/src/host/brief.rs", "host::brief"],
    ["crates/core/src/override.rs", "override"],
  ]);
  assert.equal(filesOf(root, join(root, "journeys/all.rs")).get("journeys/ask-once.rs"), "ask_once");
});

test("a file with tests gets its own, after the types of all that use it", () => {
  const [types, tests, ...more] = commands("crates/core/src/wait.rs");
  assert.match(types, /^cargo clippy .*--workspace .*--lib --bins /);
  assert.equal(tests, "cargo test --locked -p orchard-core --lib --all-features wait::");
  assert.deepEqual(more, []);
  assert.match(commands("journeys/ask-once.rs")[0], /^cargo clippy .* --test all /);
  assert.equal(commands("journeys/ask-once.rs")[1], "cargo test --locked --workspace --test all --all-features ask_once::");
});

test("a file without tests gets the programs that call what changed in it", () => {
  write("crates/core/src/host/brief.rs", "impl A {\n    pub async fn read(&self) {\n        3;\n    }\n\n    fn write() {\n        2;\n    }\n}\n");
  const names = touched(root, "HEAD", "crates/core/src/host/brief.rs");
  assert.deepEqual(names, ["read"]);
  const { steps } = nearest(root, packages, ["crates/core/src/host/brief.rs"], () => names);
  // `spread` is another word.
  assert.deepEqual(steps.slice(1).map(one => one.name), ["Tests: all ask_once, which calls read 2 times"]);
  assert.equal(commands("crates/core/src/host/brief.rs", () => ["write"]).length, 1);
  assert.equal(commands("journeys/desk.rs").length, 1);
});

test("a file for which no test runs is named, also if its types are checked", () => {
  const { steps, untested } = nearest(root, packages, ["Cargo.lock", "docs/a.md", "crates/core/src/gone.rs", "journeys/desk.rs", "web/components/a.tsx"]);
  assert.deepEqual(steps.map(one => one.name), ["Types: all", "Repository", "Types: the page"]);
  assert.deepEqual(untested, ["Cargo.lock", "crates/core/src/gone.rs", "journeys/desk.rs", "web/components/a.tsx"]);
});

test("it ends with 0 only if something was checked and nothing of that is broken", () => {
  for (const name of ["near", "nearest", "first-wrong", "rust-files", "trunk", "what-to-check"]) cpSync(fileURLToPath(new URL(name + ".mjs", import.meta.url)), join(root, "scripts", name + ".mjs"));
  write("web/tests/browser/a.spec.ts", "");
  write("artifact-types/README.md", "");
  write("bin/cargo", "#!/bin/sh\necho '{\"packages\": []}'\n");
  chmodSync(join(root, "bin/cargo"), 0o755);
  git("add", ".");
  git("commit", "--quiet", "--message", "Scripts");
  const near = (name, text) => {
    write(name, text);
    // Inside a test, node would speak to that one in words that are not for people.
    const { NODE_TEST_CONTEXT, ...env } = process.env;
    const { status, stdout } = spawnSync(process.execPath, ["scripts/near.mjs"], { cwd: root, encoding: "utf8", env: { ...env, PATH: join(root, "bin") + delimiter + env.PATH } });
    return [status, stdout];
  };
  const [nothing, said] = near("odd.txt", "");
  assert.equal(nothing, 2, said);
  assert.match(said, /No test is near enough to odd\.txt\.\nNOTHING WAS CHECKED/);
  assert.equal(near("scripts/a.test.mjs", "export {};\n")[0], 0);
  const [broken, why] = near("scripts/a.test.mjs", "throw new Error('here');\n");
  assert.equal(broken, 1, why);
  assert.match(why, /^BROKEN/m);
});

test("a Host edit runs the store scan even for a removed file, and the contract reaches the page", () => {
  const scan = "review_requests::repair::tests::every_use_of_a_repair_names_its_authority";
  for (const file of ["crates/host/src/gone.rs", "crates/host/src/sub/query.sql", "crates/host/src/types.rs"]) {
    const step = nearest(root, packages, [file]).steps.find(one => one.name.includes(scan));
    assert.equal(step.only, "crates/store/src/lib.rs " + scan);
    assert.deepEqual(step.command.slice(-3), [scan, "--", "--exact"]);
  }
  assert(commands("crates/host/src/types.rs").some(command => command.endsWith("web/scripts/typecheck.mjs")));
  assert(!commands("crates/host/src/gone.rs").some(command => command.endsWith("web/scripts/typecheck.mjs")));
});
