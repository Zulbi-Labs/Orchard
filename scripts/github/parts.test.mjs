// Guards rights: a divided check passes only if all of it ran, and a stranger reaches nothing
// node --test scripts/github/parts.test.mjs
// Whether a check that was divided over several computers says what really ran.
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { chmodSync, cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join as path, matchesGlob } from "node:path";
import { test } from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import { PARTS, isDivided, kindOf, readPart, secondsOfStep, share } from "../divide.mjs";
import { EACH, GROUP, GROUPS, LINUX, MACS, OF_A_CHECK, PLACES, SINGLES, WHOLES as TRIES } from "../places.mjs";
import { TRUNK } from "../trunk.mjs";
import { EVERY_KIND } from "../what-to-check.mjs";
import { AT_GITHUB, coveredBy, hasRepeated, WHOLES } from "../what-ran.mjs";
import { forCheck, gaps, PAGE, partsOf, queueResult, result } from "./parts.mjs";

const SHA = "a".repeat(40), OLD = "b".repeat(40);
const NAMES = ["Web: build the page", "Repository", "Format", "Rust: build the tests", "Rust: the nearest tests and the guards", "Browser: test:browser, the guards", "Browser: test:host",
  "Rust: new and changed tests, 5 times", "Rust: build the Host for the page", "Rust: Orchard as a service"];
const RUST = NAMES[4], AGAIN = NAMES[7], PAGES = NAMES[5];
const plan = { commit: SHA, since: OLD, guarded: ["rights"], steps: NAMES.map(name => ({ name, kind: kindOf(name), isRepeat: name === AGAIN, seconds: name === RUST ? 4000 : 0 })) };
const TESTS = Array.from({ length: 10 }, (_, at) => `journeys/a.rs test_${at}`);
const said = { rust: many => `test result: ok. ${many} passed; 0 failed; 1 ignored; 0 measured`, other: "ℹ pass 3\nℹ fail 0\nℹ skipped 0" };

/** What each part says if all is well. */
function good(its = plan) {
  const { build, behind, alone } = partsOf(its), everyStep = its.steps.map(one => one.name);
  return [...build, ...behind, ...alone].map((text) => {
    const part = readPart(text), names = its.steps.filter(step => step.kind === part.kind && (part.at === 1 || isDivided(step.name))).map(step => step.name);
    return { commit: SHA, since: OLD, division: its.division, repeatInputs: its.repeatInputs, part: text, what: "the quick check", everyStep, guarded: its.guarded, leftOut: ["Contracts"], isStopped: false, late: [], repeated: { all: ["a", "b"], missed: [] },
      steps: names.map((name) => {
        const all = isDivided(name) ? TESTS : undefined, ran = all && share(all, part, { keyOf: one => one, secondsOf: () => 1 }).flatMap(key => Array(Number(/, (\d+) times$/.exec(name)?.[1] ?? 1)).fill(key));
        return { name, is: "pass", took: "   1.0 s", command: "x", said: all ? said.rust(ran.length) : said.other, isRepeat: Boolean(its.steps.find(step => step.name === name).isRepeat), ...(all && { share: { all, ran, late: [], untried: [] } }) };
      }) };
  });
}
const end = told => result({ plan, told, commit: SHA, seconds: 125, what: "the quick check" });
const stepOf = (told, part, name) => told.find(one => one.part === part).steps.find(one => one.name === name);

