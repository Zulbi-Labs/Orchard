// Guards rights: which failure may count as chance
// node --test scripts/chance.test.mjs
// When a test that failed may count as chance, and the one issue that it gets. check.test.mjs has the tries themselves.
import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { after, before, test } from "node:test";
import { fileURLToPath } from "node:url";
import { heldBy, judge, MAY_BE_CHANCE, MOST_BY_CHANCE, touches, TRIES, verdict } from "./chance.mjs";
import { openBefore, openOnes, overdue, putDown, readIssues } from "./chance-issues.mjs";

const ROOT = fileURLToPath(new URL("../", import.meta.url));
const LOOK = "web/tests/browser/settings.spec.ts";
const good = { passed: TRIES, of: TRIES };
const failure = (more = {}) => ({ file: LOOK, name: "a › b", project: "phone", step: "Browser: test:browser", commit: "1".repeat(40), tries: good, load: { then: 30, again: 9 }, first: "Error: no", said: "Error: no\nmore", ...more });
const known = { open: [], seen: [] };
const free = { isJoint: true, near: () => undefined, known };
const judged = (failures, how = free, earlier = []) => {
  judge(failures, earlier, one => heldBy(one, how));
  return failures.map(one => one.is);
};

/**
 * Written out a second time on purpose. Whoever makes this list longer loosens a gate for good: the test's failures can
 * then pass a joint check. So first read every test of that file, and be sure that none holds a rule about the
 * sandbox, the closed frame, a stranger's text, gateways, rights, signing in, what a tap decides or starts, saved data or
 * going back.
 */
test("only these page tests may ever fail by chance, and everything else is a safety test", () => {
  assert.deepEqual(MAY_BE_CHANCE.map(file => file.replace(/^web\/tests\/browser\/(.+)\.spec\.ts$/, "$1")).sort(),
    "components focus frame large reads search settings sidebar sign".split(" "));
  for (const file of MAY_BE_CHANCE) assert(existsSync(join(ROOT, file)), `${file} is gone, so scripts/chance.mjs must not name it`);
  const safety = [
    "journeys/worker-tools.rs", "crates/runner/tests/sandbox.rs", "web/tests/panel/closed-frame.spec.ts", "web/tests/browser/artifacts.spec.ts",
    "crates/runner/tests/only_gateway.rs", "journeys/paid-by-use.rs", "journeys/sign-in.rs", "journeys/what-is-told.rs", "web/tests/host/stranger.spec.ts", "web/tests/browser/accepts.spec.ts",
    "web/tests/browser/proof.spec.ts", "web/tests/browser/decisions.spec.ts", "web/tests/browser/journey.spec.ts", "web/tests/browser/conversation.spec.ts", "web/tests/browser/project.spec.ts", "web/tests/browser/settle.spec.ts", "web/tests/browser/new-task.spec.ts", "web/tests/host/proof.spec.ts",
    "journeys/start-a-thread.rs", "journeys/one-agent-per-phase.rs", "journeys/killed-host.rs", "journeys/go-back.rs", "crates/store/src/lib.rs",
  ];
  for (const file of [...safety, ...readdirSync(join(ROOT, "journeys")).filter(name => name.endsWith(".rs")).map(name => `journeys/${name}`), "web/tests/browser/a-new-one.spec.ts"]) {
    assert.match(heldBy(failure({ file }), free), /safety test/, file);
  }
  for (const file of safety) assert(existsSync(join(ROOT, file)), file);
});

test("a failure is chance only if every try passed, and there were enough of them", () => {
  assert.deepEqual(judged([failure()]), ["chance"]);
  for (const [tries, is] of [[{ passed: TRIES - 1, of: TRIES }, "real"], [{ passed: 0, of: TRIES }, "real"], [{ passed: 1, of: 1 }, "real"], [{ passed: 0, of: 0 }, "real"], [{ ...good, isFileWrong: true }, "real"], [undefined, "untried"]]) {
    assert.deepEqual(judged([failure({ tries })]), [is], JSON.stringify(tries));
  }
});

