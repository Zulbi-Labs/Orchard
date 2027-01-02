// Tries single tests of a commit on one of GitHub's own computers, where it needs no place on yours. IT IS NO CHECK, whatever it says:
// it writes nothing at the commit, and only the label `check` can let a change merge.
//
//   node scripts/try.mjs --whole 123 [--mac]              the whole suite of the pull request joined with main
//   node scripts/try.mjs journeys/answer-once.rs                          a program of tests in Rust, by its first file
//   node scripts/try.mjs "journeys/one-tap.rs it_works" --times 5         one test in it, or with module::* all of a module
//   node scripts/try.mjs web/tests/browser/ask.spec.ts --project phone    a file of the page's tests, or in web/tests/host against a real Host
//   node scripts/try.mjs "scripts/merge.test.mjs nothing merges that"     the tests of a script, here those with these words in their name
//
// Several of one kind stand one after the other. --times plays each up to 20 times. --commit takes another commit than the last one here.
// The commit has to be at GitHub, and what nobody committed is not in it. A push to a branch without a pull request starts no check.
//
// Start it in the background and go on. It waits for a place, starts the try, waits for its end and then says in a few lines what failed.
// It ends with 0 if nothing failed, 1 if something did, 2 if it was asked for something wrong and 3 without a result, also if only one of
// several names fits no test. Checks have first claim on the computers, even after a try begins.
// docs/decisions/005-join.md has the reasons.
//
//   node scripts/try.mjs --waits    how many tries of this computer had to wait for checks, and how long
import { execFileSync, spawn } from "node:child_process";
import { appendFileSync, closeSync, mkdirSync, mkdtempSync, openSync, readFileSync, rmSync, statSync, utimesSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { setTimeout as pause } from "node:timers/promises";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { evidence } from "./github/repetitions.mjs";
import { take } from "./failed-pages.mjs";
import { askerOf, patientOf } from "./github/asks.mjs";
import { macBusy, placeFor, request } from "./github/whole.mjs";
import { logOf, plain } from "./github/logs.mjs";
import { outside } from "./lane.mjs";
import { EACH, isGroup, LINUX, MACS, OF_A_CHECK, PLACES, SINGLES, slots } from "./places.mjs";
import { TRUNK } from "./trunk.mjs";
import { count, failedTests, last, whyFailed } from "./what-ran.mjs";

const NO_CHECK = "This is no check and counts for no merge.";
class Refused extends Error {}
const refuse = (why) => { throw new Refused(why); };

/** What may be tried: the kinds, with how a file of each looks, and the names of the tests in it. */
const KINDS = {
  rust: [/^(journeys\/[\w-]+|crates\/[\w-]+\/(src|tests)(\/[\w-]+)+)\.rs$/, /^\w+(::\w+)*(::\*)?$/],
  page: [/^web\/tests\/browser\/[\w-]+\.spec\.ts$/],
  host: [/^web\/tests\/host\/[\w-]+\.spec\.ts$/],
  script: [/^scripts\/(github\/)?[\w-]+\.test\.mjs$/],
};
/** The words of a name in a page's or a script's test. pnpm hands them to a shell, in quotes, so whoever allows more here has to try that too. */
const WORDS = /^[\p{L}\p{N}][\p{L}\p{N} _,.:;'’()›#=/+%?!-]{0,199}$/u;
const PROJECTS = ["desktop", "phone"], MOST_FILES = 20, MOST_TIMES = 20;

/** Reads what somebody asks for, on their own computer and once more where it runs, because anybody who may write can send anything there. */
export function readWhat({ tests, times = 1, project, ...others }) {
  if (Object.keys(others).length > 0 || !Array.isArray(tests) || tests.length < 1 || tests.length > MOST_FILES) refuse(`Name 1 to ${MOST_FILES} files or tests.`);
  if (!Number.isInteger(times) || times < 1 || times > MOST_TIMES) refuse(`--times is a number from 1 to ${MOST_TIMES}.`);
  const all = tests.map((one) => {
    if (typeof one !== "string") refuse("A test is a text.");
    const [, file, name] = /^(\S+)(?: (.+))?$/.exec(one) ?? [], kind = Object.keys(KINDS).find(kind => KINDS[kind][0].test(file ?? ""));
    if (!kind) refuse(`${JSON.stringify(one)} is no file of tests that can be tried. The top of scripts/try.mjs shows which can.`);
    if (name !== undefined && !(KINDS[kind][1] ?? WORDS).test(name)) refuse(`${JSON.stringify(name)} is no name of a test that can be sent. For a page or a script a few plain words of it are enough.`);
    return { kind, file, name };
  });
  const [{ kind }] = all;
  if (all.some(one => one.kind !== kind)) refuse("One try has only tests of one kind: Rust, pages, pages against a real Host, or scripts.");
  if (project !== undefined && (!PROJECTS.includes(project) || !["page", "host"].includes(kind))) refuse(`--project is ${PROJECTS.join(" or ")}, and only for tests of a page.`);
  return { kind, tests: all, times, project };
}

const inPattern = (text) => text.replaceAll(/[\\^$.*+?()[\]{}|/]/g, "\\$&");
/** The commands of a try, each as a list and never as one text for a shell. `packages` is what Cargo says of the workspace. */
export function commandsOf({ kind, tests, times, project }, packages = []) {
  const files = [...new Set(tests.map(one => one.file))], node = process.execPath;
  if (kind === "script") return { install: [], build: [], play: files.flatMap((file) => {
    const its = tests.filter(one => one.file === file);
    return Array(times).fill([node, "--test", "--test-reporter=tap", ...(its.every(one => one.name) ? its.map(one => `--test-name-pattern=${inPattern(one.name)}`) : []), file]);
  }) };
  if (kind === "rust") {
    const which = files.map((file) => {
      const found = packages.flatMap(({ name, targets }) => targets.map(target => ({ crate: name, ...target }))).find(one => one.src_path.endsWith(`/${file}`) && ["lib", "bin", "test"].includes(one.kind[0]));
      return found ?? refuse(`Cargo has no program of tests that begins with ${file}. For a module name the first file and the module, such as "crates/core/src/lib.rs wait::*".`);
    });
    const chosen = [...new Set(which.flatMap(one => ["-p " + one.crate, { lib: "--lib", bin: "--bin " + one.name, test: "--test " + one.name }[one.kind[0]]]))].flatMap(one => one.split(" "));
    return { install: [], build: [["cargo", "test", "--no-run", "--locked", ...chosen, "--all-features"]],
      play: [[node, "scripts/rust-tests.mjs", "--limit", "600", "--times", String(times), ...tests.flatMap(one => ["--only", one.name ? `${one.file} ${one.name}` : one.file]), "--", ...chosen, "--all-features"]] };
  }
  // Playwright applies one grep to every file on its command line.
  const groups = Map.groupBy(files, file => {
    const names = tests.filter(one => one.file === file).map(one => one.name);
    return names.every(Boolean) ? names.map(inPattern).join("|") : "";
  });
  const build = kind === "host" ? [["cargo", "build", "--locked", "-p", "orchard-host", "--bins", "--examples"]] : [];
  if (groups.size > 1) build.push(["pnpm", "--dir", "web", "built"]);
  return { install: [["pnpm", "--dir", "web", "install", "--frozen-lockfile"]], build,
    play: [...groups].map(([grep, some]) => ["pnpm", "--dir", "web", kind === "host" ? "test:host" : "test:browser", ...some.map(file => file.slice("web/".length)), ...(grep ? ["--grep=" + grep] : []), ...(project ? [`--project=${project}`] : []), `--repeat-each=${times}`, "--reporter=list"]) };
}

/**
 * What was asked for and met no test, by what each command said. Node counts a file of which no name fits as one test that
 * passed, and nobody else says that one name of several is wrong.
 */
export function unmetOf({ kind, tests }, outputs) {
  const said = outputs.map(one => one.text).join("\n").replaceAll(/\x1b\[[\d;]*m/g, "");
  if (kind === "rust") return [...new Set([...said.matchAll(/^Not tried: (.+) (?:is|has) no test that runs on this computer by itself\.$/gm)].map(([, name]) => name))];
  const met = kind === "script" ? ({ file, name = "" }) => outputs.some(one => one.command.at(-1) === file && namesIn(one.text).some(its => !its.endsWith(file) && its.includes(name)))
    : ({ file, name = "" }) => [...said.matchAll(/^ +\S+ +\d+ (.*?(\S+\.spec\.ts):\d+:\d+ › .+)$/gm)].some(([, line, its]) => `/${file}`.endsWith(`/${its}`) && line.replaceAll(" › ", " ").toLowerCase().includes(name.toLowerCase()));
  return [...new Set(tests.filter(one => !met(one)).map(({ file, name }) => name ? `${file} ${name}` : file))];
}
const namesIn = text => [...text.matchAll(/^ *(?:not )?ok \d+ - (.+?)(?: # (?:SKIP|TODO)\b.*)?$/gm)].map(([, name]) => name.replaceAll(/\\([#\\])/g, "$1"));

const TRIED = "TRIED ";
/** On GitHub's computer: plays it and says in its last line how that ended. */
async function play() {
  const what = readWhat(JSON.parse(process.env.WHAT)), env = { ...outside(process.env), ORCHARD_HOST_IS_BUILT: "1" };
  // No test may have the job's token, nor words such as CI, which change what tools do.
  delete env.WHAT; delete env.COMMIT;
  const packages = what.kind === "rust" ? JSON.parse(execFileSync("cargo", ["metadata", "--format-version=1", "--locked", "--no-deps"], { encoding: "utf8", env, maxBuffer: 1 << 28 })).packages : [];
  const stages = commandsOf(what, packages), took = {};
  let report;
  if (what.times === 20 && what.kind !== "script" && stages.play.length === 1 && process.env.RUNNER_TEMP) {
    report = join(process.env.RUNNER_TEMP, "twenty.json");
    const command = stages.play[0];
    if (what.kind === "rust") command.splice(command.indexOf("--"), 0, "--part", "1/1", "--write", report);
    else {
      command[command.indexOf("--reporter=list")] = "--reporter=list,json";
      env.PLAYWRIGHT_JSON_OUTPUT_FILE = report;
    }
  }
  // Only a page with a stand-in. Each Playwright command clears its own output before it starts.
  let results;
  if (what.kind === "page" && process.env.GITHUB_OUTPUT && process.env.RUNNER_TEMP) {
    try {
      results = mkdtempSync(join(process.env.RUNNER_TEMP, "pages-"));
      stages.play.forEach((command, i) => {
        command.push(`--output=${join(results, "Browser-test-browser-" + (i + 1) + "-times")}`);
      });
    } catch { console.log("Could not prepare a folder for failed page tests."); }
  }
  // What a test says could look like an order to the runner. Until it hears this word, it takes none.
  const word = crypto.randomUUID();
  console.log(`::stop-commands::${word}`);
  let ended = { is: "tried" };
  for (const [stage, commands] of Object.entries(stages)) {
    const from = performance.now(), said = [], outputs = [];
    let code = 0;
    for (const [command, ...args] of commands) {
      const before = said.length;
      console.log(`\n== ${[command, ...args].join(" ")}`);
      code = await new Promise((done) => {
        const child = spawn(command, args, { env, stdio: ["ignore", "pipe", "pipe"] });
        for (const [out, to] of [[child.stdout, process.stdout], [child.stderr, process.stderr]]) out.on("data", (part) => { said.push(part); to.write(part); });
        child.on("error", error => done(error.message));
        child.on("close", (code, signal) => done(code ?? signal));
      }) || code;
      outputs.push({ command: [command, ...args], text: Buffer.concat(said.slice(before)).toString() });
      if (stage !== "play" && code !== 0) break;
      if (stage === "build" && command === "pnpm") env.ORCHARD_PAGE_IS_BUILT = "1";
    }
    took[stage] = Math.round((performance.now() - from) / 1000);
    const text = Buffer.concat(said).toString();
    if (stage === "play") {
      const { passed, failed, skipped } = count(text), names = [...new Set(failedTests(text))], unmet = unmetOf(what, outputs);
      const notTried = [...new Set(text.match(/^Not tried: .+$/gm))].filter(line => !unmet.some(one => line.startsWith(`Not tried: ${one} `)));
      const isNothing = passed + failed === 0 && /^Error: No tests found/m.test(text), empty = what.kind === "script" ? outputs.filter(one => namesIn(one.text).every(name => name.endsWith(one.command.at(-1)))).length : 0;
      ended = { is: "tried", passed: Math.max(0, passed - empty), failed, skipped, unmet, isNothing, code, tests: names.slice(0, 20), more: Math.max(0, names.length - 20), notTriedCount: notTried.length, notTried: notTried.slice(0, 5), why: code === 0 ? "" : whyFailed(text).text.slice(0, 2500) };
    } else if (code !== 0) {
      ended = { is: stage, why: whyFailed(text).text.slice(0, 2500) };
      break;
    }
  }
  if (results) {
    try {
      const folder = mkdtempSync(join(process.env.RUNNER_TEMP, "failed-"));
      const { taken, without } = take(results, folder, { isPublic: true });
      if (taken) appendFileSync(process.env.GITHUB_OUTPUT, `folder=${folder}\n`);
      if (without) console.log(`Could not keep ${without} files of failed page tests.`);
    } catch { console.log("Could not keep files of failed page tests."); }
  }
  // The job belongs to main. Give it the counts alone, never a test's words as Markdown.
  if (process.env.GITHUB_STEP_SUMMARY) {
    try { appendFileSync(process.env.GITHUB_STEP_SUMMARY, `## ${sayEnd(ended, process.env.COMMIT).title}\n`); }
    catch { console.log("Could not write the try summary."); }
  }
  if (report) {
    try { ended.proof = evidence(process.env.COMMIT, what, ended, JSON.parse(readFileSync(report, "utf8"))); }
    catch { console.log("No complete record of repeats."); }
  }
  // Before the word, because the words of a test in it can be an order too.
  console.log(`\n${TRIED}${JSON.stringify({ ...ended, took })}\n::${word}::`);
}

/** What a log of GitHub says of how a try ended, by its last such line. */
export const endOf = (log) => {
  // Not by a pattern, for which a line also ends at U+2028. That can stand in what a test said, and then an earlier line would count that a test printed.
  const line = log.split("\n").map(one => one.replace(/\r$/, "").replace(/^\S+Z /, "")).findLast(one => one.startsWith(`${TRIED}{`) && one.endsWith("}"));
  return line && JSON.parse(line.slice(TRIED.length));
};
const sayTime = seconds => seconds < 100 ? `${Math.round(seconds)} s` : `${(seconds / 60).toFixed(1)} min`;
/** The few lines that somebody reads, and what the script ends with. None of them may sound like a check that passed. */
export function sayEnd(end, commit) {
  const { code, text } = details(end, commit);
  return { code, text, title: headline(end, code) };
}
function details(end, commit) {
  const at = `at ${commit.slice(0, 7)} on a computer of GitHub`;
  if (!end) return { code: 3, text: `NO RESULT ${at}.` };
  if (end.is === "install") return { code: 3, text: `NO RESULT ${at}: the packages of the page did not arrive.\n${end.why}` };
  if (end.is === "build") return { code: 1, text: `DOES NOT BUILD ${at}.\n${end.why}` };
  const { passed, failed, skipped, unmet = [], isNothing, code, tests, more, notTried, why } = end, all = passed + failed;
  const left = `${unmet.length > 0 ? `\nNo test ran for these. Are the names right, and does this computer run them?\n${unmet.map(one => `  ${one}`).join("\n")}` : ""}${notTried.length > 0 ? `\n${notTried.join("\n")}` : ""}`;
  if (failed > 0 || code !== 0 && !(isNothing && all === 0)) return { code: 1, text: `FAILED ${at}: ${failed} of ${all}${tests.length > 0 ? `\n${tests.map(one => `  ${one}`).join("\n")}${more > 0 ? `\n  and ${more} more` : ""}` : `, and it ended with ${code}`}${left}\n\n${why}` };
  if (all === 0) return { code: 3, text: `NO RESULT ${at}: no test ran${skipped > 0 ? `, and ${skipped} were skipped` : ""}.${left}` };
  if (unmet.length > 0) return { code: 3, text: `NO RESULT for all that was asked ${at}: of ${all} others nothing failed. ${NO_CHECK}${left}` };
  return { code: 0, text: `Nothing failed ${at}: ${all} tried${skipped > 0 ? `, ${skipped} skipped` : ""}. ${NO_CHECK}${left}` };
}

function headline(end, code) {
  const title = "Try (no check) — ";
  if (end?.is === "build") return title + "build failed";
  if (code === 3) return title + "no result";
  const { passed, failed, skipped } = end;
  if (failed) return title + `${failed} failed, ${passed} passed, ${skipped} skipped`;
  if (code !== 0) return title + "test command failed";
  const missing = end.notTriedCount ?? end.notTried.length;
  if (missing) return title + `${passed} passed, ${missing} not tried${skipped ? `, ${skipped} skipped` : ""}`;
  return title + `all passed (${passed} passed, ${skipped} skipped)`;
}

export { OF_A_CHECK };
export const MOST = SINGLES;
/** GitHub gives at most five Macs at once for everybody, and they are among those places. One change uses all five. */
export const MOST_MACS = MACS, OF_A_MACS_PART = MACS;
/** After so many minutes GitHub cuts a try, as try.yml says. */
export const LIMIT = 20;
const isOf = name => run => run.path === `.github/workflows/${name}.yml` && run.status !== "completed";
/** How many computers a check may still want. Which parts come after its build shows only once they are there. One without a build lists it as skipped. */
export function wants(all, mergeGroup = false) {
  const jobs = all.filter(one => one.conclusion !== "skipped");
  const group = /^Group on Linux( again)? \/ /;
  if (mergeGroup || jobs.some(one => group.test(one.name) || one.name === "Review")) {
    const count = jobs.filter(one => one.status !== "completed").length;
    const building = jobs.some(one => group.test(one.name) && one.name.endsWith(" / Build") && one.status !== "completed");
    return !building && jobs.some(one => /^Group on Linux( again)? \/ (rust|host)/.test(one.name)) ? count : Math.max(count, LINUX);
  }
  const parts = jobs.filter(one => !["Check request", "Plan", "Build", "Result"].includes(one.name)), build = jobs.find(one => one.name === "Build");
  const isKnown = parts.some(one => /^(rust|host)/.test(one.name)) || !build && parts.length > 0;
  return isKnown ? jobs.filter(one => one.status !== "completed").length : OF_A_CHECK;
}
const placeOf = run => isOf("try")(run) && /in place (\d+)$/.exec(run.display_title)?.[1];
const isPlaying = job => job.status === "in_progress";
const isLinux = job => !job.labels?.some(label => label.startsWith("macos-"));
const isCheck = run => isGroup(run) || isOf("github")(run);
const waiting = (checks, now) => checks.flat().filter(job => job.status === "queued" && now - Date.parse(job.created_at) > 20_000).length;
/** A group can start its Macs after review. They share the same five places with all other Mac jobs. */
export const ofMacs = runs => runs.some(run => isGroup(run) || isOf("mac")(run) || isOf("whole")(run) && run.display_title?.includes(" with Mac in place ")) ? MOST_MACS : 0;
/** Which place a new try may take, or why there is none. `checks` has the Linux jobs of each check in run order. */
export function freePlace(runs, checks, ofMain = 0, now = Date.now()) {
  if (waiting(checks, now)) return { by: "checks", isFull: true, why: "a job of a check waits for a computer" };
  const tries = runs.filter(isOf("try")), taken = tries.map(placeOf), place = slots(MOST).find(one => !taken.includes(one));
  if (tries.length >= MOST || !place) return { by: "tries", why: `all ${MOST} places for tries are taken` };
  const macs = ofMacs(runs), whole = runs.filter(isOf("whole")).length * EACH, open = runs.filter(run => isCheck(run) && run.event !== "push");
  const need = checks.reduce((sum, jobs, at) => sum + wants(jobs, !!open[at] && isGroup(open[at])), ofMain + macs + whole);
  if (need + tries.length < PLACES) return { place };
  // A whole try's limit is not evidence that it has that many computers.
  const isFull = checks.flat().filter(isPlaying).length + ofMain + (runs.some(isOf("mac")) ? MOST_MACS : 0) + tries.length >= PLACES;
  return { by: "checks", isFull, why: `${checks.length} check${checks.length === 1 ? "" : "s"}${ofMain > 0 ? ` and a whole run of ${TRUNK}` : ""}${whole > 0 ? " and whole tries" : ""}${macs > 0 ? ` and ${macs} Macs` : ""} may want ${need} of GitHub's ${PLACES} computers` };
}
/** Yield one batch, youngest singles first. Give GitHub a moment to reassign places already released, without holding up the rest. */
export function makesRoom(runs, checks, ofMain = 0, now = Date.now(), occupied = () => EACH) {
  if (!runs.some(isGroup) && checks.length + (ofMain > 0 ? 1 : 0) < 2) return [];
  let short = waiting(checks, now);
  if (!short) return [];
  for (const run of runs) {
    if (run.conclusion !== "cancelled" || !run.updated_at || now - Date.parse(run.updated_at) >= EVERY) continue;
    if (run.path === ".github/workflows/try.yml") short--;
    if (run.path === ".github/workflows/whole.yml") short -= EACH;
  }
  const youngest = name => runs.filter(isOf(name)).filter(isPlaying).sort((a, b) => b.id - a.id);
  const chosen = youngest("try").slice(0, Math.max(0, short));
  short -= chosen.length;
  if (short <= 0) return chosen.map(run => run.id);
  const [first, second] = youngest("whole");
  if (first) chosen.push(first);
  // The younger whole try might still be building. Ask only when its actual size decides whether both must go.
  if (second && (short > EACH || occupied(first.id) < short)) chosen.push(second);
  return chosen.map(run => run.id);
}

const root = fileURLToPath(new URL("../", import.meta.url)), cache = join(homedir(), ".cache/orchard/tries");
const ask = (command, args) => execFileSync(command, args, { cwd: root, encoding: "utf8", timeout: 60_000, maxBuffer: 1 << 28, stdio: ["ignore", "pipe", "pipe"] });
/** How often a try looks, while there are enough questions. */
const EVERY = 30_000;
let asker;
/** The repository of this copy. Two copies on one computer can have different ones. */
function hereAt() {
  try {
    return ask("git", ["config", "--get", "remote.origin.url"]).trim();
  } catch {
    return "";
  }
}
/** Whoever holds the door says in each pause that they still live. */
const hub = () => asker ??= patientOf(askerOf(words => ask("gh", words), join(cache, "asked"), hereAt()), { every: EVERY, meanwhile: () => leaves?.stays() });
const get = path => hub().answered(its => its.get(path));
const A = "repos/{owner}/{repo}/actions", RUNS = `${A}/runs?per_page=100&exclude_pull_requests=true`;
const jobsOf = id => `${A}/runs/${id}/jobs?per_page=100`;
const toStop = (its, { runs, checks, ofMain }) => makesRoom(runs, checks, ofMain, Date.now(), id => its.get(jobsOf(id)).jobs.filter(isLinux).filter(isPlaying).length);
/**
 * Who runs now, asked in one question of `answered`, and with `isWhole` the jobs of the checks too, which costs one more question for each.
 * `isTight` says whether somebody may have stopped a try to make room. A branch that is older than the rule about
 * `main` here does that for a second run of it that only waits, and stops the tries of everybody.
 */
function look(its, isRunning, isWhole = true) {
  // Whoever wants a place or stops a try asks GitHub. For those that only wait for their end it is enough what one of them heard a moment ago.
  const get = (path, maxAge = EVERY) => its.get(path, { maxAge: isRunning ? maxAge : 0 });
  // The whole of `main` holds its own jobs back, so one that is "queued" lacks no computer. One that is "pending" waits for the run before it.
  const isMain = run => run.event === "push", isHeld = run => run.status === "pending";
  const { workflow_runs: runs } = get(RUNS), open = runs.filter(isCheck);
  const ofChecks = open.filter(run => !(isMain(run) && isHeld(run))), group = open.some(isGroup);
  const all = !isWhole || isRunning && !group && ofChecks.length < 2 ? [] : ofChecks.map(run => {
    const jobs = isHeld(run) ? [] : get(jobsOf(run.id), 2 * EVERY).jobs;
    // Giving up Linux cannot free a Mac. ofMacs reserves those places separately.
    return { run, jobs: isGroup(run) ? jobs.filter(isLinux) : jobs };
  });
  return { runs, checks: all.filter(({ run }) => !isMain(run)).map(one => one.jobs), ofMain: all.filter(({ run }) => isMain(run)).flatMap(one => one.jobs).filter(isPlaying).length, isTight: group || open.length > 1 };
}

const DOOR = join(cache, "door"), WAITS = join(cache, "waits.jsonl");
/**
 * Puts down what kept a try waiting, for whoever decides whether there are enough computers. `is` is "asks", "put off" once checks may want
 * all computers, "full" once they really had none left, "made room" for one, or "began" after so many seconds. So one that was killed while it waited is counted too.
 */
const note = (is, more = {}) => appendFileSync(WAITS, `${JSON.stringify({ at: Date.now(), of: process.pid, is, ...more })}\n`);
const putDown = new Set();
function putOff(isFull) {
  for (const is of isFull ? ["put off", "full"] : ["put off"]) {
    if (!putDown.has(is)) note(is);
    putDown.add(is);
  }
}
/** What the notes of a computer say together. A number of a process comes again some day, so each "asks" begins a new try. */
export function sayWaits(notes) {
  const tries = [], open = new Map();
  for (const { of, is, seconds } of notes) {
    if (is === "asks") tries.push(open.set(of, { made: 0 }).get(of));
    const one = open.get(of);
    // Somebody can take the file away while a try waits.
    if (!one) continue;
    if (is === "full") one.isFull = true;
    if (is === "put off") one.isPutOff = true;
    if (is === "made room") one.made++;
    // It begins again after it made room, and waited for that too.
    if (is === "began") one.seconds = (one.seconds ?? 0) + seconds;
  }
  if (tries.length === 0) return "Nobody tried anything on this computer yet.";
  const off = tries.filter(one => one.isPutOff), took = off.map(one => one.seconds).filter(one => one !== undefined).toSorted((a, b) => a - b), room = tries.filter(one => one.made > 0).length;
  return `Of ${tries.length} tries since ${new Date(notes[0].at).toISOString().slice(0, 16).replace("T", " ")} UTC, ${off.length} were put off because running checks may have wanted all ${PLACES} computers of GitHub, ${off.filter(one => one.isFull).length} of them while there was really none left`
    + `${took.length > 0 ? `. Those that began waited ${sayTime(took[Math.floor((took.length - 1) / 2)])} in the middle and ${sayTime(took.at(-1))} at most, all their waits together` : ""}. ${off.length - took.length} of them never began or still wait. ${room} had to make room for a check after they began.`;
}

/** Only one of a computer asks GitHub for a place, because all of them share the same number of questions in an hour. */
async function door(file = DOOR) {
  for (;;) {
    try {
      const at = openSync(file, "wx");
      writeFileSync(at, String(process.pid));
      closeSync(at);
      const isOurs = () => readOr(file).split(" ")[0] === String(process.pid);
      return Object.assign(() => { if (isOurs()) rmSync(file, { force: true }); }, { stays: () => { if (isOurs()) utimesSync(file, new Date(), new Date()); } });
    } catch (error) {
      if (error.code !== "EEXIST") throw error;
    }
    const [pid, by] = readOr(file).split(" ");
    // Whoever asks writes there at each look. A number can belong to another program by now, or never have come.
    if (Number(pid) > 0 && !isAlive(Number(pid)) || Date.now() - lastWritten(file) > 5 * 60_000) rmSync(file, { force: true });
    // Whoever stands behind one that waits for checks waits for them too.
    else if (["checks", "full"].includes(by)) putOff(by === "full");
    await pause(file === DOOR ? 3000 : 200);
  }
}
const readOr = (file) => {
  try {
    return readFileSync(file, "utf8");
  } catch {
    return "";
  }
};
const lastWritten = file => statSync(file, { throwIfNoEntry: false })?.mtimeMs ?? Date.now();
function isAlive(pid) {
  try {
    return process.kill(pid, 0);
  } catch (error) {
    return error.code === "EPERM";
  }
}

let started, leaves;
/** Not for long, because somebody can wait for this script to end. */
async function stop(id) {
  for (let left = 3; left > 0; left--) {
    try {
      return ask("gh", ["api", "--method", "POST", `${A}/runs/${id}/cancel`]);
    } catch {
      await pause(2000);
    }
  }
}
async function start(commit, what, order) {
  const from = Date.now();
  leaves = await door();
  try {
    for (let told; ;) {
      await hub().questions();
      // If GitHub refuses the order, others can have the place by the next time, so it looks again as well.
      const { place, why, by, isFull, id } = await hub().answered(async (its) => {
        const seen = look(its, false), { runs, checks, ofMain } = seen;
        const perhaps = order.lostAt;
        const free = freePlace(perhaps ? runs.filter(run => placeOf(run) !== perhaps) : runs, checks, ofMain);
        await Promise.all(toStop(its, seen).map(stop));
        if (!free.place) return free;
        const place = perhaps ?? free.place;
        let said;
        try {
          said = its.send("--method", "POST", `${A}/workflows/try.yml/dispatches`, "-f", `ref=${TRUNK}`, "-F", "return_run_details=true", "-f", `inputs[commit]=${commit}`, "-f", `inputs[what]=${JSON.stringify(what)}`, "-f", `inputs[place]=${place}`);
        } catch (error) {
          if (!/HTTP 4\d\d/.test(error.stderr ?? "")) order.lostAt = place;
          throw error;
        }
        if (!said?.workflow_run_id) throw Object.assign(new Error("GitHub took the order and does not say which run it is."), { isOver: true });
        return { place, id: said.workflow_run_id };
      });
      if (place) {
        started = id;
        note("began", { seconds: Math.round((Date.now() - from) / 1000) });
        // Whoever looks next has to see it.
        while (!(await get(RUNS)).workflow_runs.some(run => run.id === id)) await pause(2000);
        return id;
      }
      if (by === "checks") putOff(isFull);
      writeFileSync(DOOR, `${process.pid} ${isFull ? "full" : by}`);
      if (why !== told) console.log(`Waits: ${told = why}.`);
      await hub().untilNext();
    }
  } finally {
    leaves();
  }
}

/** Share a poll even when several scripts wake together. GitHub can still list a run as playing just after it accepted a cancellation. */
export async function watch(its, id, withJobs, folder, cancel) {
  const release = await door(join(folder, "watch")), last = join(folder, "stopped");
  try {
    const { runs, checks, ofMain, isTight } = look(its, true, withJobs);
    const mine = runs.find(run => run.id === id) ?? its.get(`${A}/runs/${id}`);
    const [at, ...ids] = readOr(last).split(" ").map(Number);
    const pending = Date.now() - at < EVERY ? ids : [];
    if (mine.status === "completed" || !makesRoom(runs, checks, ofMain).some(one => !pending.includes(one))) return { mine, isTight, stopped: [] };
    const stopped = toStop(its, look(its, false)).filter(one => !pending.includes(one));
    if (stopped.length) {
      await Promise.all(stopped.map(cancel));
      writeFileSync(last, [Date.now(), ...stopped].join(" "));
    }
    return { mine, isTight, stopped };
  } finally {
    release();
  }
}

/**
 * Waits for its end. `undefined` if it lost its place: to a check, or to another try before it began. Whichever script sees first that
 * a check needs computers makes room, because the scripts of the tries in its way can be gone.
 */
async function wait(id, whole = false) {
  let wasTight = false, gaveWay = false;
  for (let at = 0; ; at++) {
    await hub().untilNext();
    const { isTight, mine, stopped } = await hub().answered(its => watch(its, id, at % 2 === 0, cache, stop));
    gaveWay ||= stopped.includes(id);
    wasTight ||= isTight;
    if (mine.status === "completed") {
      if (whole || mine.conclusion !== "cancelled") return mine;
      const { jobs: [job] } = await get(`${A}/runs/${id}/jobs`), hasBegun = job?.steps?.length > 0;
      // GitHub calls it cancelled too if it cut one at its limit, or somebody did by hand.
      if (hasBegun && !gaveWay && (!wasTight || Date.parse(job.completed_at) - Date.parse(job.started_at) > (LIMIT - 1) * 60_000)) return mine;
      if (hasBegun) note("made room");
      return started = undefined;
    }
  }
}

async function whole(number, mac) {
  await hub().questions();
  const launched = await hub().answered(its => {
    const get = path => its.get("repos/{owner}/{repo}/" + path);
    let head;
    try {
      head = request(number, get);
    } catch (error) {
      if (error.stderr !== undefined) throw error;
      throw Object.assign(new Refused(error.message), { isOver: true });
    }
    const place = placeFor(its.get(RUNS).workflow_runs, mac);
    if (!place || mac && macBusy(get)) return;
    try {
      // A lost dispatch answer might already have started a whole run. Never send it again automatically.
      const answer = its.send("--method", "POST", A + "/workflows/whole.yml/dispatches", "-f", "ref=" + TRUNK, "-F", "return_run_details=true",
        "-f", "inputs[number]=" + number, "-f", "inputs[head]=" + head, "-f", "inputs[place]=" + place, "-f", "inputs[mac]=" + mac);
      if (!answer?.workflow_run_id) throw new Error("GitHub did not name the run.");
      return { id: answer.workflow_run_id, head };
    } catch (error) { throw Object.assign(error, { isOver: true }); }
  });
  if (!launched) return end(3, "No spare places for a whole try. Ask again later.");
  const { id, head } = launched;
  const url = A + "/runs/" + id;
  let run = await get(url);
  console.log(`Whole try of #${number} at ${head.slice(0, 7)}: ${run.html_url}. ${NO_CHECK}`);
  if (run.status !== "completed") run = await wait(id, true);
  if (run.conclusion === "cancelled") return end(3, "NO RESULT. The whole try was cancelled. Ask again later.");
  const { jobs } = await get(url + "/jobs?per_page=100"), report = jobs.find(job => job.name === "Whole report");
  const log = report && report.conclusion !== "skipped" ? await hub().answered(() => logOf(words => ask("gh", words), report.id), true) : "";
  const record = log.split("\n").map(one => one.replace(/\r$/, "").replace(/^\S+Z /, "")).findLast(one => one.startsWith("WHOLE {") && one.endsWith("}"));
  if (!record) return end(3, "NO RESULT. See " + jobs.filter(job => !["success", "skipped"].includes(job.conclusion)).map(job => job.name).slice(0, 4).join(", ") + " in the run.");
  const { commit, code, lines } = JSON.parse(record.slice("WHOLE ".length));
  if (code === 0 && run.conclusion !== "success") return end(3, "NO RESULT. A job did not finish successfully.");
  end(code, [`Joined commit ${commit}`, ...lines].join("\n"));
}

async function main() {
  const { values: flags, positionals: tests } = parseArgs({ allowPositionals: true, options: { whole: { type: "string" }, mac: { type: "boolean" }, play: { type: "boolean" }, times: { type: "string" }, project: { type: "string" }, commit: { type: "string" }, waits: { type: "boolean" } } });
  if (flags.whole !== undefined || flags.mac) {
    if (!/^[1-9]\d*$/.test(flags.whole) || tests.length || Object.keys(flags).some(key => !["whole", "mac"].includes(key))) refuse("Use --whole <number> [--mac].");
    return whole(flags.whole, !!flags.mac);
  }
  if (flags.play) return play();
  if (flags.waits) return console.log(sayWaits(readOr(WAITS).split("\n").filter(Boolean).map(line => JSON.parse(line))));
  const what = { tests, ...(flags.times !== undefined && { times: Number(flags.times) }), ...(flags.project !== undefined && { project: flags.project }) }, { tests: its } = readWhat(what);
  const commit = ask("git", ["rev-parse", "--verify", `${flags.commit ?? "HEAD"}^{commit}`]).trim(), began = Date.now();
  for (const { file } of its) {
    try {
      ask("git", ["cat-file", "-e", `${commit}:${file}`]);
    } catch {
      refuse(`${file} is not in ${commit.slice(0, 7)}.`);
    }
  }
  await get(`repos/{owner}/{repo}/git/commits/${commit}`).catch((error) => {
    if (!/HTTP 4(04|22)/.test(error.stderr ?? "")) throw error;
    refuse(`GitHub does not have ${commit.slice(0, 7)}. Push it first. A branch without a pull request gets no check by that.`);
  });
  const open = ask("git", ["status", "--porcelain"]).trim();
  if (open && !flags.commit) console.log("What nobody committed here is not in it.");
  mkdirSync(cache, { recursive: true });
  note("asks");
  for (const name of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(name, async () => {
    leaves?.();
    if (started) await stop(started);
    process.exit(3);
  });

  // A lost order can still run even if its replacement was cancelled. GitHub lets only one run in that place.
  const order = {};
  let run;
  for (let left = 3; !run; left--) {
    if (left === 0) return end(3, "NO RESULT: three times something else needed the computer.");
    const id = await start(commit, what, order);
    console.log(`Tries ${commit.slice(0, 7)}: https://github.com/${(await get(`${A}/runs/${id}`)).repository.full_name}/actions/runs/${id}`);
    run = await wait(id);
    if (!run) console.log("It lost its place, most likely to a check, and waits for one again.");
  }
  const { jobs: [job] } = await get(`${A}/runs/${run.id}/jobs`), log = await hub().answered(() => logOf(words => ask("gh", words), job.id), true), file = join(cache, `${run.id}.log`);
  writeFileSync(file, log);
  // The last line of one that was cut can be the words of a test.
  const ended = job.conclusion === "success" ? endOf(log) : undefined, { code, text, title } = sayEnd(ended, commit), seconds = (one, other) => (Date.parse(other) - Date.parse(one)) / 1000;
  const wrong = code === 3 && job.conclusion !== "success" ? `\n${job.steps.find(step => !["success", "skipped"].includes(step.conclusion))?.name ?? "It"} ended with "${job.conclusion}".\n${last(log.replaceAll(/^\S+Z /gm, ""), 10)}` : "";
  const took = Object.entries(ended?.took ?? {}).filter(([, one]) => one > 0).map(([name, one]) => `${name} ${sayTime(one)}`);
  end(code, `${title}\n${text}${wrong}\n\nIn ${sayTime((Date.now() - began) / 1000)}, of which waiting ${sayTime(seconds(new Date(began), job.started_at))}, tools ${sayTime(job.steps.filter(step => step.name !== "Try").reduce((sum, step) => sum + (seconds(step.started_at, step.completed_at) || 0), 0))}${took.map(one => `, ${one}`).join("")}. All of it: ${file}`);
}
function end(code, text) {
  // The words of a try come out of JSON, where the log had such characters only by their number.
  console.log(plain(text));
  process.exitCode = code;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  try {
    await main();
  } catch (error) {
    if (error instanceof Refused || error.code?.startsWith?.("ERR_PARSE_ARGS")) end(2, error.message);
    // On GitHub's computer the job itself fails then. Here nobody may take it for a test that failed.
    else if (process.argv.includes("--play")) throw error;
    else {
      if (started) await stop(started);
      end(3, `NO RESULT, because this script could not go on: ${error.stderr?.trim() || error.stack}`);
    }
  }
}
