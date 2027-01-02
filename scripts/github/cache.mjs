// Only the Linux Build job. Decision 005 explains why the archive belongs to a particular push.
import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { appendFileSync, closeSync, createReadStream, existsSync, mkdirSync, mkdtempSync, openSync, readFileSync, readdirSync, renameSync, rmSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { ORIGINS, TRUNK } from "../trunk.mjs";

const repository = "Zulbi-Labs/Orchard", workflow = ".github/workflows/github.yml";
const main = "refs/heads/" + TRUNK;
const remove = file => rmSync(file, { recursive: true, force: true });
const json = file => JSON.parse(readFileSync(file, "utf8"));
const run = (program, ...args) => execFileSync(program, args, { encoding: "utf8", maxBuffer: 32 << 20 }).trim();
const git = (...args) => run("git", ...args);
const sha = value => /^[0-9a-f]{40}$/.test(value);

export function mode(env) {
  if (env.ORCHARD_CACHE?.toLowerCase() === "off" || env.GITHUB_REPOSITORY !== repository ||
    env.RUNNER_ENVIRONMENT !== "github-hosted" || env.RUNNER_OS !== "Linux" || env.GITHUB_JOB !== "build") return "cold";
  if (env.GITHUB_EVENT_NAME === "push" && env.GITHUB_REF === main && env.GITHUB_REF_PROTECTED === "true" &&
    env.GITHUB_WORKFLOW_REF === repository + "/" + workflow + "@" + main && env.SHA === env.GITHUB_SHA && sha(env.SHA)) return "seed";
  if (env.GITHUB_EVENT_NAME === "pull_request" && env.IS_FORK === "false" && env.GITHUB_BASE_REF === TRUNK &&
    /^refs\/pull\/\d+\/merge$/.test(env.GITHUB_REF)) return "read";
  if (env.GITHUB_EVENT_NAME === "merge_group" && env.GITHUB_REF?.startsWith("refs/heads/gh-readonly-queue/" + TRUNK + "/")) return "read";
  return "cold";
}

const inputs = [workflow, "scripts/github/cache.mjs", "scripts/github/ready.sh", "scripts/check.mjs", "mise.toml",
  "Cargo.lock", "Cargo.toml", "*/Cargo.toml", ".cargo", "*/.cargo/*", "rust-toolchain*"];
export function key(env, rust, cargo, files) {
  const flags = Object.keys(env).filter(name => /^(CARGO_(PROFILE_|TARGET_|BUILD_|ENCODED_RUSTFLAGS)|RUSTFLAGS|RUSTC|CC$|CFLAGS$|CXX$|AR$)/.test(name))
    .sort().map(name => [name, env[name]]);
  return createHash("sha256").update(JSON.stringify(["linux-debug-incremental", env.ImageOS, env.ImageVersion, env.RUNNER_ARCH,
    rust, cargo, flags, files])).digest("hex");
}

function identity(env) {
  if (!env.ImageOS || !env.ImageVersion || !env.RUNNER_ARCH || git("rev-parse", "HEAD") !== env.SHA) throw Error("Unknown build inputs");
  git("diff", "--quiet", "HEAD", "--", ...inputs);
  return key(env, run("rustc", "-vV"), run("cargo", "-Vv"), git("ls-files", "-z", "--stage", "--", ...inputs));
}

const archive = (key, run) => `rust-${key}-${run.head_sha}-${run.run_attempt}`;
export function source(runs, ancestor) {
  return runs.find(one => one.event === "push" && one.path === workflow && one.head_branch === TRUNK &&
    one.repository?.full_name === repository && one.head_repository?.full_name === repository &&
    one.status === "completed" && one.conclusion === "success" && Number.isSafeInteger(one.id) &&
    Number.isSafeInteger(one.run_attempt) && sha(one.head_sha) && ancestor(one.head_sha));
}

export function artifact(all, run, key) {
  return all.find(file => file.name === archive(key, run) && file.expired === false && Number.isSafeInteger(file.id)
    && /^sha256:[0-9a-f]{64}$/.test(file.digest));
}

const api = path => "repos/" + repository + "/actions/" + path;
const get = path => JSON.parse(execFileSync("gh", ["api", api(path)], { timeout: 10000, encoding: "utf8" }));
function download(id, file) {
  const fd = openSync(file, "wx");
  try {
    execFileSync("gh", ["api", api("artifacts/" + id + "/zip")], { stdio: ["ignore", fd, "pipe"], timeout: 150000 });
  } finally { closeSync(fd); }
}

const folders = [".fingerprint", "build", "deps", "incremental"];
const pipe = (command, ...args) => run("bash", "-eo", "pipefail", "-c", command, "cache", ...args);
async function restore(temp, file) {
  if (!file) return false;
  const stage = mkdtempSync(join(temp, "restore-")), zip = join(stage, "rust.zip");
  try {
    download(file.id, zip);
    const hash = createHash("sha256");
    for await (const chunk of createReadStream(zip)) hash.update(chunk);
    if ("sha256:" + hash.digest("hex") !== file.digest) throw Error("Wrong archive digest");
    pipe('unzip -p "$1" rust.tar.zst | zstd -dq | tar -xf - -C "$2"', zip, stage);
    const debug = join(stage, "debug");
    for (const name of folders) readdirSync(join(debug, name));
    remove("target");
    mkdirSync("target");
    renameSync(debug, "target/debug");
    return true;
  } finally { remove(stage); }
}

async function lookup(env) {
  const id = identity(env);
  const { workflow_runs } = get("workflows/github.yml/runs?event=push&branch=" + TRUNK + "&status=success&per_page=10");
  const run = source(workflow_runs, commit => [ORIGINS, "HEAD"].every(ref =>
    spawnSync("git", ["merge-base", "--is-ancestor", commit, ref]).status === 0));
  if (!run) return false;
  const { artifacts } = get("runs/" + run.id + "/artifacts?per_page=100");
  return restore(env.RUNNER_TEMP, artifact(artifacts, run, id));
}

function outputs(commit) {
  const { files, commit: built } = json("target/check/built.json");
  if (commit !== built || !files.length || !files.every(file => file.startsWith("target/debug/") && existsSync(file)))
    throw Error("Incomplete build");
  return files;
}

function pack(temp, commit) {
  const files = outputs(commit);
  const { packages, workspace_members } = JSON.parse(run("cargo", "metadata", "--locked", "--offline", "--format-version=1"));
  const local = packages.filter(pkg => !pkg.source);
  if (!local.length || local.some(pkg => !workspace_members.includes(pkg.id))) throw Error("Unknown path dependency");
  // Keep rustc's dependency graphs. Cargo must invoke rustc for every workspace crate even if the checkout predates the seed.
  const incremental = "target/debug/incremental", saved = join(temp, "incremental");
  renameSync(incremental, saved);
  run("cargo", "clean", "--offline", "--locked", ...local.flatMap(pkg => ["-p", pkg.name]));
  const fingerprints = new Set(readdirSync("target/debug/.fingerprint").map(name => name.replace(/-[a-f0-9]+$/, "")));
  if (files.some(existsSync) || local.some(pkg => fingerprints.has(pkg.name)))
    throw Error("A workspace product survived cleaning");
  remove(incremental);
  renameSync(saved, incremental);
  pipe('cd target && tar -cf - "${@:2}" | zstd -q -T0 -1 -o "$1"', join(temp, "rust.tar.zst"), ...folders.map(name => "debug/" + name));
}

export function build(env, warm, compile) {
  const access = mode(env), hit = access === "read" && warm;
  if (!hit && access === "read") remove("target");
  const incremental = hit || access === "seed";
  const result = compile(incremental);
  if (!incremental) return result;
  const report = join(env.RUNNER_TEMP, "told/build.json");
  if (result !== 0 && existsSync(report)) {
    const { steps, isStopped } = json(report);
    if (isStopped || !steps.some(step => step.name.startsWith("Rust: build ") && step.is === "FAIL")
      || steps.some(step => step.is === "FAIL" && !step.name.startsWith("Rust: build "))) return result;
  }
  if (result === 0) {
    try { outputs(env.SHA); return 0; } catch { /* A partial build cannot go to the other jobs. */ }
  }
  console.log("Rust cache failed. Building once with a clean target.");
  remove("target");
  remove(report);
  return compile(false);
}

async function mainStep(step, env) {
  const access = mode(env);
  if (step === "build") {
    process.exitCode = build(env, env.RESTORED === "yes", incremental => {
      const result = spawnSync(process.execPath, ["scripts/github/parts.mjs", "run", "build"],
        { stdio: "inherit", env: { ...env, CARGO_INCREMENTAL: incremental ? "1" : "0" } });
      if (result.error || result.signal) throw result.error ?? Error(result.signal);
      return result.status;
    });
  } else if (step === "restore" && access === "read") {
    let hit;
    try { hit = await lookup(env); }
    catch {
      console.log("Discarded an unreadable or unverified Rust cache. Building from scratch.");
      return;
    }
    console.log(hit ? "Restored Rust cache" : "No compatible Rust cache");
    if (hit) appendFileSync(env.GITHUB_OUTPUT, "hit=yes\n");
  } else if (step === "seed" && access === "seed") {
    const id = identity(env);
    pack(env.RUNNER_TEMP, env.SHA);
    appendFileSync(env.GITHUB_OUTPUT, "key=" + id + "\n");
  }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) await mainStep(process.argv[2], process.env);
