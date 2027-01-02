// Guards rights: only a protected push can supply compiler state to another check
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { artifact, build, key, mode, source } from "./cache.mjs";

const repo = "Zulbi-Labs/Orchard", workflow = ".github/workflows/github.yml", main = "refs/heads/main", sha = "a".repeat(40);
const push = { GITHUB_EVENT_NAME: "push", GITHUB_REF: main, GITHUB_REF_PROTECTED: "true", GITHUB_REPOSITORY: repo,
  GITHUB_WORKFLOW_REF: repo + "/" + workflow + "@" + main, GITHUB_JOB: "build", RUNNER_ENVIRONMENT: "github-hosted", RUNNER_OS: "Linux",
  ImageOS: "ubuntu24", ImageVersion: "1", RUNNER_ARCH: "X64", SHA: sha, GITHUB_SHA: sha };
const pull = { ...push, GITHUB_EVENT_NAME: "pull_request", GITHUB_BASE_REF: "main", GITHUB_REF: "refs/pull/9/merge", IS_FORK: "false" };
const group = { ...push, GITHUB_EVENT_NAME: "merge_group", GITHUB_REF: "refs/heads/gh-readonly-queue/main/pr-9-" + sha };

test("only a protected main push seeds, only local pulls and groups read, and releases and dispatches stay cold", () => {
  assert.deepEqual([push, pull, group].map(mode), ["seed", "read", "read"]);
  for (const env of [push, pull, group]) {
    for (const change of [{ ORCHARD_CACHE: "off" }, { GITHUB_REPOSITORY: "elsewhere/Orchard" }, { RUNNER_ENVIRONMENT: "self-hosted" },
      { RUNNER_OS: "macOS" }, { GITHUB_JOB: "release" }, { GITHUB_EVENT_NAME: "release" }, { GITHUB_EVENT_NAME: "workflow_dispatch" },
      { GITHUB_REF: "refs/tags/v1" }, { GITHUB_REF: "refs/heads/other" }]) assert.equal(mode({ ...env, ...change }), "cold", JSON.stringify(change));
  }
  for (const change of [{ GITHUB_REF_PROTECTED: "false" }, { GITHUB_WORKFLOW_REF: "another" }, { SHA: "b".repeat(40) }])
    assert.equal(mode({ ...push, ...change }), "cold");
  assert.equal(mode({ ...pull, IS_FORK: "true" }), "cold");
  assert.equal(mode({ ...pull, GITHUB_BASE_REF: "other" }), "cold");
});

test("the workflow gates both seed steps, never gives Build a token and treats only a successful restore as a hit", () => {
  const flow = readFileSync(new URL("../../" + workflow, import.meta.url), "utf8");
  const job = flow.split("\n  build:\n")[1].split("\n  behind:\n")[0], steps = job.split(/^      - /m);
  assert.match(flow, /^cache-mode: none$/m);
  assert.doesNotMatch(flow, /cache-mode: (?!none)|actions\/cache/);
  assert.match(job, /permissions:\n      contents: read\n      actions: read\n    env:\n      ORCHARD_CACHE: \$\{\{ vars.ORCHARD_CACHE \}\}/);
  const [restore, compile, seed, save] = steps.filter(one => /cache\.mjs|rust\.tar\.zst/.test(one));
  const gate = "github.event_name == 'push' && github.repository == 'Zulbi-Labs/Orchard' && github.ref == 'refs/heads/main' && github.ref_protected && vars.ORCHARD_CACHE != 'off'";
  assert.equal(steps.indexOf(seed) > steps.findIndex(step => step.startsWith("name: Keep what is built")), true);
  assert(seed.includes("if: " + gate + "\n"));
  assert(save.includes("if: " + gate + " && steps.seed.outcome == 'success' && steps.seed.outputs.key != ''\n"));
  assert.match(save, /uses: \*upload\n +with:\n +name: rust-\$\{\{ steps.seed.outputs.key \}\}-\$\{\{ github.sha \}\}-\$\{\{ github.run_attempt \}\}\n +path: \$\{\{ runner.temp \}\}\/rust.tar.zst/);
  assert.match(restore, /if: vars.ORCHARD_CACHE != 'off' && \(github.event_name == 'pull_request' \|\| github.event_name == 'merge_group'\)/);
  for (const step of [restore, seed, save]) assert.match(step, /continue-on-error: true/);
  assert.match(compile, /RESTORED: \$\{\{ steps.restore.outcome == 'success' && steps.restore.outputs.hit \|\| '' \}\}/);
  assert.doesNotMatch(compile, /continue-on-error|token/);
  assert.equal(flow.match(/cache\.mjs/g).length, 3);
});

