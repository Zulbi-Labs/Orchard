// Guards rights: the selection covers the whole chain and a single run cannot excuse missing tests
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { cpSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { keyOfPage } from "../budget.mjs";
import { isDivided, readPart, rustRepeats, secondsOfRust, share, SHORT, WEIGHTS } from "../divide.mjs";
import { changedRustTests, repeatsAt } from "../repeat.mjs";
import { EVERY_KIND } from "../what-to-check.mjs";
import { DIVIDED, divisionFor } from "./divisions.mjs";
import { GROUP } from "../places.mjs";
import { complete, fromReports, gaps, partsOf, queueResult } from "./parts.mjs";
import { cleanPages, repeated, digest, evidence, verified, credits, forGroup, remainingPages } from "./repetitions.mjs";
import { SHARES } from "./mac.mjs";
import { affected } from "./affected.mjs";
import { compare, summarize } from "./shadow.mjs";

const judge = "a".repeat(40), commit = "b".repeat(40), head = "c".repeat(40), tree = "d".repeat(40);
const key = "journeys/a.rs a", hash = digest(key);
const result = { is: "tried", code: 0, failed: 0, skipped: 0, passed: 20, notTriedCount: 0, notTried: [], unmet: [], tests: [], more: 0, isNothing: false };
const report = { isWhole: true, share: { all: [key], ran: Array(20).fill(key), late: [], untried: [] } };
const proof = { commit: head, times: 20, keys: [hash] };
const run = { id: 3, head_sha: judge, head_branch: "main", status: "completed", conclusion: "success", path: ".github/workflows/try.yml",
  event: "workflow_dispatch", run_attempt: 1, display_title: `Try ${head} in place 1`, repository: { full_name: "a/b" } };
const job = { id: 4, run_id: 3, head_sha: judge, status: "completed", conclusion: "success", name: "Try, which is no check",
  steps: ["Fetch", "Tools", "Try"].map(name => ({ name, conclusion: "success" })) };
const line = (change = {}) => "2026-12-31T10:00:00Z TRIED " + JSON.stringify({ ...result, proof, ...change }) + "\n";
const read = (changes = {}) => verified({ judge, head, commit, repository: "a/b", git: () => tree,
  runs: [run], jobs: () => [job], log: () => line(), ...changes });

test("twenty successful executions of each Rust case, never an aggregate or an ignored case", () => {
  const make = (share, changes = {}) => evidence(head, { kind: "rust", times: 20, ...changes }, result, { ...report, share });
  assert.deepEqual(make(report.share), proof);
  for (const change of [{ untried: [key] }, { late: [key] }, { all: [key, key] }, { ran: Array(19).fill(key) },
    { ran: [...Array(19).fill(key), "other"] }]) assert.equal(make({ ...report.share, ...change }), undefined);
  assert.equal(make(report.share, { times: 19 }), undefined);
});

test("Playwright proof distinguishes screens, retries, skips and expected failures", () => {
  const file = "web/tests/browser/a.spec.ts", rootDir = process.cwd();
  const make = (change = {}) => evidence(head, { kind: "page", times: 20 }, { ...result, passed: 40 }, { config: { rootDir },
    suites: [{ specs: [{ file, title: "a", tests: Array.from({ length: 40 }, (_, i) => ({ projectName: i < 20 ? "phone" : "desktop",
      status: "expected", expectedStatus: "passed", results: [{ status: "passed", duration: 10, retry: 0 }], ...i === 0 && change })) }] }] });
  assert.deepEqual(make().keys, ["phone", "desktop"].map(project => digest(keyOfPage({ file, titles: ["a"], project }))));
  for (const change of [{ projectName: "desktop" }, { results: [{ status: "passed", retry: 1 }] }, { expectedStatus: "failed" }, { status: "skipped" }, { results: [{ status: "failed" }, { status: "passed" }] }])
    assert.equal(make(change), undefined);
});

test("only a single explicit skip can await confirmation by the other screen", () => {
  const skipped = { status: "skipped", expectedStatus: "skipped", annotations: [{ type: "skip" }], results: [{ status: "skipped", retry: 0 }] };
  const report = change => ({ suites: [{ specs: [{ tests: [{ ...skipped, ...change }] }] }] });
  assert(!cleanPages(report()));
  assert(cleanPages(report(), true));
  for (const change of [{ expectedStatus: "passed" }, { annotations: [] }, { annotations: [{ type: "fixme" }] },
    { results: [] }, { results: [{ status: "skipped", retry: 1 }] }, { results: [{ status: "failed", retry: 0 }] },
    { results: [...skipped.results, ...skipped.results] }, { status: "unexpected" }]) assert(!cleanPages(report(change), true));
});

test("only one unambiguous successful report from the exact trusted dispatch can count", () => {
  assert.deepEqual(credits(read(), commit, tree), [hash]);
  for (const change of [{ event: "push" }, { path: "x" }, { head_branch: "else" }, { head_sha: head }, { status: "queued" },
    { conclusion: "cancelled" }, { run_attempt: 2 }, { repository: { full_name: "c/d" } }, { display_title: `Try ${commit} in place 1` }])
    assert.equal(read({ runs: [{ ...run, ...change }] }), undefined);
  for (const change of [{ run_id: 9 }, { head_sha: head }, { conclusion: "skipped" }, { steps: job.steps.slice(0, 2) },
    { steps: [...job.steps.slice(0, 2), { name: "Try", conclusion: "skipped" }] }])
    assert.equal(read({ jobs: () => [{ ...job, ...change }] }), undefined);
  for (const change of [{ code: 1 }, { passed: 19 }, { failed: 1 }, { skipped: 1 }, { unmet: ["x"] }, { notTriedCount: 1 },
    { notTried: ["x"] }, { is: "install" }, { proof: { ...proof, commit } }, { proof: { ...proof, times: 19 } }, { proof: undefined }])
    assert.equal(read({ log: () => line(change) }), undefined);
  for (const text of ["", "TRIED {", line() + line({ failed: 1 }), line({ failed: 1 }) + line()]) assert.equal(read({ log: () => text }), undefined);
  assert.deepEqual(credits(read(), head, tree), []);
  assert.deepEqual(credits(read(), commit, judge), []);
  assert.deepEqual(credits({ commit, tree, runs: [{ keys: [hash] }] }, commit, tree), []);
  assert.deepEqual(forGroup({ GITHUB_EVENT_NAME: "push", REPETITIONS: JSON.stringify(read()) }), []);
  assert.deepEqual(forGroup({ GITHUB_EVENT_NAME: "merge_group", REPETITIONS: "partial" }), []);
});

test("Git compares the full joined tree including product, dependencies and the test itself", t => {
  const { cwd, git } = fixture(t);
  git("init", "-q");
  const save = () => { git("add", "."); git("-c", "user.name=Test", "-c", "user.email=test@example.test", "commit", "-qm", "Change"); return git("rev-parse", "HEAD"); };
  writeFileSync(join(cwd, "test.rs"), "passes");
  const at = save();
  const check = now => read({ commit: now, git: (...args) => git(...args.map(arg => arg.replace(head, at))) });
  assert(check(at));
  for (const file of ["product.rs", "Cargo.lock", "test.rs"]) {
    git("checkout", "-q", "--detach", at);
    writeFileSync(join(cwd, file), "changed");
    assert.equal(check(save()), undefined);
  }
});

test("a credit covers only the extra copies and only after a normal execution", () => {
  const first = "Rust: the tests", repeat = "Rust: new and changed tests, 5 times";
  const plan = { commit, since: judge, guarded: [], steps: [first, repeat].map(name => ({ name, kind: "rust", seconds: 1 })) };
  const check = (verified, normal = [key], extra = [], other = {}) => gaps({ plan, commit, verified, told: [{ commit, since: judge, guarded: [], late: [],
    part: "rust", everyStep: [first, repeat], steps: [first, repeat].map(name => ({ name, is: "pass", share: {
      all: [key], ran: name === first ? normal : extra, untried: [], ...name === first && other } })) }] });
  assert.deepEqual(check([hash]), []);
  assert.deepEqual(check([], [key], Array(5).fill(key)), []);
  for (const wrong of [check([]), check([digest("other")]), check([hash], []), check([hash], [key], [key]),
    check([hash], [key], [], { skipped: [key] }), check([hash], [key], [], { untried: ["a a"] })]) assert(wrong.length);
});

const pages = "web/tests/browser/ask.spec.ts", rust = "journeys/a.rs", docs = "docs/notes.md";
const encoded = value => Buffer.from(JSON.stringify(value)).toString("base64");
const normal = { result: "success", outputs: { commit, state: "success", passed: "40", red: encoded([]) } };
const skipped = { result: "skipped", outputs: {} };
const prefix = "Group on Linux / ";
function observed(plan) {
  const jobs = [...plan.run, ...plan.skip, ...plan.mac ? SHARES : []].map((name, i) => ({ name: (i >= 31 ? "Group on Mac / " : prefix) + name,
    run_id: 1, head_sha: commit, status: "completed", conclusion: "success", started_at: "2027-01-01T00:00:00Z",
    completed_at: plan.skip.includes(name) ? "2027-01-01T00:03:00Z" : "2027-01-01T00:01:00Z" }));
  return { jobs, run: 1, commit, decision: "success", needs: structuredClone({ linux: normal, retry: skipped, mac: plan.mac ? normal : skipped, second: skipped }) };
}

test("only known inputs with no strict request can cut jobs, and the platform stays", () => {
  for (const file of ["gone", ".github/workflows/queue.yml", "Cargo.lock", "crates/core/Cargo.toml", "web/package.json",
    "web/playwright.config.ts", "web/pnpm-lock.yaml", "scripts/check.mjs", "mise.toml", "crates/a/build.rs", "docs/a.yml"]) {
    assert.deepEqual(affected([file, pages], []).skip, [], file);
  }
  assert.deepEqual(affected([docs], []).run, ["lint", "small"]);
  assert.deepEqual(affected([pages], [], true).skip, []);
  for (const area of ["data", "rights", "start"]) assert.deepEqual(affected([docs], [area]).skip, []);
  for (const reason of ["mac", "start"]) {
    const plan = affected([docs], [reason]);
    assert.equal(plan.mac, true);
    const actual = observed(plan);
    assert(compare(plan, actual).comparable);
    actual.needs.mac = skipped;
    assert.equal(compare(plan, actual).comparable, false);
  }
  for (const file of ["crates/host/src/types/page.rs", "crates/store/src/threads/limit.rs"]) {
    const { run } = affected([file], []);
    for (const kind of Object.keys(GROUP)) assert(run.includes(kind + ":1/" + GROUP[kind]));
  }
});

test("the second entry includes the first and exposes a failure seen only together, even after twenty replays", () => {
  const earlier = affected([rust], []), later = affected([pages], []), both = affected([rust, pages], []);
  assert(!later.run.includes("service") && !earlier.run.includes("pages:1/9"));
  for (const name of [...earlier.run, ...later.run]) assert(both.run.includes(name));
  assert.deepEqual(compare(earlier, observed(earlier)).missed, []);
  assert.deepEqual(compare(later, observed(later)).missed, []);
  const actual = observed(both);
  actual.needs.linux.outputs.red = encoded(["service"]);
  assert.deepEqual(compare(both, actual).failures, [prefix + "service"]);
  assert.deepEqual(compare(both, actual).missed, []);
  assert.deepEqual(compare(later, actual).missed, [prefix + "service"]);
  actual.jobs.find(job => job.name === prefix + "service").conclusion = "failure";
  actual.needs.linux.outputs.red = encoded([]);
  actual.decision = "failure";
  assert.deepEqual(compare(later, actual).missed, [prefix + "service"]);
});

test("skips, stale results and a withdrawn queue entry give no estimate or clean comparison", () => {
  const plan = affected([docs], []);
  for (const damage of [one => one.jobs.shift(), one => one.jobs.push(one.jobs[0]), one => one.jobs[0].conclusion = "skipped",
    one => one.jobs[0].head_sha = judge, one => one.jobs[0].run_id++, one => one.needs.linux = skipped,
    one => one.needs.linux.outputs.commit = head, one => one.decision = "failure", one => one.needs.linux.outputs.passed = "0"]) {
    const actual = observed(plan);
    damage(actual);
    const answer = compare(plan, actual);
    assert.deepEqual([answer.comparable, answer.missed, answer.estimatedMinutesSaved], [false, null, undefined]);
  }
});

test("runner minutes add, elapsed savings use the last finishing job and retries stay visible", () => {
  const plan = affected([docs], []), actual = observed(plan), good = compare(plan, actual);
  assert.deepEqual([good.runnerMinutes, good.estimatedRunnerMinutesSaved, good.estimatedMinutesSaved], [89, 87, 2]);
  actual.needs.retry = normal;
  actual.needs.linux.outputs.state = "error";
  const retry = compare(plan, actual);
  const all = summarize([{ ...good, mergeMinutes: 5 }, { ...good, mergeMinutes: 9 }, retry]);
  assert.deepEqual([all.retries, all.unknown, all.medianMergeMinutes, all.estimatedMedianMergeMinutes], [1, 1, 7, 5]);
});

test("the observer is after the decision, and only review passes the same evidence to both Linux attempts", () => {
  const read = name => readFileSync(new URL("../../.github/workflows/" + name + ".yml", import.meta.url), "utf8");
  const queue = read("queue");
  assert.match(queue, /gate before\n +- name: Verify earlier repeats[^]*CHAIN: \$\{\{ steps.ask.outputs.chain \}\}/);
  assert.equal(queue.split("repetitions: ${{ needs.review.outputs.repetitions }}").length, 3);
  assert.match(queue, /gate "\$WHEN"\n +- name: Compare[^]*continue-on-error: true[^]*shadow.mjs/);
  assert.equal(read("github").split("REPETITIONS: ${{ inputs.repetitions || needs.plan.outputs.repetitions }}").length, 3);
  assert.equal(queue.split("selection: ${{ needs.review.outputs.selection }}").length, 3);
  assert.equal(queue.split("MODE: ${{ vars.ORCHARD_FULL == 'yes' && 'full' || 'affected' }}").length, 3);
  assert.doesNotMatch(read("github"), /Passed the whole/);
  assert.match(read("github"), /if \[ "\$queue" = false \] && \[ "\$DRAFT" = true \]/);
  assert.match(read("try"), /run-name: Try \$\{\{ inputs.commit \}\} in place/);
});

function fixture(t) {
  const cwd = realpathSync(mkdtempSync(join(tmpdir(), "queue-")));
  t.after(() => rmSync(cwd, { recursive: true, force: true }));
  const env = { HOME: cwd, PATH: cwd + ":/usr/bin:/bin" };
  const run = (cmd, args, more = {}) => execFileSync(cmd, args, { cwd, env: { ...env, ...more }, encoding: "utf8" }).trim();
  const write = (name, text) => writeFileSync(join(cwd, name), text, { mode: text.startsWith("#!") ? 0o755 : 0o644 });
  return { cwd, write, git: (...args) => run("git", args), node: (args, env) => run(process.execPath, args, env) };
}

test("the Rust wrapper records all twenty copies and the worker leaves only that case out of repeats", t => {
  const { cwd, write, node } = fixture(t);
  cpSync(new URL("../", import.meta.url), join(cwd, "scripts"), { recursive: true });
  const target = { name: "a", kind: ["test"], src_path: join(cwd, rust) };
  const metadata = { target_directory: join(cwd, "target"), packages: [{ name: "a", targets: [target] }] };
  const built = { executable: join(cwd, "cases"), profile: { test: true }, target, manifest_path: join(cwd, "Cargo.toml") };
  write("cargo", `#!/bin/sh
if [ "$1" = metadata ]; then echo '${JSON.stringify(metadata)}'; else echo '${JSON.stringify(built)}'; fi`);
  write("cases", `#!/bin/sh
if [ "$1" = --list ]; then
  if [ "$4" != --ignored ]; then echo 'a: test'; echo 'b: test'; fi
else echo 'test result: ok. 1 passed; 0 failed;'
fi`);
  const log = node(["scripts/try.mjs", "--play"], { RUNNER_TEMP: cwd, COMMIT: head, WHAT: JSON.stringify({ tests: [key], times: 20 }) });
  const keys = credits(read({ log: () => log }), commit, tree);
  assert.deepEqual(keys, [hash], log);
  const play = (times, part = "1/1") => {
    node(["scripts/rust-tests.mjs", "--part", part, "--times", times, "--verified", JSON.stringify(keys), "--write", "out", "--", "--workspace"]);
    return JSON.parse(readFileSync(join(cwd, "out"))).share;
  };
  assert.deepEqual(play("20").ran, Array(20).fill(rust + " b"));
  const parts = [1, 2, 3].map(at => play("20", at + "/3"));
  assert.deepEqual(parts.map(one => one.ran.length).sort(), [6, 7, 7]);
  for (const one of parts) assert.deepEqual(one.all, [key, rust + " b"]);
  assert.deepEqual(parts.flatMap(one => one.ran), Array(20).fill(rust + " b"));
  const extra = play("5");
  assert.deepEqual(extra.all, [key, rust + " b"]);
  assert.deepEqual(extra.ran, Array(5).fill(rust + " b"));
  assert.deepEqual(play("1").ran.sort(), extra.all);
});

test("the decision reads the pinned chain from Git, even when the earlier entry landed, and refuses a withdrawn entry", t => {
  const { cwd, write, node, git } = fixture(t);
  const save = () => { git("add", "."); git("-c", "user.name=Test", "-c", "user.email=test@example.test", "commit", "-qm", "Change"); return git("rev-parse", "HEAD"); };
  git("init", "-q");
  write("README.md", "old");
  const judge = save();
  mkdirSync(join(cwd, "web/tests/browser"), { recursive: true });
  write(pages, "test('a', () => {});");
  const earlier = save();
  write("README.md", "new");
  const commit = save(), chain = { judge, links: [{ commit: earlier }, { commit }] };
  const actual = observed(affected([pages, "README.md"], []));
  actual.needs.review = { result: "success", outputs: { chain: JSON.stringify(chain), judge, parent: earlier, division: "group", scope: "[]", mac: "no" } };
  actual.needs.linux.outputs.commit = commit;
  for (const job of actual.jobs) job.head_sha = commit;
  write("gh", `#!/bin/sh\necho '${JSON.stringify({ jobs: actual.jobs, total_count: actual.jobs.length })}'`);
  const read = scope => JSON.parse(node([new URL("shadow.mjs", import.meta.url).pathname], {
    JOBS: JSON.stringify(actual.needs), SCOPE: scope, DECISION: "success", GITHUB_RUN_ID: "1", GITHUB_RUN_ATTEMPT: "1",
    GITHUB_SHA: commit, GITHUB_STEP_SUMMARY: join(cwd, "summary"),
  }).slice("SHADOW ".length));
  const report = read("[]");
  assert.equal(report.runId, 1);
  assert(report.comparable && report.run.includes("pages:1/9") && report.skip.includes("service"), JSON.stringify(report));
  assert.deepEqual(read('["rights"]').skip, []);
  assert.equal(read("").comparable, false);
  actual.needs.review.outputs.parent = judge;
  assert.equal(read("[]").reason, "stale group");
});

test("a phone try cannot cover desktop or split a serial group", () => {
  const all = ["phone a", "phone b", "desktop a"], same = test => test, screen = test => test.split(" ")[0];
  const known = new Set([digest("phone a")]);
  assert.deepEqual(remainingPages(all, known, same, same), all.slice(1));
  assert.deepEqual(remainingPages(all, known, same, screen), all);
  known.add(digest("phone b"));
  assert.deepEqual(remainingPages(all, known, same, screen), ["desktop a"]);
});

test("the review reads GitHub at the pinned judge and hands nothing to a changed group or on API failure", t => {
  const { cwd, git, node, write } = fixture(t);
  git("init", "-q");
  const save = () => { git("add", "."); git("-c", "user.name=Test", "-c", "user.email=test@example.test", "commit", "-qm", "Change"); return git("rev-parse", "HEAD"); };
  write("README.md", "old");
  const base = save();
  mkdirSync(join(cwd, "journeys"));
  write(rust, "test");
  const branch = save();
  git("checkout", "-q", "--detach", base);
  const runOf = { ...run, head_sha: base, display_title: "Try " + branch + " in place 1" };
  const tried = line({ proof: { ...proof, commit: branch } });
  const env = { CHAIN: JSON.stringify({ judge: base, links: [{ head: branch, commit: branch }] }), GITHUB_REPOSITORY: "a/b", GITHUB_OUTPUT: join(cwd, "output") };
  const review = () => {
    write("output", "");
    node([new URL("repetitions.mjs", import.meta.url).pathname], env);
    return readFileSync(env.GITHUB_OUTPUT, "utf8");
  };
  write("gh", `#!/bin/sh
case "$2" in
  */workflows/try.yml/runs*) echo '${JSON.stringify({ workflow_runs: [runOf] })}' ;;
  */runs/3/attempts/1/jobs) echo '${JSON.stringify({ jobs: [{ ...job, head_sha: base }] })}' ;;
  */jobs/4/logs) echo '${tried}' ;;
  *) exit 1 ;;
esac`);
  const sent = JSON.parse(review().slice("proof=".length));
  assert.deepEqual(credits(sent, branch, git("rev-parse", branch + "^{tree}")), [hash]);
  assert.deepEqual(credits(sent, base, sent.tree), []);
  write("gh", "#!/bin/sh\nexit 1");
  assert.equal(review(), "");
});

test("only a complete PR result on this exact head, tree and base can cover twenty copies", () => {
  const check = { ...run, path: ".github/workflows/github.yml", head_repository: run.repository, event: "pull_request", head_sha: head,
    pull_requests: [{ head: { sha: head }, base: { sha: judge } }] };
  const joined = { ...job, head_sha: head, name: "Result", steps: [{ name: "Join", conclusion: "success" }] };
  const step = { name: "Rust: new and changed tests, 20 times", is: "pass", share: report.share };
  const record = one => repeated([{ steps: [{ ...step, ...one }] }], head, tree);
  const checkLog = (change = {}) => "REPEATED " + JSON.stringify({ ...record(), ...change });
  const use = (change = {}, result = joined, log = checkLog()) => read({ runs: [], pulls: [{ ...check, ...change }], jobs: () => [result], log: () => log });
  assert.deepEqual(credits(use(), commit, tree), [hash]);
  for (const damage of [{ is: "FAIL" }, { said: "Not tried: a" }, ...[{ skipped: [key] }, { untried: [key] }, { ran: Array(19).fill(key) }]
    .map(fields => ({ share: { ...report.share, ...fields } }))]) assert.equal(record(damage), undefined);
  for (const change of [{ event: "push" }, { path: "x" }, { head_repository: { full_name: "a/c" } }, { run_attempt: 2 },
    { pull_requests: [] }, { head_sha: judge }, { conclusion: "failure" }]) assert.equal(use(change), undefined);
  for (const damage of [{ run_id: 11 }, { head_sha: commit }, { name: "Build" }, { steps: [] }, { conclusion: "skipped" }])
    assert.equal(use({}, { ...joined, ...damage }), undefined);
  for (const log of ["", checkLog() + "\n" + checkLog(), checkLog({ commit }), checkLog({ tree: judge }), checkLog({ times: 19 })])
    assert.equal(use({}, joined, log), undefined);
});

test("repeat discovery uses the joined blobs even when the judge has the base checked out", t => {
  const { cwd, git, write } = fixture(t);
  for (const dir of ["journeys", "web/tests/browser", "web/src", "crates/example/src"]) mkdirSync(join(cwd, dir), { recursive: true });
  git("init", "-q");
  const save = () => {
    git("add", ".");
    git("-c", "user.name=Test", "-c", "user.email=test@example.test", "commit", "-qm", "Change");
    return git("rev-parse", "HEAD");
  };
  write(pages, "test('first', async () => {});\n");
  write("web/src/Ask.tsx", "before");
  write(rust, "#[test]\nfn a() {}\n");
  const source = "crates/example/src/lib.rs";
  const module = "\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn b() {}\n}\n";
  write(source, "fn product() {}" + module);
  const base = save();
  git("mv", rust, "journeys/moved.rs");
  git("rm", "-q", "web/src/Ask.tsx");
  write(source, "fn product_changed() {}" + module);
  const moved = save();
  write(source, "fn product_changed() {}" + module.replace("fn b()", "fn changed()"));
  write(pages, "test('changed', async () => {});\n");
  const combined = save();
  git("checkout", "-q", "--detach", base);
  assert.deepEqual(repeatsAt(cwd, base, moved), { changed: [], nearby: true });
  assert.deepEqual(repeatsAt(cwd, moved, combined), { changed: ["browser", "rust"], nearby: false });
  assert.deepEqual(repeatsAt(cwd, base, combined), { changed: ["browser", "rust"], nearby: true });
});

test("the judge follows the same test-only module gates as Rust workers for helpers above the first test", t => {
  const { cwd, git, write } = fixture(t);
  const src = "crates/core/src/", file = src + "line/tests.rs";
  mkdirSync(join(cwd, src, "line"), { recursive: true });
  const packages = [{ targets: [{ kind: ["lib"], src_path: join(cwd, src, "lib.rs") }] }];
  git("init", "-q");
  const save = () => {
    git("add", ".");
    git("-c", "user.name=Test", "-c", "user.email=test@example.test", "commit", "-qm", "Change");
    return git("rev-parse", "HEAD");
  };
  write(src + "lib.rs", "pub mod line;\n");
  const tests = value => `const WHOLE: &str = "${value}";\n#[test]\nfn reads() { assert!(!WHOLE.is_empty()); }\n`;
  for (const gate of ["#[cfg(test)]\n", "#[cfg(all(test, unix))]\n", ""]) {
    write(src + "line.rs", gate + "mod tests;\n");
    write(file, tests("first"));
    const base = save();
    write(file, tests("second"));
    const commit = save();
    const worker = changedRustTests(cwd, packages, [base], file);
    assert.equal(worker.length, gate ? 1 : 0);
    git("checkout", "-q", "--detach", base);
    assert.deepEqual(repeatsAt(cwd, base, commit).changed, worker.length ? ["rust"] : [], gate);
    git("checkout", "-q", "--detach", commit);
  }
});

test("moving an unchanged helper below a journey test needs no repeat from the worker or the judge", t => {
  const { cwd, git, write } = fixture(t);
  const file = "journeys/recover-approval.rs";
  const packages = [{ targets: [{ kind: ["test"], src_path: join(cwd, file) }] }];
  mkdirSync(join(cwd, "journeys"));
  git("init", "-q");
  const save = text => {
    write(file, text);
    git("add", file);
    git("-c", "user.name=Test", "-c", "user.email=test@example.test", "commit", "-qm", "Change");
    return git("rev-parse", "HEAD");
  };
  const helper = "const APPROVAL: u32 = 7;\n", body = "#[tokio::test]\nasync fn recovers() { assert_eq!(APPROVAL, 7); }\n";
  const base = save(helper + body), moved = save(body + helper);
  assert.deepEqual(changedRustTests(cwd, packages, [base], file), []);
  git("checkout", "-q", "--detach", base);
  assert.deepEqual(repeatsAt(cwd, base, moved).changed, []);
});

function planner(t) {
  const { cwd, git, node, write } = fixture(t);
  cpSync(new URL("../", import.meta.url), join(cwd, "scripts"), { recursive: true });
  for (const dir of ["artifact-types", "web/tests/browser", "journeys", "target"]) mkdirSync(join(cwd, dir), { recursive: true });
  for (const name of EVERY_KIND) {
    mkdirSync(join(cwd, "artifact-types", name));
    write("artifact-types/" + name + "/check.mjs", "");
  }
  const targets = ["a", "as-a-service"].map(name => ({ name, kind: ["test"], src_path: join(cwd, "journeys", name + ".rs") }));
  const metadata = { target_directory: join(cwd, "target"), packages: [{ name: "orchard-host", targets, dependencies: [] }, { name: "orchard-packs", targets: [], dependencies: [] }] };
  write("cargo", `#!/bin/sh\necho '${JSON.stringify(metadata)}'`);
  return { cwd, git, node, write };
}

test("the real planner checks drafts and the combined tree, including earlier tests, and always runs all of main", t => {
  const { cwd, git, node, write } = planner(t);
  write("README.md", "first");
  write(rust, "#[test]\nfn a() {}\n");
  write("web/tests/browser/other.spec.ts", "test('other', async () => {});\n");
  write(pages, "test('first', async () => {});\n");
  git("init", "-q");
  const save = () => { git("add", "README.md", "web", "journeys", "artifact-types"); git("-c", "user.name=Test", "-c", "user.email=test@example.test", "commit", "-qm", "Change"); return git("rev-parse", "HEAD"); };
  const base = save();
  git("update-ref", "refs/remotes/origin/main", base);
  write(pages, "test('first', async () => {});\ntest('another', async () => {});\n");
  const first = save();
  const plan = (name, event, more = {}) => {
    write("event", JSON.stringify(event));
    node(["scripts/github/parts.mjs", "plan"], { SHA: git("rev-parse", "HEAD"), RUNNER_TEMP: cwd, GITHUB_OUTPUT: join(cwd, "out"),
      GITHUB_EVENT_PATH: join(cwd, "event"), GITHUB_EVENT_NAME: name, ...more });
    return JSON.parse(readFileSync(join(cwd, "told/plan.json")));
  };
  const pr = { pull_request: { draft: true, head: { ref: "change" }, body: "" } };
  const planned = plan("pull_request", pr, { QUEUED: "true" });
  assert.equal(planned.profile, "lint,pages,small");
  assert(planned.steps.some(step => step.name === "Browser: test:browser, 20 times"));
  assert(!planned.steps.some(step => step.kind === "rust"));
  const selected = Object.fromEntries(["announce", "plan", "build", "behind", "alone"].map(name => [name,
    { result: ["build", "behind"].includes(name) ? "skipped" : "success" }]));
  assert(complete(planned, planned.profile, selected, cwd));
  assert(!complete(planned, planned.profile, { ...selected, alone: { result: "skipped" } }, cwd));
  assert.equal(plan("pull_request", pr, { QUEUED: "true", FULL: "yes" }).profile, "all");
  git("update-ref", "refs/remotes/origin/main", first);
  write(rust, "#[test]\nfn a() {}\n#[test]\nfn new_test() {}\n");
  const second = save(), combined = selectionIn(node, { judge: base, links: [{ commit: first }, { commit: second }] });
  const group = plan("merge_group", { merge_group: { base_sha: first } }, { DIVISION: "group", JUDGE: base, BASE: first, SELECTION: combined.profile });
  assert.equal(group.since, base);
  for (const name of ["Browser: test:browser, 20 times", "Rust: new and changed tests, 20 times", "Rust: Orchard as a service"])
    assert(group.steps.some(step => step.name === name), name);
  const jobs = Object.fromEntries(["announce", "plan", "build", "behind", "alone"].map(name => [name, { result: "success" }]));
  const expect = (plan, jobs, profile = plan.profile) => complete(plan, profile, jobs, cwd);
  assert(expect(group, jobs), JSON.stringify(group));
  for (const name of Object.keys(jobs)) assert(!expect(group, { ...jobs, [name]: { result: "skipped" } }), name);
  assert(!expect(group, jobs, "lint,small"));
  assert(!expect({ ...group, repeatInputs: undefined }, jobs));
  assert(!expect({ ...group, commit: "0".repeat(40) }, jobs));
  assert(!expect({ ...group, since: "0".repeat(40) }, jobs));
  const nearby = { ...group, repeatInputs: { ...group.repeatInputs, nearby: true } };
  assert(!expect(nearby, jobs));
  assert(expect({ ...nearby, steps: [...group.steps, { name: "Browser: test:browser, 3 times", kind: "pages" }] }, jobs));
  assert(!expect({ ...group, profile: "lint,small" }, jobs, group.profile));
  assert(!expect({ ...group, steps: group.steps.map(step => ({ ...step, name: step.name.replace("20 times", "5 times") })) }, jobs));
  for (const name of ["Rust: the tests", "Rust: lint", "Browser: test:host", "Contracts", "Web", "Rust: Orchard as a service"])
    assert(!expect({ ...group, steps: group.steps.filter(step => step.name !== name) }, jobs), name);
  const altered = steps => queueResult({ plan: { ...group, steps }, told: reportsFor({ ...group, steps }),
    profile: group.profile, jobs, commit: second, division: "group", base, seconds: 5, cwd }).state;
  const rustRepeat = "Rust: new and changed tests, 20 times";
  assert.deepEqual([
    altered(group.steps.map(step => step.name === rustRepeat ? { ...step, name: step.name.replace("20", "3") } : step)),
    altered(group.steps.filter(step => step.name !== rustRepeat)),
    altered(group.steps.filter(step => step.name !== "Browser: test:browser, 20 times")),
  ], ["error", "error", "error"]);
  const told = reportsFor(group);
  const decide = reports => queueResult({ plan: group, told: reports, profile: group.profile, jobs, commit: second, division: "group", base, seconds: 5, cwd });
  const good = decide(told);
  assert.equal(good.state, "success", good.title);
  told.forEach((row, i) => write("told/part-" + i + ".json", JSON.stringify(row)));
  git("checkout", "-q", "--detach", base);
  node(["scripts/github/parts.mjs", "join"], { GITHUB_EVENT_NAME: "merge_group", GITHUB_EVENT_PATH: join(cwd, "event"),
    SHA: second, SELECTION: group.profile, JUDGE: base, BASE: first, DIVISION: "group", JOBS: JSON.stringify(jobs),
    RUNNER_TEMP: cwd, GITHUB_OUTPUT: join(cwd, "joined"), GITHUB_STEP_SUMMARY: join(cwd, "summary") });
  assert.match(readFileSync(join(cwd, "joined"), "utf8"), /^state=success$/m);
  git("checkout", "-q", "--detach", second);
  for (const name of ["Rust: the tests", "Browser: test:host", "Browser: test:browser", "Contracts", "Browser: test:panel"]) {
    const copy = structuredClone(told);
    for (const step of copy.flatMap(one => one.steps).filter(step => step.name === name)) {
      if (isDivided(name)) Object.assign(step.share, { all: [], ran: [] });
      else Object.assign(step, { is: "none", share: { all: ["unplayed"], ran: [] } });
    }
    assert.equal(decide(copy).state, "error", name);
  }
  for (const name of ["Rust: the tests", "Browser: test:host"]) {
    const copy = structuredClone(told);
    for (const { share } of copy.flatMap(one => one.steps).filter(step => step.name === name)) {
      if (name === "Rust: the tests") share.untried = [...share.ran];
      else share.skipped = [...share.ran];
    }
    assert.equal(decide(copy).state, "error", name);
  }
  assert.equal(group.profile, "all");
  const stripped = (steps, repeatInputs) => {
    const plan = { ...group, steps, repeatInputs };
    return queueResult({ plan, told: reportsFor(plan), profile: group.profile, jobs, commit: second, division: "group", base, seconds: 5, cwd });
  };
  for (const name of EVERY_KIND) {
    const steps = group.steps.filter(step => step.name !== "Kind: " + name);
    assert.equal(stripped(steps, group.repeatInputs).state, "error", name);
  }
  const fewer = group.steps.filter(step => !step.name.startsWith("Kind: "));
  assert.equal(group.steps.length - fewer.length, EVERY_KIND.length);
  assert.equal(stripped(fewer, group.repeatInputs).state, "error");
  const withoutRust = group.steps.filter(step => step.name !== rustRepeat);
  for (const missing of [undefined, null, {}, { changed: [], nearby: false }, { changed: ["browser"], nearby: false }])
    assert.equal(stripped(withoutRust, missing).state, "error");
  assert.equal(decide(told.slice(1)).state, "error");
  for (const damage of [one => one.share.ran.pop(), one => one.share.skipped = [...one.share.ran], one => one.share.untried = ["a one"],
    one => one.said += "\nNot tried: a", one => one.share.ran.fill("different")]) {
    const broken = structuredClone(told);
    damage(broken.flatMap(row => row.steps).find(step => step.name.endsWith(", 20 times") && step.share.ran.length));
    assert.equal(decide(broken).state, "error", String(damage));
  }
  const stale = structuredClone(told);
  delete stale[0].repeatInputs;
  assert.equal(decide(stale).state, "error");
  stale[0].repeatInputs = group.repeatInputs;
  stale[0].profile = "lint,small";
  assert.equal(decide(stale).state, "error");
  stale[0].profile = group.profile;
  stale[0].since = first;
  assert.equal(decide(stale).state, "error");
  for (const kind of ["rust", "pages", "service", "host", "plugins", "lint", "small"]) {
    const red = structuredClone(told), row = red.find(one => readPart(one.part).kind === kind);
    row.steps[0].is = "FAIL";
    row.unnamed.push({ tests: ["only broken together"] });
    assert.equal(decide(red).state, "failure", kind);
  }
  let main;
  assert.doesNotThrow(() => { main = plan("push", {}, { SELECTION: "lint,small", JUDGE: base, QUEUED: "true" }); });
  assert.equal(main.profile, undefined);
  assert.equal(main.since, second);
  assert.deepEqual([...new Set(main.steps.map(step => step.kind))].sort(), ["build", "host", "lint", "pages", "plugins", "rust", "service", "small"]);
  assert(!main.steps.some(step => step.name.endsWith(" times")));
  const push = (change = {}, what = "the whole", needs = jobs, damage = () => {}) => {
    const current = { ...main, ...change };
    const told = reportsFor(current).map(one => ({ ...one, what }));
    damage(told.flatMap(one => one.steps));
    return fromReports({ plan: current, told },
      { commit: second, what: "the whole", group: false, jobs: needs, cwd });
  };
  for (const name of ["Contracts", "Rust: the tests", "Browser: test:panel", "Kind: " + EVERY_KIND[0]]) {
    for (const bad of [{ is: "not run", took: "" }, { is: "not run" }, { is: "skipped" }, { is: "FAIL" },
      { took: "" }, { took: "        " }, { took: undefined }, { took: "not timed" }]) {
      const damage = steps => Object.assign(steps.find(step => step.name === name), bad);
      const copy = structuredClone(told);
      damage(copy.flatMap(one => one.steps));
      assert.notEqual(push({}, "the whole", jobs, damage).state, "success", name);
      assert.notEqual(decide(copy).state, "success", name);
    }
  }
  assert.equal(push().state, "success");
  for (const change of [{ profile: "all" }, { profile: "lint,small" }, { since: base }, { division: "group" }])
    assert.equal(push(change).state, "error");
  assert.equal(push({}, "the affected checks").state, "error");
  assert.equal(push({}, "the whole", { ...jobs, behind: { result: "skipped" } }).state, "error");
  assert.equal(push({ steps: main.steps.filter(step => !step.name.startsWith("Kind: ")) }).state, "error");
  for (const damage of [
    steps => Object.assign(steps.find(one => one.name === "Repository"), { is: "none", share: { all: ["unused"], ran: [] } }),
    steps => Object.assign(steps.find(one => one.name === "Rust: the tests").share, { all: [], ran: [] }),
  ]) assert.equal(push({}, "the whole", jobs, damage).state, "error");
  for (const { name } of main.steps) assert.equal(push({ steps: main.steps.filter(step => step.name !== name) }).state, "error", name);
  git("rm", "-q", pages);
  git("-c", "user.name=Test", "-c", "user.email=test@example.test", "commit", "-qm", "Remove input");
  assert.equal(selectionIn(node, { judge: second, links: [{ commit: git("rev-parse", "HEAD") }] }).profile, "all");
});

function selectionIn(node, chain) {
  return JSON.parse(node(["--input-type=module", "-e", `import { selection } from "./scripts/github/affected.mjs";
    console.log(JSON.stringify(selection(${JSON.stringify(chain)}, [])))`]));
}

function reportsFor(plan) {
  const everyStep = plan.steps.map(step => step.name);
  return Object.values(partsOf(plan)).flat().map(part => {
    const { kind, at } = readPart(part);
    const steps = plan.steps.filter(step => step.kind === kind && (at === 1 || isDivided(step.name))).map(({ name }) => {
      const all = [kind + " one"], ran = Array(at === 1 ? Number(/, (\d+) times$/.exec(name)?.[1] ?? 1) : 0).fill(all[0]);
      return { name, is: "pass", command: "test", took: "   1.0 s", said: `test result: ok. ${ran.length} passed; 0 failed; 0 ignored; 0 measured`,
        ...((isDivided(name) || name === "Browser: test:panel, 20 times") && { share: { all, ran, untried: [], skipped: [] } }) };
    });
    return { ...plan, steps, part, everyStep, what: "the affected checks", leftOut: [], late: [], failures: [], unnamed: [], repeated: { all: [], missed: [] } };
  });
}

test("the contract from Rust and the store limit reach every screen, and web changes reach the real Host", () => {
  for (const file of ["crates/host/src/types.rs", "crates/host/src/types/page.rs", "crates/store/src/threads/limit.rs", "web/src/api/host.ts"]) {
    const { run } = affected([file], []);
    for (const kind of ["pages", "host", "rust"]) assert(run.includes(kind + ":1/" + GROUP[kind]), file);
  }
  for (const file of ["crates/store/src/schema.sql", "crates/store/src/host.sql", "web/vite.config.ts", "pnpm-workspace.yaml", "Cargo.toml"])
    assert.equal(affected([file], []).profile, "all");
  for (const [file, kinds] of [["web/src/screens/Task.tsx", "build,host,lint,pages,small"], [pages, "lint,pages,small"],
    ["web/tests/host/proof.spec.ts", "build,host,lint,small"], ["journeys/ask-to-open.rs", "build,host,lint,plugins,rust,service,small"]])
    assert.equal(affected([file], []).profile, kinds);
});

test("a changed reader and a removed field pass separately but the joined contract fails", t => {
  const { cwd, git, node, write } = fixture(t);
  cpSync(new URL("../", import.meta.url), join(cwd, "scripts"), { recursive: true });
  for (const dir of ["artifact-types", "web/tests/browser", "crates/host/src/types"]) mkdirSync(join(cwd, dir), { recursive: true });
  const file = "crates/host/src/types/page.rs";
  const save = () => { git("add", "web", "crates"); git("-c", "user.name=Test", "-c", "user.email=test@example.test", "commit", "-qm", "Change"); return git("rev-parse", "HEAD"); };
  const check = () => node(["-e", `const { readFileSync: read } = require("node:fs");
    console.log(read("${file}", "utf8").includes(read("${pages}", "utf8")) ? "pass" : "failure")`]);
  git("init", "-q");
  write(file, "struct Page { text: String, title: String }");
  write(pages, "text");
  const base = save();
  write(file, "struct Page { text: String }");
  const first = save();
  assert.equal(check(), "pass");
  git("checkout", "-q", "--detach", base);
  write(pages, "title");
  const other = save();
  assert.equal(check(), "pass");
  git("-c", "user.name=Test", "-c", "user.email=test@example.test", "merge", "-q", "--no-edit", first);
  const combined = git("rev-parse", "HEAD");
  assert.equal(check(), "failure");
  assert(!selectionIn(node, { judge: base, links: [{ commit: other }] }).run.includes("service"));
  const plan = selectionIn(node, { judge: base, links: [{ commit: first }, { commit: combined }] });
  for (const kind of ["rust", "host", "pages"]) assert(plan.run.includes(kind + ":1/" + GROUP[kind]));
});

const panel = "web/tests/panel/changed.spec.ts";
const safari = "Not tried: Safari's engine, because WebKit does not start on this computer: missing libraries To get what it needs, with the rights of root: mise exec -- pnpm --dir web exec playwright install-deps webkit";

function pageWorker(t, changed) {
  const { cwd, git, node, write } = fixture(t);
  cpSync(new URL("../", import.meta.url), join(cwd, "scripts"), { recursive: true });
  for (const dir of ["artifact-types", "web/tests/browser", "web/tests/panel", "web/node_modules"]) mkdirSync(join(cwd, dir), { recursive: true });
  const target = { name: "as-a-service", kind: ["test"], src_path: join(cwd, "journeys/as-a-service.rs") };
  const metadata = { target_directory: join(cwd, "target"), packages: [{ name: "orchard-host", targets: [target], dependencies: [] }] };
  write("cargo", `#!/bin/sh\necho '${JSON.stringify(metadata)}'`);
  write("web/node_modules/.modules.yaml", "");
  write(pages, "test('first', async () => {});");
  git("init", "-q");
  const save = () => {
    git("add", "web/tests");
    git("-c", "user.name=Test", "-c", "user.email=test@example.test", "commit", "-qm", "Change");
    return git("rev-parse", "HEAD");
  };
  const base = save();
  write(changed, "test('changed', async () => {});");
  save();
  write("pnpm", `#!${process.execPath}
const args = process.argv.slice(2), out = process.env.PLAYWRIGHT_JSON_OUTPUT_FILE;
if (!out && !args.includes("--list")) process.exit(0);
const panel = args.some(arg => arg.includes("panel")), file = panel ? "${panel}" : "${pages}";
const count = args.includes("--repeat-each") ? Number(args[args.indexOf("--repeat-each") + 1]) : 1;
const chromeOnly = panel && out && process.env.CHROME_ONLY;
if (chromeOnly) console.log("${safari}");
const projects = panel ? chromeOnly ? ["chrome"] : ["chrome", "webkit"] : ["desktop", "phone"];
const tests = projects.flatMap(projectName => {
  const skip = projectName === "desktop";
  return Array(count).fill({ projectName, status: skip ? "skipped" : "expected", expectedStatus: skip ? "skipped" : "passed",
    annotations: skip ? [{ type: "skip", description: "Only on a phone" }] : [],
    results: [{ status: skip ? "skipped" : "passed", retry: 0, duration: 1 }] });
});
const report = JSON.stringify({ config: { rootDir: process.cwd() }, errors: [], suites: [{ specs: [{ title: "case", ok: true, file, line: 1, tests }] }] });
if (out) require("node:fs").writeFileSync(out, report);
else console.log(report);`);
  return (extra = {}) => {
    node(["scripts/check.mjs", "--browser", "--row", "--part", "pages", "--tell", "result"], { PROFILE: "lint,pages,small", COMPARE: base, ...extra });
    const row = JSON.parse(readFileSync(join(cwd, "result")));
    const plan = { ...row, steps: row.everyStep.filter(name => name.startsWith("Browser:")).map(name => ({ name, kind: "pages", seconds: 1 })) };
    row.steps = row.steps.filter(step => step.name.startsWith("Browser:"));
    row.everyStep = plan.steps.map(step => step.name);
    const wrong = (damage = () => {}) => {
      const copy = structuredClone(row), step = copy.steps.find(one => one.name.endsWith(", 20 times"));
      damage(step, copy.steps.find(one => one.name === step.name.split(",")[0]));
      return gaps({ plan, told: [copy], commit: row.commit });
    };
    return { row, wrong };
  };
}

test("the page worker can repeat a phone test skipped on desktop only if the first run agrees", t => {
  const { row, wrong } = pageWorker(t, pages)();
  const step = row.steps.find(one => one.name === "Browser: test:browser, 20 times");
  const desktop = "[desktop] " + pages + " › case", phone = "[phone] " + pages + " › case";
  assert.deepEqual(step.share.skipped, Array(20).fill(desktop));
  assert.deepEqual(wrong(), []);
  assert.equal(repeated([row], head, tree), undefined);
  const first = row.steps.find(one => one.name === "Browser: test:browser");
  // A different passing test keeps the ordinary run nonempty even if both screens skip this case.
  first.share.all.push("[phone] another");
  first.share.ran.push("[phone] another");
  const incomplete = structuredClone(step);
  delete incomplete.share.skipped;
  assert.equal(repeated([{ steps: [incomplete] }], head, tree), undefined);
  for (const damage of [step => delete step.share.skipped, step => step.share.skipped = [], (_, first) => delete first.share.skipped,
    (_, first) => first.share.skipped.push(phone), (_, first) => { first.share.ran = first.share.all = [desktop, "[phone] another"]; },
    (_, first) => first.share.skipped = [], step => step.share.skipped.pop(), step => step.share.ran.pop(),
    step => step.share.skipped.push(phone), step => step.share.skipped.push(...Array(20).fill(phone)),
    step => step.share.ran.fill(desktop), step => step.said += "Not tried: a"]) assert(wrong(damage).length, String(damage));
});

test("the panel worker lists changed cases before counting their copies in its report", t => {
  const run = pageWorker(t, panel);
  for (const only of [true, false]) {
    const { row, wrong } = run(only ? { CHROME_ONLY: "yes" } : {});
    assert.deepEqual(row.repeatInputs, { changed: ["panel"], nearby: false });
    const step = row.steps.find(one => one.name === "Browser: test:panel, 20 times");
    const keys = ["chrome", "webkit"].map(project => "[" + project + "] " + panel + " › case");
    assert.deepEqual(step.share.all, keys);
    assert.deepEqual(step.share.skipped, []);
    assert.deepEqual(repeated([row], head, tree)?.keys, only ? undefined : keys.map(digest));
    assert.deepEqual(step.share.ran, keys.slice(0, only ? 1 : 2).flatMap(key => Array(20).fill(key)));
    assert.deepEqual(wrong(), []);
    for (const damage of [step => delete step.share.skipped, step => step.share.ran.shift(), step => step.share.ran.pop(), step => step.share.ran.splice(0, 20),
      step => step.share.skipped = [keys[0]], step => step.said += "Not tried: a", step => step.said = only ? "" : safari,
      step => { step.share.all.shift(); step.share.ran.splice(0, 20); },
      ...only ? [(_, first) => first.said = "", (_, first) => first.share.projects.push("webkit")]
        : [step => step.share.ran.splice(20), step => step.share.ran.fill(keys[0]), step => { step.share.all.pop(); step.share.ran.splice(20); }]])
      assert(wrong(damage).length, String(damage));
  }
});

test("the first page job must show all twenty copies of every changed panel test", () => {
  const name = "Browser: test:panel, 20 times";
  const plan = { commit, since: judge, guarded: [], steps: [{ name, kind: "pages" }] };
  const told = reportsFor(plan), step = told[0].steps[0];
  step.share.all = ["[chrome] a", "[webkit] a"];
  step.share.ran = step.share.all.flatMap(key => Array(20).fill(key));
  const wrong = () => gaps({ plan, told, commit });
  assert.deepEqual(wrong(), []);
  step.share.ran.length = 1;
  assert.match(wrong().join(), /how often/);
  delete step.share;
  assert.match(wrong().join(), /do not agree/);
});

test("a push with only Repository cannot say it passed the whole suite", () => {
  const plan = { commit, began: Date.now(), since: commit, division: "ordinary", guarded: [], steps: [{ name: "Repository", kind: "small" }] };
  const told = reportsFor(plan).map(one => ({ ...one, what: "the whole" }));
  const jobs = Object.fromEntries(["announce", "plan", "build", "behind", "alone"].map(name => [name, { result: "success" }]));
  assert.equal(fromReports({ plan, told }, { commit, what: "the whole", group: false, jobs }).state, "error");
});

test("only a large repeat load widens an ordinary check and an explicit division wins", () => {
  const full = DIVIDED.rust.seconds * DIVIDED.rust.most;
  assert.equal(divisionFor("", full - 1), "ordinary");
  assert.equal(divisionFor("", full), "group");
  assert.equal(divisionFor("pages-10", full), "pages-10");
});

test("the difference in estimated Rust repeat time is at most one copy of the longest test", () => {
  const slow = Object.keys(WEIGHTS.tests).sort((a, b) => secondsOfRust(b) - secondsOfRust(a)).slice(0, 12);
  const tests = slow.flatMap((is, i) => [is, "new a", "new b"].map((name, j) => ({ is: name, key: String(i).padStart(2, "0") + j })));
  const loads = Array.from({ length: GROUP.rust }, (_, i) => rustRepeats(tests, { at: i + 1, of: GROUP.rust })
    .reduce((total, one) => total + secondsOfRust(one.is), 0));
  assert(Math.max(...loads) - Math.min(...loads) <= secondsOfRust(slow[0]));
});

test("438 renamed Rust tests share the PR and queue jobs and require every copy", t => {
  const { cwd, git, node, write } = planner(t);
  git("init", "-q");
  write(pages, "test('first', async () => {});\n");
  const names = Array.from({ length: 438 }, (_, i) => "case_" + i);
  const save = prefix => {
    write(rust, names.map(name => "#[test]\nfn " + prefix + name + "() {}\n").join(""));
    git("add", "journeys", "artifact-types", "web");
    git("-c", "user.name=Test", "-c", "user.email=test@example.test", "commit", "-qm", "Rename");
    return git("rev-parse", "HEAD");
  };
  const base = save("old_"), commit = save("");
  git("update-ref", "refs/remotes/origin/main", base);
  const jobs = Object.fromEntries(["announce", "plan", "build", "behind", "alone"].map(name => [name, { result: "success" }]));
  for (const group of [false, true]) {
    write("event", JSON.stringify(group ? { merge_group: { base_sha: base } } : { pull_request: { draft: true, head: { ref: "change" }, body: "" } }));
    node(["scripts/github/parts.mjs", "plan"], { SHA: commit, RUNNER_TEMP: cwd, GITHUB_OUTPUT: join(cwd, "out"),
      GITHUB_EVENT_PATH: join(cwd, "event"), GITHUB_EVENT_NAME: group ? "merge_group" : "pull_request",
      ...group ? { DIVISION: "group", JUDGE: base, BASE: base, SELECTION: "all" } : { QUEUED: "true", FULL: "yes" } });
    const plan = JSON.parse(readFileSync(join(cwd, "told/plan.json")));
    assert.equal(plan.division, "group");
    assert(partsOf(plan).behind.length <= 20);
    assert(complete(plan, "all", jobs, cwd), JSON.stringify(plan));
    const told = reportsFor(plan), rows = told.filter(one => readPart(one.part).kind === "rust");
    const repeat = "Rust: new and changed tests, 20 times";
    assert.equal(rows.length, GROUP.rust);
    assert(plan.steps.find(step => step.name === repeat).seconds >= names.length * 20 * SHORT);
    const changed = names.map(name => ({ key: rust + " " + name, is: "a " + name }));
    const all = [...changed, ...Array.from({ length: 4063 - names.length }, (_, i) => ({ key: rust + " old_" + i }))];
    const keys = tests => tests.map(one => one.key).sort();
    for (const row of rows) {
      const part = readPart(row.part);
      const baseline = share(all, part, { keyOf: one => one.key, secondsOf: () => 1 });
      const copies = rustRepeats(part.at % 2 ? changed : changed.toReversed(), part);
      assert.equal(copies.length, 730);
      assert(baseline.length >= 338 && baseline.length <= 339);
      assert.equal(new Set(keys(copies)).size, names.length);
      for (const step of row.steps) {
        const again = step.name === repeat;
        Object.assign(step.share, { all: keys(again ? changed : all), ran: keys(again ? copies : baseline) });
        step.said = `test result: ok. ${step.share.ran.length} passed; 0 failed; 0 ignored; 0 measured`;
      }
    }
    const decide = () => fromReports({ plan, told }, { group, commit, base, division: "group", profile: "all", jobs, cwd, what: "the affected checks" });
    assert.equal(decide().state, "success");
    assert.equal(repeated(told, commit, tree).keys.length, 438);
    const row = rows[4], step = row.steps.find(one => one.name === repeat);
    told.splice(told.indexOf(row), 1);
    assert.equal(decide().state, "error");
    told.push(row);
    row.steps.splice(row.steps.indexOf(step), 1);
    assert.equal(decide().state, "error");
    row.steps.push(step);
    const copy = step.share.ran.pop();
    assert.equal(decide().state, "error");
    assert.equal(repeated(told, commit, tree), undefined);
    step.share.ran.push(copy);
    step.share.ran[0] = copy;
    assert.equal(decide().state, "error");
  }
});
