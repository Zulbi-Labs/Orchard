// Runs the checks side by side and ends with a list of all of them.
//
//   node scripts/check.mjs                    everything that needs no browser
//   node scripts/check.mjs --changed [base]   only what the changes since `base` need
//   node scripts/check.mjs --quick [base]     only what is likeliest to break by them, and what guards what they touch, in ten minutes, see budget.mjs
//   node scripts/check.mjs --mac              what can differ on a Mac, on a Mac. Linux has the rest, see on-a-mac.mjs
//   --strict <areas>                          with --quick, also all that guards these, see strict.mjs. By itself it takes those that the files need
//   --browser                                 also the browser tests that belong to it
//   --list                                    only says what would run and what not
//   --verbose                                 also the output of what passed, and all of what failed
//
// On computers of GitHub a quick check, all of it with --browser and the Mac's part run divided, see github/parts.mjs:
//   --plan <file>     runs nothing, and puts down all steps and how long their tests take
//   --row             with a divided whole run, also repeat what changed since origin/main and try failures twenty times
//   --part <part>     runs only this part of it, such as rust:2/5, without a limit of time but for the repeats
//   --tell <file>     puts down what this part ran, and of what
//
// New and changed tests run several times, see repeat.mjs. In a whole check a test that failed runs again beside itself
// once all else has ended, and the end says what is real, see chance.mjs. With all of it or the Mac's part:
//   --write <file>    puts down what passed and what failed, and on which commit it ran
//   --after <file>    such a result of an earlier commit. What passed there and nothing since can reach runs no more.
//   --joint           several pull requests are joined here, and a test may have failed once by chance
//   --repeated <file> their heads that had a good check of their own, which has repeated what they bring
//   --known <file>    the tests that did so before. Without it none may.
import { execFileSync, spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, globSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { availableParallelism, constants, homedir, loadavg, release } from "node:os";
import { join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { ALWAYS, CHANGED, costsOfRust, fitting, GUARD, keepTimes, keyOfPage, listPages, NEAREST, secondsLeft, shortestFirst, staysInOneWorker, testList, testsInReport, timesOfPages, timesOfRust, UNTIMED } from "./budget.mjs";
import { chromeOnly, cleanPages, remainingPages } from "./github/repetitions.mjs";
import { divisionFor, layout } from "./github/divisions.mjs";
import { isDivided, readPart, secondsOfRust, secondsOfStep, share, WEIGHTS } from "./divide.mjs";
import { heldBy, judge as judgeFailures, keyOf, LIMITS, MOST_TRIED, ROW_TRIES, touches, TRIES, verdict } from "./chance.mjs";
import { brief, firstWrong } from "./first-wrong.mjs";
import { ALSO_ON_A_MAC, buildOf, hasTest, markedPrograms, needsAMac, taggedRuns, unmarked } from "./on-a-mac.mjs";
import { nearest, touched } from "./nearest.mjs";
import { EVERY_TIME, GUARDS_OF_PAGE, guardsOf, hostTestsThatSay, needsTheService, SLOW, testsOfHost } from "./quick.mjs";
import { byHow, changedPageTests, changedRustTests, eachChanged, repeatsOfJoining, testsOfPages, worth } from "./repeat.mjs";
import { testsWith } from "./rust-files.mjs";
import { changedFiles, EVERY_KIND, EVERY_SPEC, MACS_PART, needsNoTest, reaches, reachesAll, reachesProgram, READS_THE_PAGE, runsAnyway, whatToCheck } from "./what-to-check.mjs";
import { AREAS, changesOf, guardsOfAreas, hostTestsOfAreas, insideOf, saidStrict, toGuard, whyStrict } from "./strict.mjs";
import { ORIGINS, TRUNK } from "./trunk.mjs";
import { AGAIN, failedTests, ofFailed, ONLY_AT_GITHUB, saidBy, saysNoTest, WHOLE_FILE } from "./what-ran.mjs";

const cwd = fileURLToPath(new URL("../", import.meta.url));
const ON_A_MAC = "mise exec -- node scripts/check.mjs --mac";
const ask = (command, ...args) => execFileSync(command, args, { cwd, encoding: "utf8", maxBuffer: 1 << 28 });

const { values: flags, positionals } = parseArgs({
  allowPositionals: true,
  options: { row: { type: "boolean" }, strict: { type: "string" }, changed: { type: "boolean" }, quick: { type: "boolean" }, mac: { type: "boolean" }, browser: { type: "boolean" }, list: { type: "boolean" }, verbose: { type: "boolean" },
    after: { type: "string" }, write: { type: "string" }, joint: { type: "boolean" }, known: { type: "string" }, repeated: { type: "string" },
    plan: { type: "string" }, part: { type: "string" }, tell: { type: "string" } },
});
const part = flags.part && readPart(flags.part);
/** One change against its base, and not all that is there. */
const isBranch = Boolean(flags.changed || flags.quick);
if (flags.row && (isBranch || !flags.browser || !(flags.plan || part)) || positionals.length > (isBranch ? 1 : 0) || flags.changed && flags.quick || flags.strict !== undefined && !flags.quick || flags.mac && (isBranch || flags.browser)
  || (flags.plan || flags.part) && !flags.mac && (!flags.browser || flags.changed) || Boolean(flags.part) !== Boolean(flags.tell) || flags.plan && flags.part
  || (flags.after || flags.write || flags.joint || flags.known || flags.repeated) && (isBranch || !flags.mac && !flags.browser)) {
  console.error("Usage: node scripts/check.mjs [--changed [base] | --quick [base] [--strict <areas>]] [--browser] [--list] [--verbose], or on a Mac: node scripts/check.mjs --mac [--list] [--verbose]\nWith --mac, or with --browser for all of it, also --after <file>, --write <file>, --joint, --known <file> and --repeated <file>\nWith --mac or with --browser, but not with --changed, also --plan <file>, or --part <part> --tell <file>");
  process.exit(2);
}
/** These tests make units in the systemd of whoever runs them. github/parts.mjs says if that is a computer which GitHub throws away. */
if (part?.kind === "service" && process.env.ORCHARD_AT_GITHUB !== "1") {
  console.error("Only a computer that GitHub throws away plays Orchard as a service as a part of a check, because its tests make units in the systemd of whoever runs them.");
  process.exit(2);
}
const isMac = process.platform === "darwin";
if (flags.mac && !isMac) {
  console.error("Only a Mac can run the Mac's part.");
  process.exit(2);
}

// Under WSL, Ubuntu's disk is a file that grows on C:, and Linux does not see when that one is full.
for (const disk of [cwd, "/mnt/c"]) {
  if (disk !== cwd && !(/microsoft/i.test(release()) && existsSync(disk))) continue;
  // Not Node's statfs: it leaves out the unit that Linux counts in, and said 256 times too much of a folder shared with a container.
  const free = ask("df", "-Pk", disk).match(/\s(-?\d+)\s+\d+%\s/)?.[1] / 2 ** 20;
  if (free >= 25) continue;
  const help = disk === cwd ? "Run node scripts/tidy.mjs to see what can go." : "Clearing files in Ubuntu gives nothing back to Windows until its owner compacts the disk of WSL.";
  console.error(`Only ${Math.floor(free)} GB free${disk === cwd ? "" : " on C:"}. ${free < 10 ? "Checks need at least 10 GB." : "Aim for 25 GB."} ${help}`);
  if (free < 10) process.exit(73);
}

let compared, since;
const { packages, target_directory } = JSON.parse(ask("cargo", "metadata", "--format-version=1", "--locked", "--no-deps"));
const uses = Object.fromEntries(packages.map(p => [p.name, p.dependencies.filter(d => d.path).map(d => d.name)]));
const files = flags.mac ? [] : isBranch ? filesSince(positionals[0]) : ["everything"];
const needOf = (files, needsAMac) => whatToCheck(files, uses, file => testsWith(cwd, packages, file), needsAMac);
const need = needOf(files, file => needsAMac(cwd, packages, file, [now(file), before(file)]));
/** Whether this run has the Mac's part, by itself or beside what the changes need. */
const withMac = flags.mac || isMac && flags.changed && need.mac.length > 0;
/** Whether the change itself asks for the tests of merge.mjs, and not only the Mac's part. */
const isJoinTouched = need.join;
if (withMac) Object.assign(need, MACS_PART);
const macWants = isBranch && need.mac.length > 0 && `Because of ${need.mac.slice(0, 5).join(", ")}${need.mac.length > 5 ? ` and ${need.mac.length - 5} more` : ""}`;
/** The areas of strict.mjs that this quick check runs all of: by the files, and by what somebody said. */
const why = whyStrict(flags.quick ? changesOf(cwd, since) : []), asked = saidStrict(`Strict: ${flags.strict ?? "no"}`);
const strict = AREAS.filter(one => why[one].length > 0 || asked.includes(one));
/** All of it with the browser tests, divided over several computers. */
const isDividedWhole = flags.browser && !flags.quick && Boolean(flags.plan || part);
const guarded = toGuard(why, asked), hasNoLimit = guarded.length > 0 || Boolean(part);
const long = !flags.quick && (withMac || need.killed || need.rust.length === packages.length);
if (isBranch) {
  const { unknown } = need;
  if (long) {
    const why = unknown.length > 0 ? `Everything runs, because nobody said what these need: ${unknown.slice(0, 5).join(", ")}`
      : withMac ? "This runs the Mac's part, which takes minutes"
      : need.killed ? "This runs killed-host, which takes minutes" : "This runs the tests of every crate";
    console.log(`${why}. It is no short job, so it belongs behind the lock for heavy ones, see AGENTS.md.`);
  }
  console.log(compared);
  if (strict.length > 0) console.log(`This change is strict, so ${[guarded.length > 0 && `all that guards ${guarded.join(", ")} runs, however long it takes`, strict.length > guarded.length && `of the scripts that decide what merges their own tests run`].filter(Boolean).join(", and ")}: ${strict.map(one => `${one} because of ${why[one].slice(0, 3).join(", ") || "what somebody said"}${why[one].length > 3 ? ` and ${why[one].length - 3} more` : ""}`).join("; ")}.`);
  if (macWants) console.log(withMac ? `${macWants}, this also runs the Mac's part.` : `${macWants}, this change also needs the Mac's part, which only a Mac can run: ${ON_A_MAC}`);
}

function now(file) {
  return existsSync(join(cwd, file)) ? readFileSync(join(cwd, file), "utf8") : "";
}
/** Whoever takes a mark or a part for a Mac away has to try that there too. */
function before(file) {
  try {
    return execFileSync("git", ["show", `${since}:${file}`], { cwd, encoding: "utf8", maxBuffer: 1 << 28, stdio: ["ignore", "pipe", "ignore"] });
  } catch {
    return "";
  }
}

function filesSince(given) {
  const refuse = (why) => {
    console.error(why);
    process.exit(2);
  };
  const known = (name) => {
    try {
      return ask("git", "rev-parse", "--verify", "--quiet", name + "^{commit}").trim();
    } catch {
      return undefined;
    }
  };
  const base = given ?? [ORIGINS, `refs/heads/${TRUNK}`].find(known);
  if (!base || !known(base)) refuse(`There is no commit ${base ?? `origin/${TRUNK} or ${TRUNK}`} to compare with. Name one after --${flags.quick ? "quick" : "changed"}.`);
  try {
    since = ask("git", "merge-base", base, "HEAD").trim();
  } catch {
    refuse(`This copy knows no commit that it shares with ${base}. Fetch more of its history, or name another one after --changed.`);
  }
  const files = changedFiles(cwd, since);
  if (files.length === 0) refuse(`Nothing differs from ${base}, so there is nothing to check. Name what to compare with after --changed.`);
  compared = `${files.length} files differ from ${since.slice(0, 7)}, where this left ${base}.`;
  return files;
}

const leftOut = [];
const steps = [];
/**
 * `after` names steps that have to pass first.
 * `alone` waits until nothing else runs. `parts` is what a result names: the step itself, or each file of tests in it.
 * `only` makes the command for some of them. `isBrief` ones take seconds, so they begin first. `last` ones begin only once
 * all others have passed, which in a divided lane are those of its side. In a quick check `budget` says what of a step may
 * be left out if time is short: `wants` names tests of Rust with their ranks, and `rankOf` ranks each page test of `folder`.
 */
const step = (name, command, { after = [], ...more } = {}) => steps.push({ name, command, after: [...after], parts: [{ name, reached: need => reaches(need, name) }], ...more });
/** Tests that run several times. They count until their file changes again, and only for exactly these. */
const repeated = ({ file, tests, times }) => ({ name: `${[file, ...tests.map(one => one.split(/ |(?<=\.ts):/)[1]).filter(Boolean)].join(" ")}, ${times} times`, file, reached: (_, files) => files.includes(file) });
/**
 * Where lane.mjs gives each side processors of its own, the page tests run beside everything else, and `alone` counts
 * within a side. The page is built once before both, because a Host reads its files while it starts. The page tests against
 * a real Host belong to neither: the side that is free first takes them, so that none stands idle while the other has work.
 */
const { ORCHARD_PAGES_ON: pagesOn, ORCHARD_OTHERS_ON: othersOn, ORCHARD_IN_LANE: isInLane, ORCHARD_AT_GITHUB: _, DIVISION: selected, VERIFIED, PROFILE, COMPARE, ...outside } = process.env;
const isSplit = Boolean(flags.browser && pagesOn && othersOn);
const countOf = (range) => range.split("-").reduce((from, to) => to - from + 1);
const isOfPages = one => one.isPlaywright && !one.name.startsWith("Browser: test:host") || one.name === "Web";
const isOfNone = one => isSplit && one.name.startsWith("Browser: test:host");
const sideOf = one => one.side ?? (isOfPages(one) ? pagesOn : othersOn);
/** The side that has begun and ended all of its own that may come before this one. */
const freeFor = one => [othersOn, pagesOn].find(side => steps.every(other =>
  isOfNone(other) ? !(running.has(other) && other.side === side) : sideOf(other) !== side || other.last && !one.last || other.is && !running.has(other)));
const reports = join(target_directory, "check");
/** Whether something lies in a folder. One that nobody can read has nothing to show, and no reason to end the check. */
const hasSome = (folder) => {
  try {
    return readdirSync(folder).length > 0;
  } catch {
    return false;
  }
};
/** A short name stays as it is. A long one ends with a number of its own, so that two that begin alike stay apart. */
const fileOf = (name) => {
  const plain = name.replaceAll(/[^\w-]+/g, "-");
  return plain.length <= 120 ? plain : `${plain.slice(0, 100)}-${createHash("sha256").update(name).digest("hex").slice(0, 12)}`;
};
const reportOf = name => join(reports, fileOf(name) + ".json");
const python = ["uv", "run", "--python", "3.13.12"];

const isBrief = true;
step("Repository", [process.execPath, "scripts/check-repo.mjs"], { isBrief });
step("Format", ["cargo", "fmt", "--all", "--", "--check"], { isBrief });
if (flags.quick && !files.some(file => file.startsWith("scripts/"))) leftOut.push("The tests of the scripts that choose what runs");
else step("Script: choice", [process.execPath, "--test", "scripts/budget.test.mjs", "scripts/first-wrong.test.mjs", "scripts/nearest.test.mjs", "scripts/on-a-mac.test.mjs", "scripts/repeat.test.mjs", "scripts/quick.test.mjs", "scripts/strict.test.mjs", "scripts/guards.test.mjs", "scripts/chance.test.mjs", ...(flags.mac ? [] : ["scripts/check.test.mjs"])]);

// With half as many again it took 226 s and not 243 s on 16 cores, but some tests then came too late.
const most = process.env.RUST_TEST_THREADS ? 3 * process.env.RUST_TEST_THREADS : isSplit ? countOf(othersOn) : long ? availableParallelism() : 9;
const rustTests = (name, ...args) => [process.execPath, "scripts/rust-tests.mjs", "--at-once", String(most), "--write", reportOf(name), ...(flags.verbose ? ["--verbose"] : []), ...args];
/** Each program of tests as a part of a step. */
const programParts = (programs) => programs.map(one => ({ name: one.source, file: one.source, program: one, reached: need => reachesProgram(need, one) }));
const allPrograms = packages.flatMap(({ name, targets }) => targets.filter(hasTest)
  .map(target => ({ crate: name, target: target.name, kind: target.kind[0], source: relative(cwd, target.src_path) })));
const chosenPrograms = parts => parts.flatMap(one => ["--only", one.name]);

const profile = flags.row && PROFILE, repeatCount = profile ? 20 : 5;
const verified = new Set(flags.row && VERIFIED ? JSON.parse(VERIFIED) : []);
const repeats = { rust: [], pages: [] };
const changedKinds = new Set();
let nearby = [];
if (isBranch || flags.row || flags.joint && !flags.mac) {
  since ??= profile && COMPARE || ask("git", "merge-base", ORIGINS, "HEAD").trim();
  const changed = flags.row ? changedFiles(cwd, since) : files;
  const some = isBranch || flags.row ? changed.map(file => ({ file, rust: changedRustTests(cwd, packages, [since], file), page: changedPageTests(cwd, [since], file), each: eachChanged(cwd, packages, [since], file) }))
    : repeatsOfJoining(cwd, packages, since, flags.repeated ? JSON.parse(readFileSync(flags.repeated, "utf8")) : [], changedFiles(cwd, since));
  for (const { file, rust, page, each } of some) {
    if (rust.length) changedKinds.add("rust");
    if (page.length) changedKinds.add(file.split("/")[2]);
    if (rust.length > 0) repeats.rust.push({ file, tests: rust, times: repeatCount, each });
    if (page.length > 0) repeats.pages.push({ file, tests: page, times: profile ? 20 : 10, each });
  }
  const missed = some.filter(one => one.missed?.length > 0), isWholeFile = place => /(\.ts|\*)$/.test(place);
  if (missed.length > 0) {
    leftOut.push(`NOT REPEATED, so played once: ${missed.reduce((all, one) => all + one.missed.filter(place => !isWholeFile(place)).length, 0)} new or altered tests. The checks of their pull requests did not repeat all they bring, and they are too many for this one. By file:`,
      ...missed.map(one => `  ${one.file}: ${one.missed.map(place => isWholeFile(place) ? "and any that this could not read" : place.split(/ |(?<=\.ts):/)[1]).join(", ")}`));
  }
  if (isBranch || flags.row) nearby = testsOfPages(cwd, changed);
  repeats.pages.push(...nearby.map(file => ({ file, tests: [file.slice("web/".length)], times: 3 })));
}
/** What --only needs for the tests of Rust that this branch changed, each by itself and then the files of which all did. */
const changedOfRust = () => [...repeats.rust.flatMap(one => one.each).toSorted(byHow).map(({ place, how }) => ({ what: place, how })), ...repeats.rust.flatMap(one => one.tests).filter(what => what.endsWith("*")).map(what => ({ what }))];
const secondsOfWant = ({ what }) => {
  const [file, name] = what.split(" ");
  const program = allPrograms.find(({ source }) => source === file)?.target;
  if (!name) return WEIGHTS.programs[program] ?? 30;
  return name.endsWith("*") ? 30 : secondsOfRust(`${program} ${name}`);
};
// Count the individual cases even when --only names their whole module, as it does after a mass rename.
const repeatSeconds = profile ? repeatCount * changedOfRust().reduce((total, one) => total + secondsOfWant(one), 0) : 0;
const division = divisionFor(flags.row && selected, repeatSeconds);
const { kindOf } = layout(division);
// Every part reports discovery separately from the steps, so dropping a repeat from the plan cannot excuse it.
const selection = flags.row && { profile, repeatInputs: { changed: [...changedKinds].sort(), nearby: nearby.length > 0 } };
const repeatRust = (after, which) => {
  if (repeats.rust.length === 0) return;
  const name = `Rust: new and changed tests, ${repeatCount} times`;
  const only = parts => rustTests(name, "--times", String(repeatCount), ...(verified.size ? ["--verified", VERIFIED] : []), ...repeats.rust.filter(one => parts.some(({ file }) => file === one.file)).flatMap(one => one.tests).flatMap(one => ["--only", one]), "--", ...which);
  const wants = flags.quick && changedOfRust().map(one => ({ ...one, rank: worth(one) }));
  const parts = repeats.rust.map(one => ({ ...repeated(one), sources: one.tests.map(test => test.split(" ")[0]) }));
  step(name, wants ? rustTests(name, "--times", "5", ...wants.flatMap(one => ["--only", one.what]), "--", ...which) : only(parts),
    { after, alone: true, last: flags.quick, parts, only, repeats: repeatCount, ...(wants && { budget: { wants } }) });
};
/**
 * Orchard as systemd runs it. Only a divided check has a part for it, and that begins only on a computer that GitHub throws away. There a
 * missing systemd is a failure, because the job exists for nothing else.
 */
const SERVICE = ONLY_AT_GITHUB, service = allPrograms.find(one => one.target === "as-a-service"), isInParts = Boolean(flags.plan || part) && !flags.mac;
const playService = which => step(SERVICE, rustTests(SERVICE, "--by-hand", "--only", service.source, "--", ...which), { after: ["Rust: build the tests"], parts: programParts([service]) });
let isServiceLeft = false;
const leaveService = () => {
  isServiceLeft = true;
  leftOut.push("Orchard as a service, which only GitHub's computers play. By hand on Linux, where it makes units of your own systemd:",
    "  mise exec -- cargo test --locked -p orchard-host --test as-a-service -- --ignored");
};
const saysRepeats = some => some.map(({ file, tests, times }) => `  ${times} times ${file}: ${tests.map(one => one.replace(/^[^ ]+ /, "")).join(", ")}`);
if (flags.quick) {
  // Cargo does one of these after the other anyway, and types are what is wrong most often.
  const near = nearest(cwd, packages, files, file => touched(cwd, since, file)).steps;
  const lint = near.filter(one => /^Types: (?!the page)/.test(one.name)), everyCrate = ["cargo", "clippy", "--locked", "--workspace", "--all-features", "--lib", "--bins", "--", "-D", "warnings", "-F", "unsafe-code"];
  if (need.unknown.length > 0) step("Rust: lint of libraries and programs", everyCrate);
  for (const { name, command } of lint) if (name !== "Types: libraries and programs" || need.unknown.length === 0) step(name.replace("Types:", "Rust: lint of"), command);
  const testPrograms = allPrograms.filter(one => one.kind === "test").map(one => one.target);
  const guards = [...new Set([...guardsOf(files, file => needOf([file]).unknown.length > 0, testPrograms), ...guardsOfAreas(guarded).filter(name => testPrograms.includes(name))])];
  const guarding = allPrograms.filter(one => one.kind === "test" && guards.includes(one.target)), sourcesOf = names => names.map(name => guarding.find(one => one.target === name).source);
  // A program can have several of these ranks, and each of its tests counts by the first.
  const wants = [...changedOfRust().map(({ what }) => ({ what, rank: CHANGED })),
    ...[...near.flatMap(one => one.only ?? []), ...allPrograms.filter(one => need.page && reachesProgram({ rust: [], tests: [], page: true }, one)).map(one => one.source)].map(what => ({ what, rank: NEAREST })),
    ...nearest(cwd, packages, insideOf(cwd, guarded)).steps.flatMap(one => one.only ?? []).map(what => ({ what, rank: GUARD })),
    ...sourcesOf(EVERY_TIME.filter(name => guards.includes(name))).map(what => ({ what, rank: ALWAYS })),
    ...sourcesOf(shortestFirst(guards.filter(name => !EVERY_TIME.includes(name)))).map(what => ({ what, rank: GUARD }))].filter((one, at, all) => all.findIndex(({ what }) => what === one.what) === at);
  const some = wants.map(one => one.what);
  const isServed = needsTheService(files, guards, file => testsWith(cwd, packages, file));
  const programs = allPrograms.filter(one => some.some(what => what.split(" ")[0] === one.source) || isServed && isInParts && one === service), which = ["--workspace", ...buildOf(programs), "--all-features"];
  if (programs.length > 0) {
    step("Rust: build the tests", ["cargo", "test", "--no-run", "--locked", ...which]);
    const after = ["Rust: build the tests"], name = "Rust: the nearest tests and the guards";
    step(name, rustTests(name, ...some.flatMap(one => ["--only", one]), "--", ...which), { after, parts: programParts(programs), budget: { wants } });
    if (isServed && isInParts) playService(which);
    repeatRust(after, which);
  }
  if (isServed && !isInParts) leaveService();
  if (need.unknown.some(file => file.startsWith("scripts/")) || files.includes("scripts/rust-files.mjs")) step("Script: Rust tests", [process.execPath, "--test", "scripts/rust-tests.test.mjs"]);
  else leftOut.push("The tests of scripts/rust-tests.mjs");
  const parts = programs.filter(one => !some.includes(one.source) && one !== service).map(one => one.kind === "test" ? one.target : one.crate);
  if (parts.length > 0) leftOut.push(`Of ${[...new Set(parts)].join(", ")} all but the nearest tests`);
  const others = [...new Set(allPrograms.filter(one => !programs.includes(one)).map(one => one.kind === "test" ? one.target : one.crate))];
  const slow = SLOW.filter(name => others.includes(name));
  if (guards.length > 0 && slow.length > 0) leftOut.push(`Guards that take too long for each branch: ${slow.join(", ")}`);
  leftOut.push(`Tests of Rust in ${others.length} programs or crates: ${others.join(", ")}`, "Rust: in the documentation, and the lint of tests inside of libraries and of those that did not change");
}
// Before the others, because the tests take the longest.
if (!flags.quick && (need.rust.length > 0 || need.tests.length > 0)) {
  const programs = [...new Set(need.tests.map(one => one.target))].flatMap(name => ["--test", name]);
  const chosen = need.rust.length === packages.length || programs.length > 0 ? ["--workspace"] : need.rust.flatMap(name => ["-p", name]);
  const cargo = (what, ...args) => ["cargo", what, "--locked", ...chosen, ...programs, "--all-features", ...args];
  step("Rust: build the tests", cargo("test", "--no-run"));
  const after = ["Rust: build the tests"];
  const which = [...chosen, ...programs, "--all-features"];
  step("Rust: the tests", rustTests("Rust: the tests", ...(need.killed ? [] : ["--without", "killed-host"]), "--", ...which), {
    after, parts: programParts(allPrograms), only: parts => rustTests("Rust: the tests", ...chosenPrograms(parts), "--", ...which),
  });
  if (isInParts) playService(which);
  else if (reachesProgram(need, service)) leaveService();
  repeatRust(after, which);
  step("Script: Rust tests", [process.execPath, "--test", "scripts/rust-tests.test.mjs"]);
  if (programs.length === 0) step("Rust: in the documentation", cargo("test", "--doc"), { after });
  step("Rust: lint", cargo("clippy", ...(programs.length > 0 ? [] : ["--all-targets"]), "--", "-D", "warnings", "-F", "unsafe-code"), { after });
}

if (withMac) {
  const marked = markedPrograms(cwd, packages).filter(one => !runsAnyway(need, one));
  const which = [...(flags.mac ? ["--workspace"] : [...new Set(marked.map(one => one.crate))].flatMap(name => ["-p", name])), ...buildOf(marked), "--all-features"];
  const after = steps.some(one => one.name === "Rust: the tests") ? ["Rust: the tests"] : [];
  if (marked.length > 0) {
    step("Rust: build the Mac's part", ["cargo", "test", "--no-run", "--locked", ...which], { after });
    const name = "Rust: the Mac's part", parts = programParts(allPrograms.filter(one => marked.some(({ crate, target, kind }) => crate === one.crate && target === one.target && kind === one.kind)));
    step(name, rustTests(name, "--mac", "--", ...which), { after: ["Rust: build the Mac's part"], parts, only: parts => rustTests(name, "--mac", ...chosenPrograms(parts), "--", ...which) });
  }
}
if (flags.mac) {
  step("Script: Rust tests", [process.execPath, "--test", "scripts/rust-tests.test.mjs"]);
  // The compiler reads other lines here than on Linux.
  step("Rust: lint", ["cargo", "clippy", "--locked", "--workspace", "--all-targets", "--all-features", "--", "-D", "warnings", "-F", "unsafe-code"], { after: ["Rust: build the Mac's part"] });
  const others = unmarked(cwd, packages);
  leftOut.push(`About ${others.reduce((all, one) => all + one.count, 0)} tests of Rust that have no mark for a Mac, so Linux runs them. How many of which program:`,
    `  ${others.map(one => `${one.name} ${one.count}`).join(", ")}`, "Rust: in the documentation");
} else if (!withMac && !(isMac && !isBranch)) {
  leftOut.push(`The Mac's part${macWants ? `, which this change needs. ${macWants}` : ""}. On a Mac: ${ON_A_MAC}`);
}

if (need.contracts) step("Contracts", [...python, "--locked", "scripts/check-contracts.py"]);
else leftOut.push("Contracts");
for (const name of need.kinds) step(`Kind: ${name}`, [process.execPath, `artifact-types/${name}/check.mjs`], { isBrief });
const still = EVERY_KIND.filter(name => !need.kinds.includes(name));
if (still.length > 0) leftOut.push(`The own tests of the artifact types ${still.join(", ")}`);
if (need.pack) step("Skill pack", [...python, "--no-project", "scripts/pack-engineering.py", "--check"], { isBrief });
else leftOut.push("Skill pack");
if (need.join) step("Script: try", [process.execPath, "--test", "scripts/github/asks.test.mjs", "scripts/try.test.mjs", "scripts/wait.test.mjs"]);
if (need.callers) step("Script: callers", [process.execPath, "--test", "scripts/callers.test.mjs"]);
else leftOut.push("The tests of scripts/callers.mjs");
if (need.tidy) step("Script: tidy", [process.execPath, "--test", "scripts/tidy.test.mjs"]);
else leftOut.push("The tests of scripts/tidy.mjs");
if (need.join) step("Script: merge", [process.execPath, "--test", ...(withMac && !isJoinTouched ? [] : ["scripts/merge.test.mjs"]), "scripts/lane.test.mjs", "scripts/failed-pages.test.mjs", "scripts/github/parts.test.mjs", "scripts/github/cache.test.mjs", "scripts/github/queue.test.mjs", ...(isMac ? [] : ["scripts/github/checks.test.mjs", "scripts/github/mac.test.mjs"])]);
else leftOut.push("The tests of scripts/merge.mjs, lane.mjs and github");
if (need.join && isMac) leftOut.push("The tests of scripts/github, which Linux runs");
if (withMac) {
  // These two start hundreds of programs, and took longer on a Mac than all marked tests of Rust.
  const some = [...(flags.mac ? ["scripts/check.test.mjs"] : []), ...(isJoinTouched ? [] : ["scripts/merge.test.mjs"])];
  if (some.length > 0) {
    step("Script: what a Mac does otherwise", [process.execPath, "--test", `--test-name-pattern=${ALSO_ON_A_MAC.source}`, ...some]);
    leftOut.push(`The tests of ${some.map(file => file.replace(".test", "")).join(" and ")} without the words "also on a Mac", which Linux runs`);
  }
}

if (!flags.quick && need.page && !["orchard-host", "orchard-packs"].every(name => need.rust.includes(name))) {
  step("Rust: what reads the page", ["cargo", "test", "--locked", "--all-features", ...READS_THE_PAGE]);
}
if (!flags.quick && need.rust.includes("orchard-host") && !need.killed && !withMac) {
  leftOut.push("A Host that dies at any moment. If the change can matter there:",
    "  mise exec -- cargo test --locked -p orchard-host --test killed-host");
}
if (!flags.quick && need.tests.length > 0) leftOut.push("The journeys that this change is no part of");
const quiet = packages.map(p => p.name).filter(name => !need.rust.includes(name));
if (quiet.length > 0 && !flags.mac && !flags.quick) leftOut.push(`Rust lint and tests of ${quiet.join(", ")}`);

if (need.web) step("Web", [process.execPath, "web/scripts/check.mjs"]);
else leftOut.push("Web");

const specs = need.browser.filter(name => name !== "host" && name !== "panel");
/** The runs of those that only guard what this touches. */
const forGuards = new Set();
/** Those against a real Host that expect what this change took away. */
function hostTestsByWords() {
  const folder = "web/tests/host", texts = readdirSync(join(cwd, folder)).filter(name => name.endsWith(".spec.ts")).map(name => [`${folder}/${name}`, readFileSync(join(cwd, folder, name), "utf8")]);
  return hostTestsThatSay(ask("git", "diff", "--unified=0", since, "--", "web/src", "web/tests/browser"), Object.fromEntries(texts));
}
/** The page tests that changed or have the name of what did, all of those against a real Host if what they share did, and the guards. */
function quickBrowser() {
  const own = [...new Set([...files.filter(file => /^web\/tests\/browser\/.*\.spec\.ts$/.test(file) && now(file)), ...testsOfPages(cwd, files)])].map(file => file.slice("web/".length));
  const isWholePage = EVERY_SPEC.every(name => need.browser.includes(name));
  const guards = [...(isWholePage ? GUARDS_OF_PAGE : []), ...(need.browser.includes("artifacts") ? ["artifacts"] : [])].map(name => `tests/browser/${name}.spec.ts`);
  const others = [...new Set(guards)].filter(file => !own.includes(file));
  const host = files.some(file => /^web\/(tests\/host\/.*(?<!\.spec)|playwright(\.host)?\.config)\.ts$/.test(file)) ? [""] : [...new Set([...testsOfHost(files), ...hostTestsOfAreas(guarded), ...hostTestsByWords()])].filter(now).map(file => ` ${file.slice("web/".length)}`);
  const left = EVERY_SPEC.filter(name => !["host", "panel"].includes(name) && ![...own, ...others].includes(`tests/browser/${name}.spec.ts`));
  leftOut.push(`Page tests in ${left.length} files: ${left.join(", ")}`);
  const isOnPhone = guarded.includes("rights");
  if (others.length > 0 && !isOnPhone) leftOut.push(`On the screen of a phone: ${others.map(file => /(\w[\w-]*)\.spec/.exec(file)[1]).join(", ")}`);
  if (host[0] !== "") leftOut.push(`Tests against a real Host${host.length > 0 ? " except those that ran" : ""}`);
  if (!need.browser.includes("panel")) leftOut.push("The tests of a panel's closed frame");
  const guarding = `pnpm --dir web test:browser ${others.join(" ")}${isOnPhone ? "" : " --project=desktop"}`;
  forGuards.add(guarding);
  return [
    ...(own.length > 0 ? [`pnpm --dir web test:browser ${own.join(" ")}`] : []),
    ...(others.length > 0 ? [guarding] : []),
    ...(host.length > 0 ? [`pnpm --dir web test:host${host.join("")}`] : []),
    ...(need.browser.includes("panel") ? ["pnpm --dir web test:panel"] : []),
  ];
}
/** By `file:line`, how a page test changed in this branch. In a file of which all did, also what nobody can read there. */
const changedPages = new Map(repeats.pages.flatMap(({ file, tests, each }) => [...(tests.includes(file.slice("web/".length)) && each ? [[file, {}]] : []), ...(each ?? []).map(one => [`web/${one.place}`, one])]));
const changeOf = ({ file, line }) => changedPages.get(`${file}:${line}`) ?? changedPages.get(file);
/** Those that changed come first, then the others of a file that is named here, as `near` says. */
function budgetOf(name) {
  const [, folder] = /^test:(\w+)/.exec(name), rank = name.endsWith("the guards") ? GUARD : NEAREST;
  if (!["browser", "host"].includes(folder)) return { rank: files.some(file => file.startsWith(`web/tests/${folder}/`)) ? CHANGED : ALWAYS };
  return { rankOf: one => changeOf(one) ? CHANGED : folder === "host" && !files.includes(one.file) ? ALWAYS : rank };
}
const browser = flags.quick ? quickBrowser() : [
  ...(specs.length > 0 ? [`pnpm --dir web test:browser ${specs.join(" ")}`] : []),
  ...(need.browser.includes("host") ? ["pnpm --dir web test:host"] : []),
  ...(need.browser.includes("panel") ? ["pnpm --dir web test:panel"] : []),
];
// Other computers can lack what Safari's engine needs, so without this nobody would try it before a merge.
const always = isMac ? browser.filter(line => line.endsWith(" test:panel")) : [];
const whole = flags.browser ? browser : always;
const tagged = withMac ? taggedRuns(cwd).map(name => `pnpm --dir web test:${name}`).filter(line => !whole.includes(line)).map(line => `${line} --grep @mac`) : [];
const REPORTS = ["--reporter", "list,json"];
for (const line of [...whole, ...tagged]) {
  const command = line.split(" "), name = flags.quick ? `${command[3]}${forGuards.has(line) ? ", the guards" : ""}` : /test:\w+( --grep .*)?/.exec(line)[0];
  const each = { parts: specs.map(name => `web/tests/browser/${name}.spec.ts`).map(name => ({ name, file: name, reached: need => reaches(need, name) })),
    only: parts => [...command.slice(0, 4), ...parts.map(one => one.file.slice("web/".length)), ...REPORTS] };
  step("Browser: " + name, [...command, ...REPORTS], { alone: true, isPlaywright: true, ...(name === "test:browser" && !flags.quick && each), ...(flags.quick && { budget: budgetOf(name) }), ...(isDividedWhole && isDivided("Browser: " + name) && { budget: { rankOf: () => GUARD } }) });
}
for (const [times, some] of Map.groupBy(repeats.pages, one => one.times)) {
  for (const [folder, its] of Map.groupBy(some, one => one.file.split("/")[2])) {
    const only = parts => ["pnpm", "--dir", "web", "test:" + folder, ...its.filter(one => parts.some(({ file }) => file === one.file)).flatMap(one => one.tests), "--repeat-each", String(times)];
    const parts = its.map(repeated), command = only(parts);
    if (flags.browser) step(`Browser: test:${folder}, ${times} times`, [...command, ...REPORTS], { alone: true, last: flags.quick, isPlaywright: true, parts, only: parts => [...only(parts), ...REPORTS], repeats: times,
      ...((flags.quick || flags.row) && { budget: !["browser", "host"].includes(folder) ? { rank: CHANGED } : { rankOf: one => times === 3 ? 4 : changeOf(one) && worth(changeOf(one)) } }) });
    else browser.push(command.join(" "));
  }
}
const runsNow = [...repeats.rust, ...(flags.browser ? repeats.pages : [])];
if (runsNow.length > 0) console.log(`New and changed tests run several times:\n${saysRepeats(runsNow).join("\n")}`);
if (!flags.browser) {
  const others = browser.filter(line => !always.includes(line));
  if (always.length > 0) console.log("On a Mac this also runs the tests of a panel's closed frame, because Safari's engine may be missing elsewhere.");
  leftOut.push((always.length + tagged.length > 0 ? "The other browser tests" : "Browser tests") + (others.length > 0 ? ". These fit, or add --browser:" : ""));
  leftOut.push(...others.map(line => `  mise exec -- ${line}`));
}

if (!flags.list && !flags.plan && (need.web || flags.browser || always.length + tagged.length > 0) && !existsSync(cwd + "web/node_modules/.modules.yaml")) {
  console.error("The web packages are not installed. Run this once, then check again:\n\n  mise exec -- pnpm --dir web install --frozen-lockfile\n");
  process.exit(1);
}

if (profile && profile !== "all") {
  const include = new Set(profile.split(","));
  for (const one of steps) if (!include.has(kindOf(one.name))) {
    if (one.repeats) throw new Error("The selection missed " + one.name);
    leftOut.push(one.name);
  }
  steps.splice(0, steps.length, ...steps.filter(one => include.has(kindOf(one.name))));
}
const rank = one => one.isBrief ? 0 : one.last ? 2 : 1;
steps.sort((a, b) => rank(a) - rank(b));
const usesPage = one => isOfPages(one) || one.isPlaywright || one.parts.some(part => part.program);
/** Then no step builds the page itself, which takes seconds each time. Where no step uses it, nobody builds it. */
const isBuiltOnce = isSplit ? steps.some(usesPage) : Boolean(flags.quick || isDividedWhole) && steps.some(one => one.isPlaywright);
if (isBuiltOnce) {
  const build = "Web: build the page";
  for (const one of steps) if (usesPage(one)) one.after.push(build);
  step(build, ["env", "-u", "ORCHARD_PAGE_IS_BUILT", "pnpm", "--dir", "web", "built"]);
  steps.unshift(steps.pop());
}

/** What Cargo built on another computer, or here for others. */
const BUILT = join(cwd, "target/check/built.json");
/** The whole check that this is a part of. */
const everyStep = steps.map(one => one.name);
if (flags.plan || part) {
  // On the own computers this Host is a by-product of the tests, or the step itself builds it.
  if (steps.some(one => one.name.startsWith("Browser: test:host"))) {
    step("Rust: build the Host for the page", ["cargo", "build", "--locked", "-p", "orchard-host", "--bins", "--examples"], { after: steps.filter(one => /^(Rust: build|Web: build)/.test(one.name)).map(one => one.name) });
    everyStep.push("Rust: build the Host for the page");
  }
  for (const name of everyStep) kindOf(name);
}
if (part) {
  const mine = steps.filter(one => kindOf(one.name) === part.kind && (part.at === 1 || isDivided(one.name))), isFromElsewhere = ["rust", "host", "service"].includes(part.kind);
  // Those that only need the page build it once more, which is quicker than waiting for somebody.
  const page = isFromElsewhere ? [] : steps.filter(one => one.name === "Web: build the page" && !mine.includes(one) && mine.some(other => other.after.includes(one.name)));
  steps.splice(0, steps.length, ...page, ...mine);
  for (const one of steps) {
    one.after = one.after.filter(name => steps.some(other => other.name === name));
    if (kindOf(one.name) === "build" && one.command[0] === "cargo") one.command = [...one.command, "--message-format=json-render-diagnostics"];
    if (kindOf(one.name) === "rust") one.command.splice(one.command.indexOf("--write"), 0, "--built", BUILT, "--part", `${part.at}/${part.of}`);
    if (one.name === SERVICE) one.command.splice(one.command.indexOf("--write"), 0, "--built", BUILT);
  }
}

const head = ask("git", "rev-parse", "HEAD").trim();
/** What passed on an earlier commit, by the commit where it really ran, and nothing since can reach it. */
const kept = new Map();
/** Of those, the tests that failed once by chance there. */
let keptByChance = [];
if (flags.after) {
  const earlier = JSON.parse(readFileSync(flags.after, "utf8"));
  for (const [commit, names] of Object.entries(earlier.passed)) {
    const files = changedFiles(cwd, commit), need = needOf(files);
    if (reachesAll(need, files)) continue;
    for (const { name, reached } of steps.flatMap(one => one.parts)) if (names.includes(name) && !reached(need, files)) kept.set(name, commit);
  }
  keptByChance = (earlier.again ?? []).filter(one => one.is === "chance" && kept.get(one.part) === one.commit);
  for (const one of steps) {
    const rest = one.parts.filter(({ name }) => !kept.has(name));
    one.isCut = rest.length < one.parts.length;
    if (one.only && one.isCut && rest.length > 0) one.command = one.only(rest);
    one.parts = rest;
  }
  narrowBuilds();
}

/** Builds only what is still to run, and drops the steps that have nothing left. */
function narrowBuilds() {
  const isBuild = name => name.startsWith("Rust: build ");
  const needed = build => steps.filter(one => one.after.includes(build) && one.parts.some(part => part.program || part.sources));
  for (const build of steps.filter(one => isBuild(one.name))) {
    const its = needed(build.name), sources = its.flatMap(one => one.parts).flatMap(one => one.program ? [one.program.source] : one.sources);
    build.parts = its.length > 0 ? build.parts : [];
    const which = ["--workspace", ...buildOf(allPrograms.filter(one => sources.includes(one.source))), "--all-features"];
    if (!steps.some(one => one.after.includes(build.name) && one.only && one.isCut)) continue;
    build.command = ["cargo", "test", "--no-run", "--locked", ...which];
    for (const one of its) one.command = [...one.command.slice(0, one.command.indexOf("--") + 1), ...which];
  }
  steps.splice(0, steps.length, ...steps.filter(one => one.parts.length > 0));
  for (const one of steps) one.after = one.after.filter(name => steps.some(other => other.name === name));
}

/** What passed before, in one line for each commit. */
function sayKept() {
  if (kept.size === 0) return;
  console.log("\nPassed on an earlier commit, and nothing since can reach it:");
  for (const [commit, some] of Map.groupBy(kept, ([, commit]) => commit)) console.log(`  ${commit.slice(0, 7)}: ${some.map(([name]) => name).join(", ")}`);
}

const MOST = 3;
// Many tests start whole programs. With ten threads for each file, some of them came too late.
// A short job leaves room for others on the same computer, because it does not wait for them, unless it runs in the lane.
const env = { ...(flags.verbose && !isBranch && { ORCHARD_NAME_TESTS: "1" }), ...(!long && !isSplit && !isInLane && { CARGO_BUILD_JOBS: "3" }), RUST_TEST_THREADS: long || isSplit ? "5" : "3", ...outside, ...(isBuiltOnce && { ORCHARD_PAGE_IS_BUILT: "1" }), ...(["rust", "host", "service"].includes(part?.kind) && { ORCHARD_HOST_IS_BUILT: "1" }) };
const seconds = (from) => ((performance.now() - from) / 1000).toFixed(1).padStart(6) + " s";
const started = performance.now();
const running = new Set();

/** The first line that says so counts, so that somebody can begin to repair it. github/checks.mjs reads it. */
let isTold = false;
function tellFailure(name, test) {
  if (!isTold) console.log(`So far: ${name} failed${test ? `, first with ${test}` : ""}. The rest still runs.`);
  isTold = true;
}
/** What rust-tests.mjs and Playwright say of a test as soon as it has failed. */
const FAILED_NOW = /^(?:Failed just now: | +(?:✘|x) +\d+ )(.+?)(?: \([\d.]+m?s\))?$/m;

/** How many page tests play at once, on either side of a divided lane. Elsewhere Playwright takes half of the processors by itself. */
const workers = isSplit ? Math.ceil(countOf(pagesOn) * 2 / 3) : undefined, playAtOnce = workers ?? Math.max(1, Math.floor(availableParallelism() / 2));

/** Of a quick check: when Cargo had built the tests, and what found no time, with the step it belongs to. */
let built;
const late = [];
/** Steps of which nothing found time, or of which this part has no share. */
const dropped = [];
const filesOf = one => one.command.filter(part => part.startsWith("tests/")).map(part => `web/${part.split(":")[0]}`);
const folderOf = one => /^Browser: test:(browser|host)/.exec(one.name)?.[1];
/** Under what its seconds beside the tests are kept. Those with a real Host build it themselves if nothing here did, which takes minutes. */
const keptAs = one => folderOf(one) === "host" && !steps.some(other => other.name === "Rust: build the tests") ? `${one.name}, with Cargo` : one.name;
/** All page tests of a folder that a step of this check has. Undefined if Playwright cannot list them, and then all of them run. */
const listed = {};
function listOf(folder) {
  if (folder in listed) return listed[folder];
  const some = steps.filter(one => one.isPlaywright && folderOf(one) === folder).map(filesOf);
  try {
    listed[folder] = listPages(cwd, folder, some.some(files => files.length === 0) ? [] : [...new Set(some.flat())].map(file => file.slice("web/".length)));
  } catch (error) {
    // Without the list nobody knows what the other parts have to run.
    if (part) throw error;
    console.log(`Nobody could list the tests in web/tests/${folder}, so none is left out for lack of time: ${error.message.split("\n")[0]}`);
    listed[folder] = undefined;
  }
  return listed[folder];
}
/** What a step has to do, with the seconds that each of it takes there. A step without a list of its tests is one thing. */
function itemsOf(one) {
  if (one.items) return one.items;
  const { budget, repeats: often = 1 } = one, folder = folderOf(one), pages = part ? { pages: {}, steps: {} } : timesOfPages();
  if (budget.wants) return one.items = costsOfRust(budget.wants, allPrograms).map(item => ({ ...item, step: one, seconds: item.seconds * often / most }));
  if (!folder) return one.items = [{ step: one, rank: budget.rank, seconds: pages.steps[one.name] ?? UNTIMED.step }];
  const its = filesOf(one), isDesktop = one.command.includes("--project=desktop");
  const all = (listOf(folder) ?? []).filter(test => (its.length === 0 || its.includes(test.file)) && (!isDesktop || test.project === "desktop"))
    .map(test => ({ step: one, test, rank: budget.rankOf(test), seconds: (pages.pages[keyOfPage(test)] ?? UNTIMED[folder]) * often / playAtOnce }))
    .filter(item => item.rank !== undefined);
  if (!part) return one.items = all;
  const read = file => readFileSync(join(cwd, file), "utf8"), shared = [...globSync("web/tests/{browser,host}/**/*.ts", { cwd }).filter(file => !file.endsWith(".spec.ts")), ...globSync("web/playwright*.ts", { cwd })].map(read).join("\n");
  const keyOf = item => keyOfPage(item.test), together = new Set([...new Set(all.map(item => item.test.file))].filter(file => staysInOneWorker(read(file), shared)));
  Object.assign(one, { whole: all, all: all.map(keyOf) });
  // The budget for repeats charges each case the same, so only the first play uses measured times.
  const secondsOf = item => one.repeats ? item.seconds : WEIGHTS.pages[keyOf(item)] ?? 1;
  const groupOf = item => together.has(item.test.file) ? `[${item.test.project}] ${item.test.file}` : keyOf(item);
  const remaining = often > 1 && verified.size ? remainingPages(all, verified, keyOf, groupOf) : all;
  return one.items = share(remaining, part, { keyOf, secondsOf, groupOf });
}

const sum = some => some.reduce((all, one) => all + one, 0);
/** Of a strict change, when each side began with the repeats. What came before them took as long as it had to. */
const repeatsFrom = {};
/** Leaves out of a step what finds no time beside the others that still wait for the same processors, but never a test that the change touched, nor one of a strict change. False if nothing of it is left. */
function fit(one) {
  const folder = folderOf(one), isWhole = hasNoLimit && !one.last;
  // Panel tests stay in the first part. Count their copies against Playwright's list just as for divided tests.
  if (part && profile && one.name === "Browser: test:panel, 20 times") {
    one.all = listPages(cwd, "panel", one.command.filter(arg => arg.startsWith("tests/"))).map(keyOfPage);
    one.expects = one.all.length * one.repeats;
  }
  if (isWhole && !(part && folder)) return true;
  if (folder && !listOf(folder)) return true;
  const rivals = steps.filter(other => other.budget && (other === one || !other.is && Boolean(other.last) === Boolean(one.last)
    && (!isSplit || isOfPages(one) && (isOfPages(other) || isOfNone(other)))));
  // What a step needs beside its tests, such as the start of a server.
  const now = process.uptime(), time = hasNoLimit ? secondsLeft(now, repeatsFrom[sideOf(one)] ??= now) : secondsLeft(now, built);
  const left = time - rivals.reduce((all, other) => all + (folderOf(other) ? timesOfPages().steps[keptAs(other)] ?? (keptAs(other) === other.name ? 0 : UNTIMED.build) : 0), 0);
  const fits = isWhole ? new Set(itemsOf(one)) : fitting(rivals.flatMap(itemsOf), left, item => !one.last && item.rank === CHANGED);
  if (one.budget.wants) {
    // rust-tests.mjs chooses by itself, because it knows at each moment what time is left.
    const others = sum([...fits].filter(item => item.step !== one).map(item => item.seconds)), at = one.command.indexOf("--write");
    one.command = [...one.command.slice(0, at), "--until", String(Math.round(Date.now() + (left - others) * 1000)), ...(one.last ? [] : ["--always", String(one.budget.wants.filter(({ rank }) => rank === CHANGED).length)]), ...one.command.slice(at)];
    return true;
  }
  const mine = itemsOf(one).filter(item => fits.has(item)), without = itemsOf(one).filter(item => !fits.has(item));
  late.push(...without);
  one.isEmpty = Boolean(part && one.all?.length > 0 && itemsOf(one).length === 0);
  if (!folder) return mine.length > 0;
  one.expects = mine.length * (one.repeats ?? 1);
  // A file of which another part runs all tests is missing in the report of this one, and that is no failure. One of which nobody knows a test stays, so that each part is red.
  const isElsewhere = file => !mine.some(({ test }) => test.file === file) && !(isDividedWhole && !listOf(folder).some(test => test.file === file));
  if (part) one.parts = one.parts.filter(({ file }) => !file || one.repeats && !flags.row || !isElsewhere(file));
  if (without.length === 0 && !part) return true;
  const file = join(reports, `${fileOf(one.name)}.txt`);
  mkdirSync(reports, { recursive: true });
  writeFileSync(file, testList(mine.map(item => item.test)));
  one.command = [...one.command.slice(0, 4), "--test-list", file, ...(one.repeats ? ["--repeat-each", String(one.repeats)] : []), ...REPORTS];
  return mine.length > 0;
}

/** How long each test took, for the next quick check, and whether all ran that were chosen. */
function look(one, report, took) {
  if (!one.isPlaywright) {
    if (part) one.share = readReport(one, report)?.share;
    return;
  }
  if (!existsSync(report)) {
    if (one.is === "pass" && one.expects !== undefined) Object.assign(one, { is: "FAIL", wrong: "It ended well, but does not say which tests ran" });
    return;
  }
  const said = JSON.parse(readFileSync(report, "utf8")), ran = testsInReport(cwd, said), timed = ran.filter(test => test.seconds !== undefined);
  if (profile && one.name === "Browser: test:panel") one.share = { projects: [...new Set(ran.map(test => test.project))] };
  if (profile && one.name === "Browser: test:panel, 20 times" && chromeOnly(steps.find(step => step.name === "Browser: test:panel"), one))
    one.expects = one.all.filter(key => !key.startsWith("[webkit] ")).length * one.repeats;
  if (profile && one.repeats === 20 && !cleanPages(said, Boolean(folderOf(one)))) Object.assign(one, { is: "FAIL", wrong: "A changed test did not pass every time" });
  if (part && one.all) one.share = { all: one.all, ran: ran.map(keyOfPage), skipped: ran.filter(item => item.skipped).map(keyOfPage) };
  if (one.is === "pass" && one.expects !== undefined && ran.length !== one.expects) Object.assign(one, { is: "FAIL", wrong: `It ran ${ran.length} tests and not the ${one.expects} that were chosen` });
  const work = timed.reduce((all, test) => all + test.seconds, 0) / (said.config?.metadata?.actualWorkers ?? 1);
  if (one.is === "pass") keepTimes({ pages: Object.fromEntries(timed.map(test => [keyOfPage(test), test.seconds])), ...(flags.quick && { steps: { [keptAs(one)]: folderOf(one) ? Math.max(0, took - work) : took } }) });
}

/** What this check had to repeat, and what of it did not run so often. */
let brings = { all: [], missed: [] };
const some = (names, most = 20) => `${names.slice(0, most).join(", ")}${names.length > most ? ` and ${names.length - most} more` : ""}`;
/** Counts what found no time, and says of the new and changed tests whether all of them were repeated. */
function sayLate() {
  const isWhole = ({ test, name }) => !test && !name;
  // A step that nobody can divide has no number of tests.
  const tests = its => [its.some(one => !isWhole(one)) && `${its.filter(one => !isWhole(one)).length} tests`, its.some(isWhole) && `${its.filter(isWhole).length} whole steps`].filter(Boolean).join(" and ");
  const countOf = its => [...Map.groupBy(its, ({ step, test, file }) => test?.file ?? file ?? step.name)].map(([file, its]) => isWhole(its[0]) ? `all of ${file}` : `${file} ${its.length}`).join(", ");
  const once = late.filter(one => !one.step.last), again = late.filter(one => one.step.last);
  if (once.length > 0) leftOut.push(`NO TIME for ${tests(once)}, which the whole check of ${TRUNK} runs: ${countOf(once)}`);
  const beside = again.filter(one => one.step.repeats === 3);
  if (beside.length > 0) leftOut.push(`Not played three times for lack of time: ${countOf(beside)}`);
  // Those of another part are not missed here. Whoever joins the parts sees whether that one ran.
  const its = [...steps, ...dropped], isHere = ({ file, times }) => !part || its.some(one => one.repeats === times && one.parts.some(part => part.file === file));
  const brought = [...repeats.rust, ...repeats.pages.filter(one => one.times === 10)].filter(isHere), placesOf = some => some.flatMap(one => one.each).map(one => one.place);
  // One that Playwright does not know at its place did not run there.
  const unknown = steps.filter(one => one.repeats === 10 && one.items && folderOf(one) && listOf(folderOf(one))).flatMap(one => placesOf(repeats.pages.filter(({ file, times }) => times === 10 && one.parts.some(part => part.file === file)))
    .filter(place => !(one.whole ?? one.items).some(({ test }) => `web/${place}` === `${test.file}:${test.line}`)));
  const missed = new Set([...unknown,
    ...placesOf(brought.filter(({ file, times }) => !its.some(one => one.repeats === times && (one.is === "pass" || one.isEmpty) && one.parts.some(part => part.file === file)))),
    // What Rust ignores, or compiles only for another system, ran no time here.
    ...steps.filter(one => one.repeats === 5).flatMap(one => readReport(one, reportOf(one.name))?.untried ?? []).map(({ source, name }) => `${source} ${name}`).filter(place => placesOf(brought).includes(place)),
    // Of a whole step the places are among those above.
    ...again.filter(one => one.step.repeats !== 3 && !isWhole(one)).map(({ test, file, name }) => test ? `${test.file.slice("web/".length)}:${test.line}` : `${file} ${name}`),
  ]), all = new Set([...placesOf(brought), ...missed]);
  brings = { all: [...all], missed: [...missed] };
  if (all.size > 0) console.log(`\nRepeated: ${all.size - missed.size} of ${all.size} new and changed tests${missed.size > 0 ? `. Not repeated: ${some([...missed])}` : ""}`);
  const notAll = guarded.filter(area => isServiceLeft && guardsOfAreas([area]).includes(service.target)), ranAll = guarded.filter(area => !notAll.includes(area));
  if (ranAll.length > 0) console.log(`\nAll that guards ${ranAll.join(", ")} ran.`);
  if (notAll.length > 0) console.log(`\nNot all that guards ${notAll.join(", ")} can run here.`);
}

/** On the processors of its side, if the lane gave each its own. */
const placed = (one, command) => isSplit ? ["taskset", "-c", sideOf(one), ...command] : command;

function run(one) {
  running.add(one);
  one.is = "running";
  const from = performance.now();
  // Playwright counts all processors, also those that are not its own. It empties its folder when it starts, and with that
  // what the step before says about its failures, so each has one of its own.
  const [command, ...args] = placed(one, !one.isPlaywright ? one.command
    : [...one.command, ...(workers ? ["--workers", String(workers)] : []), "--output", `test-results/${fileOf(one.name)}`]);
  // In a group of its own, so that stopping it also reaches what it started.
  const report = reportOf(one.name);
  mkdirSync(reports, { recursive: true });
  // One of last time would say that this passed.
  rmSync(report, { force: true });
  const child = one.child = spawn(command, args, { cwd, env: { ...env, ...(one.isPlaywright && { PLAYWRIGHT_JSON_OUTPUT_FILE: report }) }, detached: true, stdio: ["ignore", "pipe", "pipe"] });
  const output = [];
  let line = "";
  child.stdout.on("data", (part) => {
    output.push(part);
    if (isTold) return;
    line += part;
    const test = FAILED_NOW.exec(line.slice(0, line.lastIndexOf("\n") + 1))?.[1];
    if (test) tellFailure(one.name, test);
    line = line.slice(line.lastIndexOf("\n") + 1);
  });
  child.stderr.on("data", part => output.push(part));
  child.on("error", error => output.push(Buffer.from(error.message + "\n")));
  const ended = (code) => {
    if (!running.delete(one)) return;
    one.took = seconds(from);
    let said = Buffer.concat(output).toString();
    if (part?.kind === "build" && one.command[0] === "cargo") said = keepBuilt(one, said);
    judge(one, code === 0, report, said);
    if (part) one.said = said;
    if (one.is === "FAIL") one.wrong = code !== 0 ? brief(ofFailed(said)).line : "It ended well, but does not say that each of its files of tests ran";
    if (one.name === "Rust: build the tests") built = process.uptime();
    if (one.budget?.wants) late.push(...(readReport(one, report)?.late ?? []).map(({ source, name, rank }) => ({ step: one, file: source, name, rank: one.budget.wants[rank].rank })));
    look(one, report, (performance.now() - from) / 1000);
    if (one.is === "FAIL") one.tests = failedTests(said);
    if (flags.verbose) console.log(`\n== ${one.name}: ${one.command.join(" ")}\n${said}`);
    else if (one.is === "FAIL") console.log(`\n${one.name}: ${one.wrong}\n\n== ${one.name}: ${one.command.join(" ")}\n${short(one, said)}`);
    // On a computer of GitHub's nobody gets there, and parts.mjs says where they are.
    const left = `web/test-results/${fileOf(one.name)}`;
    if (one.is === "FAIL" && one.isPlaywright && !part && hasSome(join(cwd, left))) console.log(`What Playwright kept of the failed tests is in ${left}, until the next check.`);
    let test;
    for (const line of said.split("\n")) {
      test = line.match(/^---- (.+) stdout ----$/)?.[1] ?? test;
      // The name of the test can stand before it in the same line.
      const at = line.indexOf("Not tried: ");
      if (at >= 0) leftOut.push(`${[one.name, test].filter(Boolean).join(", ")}. ${line.slice(at)}`);
    }
    console.log(`${one.is} ${one.took}  ${one.name}`);
    if (one.is === "FAIL" && !stopped) tellFailure(one.name);
    next();
  };
  child.on("close", ended);
  // Something it left behind can hold its output open for good.
  child.on("exit", code => setTimeout(() => {
    child.stdout.destroy();
    child.stderr.destroy();
    ended(code);
  }, 5000).unref());
}

/**
 * Says of each part whether it passed: `failed` maps those that did not to their tests. Where that is not sure, none did.
 * `failures` has each test that failed, and `isNamed` says whether these are all that is wrong.
 */
function judge(one, isGood, file, said) {
  const { isWhole, files, tests, isCut } = readReport(one, file) ?? {};
  const testsOf = part => part.file ? (part.sources ?? [part.file]).map(name => files?.[name]) : [];
  const wrong = files ? Object.values(files).flatMap(({ failed }) => failed) : [];
  one.failed = new Map();
  for (const part of one.parts) {
    const its = testsOf(part);
    if (its.some(one => !one) || its.some(one => one.failed.length > 0)) one.failed.set(part.name, its.flatMap(one => one?.failed ?? []));
  }
  const unknown = Object.keys(files ?? {}).filter(name => files[name].ran > 0 && one.parts.every(part => part.file) && !one.parts.some(part => (part.sources ?? [part.file]).includes(name)));
  if (flags.write && unknown.length > 0) console.log(`${one.name} ran ${unknown.join(", ")}, which check.mjs does not know, so none of it counts.`);
  if (!isGood && (one.failed.size === 0 || !isWhole) || unknown.length > 0) for (const { name } of one.parts) one.failed.set(name, one.parts.length === 1 ? wrong : one.failed.get(name) ?? []);
  one.is = isGood && (!flags.write && !isDividedWhole || one.failed.size === 0) ? "pass" : "FAIL";
  if (one.is === "pass") return;
  const load = { then: Math.round(loadavg()[0]) };
  one.failures = (tests ?? Object.entries(files ?? {}).flatMap(([file, { failed }]) => failed.map((name) => {
    const its = saidBy(said, `${allPrograms.find(program => program.source === file)?.target} ${name}`);
    return { file, name, first: firstWrong(its).line, said: its };
  }))).map(test => ({ ...test, step: one.name, commit: head, load: { ...load }, part: one.parts.find(part => !part.file || (part.sources ?? [part.file]).includes(test.file))?.name }));
  one.isNamed = Boolean(isWhole) && !isCut && one.failures.length > 0 && one.failures.every(test => test.part) && unknown.length === 0
    && [...one.failed].every(([name, tests]) => tests.length > 0 && one.failures.some(test => test.part === name));
}

/** Which tests failed, by file, as rust-tests.mjs writes it and as Playwright does. */
function readReport(one, file) {
  if (!existsSync(file)) return undefined;
  const said = JSON.parse(readFileSync(file, "utf8"));
  return one.isPlaywright ? pageResults(said) : said;
}

function pageResults(said) {
  const files = {}, tests = [];
  let isCut = false;
  const look = (suite, above) => {
    for (const { title, ok, file, tests: runs = [] } of suite.specs ?? []) {
      const path = relative(cwd, resolve(said.config.rootDir, file)), its = files[path] ??= { ran: 0, failed: [] };
      its.ran++;
      const name = [...above, title].join(" › ");
      if (!ok && !its.failed.includes(name)) its.failed.push(name);
      for (const { projectName: project, status, expectedStatus, results } of runs) {
        // Playwright says "ok" of one that never began, because one before it failed.
        if (status === "skipped" && expectedStatus !== "skipped") isCut = true;
        if (["expected", "skipped"].includes(status) || tests.some(one => keyOf(one) === keyOf({ file: path, name }) && one.project === project)) continue;
        const text = results.flatMap(one => one.errors ?? []).map(one => [one.message, one.snippet].filter(Boolean).join("\n")).join("\n\n").replaceAll(/\x1b\[[\d;]*m/g, "");
        tests.push({ file: path, name, project, title: [...above, title], first: text.split("\n").slice(0, 3).filter(Boolean).join("  ") || "It gave no error.", said: text });
      }
    }
    for (const inner of suite.suites ?? []) look(inner, [...above, inner.title]);
  };
  for (const suite of said.suites) look(suite, []);
  return { isWhole: said.errors.length === 0, files, tests, isCut };
}

/** What somebody has to read. The rest is in a file, because an agent pays for each line that it sees. */
function short(one, said) {
  const its = ofFailed(said), { text, isCut } = brief(its);
  if (!isCut && its === said) return text;
  const folder = join(target_directory, "check");
  const file = join(folder, one.name.replaceAll(/[^\w-]+/g, "-") + ".log");
  try {
    mkdirSync(folder, { recursive: true });
    writeFileSync(file, said);
  } catch {
    return said;
  }
  return `${text}\n\nThis is a part. All of it is in ${file}`;
}

let stopped, isToldOfRepeats = false;
function signal(name, jobs = running) {
  for (const { child } of jobs) {
    if (!child.pid) continue;
    try {
      process.kill(-child.pid, name);
    } catch (error) {
      if (error.code !== "ESRCH" && error.code !== "EPERM") throw error;
    }
  }
}
for (const name of ["SIGINT", "SIGTERM", "SIGHUP"]) {
  process.on(name, () => {
    stopped = name;
    signal(name);
    setTimeout(() => signal("SIGKILL"), 10_000).unref();
  });
}

/** Puts down which programs Cargo built, and gives back what it said to people. */
function keepBuilt(one, said) {
  const lines = said.split("\n"), isOfCargo = line => line.startsWith('{"reason":');
  const programs = lines.filter(isOfCargo).map(line => JSON.parse(line)).filter(one => one.executable), before = existsSync(BUILT) ? JSON.parse(readFileSync(BUILT, "utf8")) : { commit: head, files: [] };
  if (before.commit !== head) throw new Error("What was built here before belongs to another commit.");
  writeFileSync(BUILT, JSON.stringify({ ...before, ...(one.name !== "Rust: build the Host for the page" && { rust: programs.map(({ executable, profile, target, manifest_path }) => ({ executable, profile: { test: profile.test }, target, manifest_path })) }),
    files: [...new Set([...before.files, ...programs.map(({ executable }) => relative(cwd, executable))])] }));
  return lines.filter(line => !isOfCargo(line)).join("\n");
}

function next() {
  const is = (name) => steps.find(one => one.name === name).is;
  const isOpen = one => !one.is || one.is === "running";
  for (const one of steps.filter(one => !one.is)) {
    // They stand at the end, so all others were looked at before them. In a divided lane they need not wait for the other side.
    const others = one.last ? steps.filter(other => !other.last) : [];
    if (others.some(other => isOpen(other) && (!isSplit || (isOfNone(one) ? isOfNone(other) : isOfNone(other) && !other.side || sideOf(other) === sideOf(one))))) continue;
    if (stopped || others.some(other => !isOpen(other) && other.is !== "pass") || one.after.some(name => ["FAIL", "not run"].includes(is(name)))) {
      one.is = "not run";
      continue;
    }
    // In a whole check that builds the same Host. It only has to end: these tests build their Host themselves if it is missing.
    if (isOfNone(one) && steps.some(other => other.name === "Rust: build the tests" && (!other.is || running.has(other)))) continue;
    if (isOfNone(one)) one.side = freeFor(one);
    if (isOfNone(one) && !one.side) continue;
    const beside = [...running].filter(other => !isSplit || sideOf(other) === sideOf(one));
    if (one.alone ? beside.length > 0 : beside.length >= MOST || beside.some(other => other.alone)) continue;
    if (one.after.some(name => is(name) !== "pass")) continue;
    if (one.budget && !fit(one)) {
      steps.splice(steps.indexOf(one), 1);
      dropped.push(one);
      return next();
    }
    if (one.last && !others.some(isOpen) && !isToldOfRepeats) {
      console.log("So far: the likeliest tests passed. New and changed ones run several times now.");
      isToldOfRepeats = true;
    }
    run(one);
  }
  if (running.size > 0) return;
  // Whatever waited for a side that never got free did not run either, and the result has to say so.
  for (const one of steps) one.is ??= "not run";
  finish();
}

/** The change that a joint check is about, against `main`. */
const changeOfJoint = () => {
  since ??= ask("git", "merge-base", ORIGINS, "HEAD").trim();
  const files = changedFiles(cwd, since);
  return { files, isUnknown: file => needOf([file]).unknown.length > 0 };
};

/** Once everything has ended: what failed runs again, and the verdict says what is real. */
async function finish() {
  const failures = steps.flatMap(one => one.failures ?? []);
  if (!stopped && !isBranch) {
    let change, known;
    const near = (failure) => {
      try {
        change ??= changeOfJoint();
      } catch {
        change = { files: [] };
      }
      return touches(cwd, change.files, change.isUnknown, failure);
    };
    try {
      known = JSON.parse(readFileSync(flags.known, "utf8"));
    } catch { /* Then none may fail by chance. */ }
    const hold = failure => heldBy(failure, { isJoint: Boolean(flags.joint), near, known });
    for (const one of steps.filter(one => one.repeats)) for (const test of one.failures ?? []) test.why = `it is new or changed, and ran ${one.repeats} times`;
    const some = failures.filter(test => !test.why);
    if (some.length > MOST_TRIED) for (const test of some) test.why = `with ${some.length} failures none runs again`;
    else await tryAgain(some.toSorted((a, b) => Boolean(hold(a)) - Boolean(hold(b))), hold);
    if (!stopped) judgeFailures(failures, keptByChance, hold);
    for (const one of steps.filter(one => one.isNamed)) {
      for (const [name] of one.failed) if (one.failures.every(test => test.part !== name || test.is === "chance")) one.failed.delete(name);
      if (one.failed.size === 0) one.is = "once";
    }
  }
  end(failures);
}

/** One after the other, each several times at once, so that its copies are its load. */
async function tryAgain(failures, hold) {
  const until = performance.now() + LIMITS.all * 1000;
  const left = () => Math.min(LIMITS.one, (until - performance.now()) / 1000);
  for (const test of failures) {
    const one = steps.find(one => one.name === test.step);
    if (stopped) return;
    if (left() < 1) test.why = "no time was left to run it again";
    else await tryOne(test, one, left());
    // By itself it passes also if one before it in its file leaves something behind.
    if (stopped || !one.isPlaywright || !test.tries || test.tries.passed !== test.tries.of) continue;
    // A whole Linux check stays red either way, but only a clean replay can support a chance verdict.
    if (flags.browser && !flags.joint || !hold(test)) {
      const limit = left();
      if (limit < 1) Object.assign(test.tries, { isFileWrong: true, why: "No time was left to run its whole file" });
      else await tryFile(test, one, limit);
    }
  }
}

/** The whole file of a page test once, one test after the other in one process, as it can have been when it failed. */
async function tryFile(test, one, limit) {
  const report = reportOf("again"), from = performance.now();
  const command = [...one.command.slice(0, 4), test.file.slice("web/".length), `--project=${test.project}`, "--workers", "1", "--output", "test-results/again", ...REPORTS];
  const { code, isLate, said } = await again(one, command, report, limit);
  if (stopped) return;
  const isGood = code === 0 && !isLate && passedAgain(one, test, report) === 1;
  if (!isGood) Object.assign(test.tries, { isFileWrong: true, why: isLate ? `Its whole file did not end within ${Math.floor(limit)} s` : "Its whole file failed when it ran in one process" });
  if (flags.verbose || !isGood) console.log(`\n== Its file: ${test.file}: ${command.join(" ")}\n${flags.verbose ? said : brief(said).text}`);
  console.log(`${isGood ? "pass" : "FAIL"} ${seconds(from)}  ${WHOLE_FILE}${test.file}`);
}

/** Runs one command of the tries, for so many seconds at most. */
async function again(one, command, report, limit) {
  rmSync(report, { force: true });
  const output = [], [program, ...args] = placed(one, command);
  const child = spawn(program, args, { cwd, env: { ...env, ...(one.isPlaywright && { PLAYWRIGHT_JSON_OUTPUT_FILE: report }) }, detached: true, stdio: ["ignore", "pipe", "pipe"] });
  const its = { child };
  running.add(its);
  for (const out of [child.stdout, child.stderr]) out.on("data", part => output.push(part));
  let isLate = false, highest = 0, force;
  const looks = setInterval(() => highest = Math.max(highest, loadavg()[0]), 1000);
  const late = setTimeout(() => {
    isLate = true;
    signal("SIGTERM", [its]);
    force = setTimeout(() => signal("SIGKILL", [its]), 5000).unref();
  }, limit * 1000);
  const code = await new Promise((done) => {
    child.on("error", error => done(error.message));
    child.on("close", code => done(code));
    // Something it left behind can hold its output open for good.
    child.on("exit", code => setTimeout(() => done(code), 5000).unref());
  });
  clearTimeout(late);
  clearTimeout(force);
  clearInterval(looks);
  // What it left behind would be a load for the next one.
  signal("SIGKILL", [its]);
  running.delete(its);
  return { code, isLate, highest, said: Buffer.concat(output).toString() };
}

const exactly = text => text.replaceAll(/[\\^$.*+?()[\]{}|]/g, "\\$&");
async function tryOne(test, one, limit) {
  const times = flags.row ? ROW_TRIES : Math.max(TRIES, isSplit ? countOf(sideOf(one)) : one.isPlaywright ? TRIES : most), report = reportOf("again");
  const command = one.isPlaywright
    // The names of the screen and the file stand before it, and tags behind.
    ? [...one.command.slice(0, 4), test.file.slice("web/".length), `--project=${test.project}`, "--grep", ` ${exactly(test.title.join(" "))}( @\\S+)*$`,
      "--repeat-each", String(times), "--workers", String(flags.row ? playAtOnce : times), "--output", "test-results/again", ...REPORTS]
    : [process.execPath, "scripts/rust-tests.mjs", "--at-once", String(flags.row ? most : times), "--times", String(times), "--limit", String(Math.floor(limit)), ...(part ? ["--built", BUILT] : []), ...(one.name === SERVICE ? ["--by-hand"] : []), "--write", report,
      "--only", `${test.file} ${test.name}`, ...one.command.slice(one.command.indexOf("--"))];
  const from = performance.now(), { code, isLate, highest, said } = await again(one, command, report, limit);
  if (stopped) return;
  const passed = passedAgain(one, test, report, times);
  // Whoever did not run, or ran beside something that failed, did not pass.
  const isGood = code === 0 && !isLate && passed === times && !(flags.row && /Not tried: /i.test(said));
  test.tries = { of: times, passed: isGood ? times : Math.min(passed, times - 1),
    ...(!isGood && { why: isLate ? `It did not end within ${Math.floor(limit)} s` : passed === times ? `It ended with ${code}` : undefined }) };
  test.load.again = Math.round(Math.max(highest, loadavg()[0]));
  if (flags.verbose || !isGood) console.log(`\n== Again: ${keyOf(test)}: ${command.join(" ")}\n${flags.verbose ? said : brief(said).text}`);
  console.log(`${isGood ? "pass" : "FAIL"} ${seconds(from)}  ${AGAIN}${test.tries.passed} of ${times} times: ${keyOf(test)}`);
}

/** How many of the tries passed, by their own report. One that did not run is none of them. */
function passedAgain(one, test, file, times = 1) {
  let said;
  try {
    said = JSON.parse(readFileSync(file, "utf8"));
  } catch {
    return 0;
  }
  if (!one.isPlaywright) {
    const its = said.files[test.file];
    if (!its || !said.isWhole || said.isCut || its.ran > times) return 0;
    return Math.max(0, its.ran - its.wrong);
  }
  if (said?.errors?.length !== 0 || !Array.isArray(said.suites)) return 0;
  try {
    const ran = testsInReport(cwd, said);
    const wanted = keyOfPage({ ...test, titles: test.title });
    const passed = ran.filter(item => keyOfPage(item) === wanted && item.seconds !== undefined).length;
    if (times === 1) {
      // The original report of a divided run can lack tests of this file that another worker got.
      const all = one.whole?.map(item => item.test) ?? testsInReport(cwd, JSON.parse(readFileSync(reportOf(one.name), "utf8")));
      const expected = all.filter(item => item.file === test.file && item.project === test.project).map(keyOfPage).sort();
      const names = ran.map(keyOfPage).sort();
      if (passed !== 1 || names.length !== expected.length || names.some((name, i) => name !== expected[i])) return 0;
      if (ran.some(item => item.seconds === undefined && !item.skipped)) return 0;
      // A test can decide to skip on this screen at run time. Only its first worker can confirm that, not --list.
      const skipped = ran.filter(item => item.skipped).map(keyOfPage);
      if (skipped.length) {
        if (one.whole) (one.share.skippedInReplay ??= []).push(...skipped);
        else if (skipped.some(key => !all.some(item => item.skipped && keyOfPage(item) === key))) return 0;
      }
    }
    return passed;
  } catch {
    return 0;
  }
}

/** The steps in which more failed than tests that could run again. */
let unnamed = [];
function end(failures) {
  unnamed = steps.filter(one => one.is === "FAIL" && !one.isNamed).map(one => one.failures?.length > 0 ? { name: `${one.name}, where more is wrong than its tests say`, tests: [] } : { name: one.name, tests: one.tests ?? [] });
  const says = !stopped && !isBranch && verdict(failures, keptByChance, unnamed);
  if (says) console.log(`\n${says}`);
  // `merge.mjs` reads this line, so that nobody takes one of them for another.
  const what = profile ? "the affected checks" : flags.mac ? "the Mac's part" : flags.quick ? "the quick check" : flags.changed ? "only what the changes need" : flags.browser ? "the whole" : "everything but the browser tests";
  console.log(`\nWhat ran: ${what}, ${seconds(started).trim()}:`);
  for (const one of steps) console.log(`${one.is.padEnd(7)} ${one.took ?? " ".repeat(8)}  ${one.name}`);
  sayKept();
  if (flags.quick) sayLate();
  // Without this line github/checks.mjs takes a check without a single test for one that lost what its tests said.
  if (testless && steps.length === testless && steps.every(one => one.is === "pass")) console.log(`\n${saysNoTest(testless)}`);
  if (flags.write) write(what, failures);
  if (part) tell(what, failures);
  const wrong = steps.filter(one => one.is === "FAIL" && one.wrong);
  if (wrong.length > 0) console.log(`\nWrong:\n${wrong.map(one => `  ${one.name}: ${one.wrong}`).join("\n")}`);
  sayLeftOut();
  // As a shell says it, so that nobody takes a check that was cut for one that failed.
  process.exitCode = stopped ? 128 + constants.signals[stopped] : steps.every(one => ["pass", "once"].includes(one.is)) ? 0 : 1;
}

const clean = (text, most) => (text.length > most ? `${text.slice(0, most)}…` : text).replaceAll(homedir(), "~");
const plainly = ({ title, said, first, ...one }) => ({ ...one, first: clean(first, 300), said: clean(said, 1500) });
/** For github/checks.mjs and `--after`. */
function write(what, failures) {
  const passed = {}, put = (commit, name) => (passed[commit] ??= []).push(name);
  kept.forEach((commit, name) => put(commit, name));
  for (const one of steps.filter(one => one.failed)) for (const { name } of one.parts) if (!one.failed.has(name)) put(head, name);
  writeFileSync(flags.write, JSON.stringify({
    what, commit: head, passed,
    failed: Object.fromEntries(steps.flatMap(one => [...one.failed ?? []])),
    notRun: steps.filter(one => one.is === "not run").flatMap(one => one.parts.map(part => part.name)),
    again: [...keptByChance, ...failures.map(plainly)],
  }));
}

/** For github/parts.mjs, which joins it with the other parts. */
function tell(what, failures) {
  writeFileSync(flags.tell, JSON.stringify({
    commit: head, since: since ?? head, division, ...selection, part: flags.part, what, everyStep, guarded, leftOut, isStopped: Boolean(stopped),
    steps: [...steps, ...dropped.map(one => ({ ...one, is: one.isEmpty ? "none" : "no time" }))].map(({ name, is, took, said = "", command, share, isPlaywright, all, last }) =>
      ({ name, is, took, said, command: command.join(" "), share: share ?? (all && { all, ran: [] }), isRepeat: Boolean(last), isPlaywright })),
    late: late.map(({ step, test, file, name }) => ({ step: step.name, key: test ? keyOfPage(test) : name && `${file} ${name}` })),
    repeated: brings,
    // A check of a branch tries no failure again, so it has no verdict.
    ...(!isBranch && { failures: failures.map(plainly), unnamed }),
  }));
}

function sayLeftOut() {
  if (leftOut.length > 0) console.log(`\nLeft out, so this is not the whole suite:\n${leftOut.map(what => "  " + what).join("\n")}`);
}

/** How many steps a quick check planned, if nothing with tests reads what changed, as with most documents, and none of the steps has a test. A change of no file was refused above.
 * A part of a check cannot know it: the plan does, and parts.mjs says it for all of them. */
const testless = flags.quick && !part && needsNoTest(need) && steps.every(one => ["Repository", "Format"].includes(one.name)) && steps.length;

if (flags.plan) {
  const secondsOf = one => {
    if (one.budget?.wants) return sum(one.budget.wants.map(secondsOfWant)) * (one.repeats ?? 1);
    if (kindOf(one.name) !== "rust") return secondsOfStep(one.name);
    if (profile && one.repeats) return repeatSeconds;
    return sum(one.parts.map(({ program }) => WEIGHTS.programs[program?.target] ?? 0));
  };
  const planned = everyStep.map(name => {
    const step = steps.find(one => one.name === name);
    return { name, kind: kindOf(name), seconds: secondsOf(step), isRepeat: Boolean(step.last) };
  });
  writeFileSync(flags.plan, JSON.stringify({ commit: head, since: since ?? head, division, guarded, testless, ...selection, steps: planned }));
} else if (flags.list) {
  for (const { name, command } of steps) console.log(`would run  ${name}: ${command.join(" ")}`);
  sayKept();
  sayLeftOut();
} else next();