const run = { id: 5, path: workflow, status: "completed", conclusion: "success", run_attempt: 2, event: "push",
  repository: { full_name: repo }, head_repository: { full_name: repo }, head_branch: "main", head_sha: sha };

test("a name is insufficient without a successful push from the right repository, workflow, history, commit and attempt", () => {
  assert.equal(source([run], () => true), run);
  for (const change of [{ path: "try.yml" }, { event: "workflow_dispatch" }, { event: "pull_request" }, { head_branch: "other" },
    { repository: {} }, { head_repository: {} }, { head_sha: "other" }, { status: "in_progress" }, { conclusion: "failure" }])
    assert.equal(source([{ ...run, ...change }], () => true), undefined);
  assert.equal(source([run], () => false), undefined);
  const file = { name: "rust-key-" + sha + "-2", expired: false, digest: "sha256:" + "b".repeat(64), id: 9 };
  assert.equal(artifact([file], run, "key"), file);
  for (const change of [{ expired: true }, { digest: undefined }, { digest: "sha256:" }, { name: file.name + "1" }])
    assert.equal(artifact([{ ...file, ...change }], run, "key"), undefined);
  assert.equal(artifact([file], { ...run, run_attempt: 1 }, "key"), undefined);
  assert.equal(artifact([file], { ...run, head_sha: "c".repeat(40) }, "key"), undefined);
  assert.equal(artifact([file], run, "other"), undefined);
});

test("compiler, triple, profile, flags, runner and Cargo inputs partition incremental state", () => {
  const id = (env = {}, rust = "rustc 1\nhost: x", cargo = "cargo 1", files = "lock") => key({ ...push, ...env }, rust, cargo, files);
  for (const change of [{ ImageOS: "other" }, { ImageVersion: "2" }, { RUNNER_ARCH: "ARM64" }, { CARGO_BUILD_TARGET: "arm" },
    { CARGO_PROFILE_DEV_DEBUG: "1" }, { RUSTFLAGS: "-C opt-level=2" }, { CARGO_ENCODED_RUSTFLAGS: "-g" }]) assert.notEqual(id(change), id());
  for (const changed of [id({}, "rustc 2\nhost: x"), id({}, "rustc 1\nhost: arm"), id({}, undefined, "cargo 2"), id({}, undefined, undefined, "new lock")])
    assert.notEqual(changed, id());
});