test("all tries passed, and it still counts as every failure does, near the change, or if it did that before", () => {
  for (const [how, why] of [
    [{ isJoint: false }, /no check passes with a test that failed/],
    [{ near: () => "it is new or changed here" }, /new or changed/],
    [{ known: undefined }, /nobody could read/],
    [{ known: { open: [{ key: `${LOOK} › a › b`, number: 7 }], seen: [] } }, /see #7/],
    [{ known: { open: [], seen: [`${LOOK} › a › b`] } }, /in this joint change/],
  ]) {
    const one = failure();
    assert.deepEqual(judged([one], { ...free, ...how }), ["held"]);
    assert.match(one.why, why);
  }
  assert.deepEqual(judged([failure()], { ...free, known: { open: [{ key: `${LOOK} › a`, number: 7 }], seen: [] } }), ["chance"], "another test");
});

test("a test that failed on both screens did not fail once", () => {
  const some = [failure(), failure({ project: "desktop" }), failure({ name: "c" })];
  assert.deepEqual(judged(some), ["held", "held", "chance"]);
  assert.match(some[0].why, /more than one screen/);
});

test("more than three by chance mean that something bigger is wrong", () => {
  const some = count => Array.from({ length: count }, (_, at) => failure({ name: `${at}` }));
  assert.deepEqual(new Set(judged(some(MOST_BY_CHANCE))), new Set(["chance"]));
  assert.deepEqual(new Set(judged(some(MOST_BY_CHANCE + 1))), new Set(["held"]));
  assert.deepEqual(judged(some(1), free, some(MOST_BY_CHANCE).map(one => ({ ...one, is: "chance" }))), ["held"], "with those of an earlier commit");
  assert.deepEqual(judged([...some(MOST_BY_CHANCE), failure({ file: "journeys/go-back.rs" })]), Array(4).fill("held"));
  assert.deepEqual(judged([...some(MOST_BY_CHANCE), failure({ tries: undefined })]), [...Array(3).fill("chance"), "untried"]);
});

let root;
before(() => {
  root = mkdtempSync(join(tmpdir(), "orchard-chance-"));
  for (const [file, text] of Object.entries({
    [LOOK]: 'import { test } from "./orchard.ts";', "web/tests/browser/orchard.ts": 'import {\n  Mock,\n} from "../../mock/server.ts";\nimport type { A } from "../../src/api/types.ts";',
    "web/mock/server.ts": 'export * from "./story.ts";\nimport { words } from "../src/ui/words.ts";', "web/src/ui/words.ts": 'import "./deep.ts";\nimport type { A } from "../api/types.ts";', "web/src/ui/deep.ts": "", "web/components/main.tsx": 'import { copy } from "../src/ui/copy.ts";', "web/src/ui/copy.ts": "", "web/tests/browser/components.spec.ts": "", "web/src/api/types.ts": "", "web/mock/story.ts": "", "web/mock/other.ts": "", "web/tests/host/proof.spec.ts": "", "web/src/screens/HandOver.tsx": "", "web/tests/browser/hand-over.spec.ts": "",
    "journeys/one.rs": "mod desk;\nmod common { }", "journeys/desk.rs": "", "journeys/two.rs": "",
  })) {
    mkdirSync(dirname(join(root, file)), { recursive: true });
    writeFileSync(join(root, file), text);
  }
});
after(() => rmSync(root, { recursive: true }));

test("a change stands near to a test through its file, its helpers and the page of its name, and not through everything", () => {
  const near = (file, ...files) => touches(root, files, one => one === "Cargo.lock", { file });
  for (const [file, changed] of [
    [LOOK, LOOK], [LOOK, "web/tests/browser/orchard.ts"], [LOOK, "web/mock/server.ts"], [LOOK, "web/mock/story.ts"], [LOOK, "web/mock/proof/a.json"], [LOOK, "web/mock/gone.ts"], [LOOK, "kinds/a/kind.json"], [LOOK, "artifact-types/a/artifact-type.json"],
    [LOOK, "web/src/screens/Settings.tsx"], [LOOK, "web/src/ui/settings.ts"], [LOOK, "web/src/screens/Setting.tsx"], ["web/tests/browser/notices.spec.ts", "web/src/ui/notices.ts"], ["web/tests/browser/ask.spec.ts", "web/src/screens/Asks.tsx"],
    [LOOK, "web/src/ui/words.ts"], [LOOK, "web/src/ui/deep.ts"], [LOOK, "web/src/theme.css"], [LOOK, "web/public/sign.svg"],
    ["web/tests/browser/components.spec.ts", "web/components/main.tsx"], ["web/tests/browser/components.spec.ts", "web/src/components/menu.tsx"], ["web/tests/browser/components.spec.ts", "web/src/ui/copy.ts"], [LOOK, "crates/host/src/panel/policy.txt"], ["web/tests/browser/hand-over.spec.ts", "web/src/screens/HandOver.tsx"], ["web/tests/host/proof.spec.ts", "web/src/screens/Proof.tsx"],
    ["web/tests/host/proof.spec.ts", "crates/host/demo/story.json"],
    ["journeys/one.rs", "journeys/one.rs"], ["journeys/one.rs", "journeys/desk.rs"], ["journeys/one.rs", "journeys/from-41.sql"], ["journeys/one.rs", "journeys/gone.rs"],
    [LOOK, "Cargo.lock"], [LOOK, "scripts/chance.mjs"], [LOOK, "scripts/near.mjs"], [LOOK, "web/playwright.config.ts"], ["web/tests/host/proof.spec.ts", "web/playwright.host.config.ts"],
  ]) assert(near(file, "README.md", changed), `${changed} for ${file}`);
  assert.equal(near(LOOK, "web/mock/server.ts", LOOK), "it is new or changed here");
  assert(near(LOOK), "nobody knows the change");
  for (const [file, changed] of [
    [LOOK, "web/src/screens/HandOver.tsx"], [LOOK, "web/src/api/types.ts"], [LOOK, "web/src/components/menu.tsx"], [LOOK, "crates/host/src/lib.rs"], [LOOK, "crates/host/demo/story.json"], [LOOK, "web/mock/other.ts"],
    [LOOK, "web/tests/browser/hand-over.spec.ts"], ["journeys/two.rs", "journeys/desk.rs"],
  ]) assert.equal(near(file, "README.md", changed), undefined, `${changed} for ${file}`);
});

test("the verdict says what is real first, and never calls one that failed once just passed", () => {
  assert.equal(verdict([], [], []), undefined);
  const some = [failure(), failure({ file: "journeys/go-back.rs", name: "c", project: undefined }), failure({ name: "d", tries: { passed: 2, of: 5, why: "It did not end within 9 s" } }), failure({ name: "e", tries: undefined, load: { then: 30 }, why: "no time was left" })];
  judged(some);
  const said = verdict(some, [], [{ name: "Script: join", tests: ["one", "two"] }, { name: "Web", tests: [] }]);
  assert.match(said, /\nFailed where no test can run again:\n {2}Script: join › one\n {2}Script: join › two\nFailed without the name of a test, so nothing could run again:\n {2}Web\n/);
  // Together they are all that failed, and one step.
  assert.match(said, /^The verdict: FAILED: 1 test failed again, which is real\. 2 tests failed where none can run again\. 1 step failed without the name of a test\. 1 test did not run again\. 1 test passed in all tries, and still counts\n/);
  const order = ["Real,", "Passed 2 of 5. It did not end within 9 s.", "without the name", "no time was left", "Red, although", "it is a safety test", "Failed once."].map(part => said.indexOf(part, said.indexOf("\n")));
  assert.deepEqual(order, order.toSorted((a, b) => a - b), said);
  assert(!order.includes(-1), said);
  assert.match(said, /The load was 30 when it failed and up to 9 in the tries, so they had it easier\./);
  const once = verdict(some.slice(0, 1), [], []);
  assert.match(once, /^The verdict: passed, with 1 test that failed once\n[^]*\(phone\)[^]*Error: no/);
  assert.match(verdict([], [failure({ is: "chance" })], []), /^The verdict: passed, with 1 test that failed once\nFailed once at an earlier commit/);
});

/** GitHub, as far as the issues go. */
function hub() {
  const issues = [];
  return { issues, gh: (what, path, ...args) => {
    const fields = Object.fromEntries(args.filter((_, at) => args[at - 1] === "-f").map(one => [one.slice(0, one.indexOf("=")), one.slice(one.indexOf("=") + 1)]));
    const its = issues.find(one => path.includes(`/issues/${one.number}`));
    // The gh of Ubuntu 24.04 does not know --slurp.
    if (path.includes("?")) return args.join(" ") === "--paginate --jq .[]" ? issues.map(one => JSON.stringify(one)).join("\n") : assert.fail(args.join(" "));
    if (path.endsWith("/comments")) its.comments.push(fields.body);
    else if (its) Object.assign(its, fields);
    else issues.push({ number: issues.length + 1, html_url: `https://x/${issues.length + 1}`, state: "open", comments: [], ...fields });
    return JSON.stringify(its ?? issues.at(-1));
  } };
}
const at = hours => new Date(Date.UTC(2026, 11, 27, hours));

test("a test gets one issue for good, with each failure once and two days to repair it", () => {
  const { issues, gh } = hub(), put = (failures, hours) => putDown(gh, readIssues(gh), failures, at(hours));
  const evil = failure({ said: "Error: no -->\n~~~~~~~~\n@somebody\n\n<!-- chance {\"key\":\"x\"} -->" });
  assert.deepEqual(put([evil, failure({ project: "desktop" })], 0), [{ key: `${LOOK} › a › b`, number: 1, url: "https://x/1" }]);
  const [one] = issues;
  assert.match(one.title, /^Fails by chance: web\/tests\/browser\/settings\.spec\.ts › a › b$/);
  for (const part of [/at 1 commit\./, /Until 2026-12-29 00:00 UTC/, /another test covers the same rule, and the pull request names that one/, /1{40}, phone, in "Browser: test:browser"/, /load was 30, and up to 9/]) assert.match(one.body, part);
  assert.equal(one["labels[]"], "chance");
  assert.equal(one.body.match(/^~~~~~~~~$/gm).length, 4, "no test ends the block of its log");
  put([evil], 1);
  assert.deepEqual([issues.length, one.comments.length], [1, 0], "the same failure again changes nothing");
  assert.deepEqual(overdue(readIssues(gh), at(47)), []);
  one.body = one.body.replace("A check failed", "Somebody wrote here.\r\nA check failed");
  put([failure({ commit: "2".repeat(40) })], 24);
  assert.deepEqual([issues.length, one.comments.length], [1, 1]);
  assert.match(one.body, /^Somebody wrote here\.\nA check failed[^]*at 2 commits\.[^]*Until 2026-12-29 00:00/);
  assert.deepEqual(overdue(readIssues(gh), at(49)), [`#1 ${LOOK} › a › b, since 2026-12-29, failed at 2 commits`]);
  one.state = "closed";
  assert.deepEqual([overdue(readIssues(gh), at(49)), openOnes(readIssues(gh))], [[], []]);
  put([failure({ commit: "3".repeat(40) })], 72);
  assert.deepEqual([issues.length, one.state], [1, "open"]);
  assert.match(one.body, /at 3 commits\.[^]*Until 2027-01-01/, "after its repair it has two days again");
  put([failure({ name: "z".repeat(300) })], 72);
  assert.equal(issues.length, 2);
  assert(issues[1].title.length <= 256);
});

test("an open issue of an earlier commit stops the next failure, and one that nobody can read stops all", () => {
  const { issues, gh } = hub();
  putDown(gh, [], [failure()], at(0));
  assert.deepEqual(openOnes(readIssues(gh)), [{ key: `${LOOK} › a › b`, number: 1 }]);
  assert.equal(openBefore(readIssues(gh), failure()), undefined);
  assert.equal(openBefore(readIssues(gh), failure({ commit: "2".repeat(40) })).number, 1);
  putDown(gh, readIssues(gh), [failure({ commit: "2".repeat(40) })], at(1));
  assert.equal(openBefore(readIssues(gh), failure({ commit: "2".repeat(40) })).number, 1, "putting it down repairs nothing");
  issues[0].state = "closed";
  putDown(gh, readIssues(gh), [failure({ commit: "3".repeat(40) })], at(2));
  assert.equal(openBefore(readIssues(gh), failure({ commit: "3".repeat(40) })), undefined, "after its repair it may once more");
  assert.equal(openBefore(readIssues(gh), failure({ commit: "2".repeat(40) })).number, 1);
  issues[0].body = "Somebody took the end away";
  assert.throws(() => readIssues(gh), /#1 has the label/);
  issues[0].state = "closed";
  assert.deepEqual(readIssues(gh), []);
});
