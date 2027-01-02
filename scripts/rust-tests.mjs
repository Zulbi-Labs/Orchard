// Runs the Rust tests in one queue, each in a process of its own, those that took the longest last time first and
// those of the demo one after the other:
//
//   node scripts/rust-tests.mjs [--at-once <n>] [--without <program>] [--mac] [--by-hand] [--only <what>]… [--times <n>] [--until <milliseconds> [--always <n>]] [--limit <seconds>] [--built <file>] [--part <n>/<of>] [--write <file>] [--verbose] -- <which, as for cargo test>
//
// --only takes the first file of a program, such as journeys/taps.rs, and maybe after a space a test in it, or all of a
// module with module::*. --times runs each of them so often. --until is a time as Date.now() says it. After it no test begins,
// and none that would end later by what it took the last time. Those of the first --only then come first, those of
// the first <n> run anyway, and the end names the ones that found no time. --write puts down for each program which tests failed.
// --limit stops a test that hangs, which has failed then. Without it that is after 15 minutes.
// --mac takes only those with the mark that on-a-mac.mjs explains, and fails if a mark fits no test of this computer.
// --by-hand takes only those with #[ignore], which nobody else runs, because they need or change what not every computer may give.
// --built reads what Cargo said on another computer, see github/parts.mjs, and then needs no Cargo here. --part runs one share of
// the tests, and --write then also puts down all of them, so that whoever joins the parts sees if one is missing,
// and which passed only because this computer lacks what they need.
// It names each test that failed with all it said, and each that says "Not tried: ". --verbose shows what the others
// said too. The last line counts them in the words of cargo, which scripts/merge.mjs reads. Whoever stops it, for
// example because a test hangs, reads which ones still ran.
import { execFileSync, spawn } from "node:child_process";
import { closeSync, constants, copyFileSync, linkSync, mkdirSync, openSync, readdirSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { availableParallelism, homedir } from "node:os";
import { basename, dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { digest } from "./github/repetitions.mjs";
import { UNTIMED } from "./budget.mjs";
import { readPart, rustRepeats, secondsOfRust, share } from "./divide.mjs";
import { chosenOf } from "./on-a-mac.mjs";

const root = fileURLToPath(new URL("../", import.meta.url));
const { values: flags, positionals: which } = parseArgs({
  allowPositionals: true,
  options: { verified: { type: "string" }, "at-once": { type: "string" }, only: { type: "string", multiple: true, default: [] }, times: { type: "string", default: "1" }, limit: { type: "string", default: "900" }, until: { type: "string" }, always: { type: "string", default: "0" }, write: { type: "string" }, without: { type: "string", multiple: true, default: [] }, mac: { type: "boolean" }, "by-hand": { type: "boolean" }, built: { type: "string" }, part: { type: "string" }, verbose: { type: "boolean" } },
});
const atOnce = Number(flags["at-once"] ?? availableParallelism());
if (!(atOnce >= 1)) throw new Error("--at-once needs a number.");
const times = Number(flags.times);
if (!(times >= 1)) throw new Error("--times needs a number.");
const limit = Number(flags.limit);
if (!(limit > 0)) throw new Error("--limit needs a number.");
const end = flags.until === undefined ? undefined : Number(flags.until);
if (Number.isNaN(end)) throw new Error("--until needs a number.");
/** The tests that somebody chose, by the first file of their program. An empty list has all of them. */
const only = new Map();
for (const one of flags.only) {
  const [source, name] = one.split(" ");
  only.set(source, name && only.get(source)?.length !== 0 ? [...only.get(source) ?? [], name] : []);
}
const fits = (name, chosen) => chosen.endsWith("*") ? name.startsWith(chosen.slice(0, -1)) : name === chosen;

const ask = (command, args, stderr = "pipe") => execFileSync(command, args, { cwd: root, encoding: "utf8", maxBuffer: 1 << 28, stdio: ["ignore", "pipe", stderr] });
const built = flags.built ? JSON.parse(readFileSync(flags.built, "utf8")).rust : ask("cargo", ["test", "--no-run", "--locked", "--message-format=json", ...which], "inherit")
  .split("\n").filter(line => line.startsWith("{")).map(line => JSON.parse(line)).filter(one => one.executable);
const target = flags.built ? join(root, "target") : JSON.parse(ask("cargo", ["metadata", "--format-version=1", "--locked", "--no-deps"])).target_directory;

const temporary = join(target, "tmp");
mkdirSync(temporary, { recursive: true });
for (const name of readdirSync(temporary)) {
  const [, pid] = /^rust-tests-(\d+)$/.exec(name) ?? [];
  if (pid && !runs(Number(pid))) rmSync(join(temporary, name), { recursive: true });
}
const own = join(temporary, `rust-tests-${process.pid}`);
mkdirSync(own);
process.on("exit", () => rmSync(own, { recursive: true, force: true }));

function runs(pid) {
  try {
    return process.kill(pid, 0);
  } catch (error) {
    return error.code === "EPERM";
  }
}

// A Mac looks through each new program before its first start, so these are taken once and not by each test.
for (const { executable } of built.filter(one => !one.profile.test)) {
  const to = join(own, basename(executable));
  // Another build can replace one, and then it is missing for a moment.
  for (const end = Date.now() + 10_000; ;) {
    try {
      if (process.platform === "darwin") copyFileSync(executable, to, constants.COPYFILE_FICLONE);
      else linkSync(executable, to);
      break;
    } catch (error) {
      if (error.code !== "ENOENT" || Date.now() > end) throw error;
      Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 5);
    }
  }
}

// Beside the worktrees of a computer, because a new one would not know what is long.
const last = join(homedir(), ".cache/orchard/rust-tests.json");
const before = (() => {
  try {
    return JSON.parse(readFileSync(last, "utf8")) ?? {};
  } catch {
    return {};
  }
})();

const untried = [];
const sourceOf = ({ target }) => relative(root, target.src_path);
const programs = built.filter(one => one.profile.test && !flags.without.includes(one.target.name) && (only.size === 0 || only.has(sourceOf(one)))).map(({ executable, target, manifest_path }) => {
  const names = (...more) => ask(executable, ["--list", "--format", "terse", ...more]).split("\n")
    .filter(line => line.endsWith(": test")).map(line => line.slice(0, -": test".length));
  const asleep = new Set(names("--ignored")), ignored = flags["by-hand"] ? [] : [...asleep];
  const all = flags["by-hand"] ? [...asleep] : names().filter(name => !asleep.has(name));
  const marked = flags.mac && chosenOf(root, target.src_path);
  const chosen = only.get(relative(root, target.src_path)) ?? [];
  // Also where all of the file was named beside them.
  const named = flags.only.map(one => one.split(" ")).filter(([source, name]) => name && source === sourceOf({ target })).map(([, name]) => name);
  untried.push(...named.filter(one => !all.some(name => fits(name, one))).map(one => ({ program: target.name, source: sourceOf({ target }), name: one })));
  const tests = all.filter(name => (!marked || marked.has(name)) && (chosen.length === 0 || chosen.some(one => fits(name, one))));
  return { name: target.name, source: relative(root, target.src_path), executable, folder: dirname(manifest_path), tests, ignored, others: all.length - tests.length, missing: marked ? marked.missing(all) : [] };
});
for (const source of only.keys()) if (!programs.some(one => one.source === source)) throw new Error(`Cargo built no program of tests from ${source}.`);
for (const { program, name } of untried) console.log(`Not tried: ${program} ${name} is no test that runs on this computer by itself.`);
const missing = programs.flatMap(one => one.missing);
// Those that somebody named, because one that is empty here would look like a pass.
const empty = programs.filter(one => one.tests.length === 0 && which.includes(one.name) && !flags.mac);
for (const { name } of empty) console.log(`Not tried: ${name} has no test that runs on this computer by itself.`);
/** Each test once, by the file of its program, because two crates can have a program of the same name. */
const all = programs.flatMap(program => program.tests.map(name => ({ program, name, is: `${program.name} ${name}`, key: `${program.source} ${name}` })));
// Each fills up to four demos with work, which is more than a computer can do for several of these beside the others.
const isDemo = ({ name }) => /(^|_)demo(_|$)/.test(name);
const verified = new Set(flags.part && [5, 20].includes(times) && flags.verified ? JSON.parse(flags.verified) : []);
const remaining = verified.size ? all.filter(test => !verified.has(digest(test.key))) : all;
const part = flags.part && readPart(`rust:${flags.part}`);
function copies() {
  if (part && times === 20) return rustRepeats(remaining, part);
  const mine = part ? share(remaining, part, { keyOf: one => one.key, alone: isDemo, secondsOf: one => secondsOfRust(one.is) }) : all;
  return mine.flatMap(one => Array.from({ length: times }, () => ({ ...one })));
}
const tests = copies();
const rankOf = ({ program, name }) => flags.only.findIndex((one) => {
  const [source, chosen] = one.split(" ");
  return source === program.source && (!chosen || fits(name, chosen));
});
if (end !== undefined) for (const test of tests) test.rank = rankOf(test);
// One that nobody has timed yet can be long. A computer that has timed none, such as each of GitHub's, goes by weights.json.
const isNew = Object.keys(before).length === 0, lasts = ({ is }) => before[is] ?? (isNew ? secondsOfRust(is) : Infinity);
tests.sort((a, b) => (a.rank ?? 0) - (b.rank ?? 0) || lasts(b) - lasts(a) || 0);

const from = performance.now();
const waiting = [...tests], running = new Map();
let stopped;
function signal(name, children = [...running.values()]) {
  for (const { pid } of children.filter(child => child.pid)) {
    try {
      process.kill(-pid, name);
    } catch (error) {
      if (error.code !== "ESRCH" && error.code !== "EPERM") throw error;
    }
  }
}
for (const name of ["SIGINT", "SIGTERM", "SIGHUP"]) {
  process.on(name, () => {
    stopped = name;
    waiting.length = 0;
    signal("SIGTERM");
    setTimeout(() => signal("SIGKILL"), 2000).unref();
  });
}
const begun = new Set();
/** Whether there is time for it as often as it has to run. Once it began, it also runs the other times. */
const hasTime = ({ is, rank }) => end === undefined || rank < flags.always || begun.has(is) || Date.now() + (before[is] ?? UNTIMED.rust) * 1000 * Math.ceil(times / atOnce) <= end;
function next() {
  const isBusy = [...running.keys()].some(isDemo);
  const at = waiting.findIndex(test => !(isBusy && isDemo(test)) && hasTime(test));
  if (at < 0) return undefined;
  begun.add(waiting[at].is);
  return waiting.splice(at, 1)[0];
}
async function work() {
  for (let test; (test = next());) await run(test);
}

function run(test) {
  const began = performance.now();
  // In a file, because something that a test leaves behind can hold a pipe open for good.
  const file = join(own, `${tests.indexOf(test)}.out`), out = openSync(file, "a");
  const { executable, folder } = test.program;
  const child = spawn(executable, ["--exact", test.name, "--show-output", ...(flags["by-hand"] ? ["--ignored"] : [])], {
    // In a group of its own, so that stopping it also reaches what it started.
    cwd: folder, stdio: ["ignore", out, out], detached: true,
    env: { ...process.env, CARGO_MANIFEST_DIR: folder, ORCHARD_OWN_PROGRAMS: own },
  });
  closeSync(out);
  running.set(test, child);
  const late = setTimeout(() => {
    test.isLate = true;
    signal("SIGKILL", [child]);
  }, limit * 1000);
  return new Promise((done) => {
    child.on("error", error => done(error.message));
    child.on("exit", (code, signal) => done(code ?? signal));
  }).then((ended) => {
    clearTimeout(late);
    running.delete(test);
    test.said = readFileSync(file, "utf8");
    rmSync(file);
    // A wrong name would pass too, with no test at all.
    test.passed = ended === 0 && !test.isLate && /^test result: ok\. 1 passed;/m.test(test.said);
    // Counted once, by the last line of all.
    test.said = test.said.replace(/^test result: .*\n(?![^]*^test result: )/m, "").trim();
    test.took = (performance.now() - began) / 1000;
    test.isCut = !test.passed && stopped !== undefined;
    // Its report comes last, and somebody can begin to repair this now.
    if (!test.passed && !test.isCut) console.log(`Failed just now: ${test.is}`);
    if (!test.passed) test.said += test.isCut ? `\nIt still ran after ${test.took.toFixed(1)} s, when ${stopped} came.` : test.isLate ? `\nIt did not end within ${limit} s, so it was stopped.` : `\nIt ended with ${ended}.`;
  });
}
await Promise.all(Array.from({ length: atOnce }, work));

const ran = tests.filter(test => test.took !== undefined);
for (const program of programs) {
  const its = ran.filter(test => test.program === program);
  // In the words of cargo, which others read.
  console.log(`     Running ${program.source} (${relative(root, program.executable)})`);
  for (const test of its) {
    if (!test.passed) console.log(`test ${test.name} ... FAILED`);
    const tells = test.passed && !flags.verbose ? test.said.split("\n").filter(line => line.includes("Not tried: ")).join("\n") : test.said;
    if (tells) console.log(`---- ${test.is} stdout ----\n${tells}`);
  }
}
const failed = ran.filter(test => !test.passed);
// Each part would count them again.
const ignored = part?.at > 1 ? [] : programs.flatMap(one => one.ignored.map(name => `${one.name} ${name}`));
const longest = ran.toSorted((a, b) => b.took - a.took).slice(0, 5);
console.log(`\nThe longest: ${longest.map(test => `${test.is} ${test.took.toFixed(1)} s`).join(", ")}`);
if (flags.verbose) for (const one of ignored) console.log(`---- ${one} ignored ----`);
const names = (some) => some.map(test => "    " + test.is).join("\n");
const [cut, wrong] = [failed.filter(test => test.isCut), failed.filter(test => !test.isCut)];
if (wrong.length > 0) console.log(`\nfailures:\n${names(wrong)}`);
if (stopped) console.log(`\n${stopped} stopped this. ${tests.length - ran.length} never began. These still ran:\n${names(cut)}`);
if (missing.length > 0) console.log(`\nMarked for a Mac, but no test that runs on this computer by itself:\n${missing.map(one => "    " + one).join("\n")}`);
/** Each once that found no time. One that somebody stopped is none of these. */
const late = stopped ? [] : [...new Map(waiting.map(test => [test.is, test])).values()];
if (late.length > 0) console.log(`\nNo time for ${late.length} tests:\n${names(late)}`);
const others = programs.reduce((all, one) => all + one.others, 0) + late.length * times;
const isGood = !stopped && missing.length === 0 && failed.length === 0 && all.length + (flags["by-hand"] ? 0 : empty.length + untried.length) > 0;
console.log(`\ntest result: ${isGood ? "ok" : "FAILED"}. ${ran.length - failed.length} passed; ${failed.length} failed; ${ignored.length} ignored; 0 measured; ${others} filtered out; finished in ${((performance.now() - from) / 1000).toFixed(2)}s`);
process.exitCode = isGood ? 0 : 1;
if (flags.write) {
  const files = Object.fromEntries(programs.map(program => [program.source, {
    ran: ran.filter(test => test.program === program).length,
    wrong: failed.filter(test => test.program === program).length,
    failed: [...new Set(failed.filter(test => test.program === program).map(test => test.name))],
  }]));
  // In one order, because Cargo names the programs as it built them, and each of GitHub's Macs builds them itself.
  // Without `isWhole` nobody can say of those that did not fail that they passed.
  writeFileSync(flags.write, JSON.stringify({ isWhole: !stopped && missing.length === 0, files, ...(flags.part && { share: { all: all.map(one => one.key).sort(), ran: ran.filter(test => !test.isCut).map(test => test.key), late: late.map(test => test.key), untried: [...new Set(ran.filter(test => test.passed && /Not tried: /.test(test.said)).map(test => test.is))] } }), ...(end !== undefined && { late: late.map(({ program, name, rank }) => ({ source: program.source, name, rank })), untried: untried.map(({ source, name }) => ({ source, name })) }) }));
}

if (!stopped) {
  const took = Object.fromEntries(ran.map(test => [test.is, Number(test.took.toFixed(2))]));
  const written = `${last}.${process.pid}`;
  try {
    mkdirSync(dirname(last), { recursive: true });
    writeFileSync(written, JSON.stringify({ ...before, ...took }));
    renameSync(written, last);
  } catch (error) {
    console.error(`How long each took could not be kept for the next time: ${error.message}`);
  }
}