test("all parts together say the same as one check, in the words that merge.mjs reads", () => {
  const { state, title, text } = end(good());
  assert.equal(state, "success", title);
  assert.match(title, /^Passed the quick check, all of rights: \d+ tests, \d+ skipped, in 2 min\. Without the Mac's part$/);
  assert.deepEqual([hasRepeated({ state, description: title }), coveredBy({ state, description: title })], [true, ["rights"]]);
  assert.match(text, /the guards, 2 of 3/);
});

test("a change that needs no test passes without one, but only if each step that the plan names passed", () => {
  const TWO = ["Repository", "Format"], few = (...more) => ({ ...plan, guarded: [], testless: 2, steps: [...TWO, ...more].map(name => ({ name, kind: kindOf(name), seconds: 0 })) });
  /** Both steps passed, each in its part. Of any other step nothing arrived. */
  const ends = (its, spoil = () => {}) => {
    const told = TWO.map(name => ({ commit: SHA, since: OLD, part: kindOf(name), what: "the quick check", everyStep: its.steps.map(one => one.name), guarded: [], leftOut: [], isStopped: false, late: [], repeated: { all: [], missed: [] },
      steps: [{ name, is: "pass", took: "   1.0 s", command: "x", said: "", isRepeat: false }] }));
    spoil(told);
    return result({ plan: its, told, commit: SHA, seconds: 5, what: "the quick check" });
  };
  const { state, title } = ends(few());
  assert.deepEqual([state, title], ["success", "Passed the quick check: 0 tests, because this change needs none. Without the Mac's part"]);
  assert.notEqual(ends({ ...few(), testless: false }).state, "success", "the plan does not say it");
  const red = ends(few(), told => told[1].steps[0].is = "FAIL");
  assert.equal(red.state, "failure");
  assert.doesNotMatch(red.text, /No test is needed/);
  assert.equal(ends(few(), told => told[1].steps.pop()).state, "error");
  assert.equal(ends(few(), told => told.pop()).state, "error");
  assert.notEqual(ends(few("Web: build the page")).state, "success", "no part names it as its own");
  for (const third of ["Contracts", RUST, "Browser: test:host"]) assert.equal(ends(few(third)).state, "error", third);
});

test("without any one of its parts a check has no result", () => {
  for (const { part } of good()) {
    const { state, title } = end(good().filter(one => one.part !== part));
    assert.deepEqual([state, title], ["error", `No result: ${part} is missing`]);
  }
  assert.equal(end([]).state, "error");
});

test("a part that was cut, ran another commit, came twice or that nobody asked for is no pass", () => {
  for (const spoil of [one => one.isStopped = true, one => one.commit = OLD, one => one.everyStep = NAMES.slice(1), one => one.since = SHA, one => delete one.since, one => one.guarded = [], one => one.guarded = ["rights", "data"], (one, all) => all.push(one), (one, all) => all.push({ ...one, part: "rust:4/4" })]) {
    for (let at = 0; at < good().length; at++) {
      const told = good();
      spoil(told[at], told);
      assert.equal(end(told).state, "error", `${spoil} at ${told[at].part}`);
    }
  }
  assert.equal(result({ plan: { ...plan, commit: OLD }, told: good(), commit: SHA, seconds: 1, what: "the quick check" }).state, "error");
});

test("a step without a result is no pass, whatever a part calls it", () => {
  for (const is of [undefined, "not run", "none", "no time", "skipped", "running"]) {
    for (const name of NAMES) {
      const told = good();
      stepOf(told, told.find(one => one.steps.some(step => step.name === name)).part, name).is = is;
      assert.notEqual(end(told).state, "success", `${is} at ${name}`);
    }
  }
  const told = good();
  told[0].steps.pop();
  assert.equal(end(told).state, "error");
});

test("a test that the split left out is found and named", () => {
  for (const name of [RUST, PAGES, AGAIN]) {
    const told = good(), step = stepOf(told, told.find(one => one.steps.some(step => step.name === name)).part, name), lost = step.share.ran[0];
    step.share.ran = step.share.ran.filter(key => key !== lost);
    const { state, title } = end(told);
    assert.equal(state, "error", name);
    assert(title.includes("no part ran 1 of 10 tests of") && gaps({ plan, told, commit: SHA })[0].endsWith(lost), title);
  }
});

test("a deliberate skip on replay needs the same skip from the part that first played the case", () => {
  const its = wholePlan("group"), told = good(its).map(one => ({ ...one, what: "the whole", failures: [], unnamed: [] }));
  const decide = () => queueResult({ plan: its, division: "group", told, commit: SHA, base: OLD, seconds: 60 });
  const [here, there] = told.flatMap(one => one.steps).filter(step => step.name === "Browser: test:browser");
  const key = there.share.ran[0];
  assert(key);
  here.is = "FAIL";
  told.find(one => one.steps.includes(here)).failures.push(failed("a page", { step: here.name, tries: { of: 20, passed: 20 } }));
  here.share.skippedInReplay = [key];
  assert.equal(decide().state, "failure");
  here.share.skipped = [key];
  assert.equal(decide().state, "failure", "only the part that had this case can confirm its skip");
  delete here.share.skipped;
  there.share.skipped = [key];
  assert.equal(decide().state, "success");
});

test("parts that do not agree on what there is to run have no result", () => {
  for (const all of [TESTS.slice(1), undefined, [...TESTS].reverse()]) {
    const told = good();
    stepOf(told, "rust:2/3", RUST).share.all = all;
    assert.equal(end(told).state, "error");
  }
});

for (const [what, change] of [
  ["a first play called a repeat", (one, step) => {
    step.isRepeat = true;
    step.share.late.push(step.share.ran.pop());
  }],
  ["a missing repeat mark", (one, step, told) => stepOf(told, one.part, AGAIN).isRepeat = false],
  ["a first play both made and missed", (one, step) => step.share.late.push(step.share.ran[0])],
  ["an unplanned delay even when all tests ran", (one, step) => one.late.push({ step: RUST, key: step.share.ran[0] })],
  ["a second copy", (one, step) => one.steps.push(step)],
  ["a copy in the wrong part", (one, step, told) => told.find(other => other.part === "host").steps.push(step)],
]) {
  test(`the ordinary plan refuses ${what}`, () => {
    const told = good(), one = told.find(report => report.part === "rust:1/3");
    change(one, stepOf(told, one.part, RUST), told);
    assert.equal(end(told).state, "error");
  });
}

test("only a repeat may lack time, and then the result says so", () => {
  for (const [name, state] of [[RUST, "error"], [AGAIN, "success"]]) {
    const told = good(), { share } = stepOf(told, "rust:1/3", name);
    share.late.push(share.ran[0]);
    share.ran = share.ran.filter(key => key !== share.late[0]);
    told[0].repeated = { all: ["a", "b"], missed: ["b"] };
    const ended = end(told);
    assert.equal(ended.state, state, name);
    if (state === "success") assert.match(ended.title, /, repeated 1 of 2:/);
  }
});

test("one failure anywhere is a failure, also beside a part that is missing", () => {
  for (const isWhole of [true, false]) {
    const told = good(), step = stepOf(told, "rust:2/3", RUST);
    Object.assign(step, { is: "FAIL", said: "test journeys ... FAILED\nThe longest: x\n\nfailures:\n    a test_1\n\ntest result: FAILED. 2 passed; 1 failed; 0 ignored" });
    const { state, title, text } = end(isWhole ? told : told.filter(one => one.part !== "host"));
    assert.equal(state, "failure");
    assert.match(title, /^Failed: Rust: the nearest tests and the guards, 2 of 3$/);
    assert.equal(text.startsWith("Besides: host is missing"), !isWhole);
    assert.match(text, /failed: a test_1/);
  }
});

/** One failure as a part tells it, after it was tried again there. */
const failed = (name, more = {}) => ({ file: "journeys/a.rs", name, step: RUST, commit: SHA, is: "held", why: "no check passes with a test that failed", tries: { of: 6, passed: 6 }, load: { then: 9, again: 3 }, first: "it broke", said: "it broke", ...more });
/** All of `main`, of which `failures` failed, each in another part of Rust. */
const wholeWith = (failures, spoil = told => told) => {
  const its = { ...plan, since: SHA, guarded: [] }, told = good(its).map(one => ({ ...one, since: SHA, what: "the whole", failures: [], unnamed: [] }));
  const rust = told.filter(one => one.part.startsWith("rust"));
  failures.forEach((one, at) => {
    const part = rust[at % rust.length];
    part.steps.find(step => step.name === RUST).is = "FAIL";
    part.failures.push(one);
  });
  return result({ plan: its, told: spoil(told), commit: SHA, seconds: 1000, what: "the whole" });
};

test("all of trunk passes only with each of its parts, and none that was cut counts", () => {
  assert.match(wholeWith([]).title, /^Passed the whole: \d+ tests, \d+ skipped, in 17 min\./);
  for (let at = 0; at < good().length; at++) {
    for (const spoil of [told => told.toSpliced(at, 1), told => told.with(at, { ...told[at], isStopped: true })]) assert.equal(wholeWith([], spoil).state, "error", `${spoil} at ${good()[at].part}`);
  }
});

test("a failure of all of trunk is by chance only if the tries of all parts together say so, and no part is missing", () => {
  const { state, title, text } = wholeWith([failed("test_1"), failed("test_2")]);
  assert.deepEqual([state, title], ["failure", "Red by chance only: 2 tests passed in all tries"]);
  assert.match(text, /^The verdict: FAILED: 2 tests passed in all tries, and still counts$/m);
  // Each part has only one of them, and all together are too many.
  assert.match(wholeWith([1, 2, 3, 4].map(one => failed(`test_${one}`))).title, /^Red, and real: /);
  assert.match(wholeWith([failed("test_1"), failed("test_2", { is: "real", tries: { of: 6, passed: 3 } })]).title, /^Red, and real: /);
  // A step that failed without a test that can run again, beside one by chance.
  assert.match(wholeWith([failed("test_1")], told => told.with(0, { ...told[0], unnamed: [{ name: "Contracts", tests: [] }] })).title, /^Red, and real: /);
  // The part that failed named its tests, and one is in no part.
  const lost = wholeWith([failed("test_1")], told => {
    stepOf(told, "rust:2/3", RUST).share.ran.pop();
    return told;
  });
  assert.deepEqual([lost.state, /^Failed, and no part ran 1 of 10 tests of /.test(lost.title)], ["failure", true], lost.title);
  // It ended before it named them.
  assert.match(wholeWith([failed("test_1")], told => {
    delete stepOf(told, "rust:1/3", RUST).share;
    return told;
  }).title, /^Red by chance only: /);
  const without = wholeWith([failed("test_1")], told => told.filter(one => one.part !== "host"));
  assert.deepEqual([without.state, without.title], ["failure", "Failed, and host is missing"]);
});

test("what a test prints cannot make the whole look good", () => {
  const told = good();
  stepOf(told, "rust:1/3", RUST).said += "\nWhat ran: the quick check, 1.0 s:\npass      1.0 s  Repository\nAll that guards data, start ran.\n";
  assert.deepEqual(coveredBy({ state: "success", description: end(told).title }), ["rights"]);
});

test("a page that only others need is no reason for a build", () => {
  const { build, behind, alone } = partsOf({ steps: ["Web: build the page", "Repository", "Browser: test:browser"].map(name => ({ name, kind: kindOf(name), seconds: 0 })) });
  assert.deepEqual([build, behind, alone], [[], [], ["pages", "small"]], "the longest first, because all of trunk does not begin at once");
});

test("the divided parts of two checks fit into the 20 jobs that GitHub gives at once, and the tests with a real Host are divided only for their repeats", () => {
  const count = (...names) => partsOf({ steps: names.map(name => ({ name, kind: kindOf(name), seconds: kindOf(name) === "rust" ? 99_999 : secondsOfStep(name) })) });
  const { behind, alone } = count(RUST, AGAIN, "Browser: test:host", "Browser: test:host, 10 times", "Browser: test:browser", PAGES, "Browser: test:browser, 10 times");
  assert.deepEqual([behind.length, alone.length], [7, 3]);
  assert.deepEqual(count("Browser: test:host").behind, ["host"]);
});

test("every test belongs to exactly one share, in whatever order they come", () => {
  const items = Array.from({ length: 101 }, (_, at) => ({ key: `t${at}`, seconds: at % 7 ? 1 : at })), by = { keyOf: one => one.key, secondsOf: one => one.seconds };
  for (const of of [1, 2, 3, 7, 200]) {
    const shares = Array.from({ length: of }, (_, at) => share(at % 2 ? items : [...items].reverse(), { at: at + 1, of }, by));
    assert.deepEqual(shares.flat().map(one => one.key).sort(), items.map(one => one.key).sort());
    const sums = shares.map(some => some.reduce((sum, one) => sum + one.seconds, 0));
    if (of < 8) assert(Math.max(...sums) - Math.min(...sums) <= 100, String(sums));
  }
});

test("a test that this computer could not try takes away the word of its area, and of no other", () => {
  const strict = { ...plan, guarded: ["data", "rights", "start"] };
  const after = (spoil, its = strict) => {
    const told = good(its);
    spoil(told);
    return result({ plan: its, told, commit: SHA, seconds: 1, what: "the quick check" });
  };
  const covers = ({ state, title }) => coveredBy({ state, description: title }), untried = one => told => stepOf(told, "rust:2/3", RUST).share.untried.push(one);
  const room = after(untried("sandbox a_run_stays_inside"));
  assert.deepEqual([room.state, covers(room)], ["success", ["data", "rights"]]);
  assert.match(room.title, /Not all that guards start can run here$/);
  // Those of a crate stand in no table, and a word of the tests in Python names no area.
  assert.deepEqual(covers(after(untried("orchard_runner room::tests::it_holds"))), []);
  assert.deepEqual(covers(after(told => stepOf(told, "small", "Repository").said += "\nskipped 'NOT TRIED: there is no /usr/bin/tmux'")), []);
  // It guards nothing by that table.
  assert.deepEqual(covers(after(untried("long_answers a_long_brief"))), strict.guarded);
  // Nothing is missing here that the own computers would run: Safari's engine, and programs that only a Mac has tests in.
  const same = ["Browser: test:panel. Not tried: Safari's engine", `${RUST}. Not tried: locks has no test that runs on this computer by itself.`, `${RUST}. Not tried: process hidden::mac::* is no test that runs on this computer by itself.`];
  assert.deepEqual(covers(after(told => told[1].leftOut.push(...same))), strict.guarded);
  // A slip in how that is written down would look like a test that was tried.
  assert.deepEqual(covers(after(untried("crates/runner/tests/sandbox.rs a_run_stays_inside"))), []);
  for (const spoil of [one => delete one.share.untried, one => one.share.untried = "sandbox"]) {
    const { state, text } = after(told => spoil(stepOf(told, "rust:2/3", RUST)));
    assert.deepEqual([state, /no part says which tests of ".+" could not be tried/.test(text)], ["error", true]);
  }
  // What a script skipped takes no word away and is named.
  const few = after(told => stepOf(told, "small", "Repository").said += "\nok 60 - light keeps to it # SKIP Too few processors\nskipped test_a (__main__.A.test_a): Here it can work");
  assert.deepEqual(covers(few), strict.guarded);
  assert.match(few.text, /Repository, skipped: light keeps to it: Too few processors\n *Repository, skipped: test_a \(__main__\.A\.test_a\): Here it can work/);
  // It has to fit into a status, which takes 140 letters.
  assert(room.title.length <= 139, String(room.title.length));
  assert.doesNotMatch(after(untried("sandbox a"), { ...plan, guarded: [] }).title, /Not all/);
});

test("a step that nobody placed stops the check, and so does an unknown part", () => {
  assert.throws(() => kindOf("Something new"), /Name it in scripts\/divide\.mjs/);
  for (const text of ["", "rust:0/3", "rust:4/3", "rust:1", "all", "Rust"]) assert.throws(() => readPart(text), /There is no part/);
  assert.equal(PARTS.length, 8);
});

const flow = readFileSync(new URL("../../.github/workflows/github.yml", import.meta.url), "utf8").replaceAll(/^ *#.*$/gm, "");
/** Each job with its text, and each step in it. An alias stands for the step that has its anchor. */
const jobs = Object.fromEntries(flow.slice(flow.indexOf("\njobs:\n") + 7).split(/^(?= {2}\w+:$)/m).filter(one => one.trim()).map(one => [/^ {2}(\w+):/.exec(one)[1], one]));
const anchored = Object.fromEntries([...flow.matchAll(/^ {6}- &(\w+)\n((?: {8}.*\n|\n)+)/gm)].map(([, name, text]) => [name, text]));
const stepsOf = job => jobs[job].slice(jobs[job].indexOf("    steps:\n")).split(/^ {6}- /m).slice(1).map(one => anchored[/^\*(\w+)/.exec(one)?.[1]] ?? one);
const ifOf = job => /^ {4}if: (.+)$/m.exec(jobs[job])?.[1];

test("one place switches all of it off while the repository is private", () => {
  assert.equal(flow.match(/repository\.private/g).length, 1);
  assert.equal(ifOf("announce"), "${{ !github.event.repository.private && (github.event_name != 'pull_request' || github.event.pull_request.head.repo.id == github.event.repository.id) }}");
  for (const name of Object.keys(jobs).filter(one => one !== "announce")) {
    assert.match(jobs[name], /^ {4}needs: (announce|plan|\[(announce|plan), .+\])$/m, name);
    // GitHub skips a job behind one that was skipped, unless its condition asks for more. `outputs` of a skipped job are empty.
    if (/always|cancelled|failure|success/.test(ifOf(name))) assert.match(ifOf(name), /^always\(\) && needs\.announce\.outputs\.kind == 'check'( && [^|]+)?$/, name);
  }
});

test("the result waits for every job in which something runs", () => {
  // This one only hands on what the result found.
  const parts = Object.keys(jobs).filter(name => !["result", "chance"].includes(name));
  assert.deepEqual(/^ {4}needs: \[(.+)\]$/m.exec(jobs.result)[1].split(", ").sort(), parts.sort());
});

test("exactly one of the two workflows checks a pull request, and a push gets both once the repository is public", () => {
  const own = readFileSync(new URL("../../.github/workflows/check.yml", import.meta.url), "utf8");
  const holds = (text, github) => new Function("github", "needs", "always", `return ${text.replace(/^\$\{\{ (.+) \}\}$/, "$1")}`)(github, { announce: { outputs: planned(github) } }, () => true);
  const kindOfEvent = /^ {2}KIND: \$\{\{ (.+) \}\}$/m.exec(flow)[1].replaceAll("github.event.pull_request.labels.*.name", "[]").replaceAll(/(?<=[a-z_])\.(?=[a-z])/g, "?.").replace("contains(", "((all, one) => all.includes(one))(");
  /** What `announce` says to the others. Nothing, if GitHub skips it. */
  const planned = github => holdsPlan(github) ? { kind: new Function("github", `return ${kindOfEvent}`)(github) } : {};
  const holdsPlan = github => new Function("github", `return ${ifOf("announce").replace(/^\$\{\{ (.+) \}\}$/, "$1")}`)(github);
  assert.equal(holdsPlan({ event_name: "pull_request", event: { repository: { id: 1 }, pull_request: { head: { repo: { id: 2 } } } } }), false);
  for (const isPrivate of [true, false]) {
    for (const event_name of ["push", "pull_request"]) {
      const github = { event_name, event: { repository: { private: isPrivate, id: 1 }, ...(event_name === "pull_request" && { action: "opened", pull_request: { draft: false, head: { repo: { id: 1 } } } }) } };
      const here = new RegExp(`^ {2}${event_name}:$`, "m").test(flow) && holds(ifOf("result"), github), there = Boolean(holds(/^ {4}if: (.+)$/m.exec(own)[1], github));
      assert.deepEqual([here, there], isPrivate ? [false, true] : [true, event_name === "push"], `${event_name}, private: ${isPrivate}`);
    }
  }
  // Groups count for the whole repository, and check.yml takes its own before GitHub skips its job.
  assert.match(flow, /^ {2}group: github-\$\{\{ /m);
  // Each push keeps its run, even with two other merges waiting.
  const [, group] = /^ {2}group: github-\$\{\{ (.+) \}\}$/m.exec(flow), [, cancels] = /^ {2}cancel-in-progress: \$\{\{ (.+) \}\}$/m.exec(flow);
  const of = (text, github) => new Function("github", `return ${text}`)({ ...github, event: { merge_group: {}, ...github.event } });
  for (const [github, name, isCut] of [[{ event_name: "push", ref_name: TRUNK, run_id: 42, event: {} }, 42, false], [{ event_name: "pull_request", ref_name: "7/merge", run_id: 1, event: { action: "synchronize", number: 7 } }, 7, true]]) assert.deepEqual([of(group, github), of(cancels, github)], [name, isCut]);
  assert.doesNotMatch(own, /^ {2}group: github-/m);
});

test("a job in which tests run can write nothing and has no token beside them", () => {
  assert.match(flow, /^permissions:\n {2}contents: read\n(?=\S)/m);
  const writes = Object.keys(jobs).filter(name => /: write/.test(jobs[name]) || /permissions: \*/.test(jobs[name]));
  assert.deepEqual(writes, ["announce", "result", "chance"]);
  assert.deepEqual([jobs.announce, jobs.result, jobs.chance].map(one => one.match(/\w+: write/g)), [["statuses: write"], ["statuses: write"], ["checks: write"]]);
  assert.doesNotMatch(jobs.announce, /checkout|ready\.sh|mise |\buses:|\*fetch/);
  assert.match(jobs.plan, /permissions:\n      contents: read\n\s+actions: read\n    outputs:/);
  assert.match(ifOf("plan"), /^needs\.announce\.outputs\.kind == 'check'$/);
  assert.match(ifOf("chance"), / && needs\.result\.outputs\.chance == 'yes'$/, "which join says of trunk alone");
  for (const name of Object.keys(jobs)) {
    for (const step of stepsOf(name)) {
      const run = /^ {8}run: (.*)$/m.exec(step)?.[1] ?? "", hasToken = /github\.token/.test(step);
      if (/parts\.mjs (run|build|pack|unpack|plan)|pnpm/.test(run)) assert(!hasToken, `${name}: ${run}`);
    }
  }
});

test("a stranger reaches none of the owner's computers, no secret and no command", () => {
  for (const [, on] of flow.matchAll(/runs-on: (.+)/g)) assert(on === "ubuntu-24.04", on);
  assert.equal(flow.match(/runs-on:/g).length, Object.keys(jobs).length);
  assert.equal(flow.match(/^ {4}timeout-minutes:/gm).length, Object.keys(jobs).length);
  assert.doesNotMatch(flow, /pull_request_target|workflow_run|issue_comment|workflow_dispatch|secrets|self-hosted|orchard-/);
  assert.deepEqual([...flow.slice(0, flow.indexOf("\njobs:")).matchAll(/^ {2}(\w+):$/gm)].map(([, name]) => name).filter(name => name !== "run"), ["pull_request", "push", "workflow_call"]);
  for (const [, on] of flow.matchAll(/^ {4}branches: \[(.+)\]$/gm)) assert.equal(on, TRUNK);
  // Every `run`, in one line or in a block.
  const commands = [...flow.matchAll(/^( *)(?:- )?run: (?:\|\n((?:\1 {2,}.*\n|\n)+)|(.+)\n)/gm)].map(([, , block, line]) => block ?? line);
  assert.equal(commands.length, flow.match(/^ {8}run: /gm).length);
  for (const one of commands) assert.doesNotMatch(one, /\$\{\{/);
  // What somebody else chose, such as the name of a branch, is in no variable either.
  assert.doesNotMatch(flow, /head\.ref|head_ref|\.title|\.body|label\.name(?! != 'check')/);
});

test("the only actions are GitHub's own, each by its full commit", () => {
  const used = [...flow.matchAll(/^ +(?:- )?uses: (?!\*)(?:&\w+ )?(\S+)/gm)].map(([, name]) => name);
  assert.equal(used.length, flow.match(/\buses: (?!\*)/g).length);
  for (const one of used) assert.match(one, /^actions\/(upload|download)-artifact@[0-9a-f]{40}$/);
});

/** Runs one command of parts.mjs as a job does, with a played `gh`, and says what that was asked. */
function asJob(command, { event, parent, division, args = [], sees = () => {}, mac = false, told = [], previous, unreadable, its = plan, here = new URL(".", import.meta.url), programs = {} }) {
  const folder = mkdtempSync(path(tmpdir(), "parts-")), at = name => path(folder, name), read = name => existsSync(at(name)) ? readFileSync(at(name), "utf8") : "";
  try {
    mkdirSync(at("told"));
    writeFileSync(at("gh"), `#!/bin/sh\nprintf '%s\\n' "$@" >> "${at("asked")}"\n`, { mode: 0o755 });
    for (const [name, text] of Object.entries(programs)) writeFileSync(at(name), `#!/bin/sh\n${text}\n`, { mode: 0o755 });
    writeFileSync(at("event.json"), JSON.stringify(event));
    if (["join", "report"].includes(command) && its) writeFileSync(at("told/plan.json"), JSON.stringify({ ...its, began: Date.now() }));
    if (previous) {
      mkdirSync(at("previous"));
      previous.forEach((one, number) => writeFileSync(at(`previous/${number}.json`), JSON.stringify(one)));
    }
    told.forEach((one, number) => writeFileSync(at(`told/${number}.json`), JSON.stringify(one)));
    if (unreadable) writeFileSync(at(unreadable + "/cut.json"), '{"steps":[');
    const { status, stdout, stderr } = spawnSync(process.execPath, [fileURLToPath(new URL(command === "report" ? "whole.mjs" : "parts.mjs", here)), command, ...args], { encoding: "utf8", env: { PATH: `${folder}:/usr/bin:/bin`, HOME: folder, SHA, BASE: parent, DIVISION: division,
      JOBS: JSON.stringify(Object.fromEntries(["announce", "plan", "build", "behind", "alone"].map(name => [name, { result: "success" }]))),
      ...(command === "report" && { BASE: OLD, MAC: String(mac), COMMIT: SHA }), RUNNER_TEMP: folder, GITHUB_REPOSITORY: "a/b", GITHUB_EVENT_PATH: at("event.json"), GITHUB_OUTPUT: at("output"), GITHUB_STEP_SUMMARY: at("summary"), GITHUB_SERVER_URL: "https://github.com", GITHUB_RUN_ID: "1" } });
    sees(at);
    return { status, said: stdout + stderr, asked: read("asked").split("\n"), output: read("output"), summary: read("summary") };
  } finally {
    rmSync(folder, { recursive: true });
  }
}
const PUSH = { ref: `refs/heads/${TRUNK}`, after: SHA };
const pullOf = repo => ({ pull_request: { head: { ref: "one", repo }, base: { ref: TRUNK }, body: "" } }), OWN = { full_name: "a/b" };

test("a run that is started again counts nothing that an earlier attempt of it said or built", () => {
  // GitHub keeps what every attempt left, and gives whoever asks for a name the one with the highest number, which need not be the newest.
  const names = step => [...step.matchAll(/^ {10}(?:name|pattern): (.+)$/gm)].map(([, name]) => name), all = Object.keys(jobs).flatMap(job => stepsOf(job).flatMap(names));
  const said = (name, attempt, job) => name.replace("${{ inputs.round }}", "first").replace("${{ github.run_attempt }}", attempt).replace("${{ github.job }}", job).replace("${{ strategy.job-index }}", "1");
  const kept = attempt => ["plan", "build", "behind", "alone"].flatMap(job => stepsOf(job).filter(step => /uses: (&upload actions\/upload|\*upload)/.test(step)).flatMap(names).map(name => said(name, attempt, job)));
  assert.deepEqual(kept(2), ["told-first-2-plan", "built-first-2", "told-first-2-build-1", "rust-${{ steps.seed.outputs.key }}-${{ github.sha }}-2", "told-first-2-behind-1", "failed-first-2-behind-1", "told-first-2-alone-1", "failed-first-2-alone-1"]);
  const [wanted] = names(stepsOf("result").find(step => step.includes("download-artifact"))), [built] = names(stepsOf("behind").find(step => step.includes("download-artifact")));
  for (const [attempt, others] of [[1, [2, 11, 12]], [2, [1, 12, 21]], [11, [1, 2, 111]]]) {
    assert(kept(attempt).includes(said(built, attempt)));
    const isRead = one => matchesGlob(one, said(wanted, attempt));
    assert.equal(kept(attempt).filter(isRead).length, 4, "all that its own parts say");
    assert.deepEqual(others.flatMap(kept).filter(one => isRead(one) || one === said(built, attempt)), []);
  }
  assert.equal(all.length, 12);
  assert.equal(stepsOf("chance").filter(step => names(step).includes(wanted)).length, 1);
  // Then the plan of the first attempt is not there either, and the check has no result.
  assert.match(asJob("join", { event: pullOf(OWN), told: good(), its: null }).said, /^No result: nobody planned this check\. If only some jobs were started again, start all of them\.$/m);
});

test("the last job writes one status to the commit it checked, and it is what the parts say", () => {
  const passed = asJob("join", { event: pullOf(OWN), told: good() });
  assert.equal(passed.status, 0, passed.said);
  for (const one of [`repos/a/b/statuses/${SHA}`, "context=Linux", "state=success"]) assert(passed.asked.includes(one), one);
  const cut = asJob("join", { event: pullOf(OWN), told: good().slice(1) });
  assert.deepEqual([cut.status, cut.asked.filter(one => /^(state|context)=/.test(one))], [1, ["context=Linux", "state=error"]]);
  const red = good();
  red[1].steps[0].is = "FAIL";
  const failed = asJob("join", { event: pullOf(OWN), told: red });
  assert.deepEqual([failed.status, failed.asked.includes("state=failure")], [1, true]);
});

test("an unreadable report cannot hide a failure or complete a passing check", () => {
  const told = good(), join = () => asJob("join", { event: pullOf(OWN), told, unreadable: "told" });
  assert(join().asked.includes("state=error"));
  stepOf(told, "rust:2/3", RUST).is = "FAIL";
  const red = join();
  assert(red.asked.includes("state=failure"), red.said);
  assert.match(red.said, /Rust: the nearest tests and the guards/);
  assert.match(red.said, /unreadable/);
});

const fullSteps = ["Web: build the page", "Repository", "Format", "Rust: build the tests", "Rust: the tests", "Rust: build the Host for the page",
  "Rust: Orchard as a service", "Browser: test:host", "Browser: test:browser", "Browser: test:panel", "Rust: lint", "Rust: in the documentation",
  "Script: choice", "Script: merge", "Script: Rust tests", "Script: try", "Script: callers", "Script: tidy", "Skill pack", "Contracts", "Web",
  ...EVERY_KIND.map(name => "Kind: " + name)];

test("all of trunk gets a status of its own name, so that it never replaces what the owner's computer said", () => {
  const its = { commit: SHA, since: SHA, division: "ordinary", guarded: [], steps: fullSteps.map(name => ({ name, kind: kindOf(name), seconds: 1 })) };
  const told = good(its).map(one => ({ ...one, since: SHA, what: "the whole", leftOut: [], failures: [], unnamed: [] }));
  const passed = asJob("join", { event: PUSH, told, its });
  assert.deepEqual([passed.status, passed.asked.filter(one => /^(state|context)=/.test(one)), passed.output], [0, [`context=${AT_GITHUB}`, "state=success"], "said=yes\nchance=no\n"], passed.said);
  // For names.mjs. The check of a pull request compares nothing.
  assert.match(passed.said, /^Test: \w+ {2}Web/m);
  assert.doesNotMatch(asJob("join", { event: pullOf(OWN), told: good() }).said, /^Test: /m);
  assert.deepEqual([WHOLES, new Set(WHOLES).size], [["Linux", AT_GITHUB], 2]);
  const [, name] = /^ {2}CONTEXT: \$\{\{ (.+) \}\}$/m.exec(flow);
  assert.deepEqual(["push", "pull_request"].map(event_name => new Function("github", `return ${name}`)({ event_name })), [AT_GITHUB, "Linux"]);
  assert.equal(flow.match(/context=/g).length, flow.match(/-f context="\$CONTEXT" /g).length);

  const one = failed("test_1");
  told[1] = { ...told[1], failures: [one, failed("test_2", { is: "real" })] };
  told[1].steps[0].is = "FAIL";
  assert.match(asJob("join", { event: PUSH, told, its }).output, /^chance=yes$/m);
  const left = asJob("chance", { event: PUSH, told });
  for (const line of [`repos/a/b/check-runs`, "name=Failed by chance", `head_sha=${SHA}`, "conclusion=neutral"]) assert(left.asked.includes(line), left.said);
  assert.deepEqual(JSON.parse(/<!-- again (.+) -->/.exec(left.asked.join("\n"))[1]), [one], "what is real gets no such issue");
  assert.deepEqual(asJob("chance", { event: PUSH, told: good() }).asked, [""]);
  assert.match(ifOf("chance"), / && github\.event_name == 'push' && /, "not only a script of the checked branch keeps it from a pull request");
});

test("all of trunk waits only while a check of a pull request finds no computer, and takes no more than its share", () => {
  const begins = (gh, pattern) => {
    const its = asJob("wait", { event: PUSH, programs: { gh } });
    assert.deepEqual([its.status, pattern.test(its.said)], [0, true], its.said);
  };
  begins(`case "$*" in *workflows*) echo 1; echo 2 ;; esac`, /^No pull request waits/m);
  begins("exit 1", /^GitHub does not say who waits/m);
  // It would wait here, so somebody ends it.
  const { said } = asJob("wait", { event: PUSH, programs: { gh: `case "$*" in *workflows*) echo 1; echo 2 ;; *runs/2/*) kill $PPID; echo 9 ;; esac` } });
  assert.doesNotMatch(said, /begins/);
  assert.match(flow, /^ {8}if: github\.event_name == 'push' && env\.KIND == 'check'\n(?: {8}.*\n| {10}.*\n)*? {8}run: exec mise exec -- node scripts\/github\/parts\.mjs wait$/m);
  const at = event_name => ["behind", "alone"].map(job => new Function("github", `return ${/^ {6}max-parallel: \$\{\{ (.+) \}\}$/m.exec(jobs[job])[1]}`)({ event_name })).reduce((all, one) => all + one);
  assert.deepEqual([at("push"), at("pull_request")], [8, 40]);
});

test("a fork gets no status and no green mark, and is told why", () => {
  for (const repo of [{ full_name: "somebody/b" }, null]) {
    const { status, asked, said, summary } = asJob("join", { event: pullOf(repo), told: good() });
    assert.deepEqual([status, asked], [1, [""]]);
    assert.match(said, /This comes from a fork/);
    assert.match(summary, /Passed the quick check/);
  }
});

test("the runner takes no order from what a test said", () => {
  const told = good();
  told[1].steps[0].said += "\n::add-path::/tmp/of-somebody";
  const { said: all } = asJob("join", { event: pullOf(OWN), told });
  const [, word] = /^::stop-commands::(\S{20,})$/m.exec(all) ?? [];
  assert(word, all);
  const from = all.indexOf("::stop-commands::"), to = all.indexOf(`\n::${word}::`), its = all.indexOf("Passed the quick check");
  assert(from >= 0 && from < its && its < to, "it is deaf from before the first word to after the last");
  // The same around the check itself, whose output comes from the tests.
  assert.match(readFileSync(new URL("parts.mjs", import.meta.url), "utf8"), /^const check = \(\.\.\.more\) => quietly\(/m);
});

test("behind its result a part keeps what failed page tests left for a file of the run", () => {
  const folder = realpathSync(mkdtempSync(path(tmpdir(), "parts-copy-")));
  /** Runs one step of a part, after steps of check.mjs that left a picture each. */
  const play = (command, steps, mode = 0o755) => {
    rmSync(path(folder, "web"), { recursive: true, force: true });
    for (const step of steps) {
      mkdirSync(path(folder, "web/test-results", step, "a"), { recursive: true });
      writeFileSync(path(folder, "web/test-results", step, "a/test-failed-1.png"), "x");
      chmodSync(path(folder, "web/test-results", step, "a"), mode);
    }
    let kept = [], given;
    const its = asJob(command, { event: pullOf(OWN), here: pathToFileURL(path(folder, "scripts/github/")), args: command === "run" ? ["pages:1/5"] : [], sees: (at) => {
      given = existsSync(at("output")) ? /^folder=(.+)\n$/.exec(readFileSync(at("output"), "utf8"))?.[1] : undefined;
      assert(!given || given.startsWith(at("failed-")) && /^\/[\w./-]+$/.test(given), given);
      kept = given ? readdirSync(given) : [];
    } });
    for (const step of steps) chmodSync(path(folder, "web/test-results", step, "a"), 0o755);
    return { ...its, kept, given };
  };
  try {
    cpSync(new URL("../", import.meta.url), path(folder, "scripts"), { recursive: true });
    const its = play("kept", ["Browser-test-browser", "Browser-test-host"]);
    assert.deepEqual([its.status, its.kept], [0, ["Browser-test-browser"]], its.said);
    assert.match(its.said, /for 7 days: the files of this run whose names begin with "failed-"\..* Not kept, because everybody could read it: Browser-test-host\.$/m);
    assert.match(its.said, /^::stop-commands::(\S+)\nPictures and traces .*\n\n::\1::$/m, "a name in it gives the runner no order");
    // Without anything to keep nothing is uploaded, also if something else lies there.
    const none = play("kept", []), host = play("kept", ["Browser-test-host"]), closed = play("kept", ["Browser-test-browser"], 0);
    assert.deepEqual([none, host, closed].map(one => [one.status, one.given]), [[0, undefined], [0, undefined], [1, undefined]]);
    assert.doesNotMatch(none.said, /failed page tests/);
    assert.match(closed.said, /^::stop-commands::(\S+)\nWhat failed page tests left could not be kept: EACCES.*\n\n::\1::$/m);
    // The part itself copies nothing, so nothing of it can delay or lose what the part says.
    for (const code of [1, 0]) {
      writeFileSync(path(folder, "scripts/check.mjs"), `process.exit(${code});`);
      const run = play("run", ["Browser-test-browser"]);
      assert.deepEqual([run.status, run.given], [code, undefined], run.said);
      assert.doesNotMatch(run.said, /failed page tests/);
    }
  } finally {
    rmSync(folder, { recursive: true });
  }
});

test("in both workflows the pictures come behind the result, take little time and change nothing", () => {
  const lines = (step, ...more) => { for (const one of ["continue-on-error: true", "timeout-minutes: 5", ...more]) assert(step.includes(`        ${one}\n`), `${one}\n${step}`); };
  for (const job of ["behind", "alone"]) {
    const steps = stepsOf(job), names = steps.map(step => /^ *name: (.+)$/m.exec(step)?.[1]), at = names.indexOf("Run");
    assert.deepEqual(names.slice(at), ["Run", "Keep what it says", "Pictures and traces of failed page tests", "Keep pictures and traces of failed page tests"], job);
    lines(steps[at + 2], "id: kept", "if: ${{ !cancelled() }}", "run: exec mise exec -- node scripts/github/parts.mjs kept");
    lines(steps[at + 3], "if: ${{ !cancelled() && steps.kept.outputs.folder != '' }}", "  path: ${{ steps.kept.outputs.folder }}", "  if-no-files-found: ignore", "  retention-days: 7");
    assert.match(steps[at + 1], /^ {8}if: always\(\)$/m);
  }
  // Only the pictures and the optional Rust cache may fail without losing the check.
  assert.deepEqual(stepsOf("build").filter(step => step.includes("continue-on-error")).map(step => step.split("\n")[0]),
    ["name: Read the Rust cache", "name: Remove workspace products before saving", "name: Save the Rust cache"]);
  assert.equal(flow.match(/continue-on-error/g).length, 5);
  const own = readFileSync(new URL("../../.github/workflows/check.yml", import.meta.url), "utf8"), steps = own.slice(own.lastIndexOf("    steps:\n")).split(/^ {6}- /m).slice(1);
  assert.deepEqual(steps.slice(-3).map(step => /^name: (.+)$/m.exec(step)[1]), ["Check", "Result", "Pictures and traces of failed page tests"]);
  // Where fetching failed, an earlier commit can still stand on this computer. The step that fetches is skipped if there is nothing to check.
  lines(steps.at(-1), "if: ${{ !cancelled() && steps.fetch.outcome == 'success' }}", "run: exec mise exec -- node scripts/github/checks.mjs kept");
  assert.match(steps[1], /^name: Fetch exactly this commit\n {8}id: fetch\n {8}if: env\.KIND == 'check'\n(?![\s\S]*continue-on-error)/);
  assert.doesNotMatch(steps.at(-1), /GH_TOKEN/);
  assert.equal(own.match(/continue-on-error/g).length, 1);
});

test("no part runs what was built from another commit", () => {
  const folder = realpathSync(mkdtempSync(path(tmpdir(), "parts-copy-")));
  try {
    cpSync(new URL("../", import.meta.url), path(folder, "scripts"), { recursive: true });
    mkdirSync(path(folder, "target/check"), { recursive: true });
    for (const [commit, status] of [[SHA, 0], [OLD, 1]]) {
      const its = asJob("unpack", { event: pullOf(OWN), here: pathToFileURL(path(folder, "scripts/github/")), programs: {
        zstd: `mkdir -p "$RUNNER_TEMP/built"; : > "$RUNNER_TEMP/built/built.tar.zst"`, tar: `cat > /dev/null; echo '{"commit":"${commit}"}' > target/check/built.json` } });
      assert.equal(its.status, status, its.said);
      if (status) assert.match(its.said, /These programs were built from b+, and not from a+/);
    }
  } finally {
    rmSync(folder, { recursive: true });
  }
});

test("a part with a real Host gets all that the build of the page makes", () => {
  const web = name => readFileSync(new URL(`../../web/${name}`, import.meta.url), "utf8"), { built } = JSON.parse(web("package.json")).scripts;
  const others = [...web("vite.config.ts").matchAll(/\boutDir: path\("(.+?)"\)/g)].map(([, name]) => `web/${name}`);
  assert.deepEqual([PAGE, built.match(/\bvite build\b/g).length], [["web/dist", ...others], PAGE.length], "each build has a folder, and each folder is handed on");
  const folder = realpathSync(mkdtempSync(path(tmpdir(), "parts-copy-"))), list = path(folder, "list");
  const pack = () => asJob("pack", { event: pullOf(OWN), here: pathToFileURL(path(folder, "scripts/github/")), programs: { zstd: "cat > /dev/null", tar: `cat "$3" > "${list}"` } });
  try {
    cpSync(new URL("../", import.meta.url), path(folder, "scripts"), { recursive: true });
    mkdirSync(path(folder, "target/check"), { recursive: true });
    writeFileSync(path(folder, "target/check/built.json"), JSON.stringify({ commit: SHA, files: ["target/debug/a"] }));
    const handedOn = () => readFileSync(list, "utf8").split("\n");
    assert.equal(pack().status, 0);
    assert.deepEqual(handedOn(), ["target/debug/a", "target/check/built.json"], "a check that opens no page");
    mkdirSync(path(folder, PAGE[0]), { recursive: true });
    assert.match(pack().said, /The page was built, but web\/\.components is not there\./);
    for (const one of PAGE) mkdirSync(path(folder, one), { recursive: true });
    assert.equal(pack().status, 0);
    assert.deepEqual(handedOn(), ["target/debug/a", "target/check/built.json", ...PAGE]);
  } finally {
    rmSync(folder, { recursive: true });
  }
});

test("a last job that cannot begin or breaks leaves no status behind that says the check runs", () => {
  for (const told of [good(), good().slice(1)]) assert.equal(asJob("join", { event: pullOf(OWN), told }).output, "said=yes\nchance=no\n", "it wrote one itself");
  assert.equal(asJob("join", { event: pullOf(OWN), told: [null] }).output, "", "it broke before that");
  assert.equal(asJob("join", { event: pullOf(OWN), told: good(), programs: { gh: "exit 1" } }).output, "", "GitHub did not take it");
  const steps = stepsOf("result"), last = steps.at(-1);
  assert.match(steps.at(-2), /parts\.mjs join/);
  assert.match(last, /if: \(failure\(\) \|\| cancelled\(\)\) && steps\.join\.outputs\.said != 'yes' && env\.IS_FORK == 'false' && github\.event_name != 'merge_group'\n/);
  assert.match(last, /-f context="\$CONTEXT" -f state=error /);
  assert(/-f description='(.+)'/.exec(last)[1].length <= 139);
});

test("every part compares with the trunk that the plan saw", () => {
  assert.match(jobs.plan, /^ {6}trunk: \$\{\{ steps\.plan\.outputs\.trunk \}\}$/m);
  assert.match(anchored.fetch, /^ {10}AT: \$\{\{ needs\.plan\.outputs\.trunk \}\}$/m);
  // Without it every job but that one fails, and is no pass.
  const [line] = /^ {10}if \[ "\$GITHUB_JOB" != plan \].+$/m.exec(anchored.fetch);
  assert(line.includes(`git update-ref refs/remotes/origin/${TRUNK} "$at"`));
  for (const [job, at, status, asked] of [["plan", "", 0, ""], ["build", JSON.stringify(OLD), 0, `update-ref refs/remotes/origin/${TRUNK} ${OLD}\n`], ["build", "", 1, ""], ["build", "null", 1, ""]]) {
    const its = spawnSync("bash", ["-e", "-o", "pipefail", "-c", `git() { echo "$*"; }\n${line}`], { env: { ...process.env, GITHUB_JOB: job, AT: at }, encoding: "utf8" });
    assert.deepEqual([its.status === 0 ? 0 : 1, its.stdout], [status, asked], `${job} with ${at}: ${its.stderr}`);
  }
  assert.match(readFileSync(new URL("parts.mjs", import.meta.url), "utf8"), /Object\.entries\(\{ \.\.\.partsOf\(said\), trunk \}\)/);
  for (const name of Object.keys(jobs)) assert.equal(stepsOf(name).filter(step => step === anchored.fetch).length, Number(!["announce", "plan"].includes(name)), name);
});

test("only the part of Orchard as a service gets a systemd of its own, behind the build", () => {
  assert.match(jobs.behind, /\n {4}env:\n {6}PART: \$\{\{ matrix\.part \}\}\n/);
  assert.match(flow, /^ {8}run: exec scripts\/github\/ready\.sh room "\$\{PART:-\}"$/m);
  assert.deepEqual(partsOf(plan).behind.at(-1), "service");
  const ready = readFileSync(new URL("ready.sh", import.meta.url), "utf8"), begins = 'if [ "${2:-}" = service ]; then\n';
  assert.equal(ready.split(/enable-linger|systemctl/).length, 3);
  assert(ready.indexOf(begins) > 0 && ready.indexOf(begins) < ready.search(/enable-linger|systemctl/));
});

test("only a computer that GitHub throws away is called one, and check.mjs gets no other word of the job", () => {
  const job = { HOME: "/x", CI: "true", GITHUB_TOKEN: "secret", GH_TOKEN: "secret", RUNNER_TEMP: "/tmp" };
  assert.deepEqual(forCheck({ ...job, RUNNER_ENVIRONMENT: "github-hosted" }), { HOME: "/x", ORCHARD_AT_GITHUB: "1" });
  for (const is of [{}, { RUNNER_ENVIRONMENT: "self-hosted" }]) assert.deepEqual(forCheck({ ...job, ...is }), { HOME: "/x" });
});

test("a computer that reaches nothing for a while tries each download again for two minutes, and then gives up", () => {
  const ready = readFileSync(new URL("ready.sh", import.meta.url), "utf8"), [patiently] = /^patiently\(\) \{\n[^]*?^\}\n/m.exec(ready);
  // `after` is how often it fails before it works.
  // Each line goes out in one piece: `cat` passes on what it has, so "ready" could land in the middle of a line written in two.
  const plays = (after) => {
    const { status, stdout } = spawnSync("bash", ["-euo", "pipefail", "-c", `n=0; sleep() { echo "pause $1"; }; load() { n=$((n + 1)); local said; printf -v said "<%s>" "$@"; echo "$said"; [ "$n" -gt ${after} ]; }\n${patiently}patiently load "a b" c > >(cat) || exit 7; echo ready`], { encoding: "utf8" });
    return { status, asked: stdout.match(/^<a b><c>$/gm).length, pauses: [...stdout.matchAll(/^pause (\d+)$/gm)].map(([, one]) => Number(one)) };
  };
  assert.deepEqual([plays(0), plays(2), plays(4)], [{ status: 0, asked: 1, pauses: [] }, { status: 0, asked: 3, pauses: [5, 15] }, { status: 0, asked: 5, pauses: [5, 15, 40, 60] }]);
  assert.deepEqual(plays(5), { status: 7, asked: 5, pauses: [5, 15, 40, 60] });
  assert.match(patiently, /echo "That failed.*" >&2$/m, "what a program says itself stays as it is");
});

/**
 * The whole ready.sh, in which every program is a stand-in that writes down how it was asked. PATH has nothing else, so nothing here can
 * change this computer. `fails` is what never works, `waits` what ends only after something else began.
 */
function makesReady(words, { fails, waits = [], free = 85e6, job, computer = "Linux x86_64" } = {}) {
  const home = mkdtempSync(path(tmpdir(), "ready-")), bin = path(home, "stand-ins"), asked = path(home, "asked");
  try {
    mkdirSync(bin);
    for (const real of ["bash", "mkdir", "chmod", "ln", "rm", "cat", "cp", "awk", "grep"]) symlinkSync(execFileSync("/bin/sh", ["-c", `command -v ${real}`], { encoding: "utf8" }).trim(), path(bin, real));
    const stands = `#!/bin/bash
name=\${0##*/}
says="$name $*"
echo "\${GITHUB_TOKEN:+token }$says" >> "$ASKED"
[ "$name $1" != "mise exec" ] || [ "$MISE_EXEC_AUTO_INSTALL" = false ] || echo "loads the rest itself" >> "$ASKED"
if [ -n "$AFTER" ] && [[ $says =~ $ONE ]]; then
  for ((n = 0; n < 200; n++)); do grep -Eq -- "$AFTER" "$ASKED" && break; /bin/sleep 0.05; done
  [ "$n" -lt 200 ] || { echo "ALONE: $says" >> "$ASKED"; exit 1; }
fi
[ -z "$FAILS" ] || ! [[ $says =~ $FAILS ]] || exit 1
case $name in
  uname) [ "$1" = -s ] && echo "\${COMPUTER% *}" || echo "\${COMPUTER#* }" ;;
  df) echo "Filesystem 1024-blocks Used Available Capacity Mounted on"; echo "/dev/root 150000000 1 $FREE 42% /" ;;
  mise) if [ "$3 $4" = "npm ci" ]; then
    for arch in linux-x64 darwin-arm64; do
      dir="$6/node_modules/@anthropic-ai/claude-code-$arch"
      mkdir -p "$dir" && : > "$dir/claude"
    done
    fi ;;
  shasum) cat > /dev/null ;;
  curl) while [ "$1" != -o ]; do shift; done; cat "$0" > "$2" ;;
esac
`;
    for (const name of ["uname", "df", "shasum", "curl", "sudo", "sleep", "loginctl", "id", "timeout"]) writeFileSync(path(bin, name), stands, { mode: 0o755 });
    const env = { PATH: bin, HOME: home, USER: "somebody", RUNNER_ENVIRONMENT: "github-hosted", GITHUB_TOKEN: "secret", GITHUB_PATH: path(home, "path"), GITHUB_ENV: path(home, "env"),
      GITHUB_JOB: job, ASKED: asked, FAILS: fails ?? "", ONE: waits[0] ?? "", AFTER: waits[1] ?? "", FREE: String(free), COMPUTER: computer };
    const { status, stdout: said, stderr } = spawnSync("/bin/bash", [fileURLToPath(new URL("ready.sh", import.meta.url)), ...words], { cwd: home, env, encoding: "utf8", timeout: 60_000 });
    return { status, said, stderr, asked: readFileSync(asked, "utf8").trimEnd().split("\n"), env: existsSync(env.GITHUB_ENV) ? readFileSync(env.GITHUB_ENV, "utf8") : "" };
  } finally {
    rmSync(home, { recursive: true });
  }
}
const PACKAGES = "sudo apt-get install -y -qq bubblewrap socat tmux", CODEX = "mise exec -- npm ci", CRATES = "mise exec -- cargo fetch --quiet --locked", TOOLCHAIN = "mise install rust", NODE = "mise install node pnpm";
const has = (asked, start) => asked.some(line => line.replace(/^token /, "").startsWith(start));

test("each job gets the tools that it needs, and only mise has the token", () => {
  for (const [words, needs, not] of [
    [["room"], [PACKAGES, "sudo sysctl", TOOLCHAIN, `${NODE} uv`, CODEX, CRATES], ["sudo loginctl"]],
    [["room", "service"], [PACKAGES, "sudo sysctl", TOOLCHAIN, `${NODE} uv`, CODEX, CRATES, "sudo loginctl enable-linger somebody", "timeout 30 sh -c until systemctl --user"], []],
    [["room", ""], [PACKAGES, "sudo sysctl", TOOLCHAIN, `${NODE} uv`, CODEX, CRATES], ["sudo loginctl"]],
    [[], [TOOLCHAIN, `${NODE} uv`], ["sudo", CODEX, CRATES]],
    [["web"], [NODE], ["sudo", CODEX, CRATES, TOOLCHAIN, `${NODE} uv`]],
  ]) {
    const { status, asked, env, stderr } = makesReady(words);
    assert.equal(status, 0, stderr);
    for (const one of needs) assert(has(asked, one), `${words} without ${one}`);
    for (const one of not) assert(!has(asked, one), `${words} with ${one}`);
    // Else what is played before all tools are there loads them a second time.
    assert(!has(asked, "loads the rest itself"));
    // Else the Cargo or the npm that came with the computer would answer.
    const at = one => asked.findIndex(line => line.replace(/^token /, "").startsWith(one));
    if (words[0] === "room") assert(at(TOOLCHAIN) < at(CRATES) && at(NODE) < at(CODEX), asked.join("\n"));
    // Whatever else mise.toml names comes too, and only `web` leaves the rest out, also in the steps after it.
    assert.equal(asked.includes("token mise install"), words[0] !== "web");
    assert.match(env, words[0] === "web" ? /^MISE_EXEC_AUTO_INSTALL=false\n$/ : words[1] === "service" ? /^XDG_RUNTIME_DIR=\/run\/user\/\d*\n$/ : /^$/);
    assert.deepEqual(asked.filter(line => line.startsWith("token ") !== /^(token )?mise install\b/.test(line)), []);
  }
});

test("a browser try builds the contract even without a room", () => {
  const { status, asked } = makesReady(["web"], { job: "try" });
  assert.equal(status, 0);
  assert(has(asked, TOOLCHAIN) && has(asked, NODE) && !has(asked, "sudo"));
  assert.notEqual(makesReady(["web"], { job: "try", fails: "^mise install rust" }).status, 0);
});

test("a Mac of GitHub gets its own mise and nothing of Linux, and any other computer nothing", () => {
  const { status, asked, stderr } = makesReady(["room"], { computer: "Darwin arm64" });
  assert.equal(status, 0, stderr);
  for (const one of [TOOLCHAIN, `${NODE} uv`, CODEX, CRATES]) assert(has(asked, one), one);
  assert(!has(asked, "sudo"));
  const loaded = some => some.find(line => line.startsWith("curl ")).split("/").at(-1);
  for (const [calls, platform] of [[asked, "darwin-arm64"], [makesReady(["room"]).asked, "linux-x64"]]) {
    assert(calls.some(line => line.endsWith(`/@anthropic-ai/claude-code-${platform}/claude --version`)));
    assert(calls.some(line => line.startsWith(CODEX) && line.includes("--ignore-scripts")));
  }
  assert.match(loaded(asked), /-macos-arm64$/);
  assert.match(loaded(makesReady(["room"]).asked), /-linux-x64$/);
  for (const computer of ["Darwin x86_64", "Linux aarch64"]) {
    const other = makesReady(["room"], { computer });
    assert.deepEqual([other.status, has(other.asked, "curl"), other.said], [1, false, "Nobody wrote down the sum of mise for this computer.\n"], computer);
  }
});

test("only a job that builds no Rust begins without it", () => {
  // Cargo answers check.mjs in the plan. Without the version of mise.toml, the one that came with the computer would answer.
  const words = Object.keys(jobs).map(name => [name, stepsOf(name).map(step => /run: exec scripts\/github\/ready\.sh(.*)$/m.exec(step)?.[1].trim()).filter(its => its !== undefined).join()]);
  assert.deepEqual(Object.fromEntries(words), { announce: "", plan: "", build: 'room "${PART:-}"', behind: 'room "${PART:-}"', alone: 'room "${PART:-}"', result: "web", chance: "web" });
});

test("a job whose tools are not all there does not begin, whichever of them is missing", () => {
  assert.match(makesReady(["room"], { fails: "^curl" }).stderr, /That failed, so it runs once more in 60 seconds: curl/);
  // How often each is asked for: every download five times, and new lists of packages stand between two of them.
  for (const [fails, times] of [["^curl", 5], ["^shasum", 1], ["^sudo sysctl", 1], ["^sudo apt-get install", 10], ["^sudo apt-get", 10], ["^mise install rust", 5], ["^mise install node", 5], ["^mise exec -- npm", 5],
    ["^mise exec -- .*codex --version$", 5], ["^mise exec -- .*claude --version$", 5], ["^mise exec -- cargo fetch", 5], ["^mise install$", 5]]) {
    const { status, asked } = makesReady(["room"], { fails });
    assert.notEqual(status, 0, `${fails} failed, and nobody noticed`);
    assert.equal(asked.filter(line => new RegExp(fails).test(line.replace(/^token /, ""))).length, times, fails);
  }
  for (const fails of ["^curl", "^shasum", "^mise install node"]) assert.notEqual(makesReady(["web"], { fails }).status, 0, fails);
  // Nobody runs a file before its sum is compared.
  assert(!has(makesReady(["room"], { fails: "^shasum" }).asked, "mise"));
  // One that stands still ends within the limit of the shortest job, and one that is only slow goes on.
  assert(has(makesReady(["web"]).asked, "curl -fsSL --connect-timeout 10 --speed-limit 100000 --speed-time 15 -o "));
});

test("what does not need each other is made ready at once", () => {
  for (const [one, after] of [["^sudo apt-get install", TOOLCHAIN], ["^sudo apt-get install", CODEX], [`^${TOOLCHAIN}`, CODEX], [`^${NODE}`, TOOLCHAIN]]) {
    const { status, asked } = makesReady(["room"], { waits: [one, after] });
    assert.deepEqual([status, asked.filter(line => line.startsWith("ALONE"))], [0, []], `${one} waits for no ${after}`);
  }
});

test("new lists of packages and the deletion of 8 GB take time only where they are needed", () => {
  const usual = makesReady(["room"]).asked;
  assert(!has(usual, "sudo apt-get -o") && !has(usual, "sudo rm"));
  // Without this option it ends well when it reached nothing.
  const old = makesReady(["room"], { fails: "^sudo apt-get install" }).asked;
  assert.deepEqual(old.filter(line => line.includes("apt-get")).slice(0, 3), [PACKAGES, "sudo apt-get -o APT::Update::Error-Mode=any update -qq", PACKAGES]);
  assert(has(makesReady(["room"], { free: 30e6 }).asked, "sudo rm -rf /usr/share/dotnet /opt/hostedtoolcache/CodeQL"));
});

test("both clients count only once they answer, and each try begins anew", () => {
  const ready = readFileSync(new URL("ready.sh", import.meta.url), "utf8"), [patiently] = /^patiently\(\) \{\n[^]*?^\}\n/m.exec(ready);
  const [clients] = /^ {2}clients\(\) \{\n[^]*?^ {2}\}\n(?= {2}patiently clients\n)/m.exec(ready), home = mkdtempSync(path(tmpdir(), "codex-"));
  try {
    writeFileSync(path(home, "mise"), `#!/bin/bash\nif [ "$3" = npm ]; then echo npm; [ ! -e "$tools/done" ] || exit 9; touch "$tools/done" "$tools/claude"; elif [[ "$3" = */claude ]]; then echo asks >> "$HOME/asked"; [ "$(wc -l < "$HOME/asked")" -gt 2 ]; fi\n`, { mode: 0o755 });
    const { status, stdout } = spawnSync("bash", ["-euo", "pipefail", "-c", `sleep() { echo "pause $1"; }; bin=$HOME; tools=$HOME/tools; export tools; claude=$tools/claude\n${patiently}${clients}patiently clients || exit 7; echo ready`, fileURLToPath(new URL("ready.sh", import.meta.url))], { encoding: "utf8", env: { PATH: "/usr/bin:/bin", HOME: home } });
    assert.deepEqual([status, stdout], [0, "npm\npause 5\nnpm\npause 15\nnpm\nready\n"]);
  } finally {
    rmSync(home, { recursive: true });
  }
  // Whoever adds a download has to give it the time too, and none may fail without a word.
  const [packages] = /^ {2}packages\(\) \{\n[^]*?^ {2}\}\n(?= {2}beside patiently packages\n)/m.exec(ready);
  const loads = ready.replace(clients, "").replace(packages, "").split("\n").filter(line => !line.trim().startsWith("#") && /\b(curl|apt-get|mise" install|npm (install|ci)|clients|packages|cargo fetch|wget|gh api)\b/.test(line) && !line.trim().startsWith("ln -s"));
  assert.equal(loads.length, 8);
  assert.deepEqual(loads.filter(line => !/^ *(beside |GITHUB_TOKEN=\$asks |\[ "\$1" != room \] \|\| )?patiently /.test(line) || /patiently .*\|\|/.test(line)), []);
  assert.match(ready, /^#![^\n]*\n(#[^\n]*\n)*set -euo pipefail\n/, "the first that fails ends it");
});

test("ready.sh changes no computer that stays", () => {
  const { RUNNER_ENVIRONMENT: _, ...env } = process.env;
  for (const is of [{}, { RUNNER_ENVIRONMENT: "self-hosted" }]) {
    const { status, stdout } = spawnSync("bash", [fileURLToPath(new URL("ready.sh", import.meta.url)), "room"], { env: { ...env, ...is, PATH: "/usr/bin:/bin" }, encoding: "utf8" });
    assert.deepEqual([status, /^Only a computer that GitHub throws away/.test(stdout)], [1, true]);
  }
});

function wholePlan(division) {
  const names = [...fullSteps, AGAIN, "Browser: test:browser, 10 times"];
  return { ...plan, division, repeatInputs: { changed: ["browser", "rust"], nearby: false }, steps: names.map(name => ({ name, kind: name === "Contracts" && division === "pages-10" ? "small" : kindOf(name), seconds: 1 })) };
}

test("the queue accepts only a whole group with every guard reported and twenty real passes per failure", () => {
  const its = wholePlan("group"), rustTests = "Rust: the tests";
  const all = () => good(its).map(one => ({ ...one, what: "the whole", failures: [], unnamed: [] }));
  const decide = told => queueResult({ plan: its, division: "group", told, commit: SHA, base: OLD, seconds: 60 });
  const red = (...failures) => {
    const told = all(), rust = told.find(one => one.part === "rust:1/12");
    rust.steps.find(step => step.name === rustTests).is = "FAIL";
    rust.failures.push(...failures);
    return told;
  };
  const one = failed("a_guard", { step: rustTests, tries: { of: 20, passed: 20 } });
  assert.deepEqual(decide(all()).guarded, ["data", "rights", "start"]);
  const less = all();
  stepOf(less, "rust:2/12", rustTests).share.untried.push("sandbox a_run_stays_inside");
  assert.deepEqual(decide(less).guarded, ["data", "rights"]);
  for (const missing of ["claude_commands a_guard", "long_answers a_long_brief", "conversations reads", "words_to_claude a_word", "words_to_codex a_word"]) {
    const skipped = all();
    stepOf(skipped, "rust:2/12", rustTests).share.untried.push(missing);
    assert.equal(decide(skipped).state, "error");
    assert(decide(skipped).title.includes(missing));
  }
  const absent = red(one);
  absent[0].leftOut.push("Rust: the tests. Not tried: Claude Code is not installed.");
  assert.equal(decide(absent).state, "failure");
  const maybe = decide(red(one));
  assert.deepEqual([maybe.state, maybe.failures], ["success", [one]]);
  for (const how of [{ commit: OLD }, { is: "real" }, { tries: { of: 20, passed: 19 } }, { tries: { of: 6, passed: 6 } }, { tries: { of: 20, passed: 20, isFileWrong: true } }]) {
    const verdict = decide(red({ ...one, ...how }));
    assert.equal(verdict.state, "failure");
    assert.match(verdict.title, /a_guard/);
  }
  assert.equal(decide(red(...[1, 2, 3, 4].map(n => ({ ...one, name: `test_${n}` })))).state, "failure");
  assert.equal(decide(red(one, one)).state, "failure");
  assert.equal(decide(red(one).slice(1)).state, "failure");
  assert.equal(decide(all().slice(1)).state, "error");
  for (const how of [told => delete stepOf(told, "rust:1/12", rustTests).share, told => told[1].what = "the quick check", told => told[0].steps[0].is = "not run", told => told[0].unnamed.push({ name: "Format", tests: [] })]) {
    const bad = red(one);
    how(bad);
    assert.notEqual(decide(bad).state, "success");
  }
  const group = { merge_group: { base_sha: OLD, head_sha: SHA } };
  const earlier = { merge_group: { ...group.merge_group, base_sha: "f".repeat(40) } };
  assert.match(asJob("join", { its, division: "group", event: earlier, parent: OLD, told: all() }).output, /^state=success/);
  assert.match(asJob("join", { its, division: "group", event: group, parent: earlier.merge_group.base_sha, told: all() }).output, /^state=error/);
  const joined = asJob("join", { its, division: "group", event: group, told: red(one) });
  assert.equal(joined.status, 0, joined.said);
  assert.match(joined.output, /^state=success\ncommit=a{40}\npassed=\d+\nguarded=data,rights,start\n/);
  assert.deepEqual(JSON.parse(Buffer.from(/failures=(.+)/.exec(joined.output)[1], "base64").toString()), [one]);
  assert.deepEqual(joined.asked, [""], "only the required check can mark the joined commit green");
  assert.match(asJob("join", { its, division: "group", event: group, told: all().slice(1) }).output, /^state=error/);
  const broken = (told, previous, unreadable) => asJob("join", { its, division: "group", event: group, told, previous, unreadable }).output;
  for (const folder of ["told", "previous"]) {
    assert.match(broken(all(), all(), folder), /^state=error/);
    assert.match(broken(red(one), all(), folder), /^state=failure/);
    assert.match(broken(all(), red(one), folder), /^state=failure/);
  }
  const retry = asJob("join", { its, division: "group", event: group, told: all(), previous: red({ ...one, is: "real" }).slice(1) });
  assert.match(retry.output, /^state=failure/);
  assert.match(retry.summary, /First attempt failed: .*a_guard.*Second attempt: Passed/);
  assert.match(asJob("join", { its, division: "group", event: group, told: all().slice(1), previous: all() }).output, /^state=error/);
  assert.match(asJob("join", { its, division: "group", event: group, told: all(), previous: all().slice(1) }).output, /^state=success/);
});

test("the queue gates both systems, retries only broken runs and always decides from main", () => {
  const queue = readFileSync(new URL("../../.github/workflows/queue.yml", import.meta.url), "utf8");
  assert.match(queue, /^  merge_group:\n    branches: \[main\]\n    types: \[checks_requested\]/m);
  assert.match(queue, /if: always\(\) && needs.switch.outputs.active != 'false'\n    needs: \[switch, review, linux, retry, mac, second\]/);
  assert.match(queue, /needs.switch.result == 'success' && needs.switch.outputs.active == 'true'/);
  assert.equal(queue.match(/division: \$\{\{ needs.review.outputs.division \}\}/g).length, 4);
  for (const name of ["judge", "parent", "chain"]) assert(queue.includes(name + ": ${{ steps.ask.outputs." + name + " }}"));
  for (const name of ["judge", "parent"]) assert.equal(queue.split(name + ": ${{ needs.review.outputs." + name + " }}").length, 5);
  assert.match(flow, /DIVISION: \$\{\{ inputs.division \}\}/);
  assert.match(queue, /needs: review\n    name: Group on Linux/);
  assert.match(queue, /needs: review\n    if: needs.review.outputs.mac == 'yes'/);
  for (const job of ["linux", "mac"]) assert(queue.includes(`needs.${job}.outputs.state == 'error'`));
  assert.match(queue, /git checkout --quiet --detach refs\/remotes\/origin\/main/);
  assert.match(queue, /github.event.pull_request.head.repo.id == github.event.repository.id/);
  assert.doesNotMatch(queue, /issues: write|contents: write|actions: write|pull_request_target|secrets\.|run: .*\$\{\{/);
  assert.match(anchored.fetch, /if \[ "\$GITHUB_JOB" = result \]; then git checkout --quiet --force --detach "\$JUDGE"; exit 0;/);
  assert.doesNotMatch(anchored.fetch.split('if [ "$GITHUB_JOB" = result ]')[0], /checkout|mise |ready\.sh/);
  assert.match(jobs.result, /steps:\n      - \*fetch\n      - &node/);
  assert.match(ifOf("chance"), /github\.event_name == 'push'/);
  assert.match(flow, /BASE: \$\{\{ inputs.parent \|\| github.event.merge_group.base_sha \}\}/);
  assert.match(flow, /JUDGE: \$\{\{ inputs.judge \|\| github.event.merge_group.base_sha \}\}/);
  assert.match(flow, /git update-ref refs\/remotes\/origin\/main "\$BASE"/);
  assert.doesNotMatch(jobs.announce, /echo kind=nothing|Passed the whole/);
  for (const file of [flow, readFileSync(new URL("../../.github/workflows/check.yml", import.meta.url), "utf8")]) assert.match(file, /rules\/branches\/main.*merge_queue/);
});

test("the queue checks pull requests and every push even when the same commit passed in the queue", () => {
  const step = /name: Say what happens[^]*?run: \|\n((?: {10}.*\n|\n)+)/.exec(jobs.announce)[1];
  const ask = (event, active, passed) => {
    const gh = `gh() {
      case "$2" in
        */rules/branches/main) echo "$ACTIVE" ;;
        */commits/"$SHA"/status) echo "$PASSED" ;;
        */statuses/"$SHA") echo pending >&2 ;;
        *) exit 1 ;;
      esac
    }`;
    const { status, stdout, stderr } = spawnSync("/bin/bash", ["--noprofile", "--norc", "-ec", `${gh}\n${step.replaceAll('>> "$GITHUB_OUTPUT"', "")}`], { encoding: "utf8", env: {
      HOME: homedir(), PATH: "/usr/bin:/bin", GITHUB_EVENT_NAME: event, ACTIVE: active, PASSED: passed,
      SHA, GITHUB_REPOSITORY: "a/b", IS_FORK: "false", KIND: "check", GITHUB_ENV: "/dev/null" } });
    assert.equal(status, 0, stderr);
    return [stdout.trim(), stderr.trim()];
  };
  assert.deepEqual(ask("pull_request", "false", "true"), ["queue=false\nkind=check", "pending"]);
  assert.deepEqual(ask("push", "false", "true"), ["kind=check", "pending"]);
  assert.deepEqual(ask("pull_request", "true", "false"), ["queue=true\nkind=check", "pending"]);
  assert.deepEqual(ask("push", "true", "true"), ["kind=check", "pending"]);
  assert.deepEqual(ask("push", "true", "false"), ["kind=check", "pending"]);
  assert.deepEqual(ask("merge_group", "true", "true"), ["kind=check", ""]);
});

test("the queue reserves status names and only its decision can be the required check", () => {
  const read = file => readFileSync(new URL(`../../.github/workflows/${file}.yml`, import.meta.url), "utf8");
  const queue = read("queue"), used = [...queue.matchAll(/^    uses: \.\/.github\/workflows\/(\w+)\.yml$/gm)].map(match => match[1]);
  assert.deepEqual([...new Set(used)], ["github", "mac"]);
  const names = [];
  for (const file of ["queue", ...new Set(used)]) {
    for (const job of read(file).split("\njobs:\n")[1].split(/^(?=  [\w-]+:$)/m)) {
      const key = /^  ([\w-]+):/m.exec(job)[1], name = /^    name: (.+)$/m.exec(job)?.[1] ?? key;
      if (file === "queue" && key === "decision") {
        const expression = name.slice(3, -2), condition = /^    if: (.+)$/m.exec(job)[1];
        for (const active of ["true", "false", ""]) {
          const evaluate = word => new Function("needs", "always", `return ${word}`)({ switch: { outputs: { active } } }, () => true);
          assert.equal(evaluate(condition), active !== "false");
          assert.equal(evaluate(expression), active === "false" ? "Queue inactive" : "Orchard queue");
        }
      } else if (name.startsWith("${{")) {
        assert(["${{ matrix.share }}", "${{ matrix.part }}"].includes(name), name);
      } else names.push(name);
    }
  }
  assert(names.includes("Group on Linux") && names.includes("Group on Mac"));
  for (const name of names) assert(!["Linux", AT_GITHUB, "Mac", "Orchard queue"].some(reserved => reserved.toLowerCase() === name.replaceAll(/['"]/g, "").toLowerCase()), name);
  for (const [file, prefix] of [["github", "told"], ["mac", "mac"]]) {
    const result = read(file).split("\n  result:\n")[1].split("\n  chance:\n")[0];
    assert(result.includes("pattern: " + prefix + "-first-${{ github.run_attempt }}-*"));
    assert.match(result, /if: github.event_name == 'merge_group' && inputs.round == 'second'[^]*path: \$\{\{ runner.temp \}\}\/previous/);
  }
});

test("another copy never counts for a missing one, within a step or across parts", () => {
  for (const kind of ["pages", "host", "rust"]) {
    const name = kind === "rust" ? AGAIN : `Browser: test:${kind === "host" ? "host" : "browser"}, 10 times`;
    const its = { ...plan, steps: [{ name, kind, seconds: 10_000, isRepeat: true }] };
    const parts = Object.values(partsOf(its)).flat();
    const reports = parts.map((part, i) => {
      const mine = TESTS.filter((_, at) => at % parts.length === i);
      const share = { all: TESTS, ran: mine.flatMap(key => Array(kind === "rust" ? 5 : 10).fill(key)), late: [], untried: [] };
      return { ...good()[0], part, everyStep: [name], steps: [{ name, share, is: "pass", isRepeat: true }] };
    });
    const check = () => gaps({ plan: its, told: reports, commit: SHA });
    assert.deepEqual(check(), []);
    for (const step of reports.map(report => report.steps[0])) step.share.all = [...TESTS, TESTS[0]];
    assert.match(check()[0], /twice/);
    for (const step of reports.map(report => report.steps[0])) step.share.all = TESTS;
    const ran = reports[0].steps[0].share.ran;
    reports[0].steps[0].share.late.push(ran[0]);
    assert.match(check()[0], /how often/);
    reports[0].steps[0].share.late.pop();
    ran.push("foreign");
    assert.match(check()[0], /outside the list/);
    ran.pop();
    ran.push(reports[1].steps[0].share.ran[0]);
    assert.match(check()[0], /how often/);
    ran.shift();
    assert(check().length > 0);
  }
});

test("a group divides the whole check within its reservation, including when it repeats", () => {
  const names = [...NAMES, "Contracts", "Browser: test:browser", "Browser: test:host, 10 times"];
  const its = { ...plan, division: "group", steps: names.map(name => ({ name, kind: kindOf(name), seconds: 1 })) };
  const { build, behind, alone } = partsOf(its);
  assert.deepEqual(build, ["build"]);
  assert.equal(behind.length + alone.length, LINUX);
  assert.equal(GROUPS, 2);
  assert.deepEqual(GROUP, { rust: 12, host: 5, pages: 9 });
  assert.deepEqual([PLACES, MACS, LINUX], [56, 5, 30]);
  assert(LINUX + MACS + TRIES * EACH <= PLACES);
  assert(SINGLES + MACS + TRIES * EACH + OF_A_CHECK <= PLACES);
  assert(behind.length <= 20 && alone.length <= 20);
  for (const [kind, count] of Object.entries(GROUP)) assert.equal([...behind, ...alone].filter(one => readPart(one).kind === kind).length, count);
  assert.throws(() => partsOf({ ...its, division: "unknown" }), /Unknown division/);
  const check = told => gaps({ plan: its, told, commit: SHA });
  const parts = good(its);
  assert.deepEqual(check(parts), []);
  for (const part of parts) assert.match(check(parts.filter(one => one !== part))[0], /missing/);
  const first = parts.find(one => one.part === "pages:1/" + GROUP.pages);
  first.steps[0].share.ran.push(TESTS[0]);
  assert.match(check(parts)[0], /how often/);
});

test("each demo gets a different computer before the other tests fill them", () => {
  const items = ["large", "demo1", "demo2", "tiny"];
  const by = { keyOf: one => one, secondsOf: one => one === "large" ? 100 : 1, alone: one => one.startsWith("demo") };
  for (const at of [1, 2]) assert.deepEqual(share(items, { at, of: 2 }, by).filter(by.alone), ["demo" + at]);
});

test("a whole try reads only its own reports and asks GitHub for nothing, even on failure", () => {
  const its = wholePlan("pages-10");
  const all = good(its).map(one => ({ ...one, what: "the whole", failures: [], unnamed: [] }));
  const report = (told, mac = false, unreadable) => {
    const { status, said, asked, output } = asJob("report", { its, division: "pages-10", event: {}, told, mac, unreadable });
    assert.deepEqual([asked, output], [[""], ""]);
    assert.match(said, /^WHOLE /);
    const end = JSON.parse(said.slice(6));
    assert.equal(end.commit, SHA);
    assert.equal(end.code, status);
    return end;
  };
  assert.equal(report(all).code, 0);
  assert.equal(report(all, true).code, 3, "the Mac is missing");
  assert.equal(report(all.slice(1)).code, 3);
  assert.equal(report(all, false, "told").code, 3);
  stepOf(all, "rust:1/12", "Rust: the tests").is = "FAIL";
  all.find(one => one.part === "rust:1/12").failures.push(failed("a_guard", { step: "Rust: the tests", is: "real" }));
  assert.equal(report(all, false, "told").code, 1);
  const red = report(all);
  assert.equal(red.code, 1);
  assert.match(red.lines[0], /a_guard/);
});

test("a pinned judge accepts only the complete division it selected, even while the next one is available", () => {
  for (const [division, pages, contracts] of [["group", 9, "plugins"], ["pages-10", 10, "small"]]) {
    const other = division === "group" ? "pages-10" : "group";
    const its = wholePlan(division);
    const parts = partsOf(its);
    assert.equal(parts.behind.length + parts.alone.length, LINUX);
    assert.equal(parts.alone.filter(name => name.startsWith("pages:")).length, pages);
    assert.equal(parts.alone.includes("plugins"), contracts === "plugins");
    const told = good(its).map(one => ({ ...one, what: "the whole", failures: [], unnamed: [] }));
    const judge = (reports, selected = division, plan = its) => queueResult({ plan, told: reports, commit: SHA, base: OLD, seconds: 60, division: selected });
    const first = told.find(one => one.part === "pages:1/" + pages);
    assert.equal(judge(told).state, "success");
    for (const remove of [
      plan => plan.steps = plan.steps.filter(step => !step.name.startsWith("Kind: ")),
      plan => { delete plan.repeatInputs; plan.steps = plan.steps.filter(step => step.name !== AGAIN); },
    ]) {
      const changed = structuredClone(its);
      remove(changed);
      const reports = good(changed).map(one => ({ ...one, what: "the whole", failures: [], unnamed: [] }));
      assert.equal(judge(reports, division, changed).state, "error");
    }
    const incomplete = { ...its, steps: its.steps.filter(step => step.kind !== "service") };
    const fewer = good(incomplete).map(one => ({ ...one, what: "the whole", failures: [], unnamed: [] }));
    assert.equal(judge(fewer, division, incomplete).state, "error");
    for (const selected of [other, "unknown", "ordinary", ""]) assert.equal(judge(told, selected).state, "error", selected);
    for (const changed of [other, "unknown", undefined]) assert.equal(judge(told, division, { ...its, division: changed }).state, "error");
    for (const change of [
      rows => rows.splice(rows.findIndex(one => one.part === first.part), 1),
      rows => rows.push(rows.find(one => one.part === first.part)),
      rows => rows.find(one => one.part === first.part).part = "pages:1/" + (19 - pages),
      rows => rows.find(one => one.part === "build").division = other,
      rows => delete rows[0].division,
      rows => rows.find(one => one.part === contracts).steps.push(stepOf(rows, contracts, "Contracts")),
      rows => rows.find(one => one.part === "lint").steps.push(stepOf(rows, contracts, "Contracts")),
      rows => {
        const share = stepOf(rows, "rust:1/12", AGAIN).share;
        share.late = [...new Set(share.ran.splice(0))];
      },
      rows => stepOf(rows, first.part, "Browser: test:browser, 10 times").share.ran.pop(),
      rows => stepOf(rows, first.part, "Browser: test:browser, 10 times").share.ran.push(TESTS[0]),
    ]) {
      const copy = structuredClone(told);
      change(copy);
      assert.equal(judge(copy).state, "error", String(change));
    }
    const mixed = structuredClone(its);
    mixed.steps.find(step => step.name === "Contracts").kind = contracts === "small" ? "plugins" : "small";
    assert.equal(judge(told, division, mixed).state, "error");
  }
});
