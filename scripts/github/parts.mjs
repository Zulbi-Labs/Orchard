// Runs a check in several jobs on GitHub's own computers and joins what they say, for .github/workflows/github.yml:
//
//   node scripts/github/parts.mjs plan          says which parts this change needs
//   node scripts/github/parts.mjs run <part>    runs one of them, such as rust:2/5
//   node scripts/github/parts.mjs pack          puts what Cargo built into one file, for the parts that only run it
//   node scripts/github/parts.mjs unpack
//   node scripts/github/parts.mjs join          the result of all, written to the commit as the status `Linux`, or `Linux at GitHub` for all of `main`
//   node scripts/github/parts.mjs wait          before all of `main` begins: waits while a check of a pull request finds no computer
//   node scripts/github/parts.mjs chance        leaves what failed by chance for merge.mjs, as checks.mjs does
//
// Only `join` may say that a check passed. It goes by the plan: a part that is missing, was cut or ran another commit is no
// pass, and neither is a test that no part ran. docs/decisions/005-join.md says why.
import { execFileSync, spawn } from "node:child_process";
import { appendFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { setTimeout as pause } from "node:timers/promises";
import { join as path } from "node:path";
import { fileURLToPath } from "node:url";
import { CHANCE } from "../chance-issues.mjs";
import { keyOf, MOST_BY_CHANCE, ROW_TRIES, verdict } from "../chance.mjs";
import { onOneLine, say as sayKept, take } from "../failed-pages.mjs";
import { isDivided, readPart, sayPart } from "../divide.mjs";
import { outside } from "../lane.mjs";
import { AREAS, guardsOfAreas, saidStrict } from "../strict.mjs";
import { repeatsAt } from "../repeat.mjs";
import { LINUX } from "../places.mjs";
import { chromeOnly, digest, forGroup, missingSkips, repeated } from "./repetitions.mjs";
import { DIVIDED, divisionFor, layout } from "./divisions.mjs";
import { ORIGINS } from "../trunk.mjs";
import { AT_GITHUB, hidden, ONLY_BY_CHANCE, read as readLog, saysNoTest, TEST, testsIn } from "../what-ran.mjs";
import { choose, judge } from "./checks.mjs";

const root = fileURLToPath(new URL("../../", import.meta.url));

/** The parts that a plan of check.mjs needs, those behind the build by themselves. */
export function partsOf({ steps, division = "ordinary" }) {
  const { counts } = layout(division);
  const all = [...Map.groupBy(steps, one => one.kind)].flatMap(([kind, its]) => {
    const { seconds, most } = DIVIDED[kind] ?? { seconds: Infinity, most: 1 };
    const divided = its.some(one => isDivided(one.name));
    const of = !divided ? 1 : counts ? counts[kind] : Math.min(most, Math.max(1, Math.ceil(its.reduce((sum, one) => sum + one.seconds, 0) / seconds)));
    // The page alone is no reason for a build: whoever needs it builds it, see check.mjs.
    if (kind === "build" && its.every(one => one.name === "Web: build the page")) return [];
    return Array.from({ length: of }, (_, at) => ({ kind, at: at + 1, of }));
  });
  const names = some => some.map(sayPart);
  // For all of `main` not every part gets a computer at once, and the longest must not begin last.
  const behind = ["host", "rust", "service"].flatMap(kind => all.filter(one => one.kind === kind)), others = all.filter(one => !["build", "rust", "host", "service"].includes(one.kind));
  return { build: names(all.filter(one => one.kind === "build")), behind: names(behind), alone: names(others.toSorted((a, b) => (b.kind === "pages") - (a.kind === "pages"))) };
}

const tried = (share, key) => !share.skipped?.includes(key)
  && !share.untried?.some(test => test.slice(test.indexOf(" ") + 1) === key.slice(key.indexOf(" ") + 1));
const countsCopies = name => isDivided(name) || name === "Browser: test:panel, 20 times";
const otherProject = (key, a, b) => {
  const [, project, test] = /^\[(\w+)\] (.+)$/s.exec(key) ?? [];
  if (project === a || project === b) return `[${project === a ? b : a}] ${test}`;
};
const unique = some => [...new Set(some)];
const isSame = (one, other) => JSON.stringify(one) === JSON.stringify(other);

/**
 * What is wrong with the parts themselves, whatever their tests say. Each entry is one sentence. `told` is what each part
 * put down, see `tell` in check.mjs, and `wanted` has all that there have to be.
 */
export function gaps({ plan, told, commit, verified = [], wanted = Object.values(partsOf(plan)).flat() }) {
  const wrong = [];
  const { kindOf, counts } = layout(plan.division ?? "ordinary");
  if (plan.commit !== commit) return [`the plan belongs to ${plan.commit?.slice(0, 7)}`];
  for (const name of wanted) {
    const its = told.filter(one => one.part === name);
    if (its.length !== 1) wrong.push(`${name} ${its.length === 0 ? "is missing" : "came twice"}`);
  }
  for (const one of told) {
    if (!wanted.includes(one.part)) wrong.push(`nobody asked for ${one.part}`);
    else {
      if (counts && one.division !== plan.division) wrong.push(`${one.part} used another division`);
      const { kind, at } = readPart(one.part), seen = new Set();
      for (const { name, isRepeat, share } of one.steps) {
        const planned = plan.steps.find(step => step.name === name);
        // Page jobs and the Web step build the page locally while the shared build runs.
        const local = name === "Web: build the page" && (kind === "pages" || kind === "small");
        if (seen.has(name) || !planned || !local && (kindOf(name) !== kind || at !== 1 && !isDivided(name)))
          wrong.push(`unexpected step "${name}" in ${one.part}`);
        if (Boolean(isRepeat) !== Boolean(planned?.isRepeat) || share?.late?.length && (!planned?.isRepeat || counts))
          wrong.push(`${one.part} disagrees with the plan about repeats of "${name}"`);
        seen.add(name);
      }
      for (const { step } of one.late) {
        if (counts || !seen.has(step) || !plan.steps.some(one => one.name === step && one.isRepeat))
          wrong.push(`${one.part} ran out of time for "${step}"`);
      }
    }
    if (one.profile !== plan.profile || !isSame(one.repeatInputs, plan.repeatInputs)) wrong.push(`${one.part} used another selection`);
    if (one.commit !== commit) wrong.push(`${one.part} ran ${one.commit?.slice(0, 7)}`);
    if (one.isStopped) wrong.push(`${one.part} was stopped`);
    // `main` can move while a check runs, and then another choice can have steps of the same names.
    if (!one.since || one.since !== plan.since || !isSame(one.guarded, plan.guarded)) wrong.push(`${one.part} compared with another state of the trunk`);
    if (!isSame(one.everyStep, plan.steps.map(step => step.name))) wrong.push(`${one.part} chose other steps than the plan`);
  }
  if (wrong.length > 0) return wrong;
  for (const { name, isRepeat } of plan.steps) {
    const kind = kindOf(name), its = told.filter(({ part }) => readPart(part).kind === kind).filter(({ part }) => isDivided(name) || readPart(part).at === 1);
    const ran = its.map(one => one.steps.find(step => step.name === name));
    if (name === "Web: build the page" && its.length === 0) continue;
    if (ran.length === 0 || ran.some(one => !one)) {
      wrong.push(`no part ran "${name}"`);
      continue;
    }
    // `none` is a share without a test, and only a repeat may find no time. Neither can have run something.
    const isGood = ({ is, share }) => ["pass", "FAIL", "not run"].includes(is) || !share?.ran?.length && (is === "none" ? isDivided(name) && share?.all?.length > 0 : is === "no time" && isRepeat);
    if (!ran.every(isGood)) wrong.push(`"${name}" has no result`);
    // One that failed says so by itself, and can have ended before it named its tests. If all named them, one that nobody ran still shows.
    if (!countsCopies(name) || ran.some(one => one.is === "not run" || one.is === "FAIL" && !one.share?.all)) continue;
    if (kind === "rust" && !ran.every(one => Array.isArray(one.share?.untried))) wrong.push(`no part says which tests of "${name}" could not be tried`);
    const { all } = ran[0].share ?? {};
    if (!Array.isArray(all) || !ran.every(one => isSame(one.share?.all, all) && Array.isArray(one.share.ran))) {
      wrong.push(`the parts of "${name}" do not agree on its tests`);
      continue;
    }
    if (!all.length || all.some(key => typeof key !== "string" || !key.trim())) {
      wrong.push(`"${name}" has no valid list of tests`);
      continue;
    }
    // Only an ordinary check can run out of time for repeats.
    const late = isRepeat ? [...ran.flatMap(one => one.share.late ?? []), ...told.flatMap(one => one.late).filter(one => one.step === name).map(one => one.key)] : [];
    const copies = Number(/, (\d+) times$/.exec(name)?.[1] ?? 1);
    const played = Map.groupBy(ran.flatMap(one => one.share.ran), key => key), missed = new Set(late);
    if (copies === 1 && !ran.some(({ share }) => share.ran.some(key => tried(share, key))))
      wrong.push(`no test of "${name}" was tried`);
    const normal = /^Rust: new and changed tests, (5|20) times$/.test(name) ? "Rust: the tests"
      : /^(Browser: test:(browser|host|panel)), (3|10|20) times$/.exec(name)?.[1];
    const ordinary = normal ? told.flatMap(one => one.steps).filter(step => step.name === normal) : [];
    const panel = normal === "Browser: test:panel", chrome = panel && chromeOnly(ordinary[0], ran[0]);
    const triedFirst = key => ordinary.some(step => step.is === "pass" && step.share?.ran?.includes(key) && tried(step.share, key));
    const covered = key => !panel && ordinary.length && verified.length && verified.includes(digest(key)) && triedFirst(key);
    const expected = new Set(all);
    if (panel && all.some(key => !expected.has(otherProject(key, "chrome", "webkit"))))
      wrong.push("the list of panel tests needs both Chrome and WebKit");
    const excluded = key => chrome && key.startsWith("[webkit] ");
    const without = all.filter(key => !played.has(key) && !missed.has(key) && !covered(key) && !excluded(key));
    if (copies === 20) {
      if ([...ordinary, ...ran].some(missingSkips)) {
        wrong.push(`missing skip counts for "${name}"`);
        continue;
      }
      const skips = Map.groupBy(ran.flatMap(step => step.share.skipped ?? []), key => key);
      const screenSkip = ([key, skipped]) => {
        if (!/^Browser: test:(browser|host)$/.test(normal) || skipped.length !== copies) return false;
        const other = otherProject(key, "desktop", "phone");
        return expected.has(key) && played.get(key)?.length === copies
          && ordinary.some(step => step.is === "pass" && step.share?.ran.includes(key) && step.share.skipped?.includes(key))
          && expected.has(other) && !skips.has(other) && triedFirst(other) && (played.get(other)?.length === copies || covered(other));
      };
      const changedScreen = kind !== "rust" && !panel && ordinary.some(step => step.share?.skipped?.some(key => expected.has(key) && !skips.has(key)));
      if (changedScreen || ![...skips].every(screenSkip) || ran.some(step => step.share.untried?.length || !chrome && /Not tried: /i.test(step.said)))
        wrong.push(`a changed test was skipped in "${name}"`);
      if (chrome && [...played.keys()].some(key => !key.startsWith("[chrome] "))) wrong.push("the panel projects changed between runs");
    }
    if (expected.size !== all.length) wrong.push(`the list of "${name}" names a test twice`);
    if (without.length > 0) wrong.push(`no part ran ${without.length} of ${all.length} tests of "${name}", such as ${without[0]}`);
    if ([...played.keys(), ...missed].some(key => !expected.has(key))) wrong.push(`a part ran tests outside the list of "${name}"`);
    const uneven = all.find(key => played.has(key) && (played.get(key).length !== copies || missed.has(key)));
    if (uneven) wrong.push(`the parts of "${name}" disagree on how often to play ${uneven}`);
    const skipped = new Set(ran.flatMap(({ share }) => (share.skipped ?? []).filter(key => share.ran.includes(key))));
    const changed = ran.flatMap(one => one.share.skippedInReplay ?? []).find(key => !skipped.has(key));
    if (changed) wrong.push(`only the replay of "${name}" skipped ${changed}`);
  }
  return wrong;
}

/**
 * The areas whose guards did not all run, because a test found that this computer lacks what it needs. It passes then or is skipped, and
 * only says so. The own computers try all of these. What is not in a program at all, such as the tests for a Mac, is missing there too
 * and counts for nothing here. The tests inside of a crate stand in no table of guards, nor do those of other languages, so these count for all.
 */
export function unsure(told) {
  const steps = told.flatMap(one => one.steps), programs = steps.flatMap(one => one.share?.untried ?? []).map(one => one.split(" ")[0]);
  if (steps.some(one => /\bNOT TRIED\b/.test(one.said)) || programs.some(one => /^orchard(_|$)/.test(one) || !/^[\w-]+$/.test(one))) return AREAS;
  return AREAS.filter(area => programs.some(one => guardsOfAreas([area]).includes(one)));
}

/** What a step of Node or Python skipped, with its reason, because its number alone tells nobody that a computer was too small. */
const skippedIn = ({ name, said }) => [...said.matchAll(/^ *ok \d+ - (.+) # SKIP (.+)$|^skipped (.+?): (.+)$/gm)].map(([, test, why, other, its]) => `${name}, skipped: ${test ?? other}: ${why ?? its}`);

/** One output in the words of check.mjs, which `judge` reads. A divided step stands in it once for each part. */
export function joined({ plan, told, seconds, what }) {
  const order = plan.steps.map(one => one.name);
  const all = told.flatMap(({ part, steps }) => steps.map(one => ({ ...one, is: one.is ?? "not run", from: readPart(part) })))
    .filter(one => !["none", "no time"].includes(one.is))
    .sort((a, b) => order.indexOf(a.name) - order.indexOf(b.name) || a.from.at - b.from.at)
    .filter((one, at, all) => one.name !== "Web: build the page" || one.is !== "pass" || all.findIndex(other => other.name === one.name) === at)
    .map(one => ({ ...one, name: one.from.of > 1 && isDivided(one.name) ? `${one.name}, ${one.from.at} of ${one.from.of}` : one.name, took: one.took ?? " ".repeat(8) }));
  const missed = unique(told.flatMap(one => one.repeated.missed)), brought = unique(told.flatMap(one => one.repeated.all));
  // Each part tried its own failures again, but only all together are more than a few by chance, see chance.mjs. A quick check tries none.
  const failures = told.flatMap(one => one.failures ?? []), says = verdict(failures, [], told.flatMap(one => one.unnamed ?? []));
  const without = unsure(told), guarded = plan.guarded.filter(one => !without.includes(one)), leftOut = unique([...told.flatMap(one => one.leftOut), ...told.flatMap(one => one.steps).flatMap(skippedIn)]);
  return [
    ...all.filter(one => one.is !== "not run").map(one => `\n== ${one.name}: ${one.command}\n${one.said}\n${one.is} ${one.took}  ${one.name}`),
    ...(says ? [`\n${says}`] : []),
    `\nWhat ran: ${what}, ${seconds.toFixed(1)} s:`,
    ...all.map(one => `${one.is.padEnd(7)} ${one.took}  ${one.name}`),
    ...(brought.length > 0 ? [`\nRepeated: ${brought.length - missed.length} of ${brought.length} new and changed tests${missed.length > 0 ? `. Not repeated: ${missed.slice(0, 20).join(", ")}${missed.length > 20 ? ` and ${missed.length - 20} more` : ""}` : ""}`] : []),
    ...(plan.testless && plan.testless === plan.steps.length && all.every(one => one.is === "pass") ? [`\n${saysNoTest(plan.testless)}`] : []),
    ...(guarded.length > 0 ? [`\nAll that guards ${guarded.join(", ")} ran.`] : []),
    ...(leftOut.length > 0 ? [`\nLeft out, so this is not the whole suite:\n${leftOut.map(one => `  ${one}`).join("\n")}`] : []),
  ].join("\n") + "\n";
}

/** How the whole ended, as `judge` says it. A failure counts even if a part is missing, and a pass only if none is. */
export function result({ plan, told, commit, seconds, what, verified }) {
  const wrong = gaps({ plan, told, commit, verified });
  // A missing time can hide the entire row from the log reader. Check the original reports first.
  if (what === "the whole" || what === AFFECTED) {
    for (const step of told.flatMap(one => one.steps)) {
      if (step.is === "none" && isDivided(step.name) && step.share?.ran?.length === 0) continue;
      if (!["pass", "FAIL"].includes(step.is) || typeof step.took !== "string" || !/^(?=.{8,9}$) *\d+\.\d s$/.test(step.took))
        wrong.push(`"${step.name}" has no timed result`);
    }
  }
  const log = joined({ plan, told: told.filter(one => one.commit === commit), seconds, what });
  const isRed = told.some(one => one.commit === commit && one.steps.some(step => step.is === "FAIL"));
  if (wrong.length > 0 && !isRed) return { state: "error", title: `No result: ${wrong[0]}${wrong.length > 1 ? `, and ${wrong.length - 1} more` : ""}`, text: wrong.join("\n") };
  const said = judge({ code: isRed ? 1 : 0, log, runs: what });
  const missing = unsure(told).filter(one => plan.guarded.includes(one));
  if (said.state === "success" && missing.length > 0) said.title += `. Not all that guards ${missing.join(", ")} can run here`;
  if (wrong.length === 0) return said;
  // Nobody knows what the missing part would have said, so this is never red by chance only.
  return { ...said, ...(said.title.startsWith(ONLY_BY_CHANCE) && { title: `Failed, and ${wrong[0]}` }), text: `Besides: ${wrong.join("; ")}\n\n${said.text}` };
}

const AFFECTED = "the affected checks";
const required = {
  lint: ["Format", "Rust: lint", "Rust: in the documentation"],
  small: ["Repository", "Web", "Script: choice", "Script: merge", "Script: Rust tests", "Script: try", "Script: callers", "Script: tidy", "Skill pack"],
  build: ["Rust: build the tests", "Rust: build the Host for the page", "Web: build the page"],
  service: ["Rust: Orchard as a service"], plugins: ["Contracts"], rust: ["Rust: the tests"],
  pages: ["Browser: test:browser", "Browser: test:panel", "Web: build the page"], host: ["Browser: test:host"],
};

// The queue judge has the base checked out. Inspect the proposed tree without loading code from it.
function discovered(plan, names, profile, wholeTry, cwd) {
  if (profile && ![plan.commit, plan.since].every(id => typeof id === "string" && /^[a-f0-9]{40}$/.test(id))) return false;
  const checks = profile ? execFileSync("git", ["ls-tree", "-r", "--name-only", "-z", plan.commit, "--", "artifact-types"], { cwd, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] })
    .split("\0").flatMap(file => /^artifact-types\/([^/]+)\/check\.mjs$/.exec(file)?.slice(1) ?? [])
    : readdirSync(path(cwd, "artifact-types")).filter(name => existsSync(path(cwd, "artifact-types", name, "check.mjs")));
  if (checks.some(name => !names.has("Kind: " + name))) return false;
  const repeats = [];
  if (profile || wholeTry) {
    const { changed, nearby } = plan.repeatInputs ?? {};
    if (!Array.isArray(changed) || typeof nearby !== "boolean") return false;
    if (profile) {
      const expected = repeatsAt(cwd, plan.since, plan.commit);
      if (expected.changed.some(kind => !changed.includes(kind)) || expected.nearby && !nearby) return false;
    }
    for (const kind of changed) {
      if (!["rust", "browser", "host", "panel"].includes(kind)) return false;
      repeats.push(kind === "rust" ? `Rust: new and changed tests, ${profile ? 20 : 5} times` : `Browser: test:${kind}, ${profile ? 20 : 10} times`);
    }
    if (nearby) repeats.push("Browser: test:browser, 3 times");
  } else if (plan.repeatInputs) return false;
  return isSame(repeats.sort(), [...names].filter(name => /, \d+ times$/.test(name)).sort());
}

// The expected jobs come from the trusted review. Even a consistent set of artifacts cannot excuse a skipped job.
export function complete(plan, profile, jobs, cwd = root) {
  const wholeTry = !profile && plan.division !== "ordinary";
  if (plan.profile !== (profile || undefined) || !jobs && !wholeTry) return false;
  const kinds = !profile || profile === "all" ? Object.keys(required) : profile.split(",");
  const names = new Set(plan.steps.map(step => step.name));
  if (names.size !== plan.steps.length || !["lint", "small"].every(kind => kinds.includes(kind))
    || !kinds.every(kind => required[kind]?.every(name => names.has(name)))) return false;
  const { kindOf } = layout(plan.division);
  if (plan.steps.some(step => step.kind !== kindOf(step.name) || step.isRepeat)) return false;
  try {
    if (!discovered(plan, names, profile, wholeTry, cwd)) return false;
  } catch {
    // The judge must be able to read both revisions. An unreadable input cannot excuse a missing suite.
    return false;
  }
  const parts = partsOf(plan), found = new Set(Object.values(parts).flat().map(name => readPart(name).kind));
  const selected = kinds.filter(kind => kind !== "plugins" || plan.division !== "pages-10");
  if (found.size !== selected.length || selected.some(kind => !found.has(kind))) return false;
  if (wholeTry && !jobs) return true;
  return ["announce", "plan", "build", "behind", "alone"].every(name =>
    jobs[name]?.result === (parts[name]?.length === 0 ? "skipped" : "success"));
}

/** Only a complete run can excuse a first failure. An unreported test or a failed repeat is never a pass. */
export function queueResult({ plan, told, commit, base, seconds, division, verified, profile, jobs, cwd }) {
  const missing = title => ({ state: "error", title: "No result: " + title, text: "" });
  if (!profile && plan.profile) return missing("the review did not select a partial check");
  if (!["group", "pages-10"].includes(division) || plan.division !== division) return missing("the plan did not use the selected division");
  const { build, behind, alone } = partsOf(plan);
  if (!profile && (!build.length || behind.length + alone.length !== LINUX)) return missing("the plan lacks part of the whole check");
  const what = profile ? AFFECTED : "the whole", answer = result({ plan, told, commit, seconds, what, verified });
  const incomplete = told.some(one => one.what !== what || !Array.isArray(one.failures) || !Array.isArray(one.unnamed)
    || one.steps.some(step => step.is === "not run" || countsCopies(step.name) && !step.share?.all));
  const failures = told.flatMap(one => one.failures ?? []), wrong = told.flatMap(one => one.unnamed ?? []);
  const first = failures.find(one => one.is !== "held") ?? failures[0];
  const failed = { state: "failure", title: first ? `Failed: ${keyOf(first)}` : wrong[0]?.tests[0] ?? answer.title, text: answer.text };
  if (answer.state === "error") return answer;
  if (plan.commit !== commit || plan.since !== base || !complete(plan, profile, jobs, cwd))
    return answer.state === "failure" ? failed : missing("the selected checks or their repeat evidence are incomplete");
  const missingClient = told.flatMap(one => one.steps).flatMap(one => one.share?.untried ?? []).find(name => /^(claude_commands|conversations|long_answers|words_to_claude|words_to_codex) /.test(name))
    ?? told.flatMap(one => one.leftOut).find(line => /Not tried: .*(Claude Code|Codex)/.test(line));
  if (missingClient) return answer.state === "failure" ? failed : { ...answer, state: "error", title: `No result: not tried there: ${missingClient}` };
  if (incomplete || gaps({ plan, told, commit, verified }).length) return answer.state === "failure" ? failed : { ...answer, state: "error", title: "No result: the whole run is incomplete or used another base" };
  if (answer.state === "failure" && (!answer.title.startsWith(ONLY_BY_CHANCE) || !failures.length)) return failed;
  if (wrong.length || failures.length > MOST_BY_CHANCE || new Set(failures.map(keyOf)).size !== failures.length
    || failures.some(one => one.commit !== commit || one.is !== "held" || one.tries?.of !== ROW_TRIES || one.tries.passed !== ROW_TRIES || one.tries.isFileWrong)
    || told.some(one => one.steps.some(step => step.is === "FAIL" && !one.failures.some(failure => failure.step === step.name)))) return failed;
  const { passed } = readLog(joined({ plan, told, seconds, what })), without = unsure(told);
  if (!passed) return failed;
  return { ...answer, state: "success", title: failures.length ? `Passed after twenty repeats of ${failures.map(keyOf).join(", ")}` : answer.title,
    passed, guarded: profile && profile !== "all" ? [] : AREAS.filter(area => !without.includes(area)), failures };
}

const { SHA: commit, RUNNER_TEMP: temporary = "", GITHUB_REPOSITORY: repository } = process.env;
const TOLD = path(temporary, "told"), PLAN = path(TOLD, "plan.json"), PACKED = path(temporary, "built", "built.tar.zst"), BUILT = path(root, "target/check/built.json");
// A whole try plays the same steps on the test merge. It has its own read-only report.
const event = () => process.env.GITHUB_EVENT_NAME === "workflow_dispatch" && process.env.BASE
  ? { merge_group: { base_sha: process.env.BASE } } : JSON.parse(readFileSync(process.env.GITHUB_EVENT_PATH, "utf8"));
/** What checks.mjs chooses on the own computers too. */
const onPull = process.env.GITHUB_EVENT_NAME === "pull_request" && process.env.QUEUED === "true";
const onGroup = process.env.GITHUB_EVENT_NAME === "merge_group" && process.env.SELECTION;
const compare = onPull ? execFileSync("git", ["merge-base", ORIGINS, commit], { encoding: "utf8" }).trim() : onGroup && process.env.JUDGE;
let profile = onGroup;
if (onPull) {
  const { selection } = await import("./affected.mjs");
  profile = process.env.FULL === "yes" ? "all" : selection({ judge: compare, links: [{ commit }] }, saidStrict(event().pull_request.body)).profile;
}
const chosen = () => profile ? { runs: AFFECTED, flags: ["--browser", "--row"] } : choose(event());
/** What check.mjs gets. No test may have the job's token, nor words such as CI, which change what tools do. check.mjs needs to know that GitHub throws the computer away, and hands that on to nobody. */
export const forCheck = env => ({ ...outside(env), ...(env.RUNNER_ENVIRONMENT === "github-hosted" && { ORCHARD_AT_GITHUB: "1" }) });
const verified = forGroup(process.env);
const env = { ...forCheck(process.env), ...(profile && { PROFILE: profile, COMPARE: compare }), VERIFIED: JSON.stringify(verified), ORCHARD_IN_LANE: "1", PLAYWRIGHT_BROWSERS_PATH: path(homedir(), process.platform === "darwin" ? "Library/Caches/ms-playwright" : ".cache/ms-playwright") };

/** What a test says could look like an order to the runner. Until it hears this word, it takes none. */
export function quietly(what) {
  const word = crypto.randomUUID();
  console.log(`::stop-commands::${word}`);
  return Promise.resolve(what()).finally(() => console.log(`\n::${word}::`));
}
const check = (...more) => quietly(() => new Promise((done, failed) => {
  const child = spawn(process.execPath, ["scripts/check.mjs", ...chosen().flags, ...more], { cwd: root, env, stdio: "inherit" });
  child.on("error", failed).on("close", code => done(code ?? 1));
}));

async function plan() {
  mkdirSync(TOLD, { recursive: true });
  const code = await check("--plan", PLAN);
  if (code !== 0) return process.exitCode = code;
  const said = { ...JSON.parse(readFileSync(PLAN, "utf8")), began: Date.now() };
  const repeat = onPull && said.steps.find(step => step.name === "Rust: new and changed tests, 20 times");
  if (said.division !== divisionFor(process.env.DIVISION, repeat?.seconds)) throw new Error("The plan changed the selected division.");
  writeFileSync(PLAN, JSON.stringify(said));
  // The trunk as it is now, for all parts, because it can move until they begin.
  const trunk = execFileSync("git", ["rev-parse", ORIGINS], { cwd: root, encoding: "utf8" }).trim();
  for (const [name, value] of Object.entries({ ...partsOf(said), trunk })) {
    console.log(`${name}: ${JSON.stringify(value)}`);
    appendFileSync(process.env.GITHUB_OUTPUT, `${name}=${JSON.stringify(value)}\n`);
  }
}

/** For the step that makes a file of the run from it, also if what failed passed in the tries. That one takes only this folder, which is new, and only if this came to its end. */
async function kept() {
  let says;
  try {
    const folder = mkdtempSync(path(temporary, "failed-")), its = take(path(root, "web/test-results"), folder, { isPublic: true });
    says = sayKept(its, "the files of this run whose names begin with \"failed-\"");
    if (its.taken > 0) appendFileSync(process.env.GITHUB_OUTPUT, `folder=${folder}\n`);
  } catch (error) {
    says = `What failed page tests left could not be kept: ${error.message}`;
    process.exitCode = 1;
  }
  if (says) await quietly(() => console.log(onOneLine(says)));
}

async function run(part) {
  mkdirSync(TOLD, { recursive: true });
  const file = path(TOLD, `${part.replaceAll(/\W/g, "-")}.json`);
  const code = await check("--verbose", "--part", sayPart(readPart(part)), "--tell", file);
  // The join still sees every failure. It alone can count them across parts and ask about earlier issues.
  if (code === 1 && event().merge_group && existsSync(file)) {
    const { failures, unnamed, isStopped } = JSON.parse(readFileSync(file, "utf8"));
    if (!isStopped && !unnamed.length && failures.length && failures.every(one => one.is === "held")) return;
  }
  process.exitCode = code;
}

/** All that `pnpm built` makes. A part with a real Host builds none of it, and serves both. */
export const PAGE = ["web/dist", "web/.components"];
function pack() {
  // A check that opens no page has neither.
  const made = PAGE.filter(one => existsSync(path(root, one))), missing = PAGE.filter(one => !made.includes(one));
  if (made.length > 0 && missing.length > 0) throw new Error(`The page was built, but ${missing.join(" and ")} is not there.`);
  mkdirSync(path(PACKED, ".."), { recursive: true });
  const { files } = JSON.parse(readFileSync(BUILT, "utf8")), list = path(temporary, "files");
  writeFileSync(list, [...files, "target/check/built.json", ...made].join("\n"));
  execFileSync("sh", ["-c", 'tar -c -T "$1" | zstd -T0 -3 -q -f -o "$2"', "sh", list, PACKED], { cwd: root, stdio: "inherit" });
}

function unpack() {
  execFileSync("sh", ["-c", 'zstd -d -q -c "$1" | tar -x', "sh", PACKED], { cwd: root, stdio: "inherit" });
  // The programs need the room, and check.mjs starts nothing below 10 GB.
  rmSync(PACKED);
  const { commit: its } = JSON.parse(readFileSync(BUILT, "utf8"));
  if (its !== commit) throw new Error(`These programs were built from ${its}, and not from ${commit}.`);
}

export const cut = (text, most) => text.length <= most ? text : `${text.slice(0, most)}…`;
/** Each report stands on its own. A broken file cannot hide a failure in another one. */
export function readReports(folder) {
  const reports = { told: [], unreadable: false };
  for (const name of existsSync(folder) ? readdirSync(folder) : []) {
    if (!name.endsWith(".json")) continue;
    try {
      const one = JSON.parse(readFileSync(path(folder, name), "utf8"));
      if (name === "plan.json") reports.plan = one;
      else reports.told.push(one);
    } catch {
      reports.unreadable = true;
    }
  }
  return reports;
}

function failureIn(told, commit) {
  const red = told.find(one => one.commit === commit && one.steps.some(step => step.is === "FAIL"));
  if (!red) return;
  const failure = red.failures?.find(one => one.is !== "held") ?? red.failures?.[0];
  return failure ? keyOf(failure) : red.unnamed?.[0]?.tests[0] ?? red.steps.find(step => step.is === "FAIL").name;
}

export function fromReports({ plan, told, unreadable }, { commit, group, division, base, what, profile, jobs, cwd }) {
  if (unreadable) {
    const name = failureIn(told, commit);
    return name ? { state: "failure", title: `Failed: ${name}. Another report is unreadable`, text: "" }
      : { state: "error", title: "No result: a report is unreadable", text: "" };
  }
  if (!plan) return { state: "error", title: "No result: nobody planned this check. If only some jobs were started again, start all of them", text: "" };
  if (!group && what === "the whole" && (plan.profile || plan.since !== commit || plan.division !== "ordinary"
    || told.some(one => one.what !== what || one.profile))) return { state: "error", title: "No result: a push needs its own full run", text: "" };
  const answer = (group ? queueResult : result)({ plan, told, commit, division, base, verified, profile, jobs, cwd, seconds: (Date.now() - plan.began) / 1000, what });
  if (!group && what === "the whole" && answer.state === "success" && (!complete(plan, undefined, jobs, cwd) || told.some(one => one.late.length)))
    return { state: "error", title: "No result: the full suite did not run", text: "" };
  return answer;
}

async function join() {
  const { runs } = chosen(), group = event().merge_group;
  const reports = readReports(TOLD), { plan: its, told: parts } = reports;
  // A lost result job can hide a failure that its parts already reported. Never use an earlier pass to fill a gap.
  const previous = group && readReports(path(temporary, "previous"));
  if (previous?.unreadable) reports.unreadable = true;
  const jobs = process.env.JOBS && JSON.parse(process.env.JOBS);
  let answer = fromReports(reports, { commit, group, profile, jobs, division: process.env.DIVISION, base: compare || process.env.BASE || group?.base_sha, what: runs });
  if (profile && !group && answer.state === "success") {
    if (its.since !== compare || !complete(its, profile, jobs) || parts.some(one => one.late.length || one.steps.some(step => step.is === "not run")))
      answer = { state: "error", title: "No result: the selected jobs did not all run", text: "" };
    else {
      const proof = repeated(parts, commit, execFileSync("git", ["rev-parse", commit + "^{tree}"], { encoding: "utf8" }).trim());
      // A second line, even in output from a test, invalidates the evidence.
      console.log("REPEATED " + JSON.stringify(proof ?? null));
    }
  }
  const first = previous && failureIn(previous.told, commit);
  if (first) answer = { state: "failure", title: `First attempt failed: ${first}. Second attempt: ${answer.title}`, text: answer.text };
  const { state, title, text } = answer;
  await quietly(() => console.log(cut(`${title}.\nCommit ${commit}.\n\n${text}`, 60_000)));
  // For names.mjs, which compares them with those of the owner's computer.
  if (its && !reports.unreadable && !event().pull_request) await quietly(() => console.log(testsIn(joined({ plan: its, told: parts, seconds: 0, what: runs })).map(one => TEST + one).join("\n")));
  appendFileSync(process.env.GITHUB_STEP_SUMMARY, `~~~~~~~~\n${cut(`${title}.\n\n${text}`, 30_000).replaceAll("~~~~~~~~", "~~~~~~~")}\n~~~~~~~~\n`);
  if (state !== "success") process.exitCode = 1;
  if (group) {
    const failures = Buffer.from(JSON.stringify(answer.failures ?? [])).toString("base64");
    const red = parts.filter(one => one.commit === commit && one.steps.some(step => step.is === "FAIL")).map(one => one.part);
    if (profile) appendFileSync(process.env.GITHUB_OUTPUT, `selection=${profile}\n`);
    appendFileSync(process.env.GITHUB_OUTPUT, `state=${state}\ncommit=${commit}\npassed=${answer.passed ?? 0}\nguarded=${answer.guarded?.join(",") ?? ""}\nfailures=${failures}\nreason=${Buffer.from(cut(title, 500)).toString("base64")}\nred=${Buffer.from(JSON.stringify(red)).toString("base64")}\n`);
    return;
  }
  const { pull_request: pull } = event();
  // GitHub gives a fork no right to write here, whatever its workflow asks for. So no green mark may stand there either.
  if (pull && pull.head.repo?.full_name !== repository) {
    console.log("This comes from a fork, so its result stands only here and nobody can merge by it. Who may write to this repository can push the branch here.");
    return process.exitCode = 1;
  }
  execFileSync("gh", ["api", `repos/${repository}/statuses/${commit}`, "--silent", "-f", `context=${pull ? "Linux" : AT_GITHUB}`, "-f", `state=${state}`, "-f", `description=${cut(title, 139)}`,
    "-f", `target_url=${process.env.GITHUB_SERVER_URL}/${repository}/actions/runs/${process.env.GITHUB_RUN_ID}`], { stdio: "inherit", timeout: 60_000 });
  appendFileSync(process.env.GITHUB_OUTPUT, `said=yes\nchance=${!pull && !reports.unreadable && byChance(parts).length > 0 ? "yes" : "no"}\n`);
}

/** As checks.mjs leaves them: those that passed in all tries and count all the same. */
const byChance = told => told.filter(one => one.commit === commit).flatMap(one => one.failures ?? []).filter(one => one.is === "held");
/** In a job of its own, because no job that checks a pull request may write this. */
function chance() {
  const again = byChance(readdirSync(TOLD).filter(one => one !== "plan.json").map(name => JSON.parse(readFileSync(path(TOLD, name), "utf8"))));
  if (again.length === 0) return;
  execFileSync("gh", ["api", `repos/${repository}/check-runs`, "--silent", "-f", `name=${CHANCE}`, "-f", `head_sha=${commit}`, "-f", "conclusion=neutral",
    "-f", `output[title]=${again.length} failed and then passed each time`, "-f", `output[summary]=node scripts/merge.mjs chance ${commit}`, "-f", `output[text]=What it reads:\n\n${hidden(again, "again")}`], { stdio: "inherit", timeout: 60_000 });
}

/** Minutes that all of `main` lets pull requests go first. After that it begins anyway, or with many of them it never would. */
const POLITE = 10;
/** How many checks of pull requests have a job that found no computer yet. One that still waits for another job is not in GitHub's list. */
const waiting = () => {
  const ask = (what, jq) => execFileSync("gh", ["api", `repos/${repository}/actions/${what}`, "--jq", jq], { encoding: "utf8", timeout: 60_000 }).split("\n").filter(Boolean);
  return ask("workflows/github.yml/runs?event=pull_request&per_page=50", '.workflow_runs[] | select(.status != "completed") | .id')
    .filter(id => ask(`runs/${id}/jobs?per_page=100`, '.jobs[] | select(.status == "queued") | .id').length > 0).length;
};
/** GitHub gives places in the order of asking. So whoever can wait has to do that before it asks. */
async function wait() {
  for (const end = Date.now() + POLITE * 60_000; Date.now() < end; await pause(30_000)) {
    let many;
    try {
      many = waiting();
    } catch {
      return console.log("GitHub does not say who waits, so this begins.");
    }
    if (many === 0) return console.log("No pull request waits for a computer.");
    console.log(`${many} checks of pull requests wait for a computer, so this waits too.`);
  }
  console.log(`This waited ${POLITE} minutes and begins now.`);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [name, ...more] = process.argv.slice(2), what = { plan, run, pack, unpack, join, wait, chance, kept }[name];
  if (!what || more.length !== (name === "run" ? 1 : 0)) throw new Error("Usage: node scripts/github/parts.mjs plan | run <part> | pack | unpack | join | wait | chance | kept");
  await what(...more);
}