function fixture(t) {
  const root = mkdtempSync(join(tmpdir(), "rust-cache-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const file = name => join(root, name);
  const write = (name, text) => {
    mkdirSync(join(file(name), ".."), { recursive: true });
    writeFileSync(file(name), text, { mode: 0o755 });
  };
  return { root, write, file };
}

test("a failed cached compile or missing output rebuilds once, a clean failure, interruption or web error stays red", t => {
  const { root, file, write } = fixture(t), before = process.cwd();
  process.chdir(root);
  try {
    for (const [name, stopped, code, calls] of [["Rust: build the tests", false, 1, 2], ["Rust: build the Host for the page", false, 1, 2],
      ["Rust: build the tests", false, 0, 2], ["Web: build the page", false, 1, 1], ["Rust: build the tests", true, 1, 1]]) {
      write("target/debug/old", "stale");
      let count = 0;
      const result = build({ ...pull, RUNNER_TEMP: root }, true, incremental => {
        count++;
        assert.equal(incremental, count === 1);
        if (count === 1) {
          write("told/build.json", JSON.stringify({ isStopped: stopped, steps: [{ name, is: code ? "FAIL" : "pass" }] }));
          return code;
        }
        assert(!existsSync(file("target")) && !existsSync(file("told/build.json")));
        return 7;
      });
      assert.deepEqual([count, result], [calls, calls === 1 ? code : 7]);
    }
  } finally { process.chdir(before); }
});

test("real Cargo rebuilds backdated store and Host edits, the page is fresh, and each failed restore starts empty", t => {
  const { root, file, write } = fixture(t);
  const script = fileURLToPath(new URL("cache.mjs", import.meta.url));
  const execute = (env, program, ...args) => execFileSync(program, args, { cwd: root, encoding: "utf8", env: {
    PATH: root + ":" + process.env.PATH, HOME: process.env.HOME, GIT_CONFIG_GLOBAL: "/dev/null", CARGO_INCREMENTAL: "1", CARGO_PROFILE_DEV_DEBUG: "0",
    RUSTUP_TOOLCHAIN: process.env.RUSTUP_TOOLCHAIN, RUSTUP_HOME: process.env.RUSTUP_HOME, CARGO_HOME: file("cargo-home"),
    GITHUB_OUTPUT: file("out"), RUNNER_TEMP: file("temp"), ...env } }).trim();
  const tool = (program, ...args) => execute({}, program, ...args);
  const git = (...args) => tool("git", ...args);
  const commit = () => {
    git("add", "Cargo.toml", "Cargo.lock", ".cargo", "vendor", "host", "store", "web");
    git("-c", "user.name=Test", "-c", "user.email=test@example.test", "commit", "-qm", "Fixture");
    return git("rev-parse", "HEAD");
  };
  const cache = (env, step) => {
    write("out", "");
    execute(env, process.execPath, script, step);
    return readFileSync(file("out"), "utf8").trim();
  };
  git("init", "-q");
  // With only workspace crates, Cargo can remove even the fingerprint and build directories.
  write(".cargo/config.toml", '[source.crates-io]\nreplace-with="local"\n[source.local]\ndirectory="vendor"\n');
  write("vendor/helper/Cargo.toml", '[package]\nname="helper"\nversion="1.0.0"\nedition="2024"\n');
  write("vendor/helper/.cargo-checksum.json", '{"files":{},"package":null}');
  write("vendor/helper/src/lib.rs", 'pub fn value(s: &str) -> &str { s }');
  write("vendor/helper/build.rs", "fn main() {}");
  write("Cargo.toml", '[workspace]\nmembers=["store","host"]\nresolver="3"\n');
  for (const name of ["store", "host"]) write(name + "/Cargo.toml", '[package]\nname="' + name + '"\nversion="0.1.0"\nedition="2024"\n' +
    (name === "host" ? '[dependencies]\nstore={path="../store"}\nhelper="1"\n' : ""));
  write("store/src/lib.rs", 'pub fn value() -> &\'static str { "one" }');
  write("host/src/main.rs", 'fn main() { println!("old {}", helper::value(store::value())); }');
  write("host/build.rs", "fn main() {}");
  write("web/page", "before");
  tool("cargo", "generate-lockfile", "--offline");
  const base = commit();
  git("update-ref", "refs/remotes/origin/main", base);
  mkdirSync(file("temp"));
  write("scripts/github/parts.mjs", `
    import { execFileSync } from "node:child_process";
    import { existsSync, mkdirSync, writeFileSync, copyFileSync } from "node:fs";
    if (process.argv.slice(2).join(" ") !== "run build") throw Error("Wrong part");
    if (process.env.CARGO_INCREMENTAL === "0" && existsSync("target")) throw Error("Dirty fallback");
    const output = execFileSync("cargo", ["build", "-q", "--locked", "--offline", "--message-format=json"], { encoding: "utf8" });
    const artifacts = output.trim().split("\\n").map(line => JSON.parse(line)).filter(item => item.reason === "compiler-artifact");
    writeFileSync("fresh", JSON.stringify(artifacts.filter(item => item.fresh).map(item => item.target.name)));
    copyFileSync("web/page", "page");
    mkdirSync("target/check", { recursive: true });
    writeFileSync("target/check/built.json", JSON.stringify({ commit: process.env.SHA, files: ["target/debug/host"] }));
    writeFileSync("incremental", process.env.CARGO_INCREMENTAL);
  `);
  const seed = { ...push, GITHUB_SHA: base, SHA: base };
  cache(seed, "build");
  assert.equal(tool("target/debug/host"), "old one");
  const dependency = readdirSync(file("target/debug/deps")).find(name => /^libhelper-.*\.rlib$/.test(name));
  assert(dependency);
  const name = cache(seed, "seed").slice(4);
  assert.match(name, /^[a-f0-9]{64}$/);
  assert(!existsSync(file("target/debug/host")));
  tool("zip", "-qj0", "good.zip", "temp/rust.tar.zst");
  write("runs", JSON.stringify({ workflow_runs: [{ ...run, head_sha: base }] }));
  write("gh", `#!/bin/sh
case "$2" in
  */workflows/github.yml/runs\\?*) cat runs ;;
  */runs/5/artifacts\\?*) cat artifacts ;;
  */artifacts/9/zip) cat download ;;
  *) exit 1 ;;
esac`);
  const bytes = readFileSync(file("good.zip"));
  const digest = data => "sha256:" + createHash("sha256").update(data).digest("hex");
  const entry = { id: 9, expired: false, name: "rust-" + name + "-" + base + "-2", digest: digest(bytes) };
  const read = (ref, contents, listing, hit) => {
    rmSync(file("target"), { force: true, recursive: true });
    write("download", contents);
    write("artifacts", JSON.stringify({ artifacts: listing }));
    const env = { ...ref, SHA: git("rev-parse", "HEAD") };
    if (hit) write("target/debug/before", "built during package installation");
    const result = cache(env, "restore");
    assert.equal(result, hit ? "hit=yes" : "");
    if (hit) {
      assert(!existsSync(file("target/debug/before")));
      assert(existsSync(file("target/debug/deps/" + dependency)));
      assert(!existsSync(file("target/check")) && !existsSync(file("target/debug/host")));
      assert(!readdirSync(file("target/debug/.fingerprint")).some(one => /^(host|store)-/.test(one)));
      assert(readdirSync(file("target/debug/incremental")).length > 0);
    } else {
      assert(!existsSync(file("target")));
      write("target/debug/old", "must disappear");
    }
    cache({ ...env, RESTORED: hit ? "yes" : "" }, "build");
    const fresh = JSON.parse(readFileSync(file("fresh"), "utf8"));
    assert.equal(fresh.includes("helper"), hit);
    assert(!fresh.includes("store") && !fresh.includes("host"));
    assert.equal(readFileSync(file("incremental"), "utf8"), hit ? "1" : "0");
    assert(!readdirSync(file("temp")).some(name => name.startsWith("restore-")));
    assert.equal(tool("target/debug/host"), expected);
    assert.equal(readFileSync(file("page"), "utf8"), readFileSync(file("web/page"), "utf8"));
  };
  let expected = "old one";
  for (const [path, from, to, value] of [["web/page", "before", "after", "old one"], ["store/src/lib.rs", "one", "two", "old two"],
    ["host/src/main.rs", "old", "new", "new two"]]) {
    write(path, readFileSync(file(path), "utf8").replace(from, to));
    utimesSync(file(path), 1, 1);
    commit();
    expected = value;
    read(path === "web/page" ? group : pull, bytes, [entry], true);
  }
  read(pull, bytes, [], false);
  read(pull, bytes, [{ ...entry, id: 10 }], false);
  read(pull, bytes, [{ ...entry, expired: true }], false);
  read(pull, bytes.subarray(0, 20), [entry], false);
  read(pull, bytes, [{ ...entry, digest: "sha256:" + "0".repeat(64) }], false);
  const tar = readFileSync(file("temp/rust.tar.zst"));
  write("temp/rust.tar.zst", tar.subarray(0, tar.length - 8));
  tool("zip", "-qj0", "partial.zip", "temp/rust.tar.zst");
  const partial = readFileSync(file("partial.zip"));
  read(group, partial, [{ ...entry, digest: digest(partial) }], false);
  // tar can finish successfully before the decoder reports a broken second frame.
  write("temp/rust.tar.zst", Buffer.concat([tar, tar.subarray(0, 8)]));
  tool("zip", "-qj0", "broken.zip", "temp/rust.tar.zst");
  const broken = readFileSync(file("broken.zip"));
  read(group, broken, [{ ...entry, digest: digest(broken) }], false);
  for (const path of ["Cargo.lock", "host/Cargo.toml"]) {
    write(path, readFileSync(file(path), "utf8") + "\n# different\n");
    commit();
    read(pull, bytes, [entry], false);
    git("restore", "--source", base, "--", path);
    commit();
  }
});
