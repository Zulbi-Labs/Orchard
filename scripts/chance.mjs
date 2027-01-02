// Whether a test that failed failed by chance, for check.mjs. docs/decisions/005-join.md says why this weakens no test.
//
// A test that failed runs again several times at once, once everything else has ended. If one of those fails too, the
// failure is real. If all pass, a joint check may still pass, but only if nothing below holds the failure.
import { existsSync, readFileSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { modulesOf } from "./rust-files.mjs";

/** At least so many times. More where the tests have more processors, because the load comes from the copies. */
export const TRIES = 5, ROW_TRIES = 20;
/** More failures by chance than this in one check mean that something bigger is wrong. */
export const MOST_BY_CHANCE = 3;
/** With more failures than this none is tried again. That would take long, and they are no chance. */
export const MOST_TRIED = 10;
/** Seconds for all tries of one test, and for those of all tests. What did not end by then has failed. */
export const LIMITS = { one: 600, all: 1200 };

/**
 * In a joint check outside the queue, the only tests whose failure may count as chance. EVERY OTHER ONE IS A SAFETY TEST, also a new one that nobody has
 * looked at: the sandbox, the closed frame, gateways, rights, starting, saved data and going back.
 *
 * In each of these files every test is about how the page looks, where its focus is or how one finds something. None is
 * about what a tap decides, starts, sends or deletes, about signing in, or about a stranger's text. Tests against the
 * real Host and all of Rust are not here. Who adds a file says in chance.test.mjs too that it holds no such rule, and
 * whoever adds a test with such a rule puts it into another file.
 */
export const MAY_BE_CHANCE = ["components", "focus", "frame", "large", "reads", "search", "settings", "sidebar", "sign"]
  .map(name => `web/tests/browser/${name}.spec.ts`);

/** The name of a test, on whatever screen it ran. Its issue is found by this. */
export const keyOf = ({ file, name }) => `${file} › ${name}`;

const TESTS = /^web\/(tests|mock)\//;
/** How long a page test may take and how it is played. No test imports it. */
const PLAYWRIGHT = /^web\/playwright[\w.]*\.config\.ts$/;
/** Of a part of the page or of its test, so that ui/notices.ts, Notices.tsx and notice.spec.ts have the same. */
const nameOf = file => file.split("/").at(-1).split(".")[0].replaceAll(/\W/g, "").toLowerCase().replace(/s$/, "");
/** The files that a page test is made of: those of web/tests and web/mock, and what these use of the page itself. */
function partsOf(root, spec) {
  // This one opens a page of its own, which no import of the test names.
  const parts = new Set([spec, ...(spec === "web/tests/browser/components.spec.ts" ? ["web/components/main.tsx"] : [])]);
  // A set also visits what is added on the way.
  for (const file of parts) {
    if (!existsSync(join(root, file))) continue;
    for (const [, isType, from] of readFileSync(join(root, file), "utf8").matchAll(/\b(?:import|export)(\s+type\b)?(?:[^"';]*?\bfrom)?\s*\(?\s*["'](\.[^"']+)["']/g)) {
      const part = relative(root, join(root, dirname(file), from));
      if (TESTS.test(part) || !isType) parts.add(part);
    }
  }
  return parts;
}

/**
 * What in the change this test stands near to, or nothing. Not everything that the change can break: by the table in
 * what-to-check.mjs that is every test, in each joint commit. `isUnknown` says whether that table does not know a file.
 */
export function touches(root, files, isUnknown, { file }) {
  if (files.length === 0) return "nobody can say what the change is";
  // These also decide what a failure means.
  const [other] = files.filter(one => isUnknown(one) || one.startsWith("scripts/") || PLAYWRIGHT.test(one));
  if (other) return `${other} changed, which can reach every test`;
  const parts = file.endsWith(".rs") ? new Set(modulesOf(root, join(root, file)).keys()) : partsOf(root, file);
  if (files.includes(file)) return "it is new or changed here";
  const near = files.find(one => parts.has(one) || file.startsWith("web/") && /^web\/(src|components)\/.*\.tsx?$/.test(one) && nameOf(one) === nameOf(file)
    // One that is gone is part of nothing any more, and one that is data stands in no import.
    || file.startsWith("journeys/") && one.startsWith("journeys/") && !(one.endsWith(".rs") && existsSync(join(root, one)))
    // All of them stand on its page.
    || file === "web/tests/browser/components.spec.ts" && /^web\/(src\/)?components\//.test(one)
    || file.startsWith("web/") && (TESTS.test(one) || /^web\/(src|public)\//.test(one) && !/\.tsx?$/.test(one)) && !(one.endsWith(".ts") && existsSync(join(root, one)))
    || file.startsWith("web/") && /^(artifact-types|kinds|crates\/host\/src\/panel)\//.test(one) // The page's mock reads them.
    || file.startsWith("web/tests/host/") && /^crates\/host\/(demo|examples)\//.test(one));
  return near && `${near} changed, which belongs to it`;
}

/**
 * Why a failure counts although all tries passed, or nothing. `known` has the tests that failed by chance before: `open`
 * with an issue each, and `seen` in this joint change. It is missing if nobody could read that.
 */
export function heldBy(failure, { isJoint, near, known }) {
  const key = keyOf(failure);
  if (!isJoint) return "no check passes with a test that failed";
  if (!MAY_BE_CHANCE.includes(failure.file)) return "it is a safety test";
  if (near(failure)) return near(failure);
  if (!known) return "nobody could read which tests have failed by chance before";
  const before = known.open.find(one => one.key === key);
  if (before) return `it failed by chance before, see #${before.number}`;
  if (known.seen.includes(key)) return "it failed by chance before, in this joint change";
}

/** Whether it failed more than once in one check, as on both screens. That is not once. */
const isTwice = (failures, one) => failures.filter(other => keyOf(other) === keyOf(one)).length > 1;
const isGood = ({ tries }) => tries !== undefined && tries.passed === tries.of && tries.of >= TRIES && !tries.isFileWrong;
/**
 * Says of each failure what it `is`: `real`, `untried`, `held`, which is red although all tries passed, or `chance`.
 * Only the last one is no failure. `earlier` has those from an earlier commit of the same joint change.
 */
export function judge(failures, earlier, hold) {
  for (const one of failures) {
    if (isGood(one)) one.why = hold(one) ?? (isTwice(failures, one) ? "it failed on more than one screen" : undefined);
    one.is = !isGood(one) ? one.tries ? "real" : "untried" : one.why ? "held" : "chance";
  }
  const byChance = [...failures, ...earlier].filter(one => ["held", "chance"].includes(one.is));
  if (byChance.length > MOST_BY_CHANCE) {
    for (const one of failures.filter(one => one.is === "chance")) Object.assign(one, { is: "held", why: `${byChance.length} tests failed by chance, so something bigger is wrong` });
  }
}

/** One that failed on two screens is one test. */
const count = (some, one) => {
  const { size } = new Set(some.map(each => each.file ? keyOf(each) : each));
  return `${size} ${one}${size === 1 ? "" : "s"}`;
};
/** Never only "passed", so that nobody takes one of them for the other. */
export const passedWith = (some) => `passed, with ${count(some, "test")} that failed once`;

const load = ({ then, again }) => `The load was ${then} when it failed and up to ${again} in the tries${again < then ? ", so they had it easier" : ""}.`;
const line = (one) => [
  `  ${keyOf(one)}${one.project ? ` (${one.project})` : ""}`,
  `    ${[one.tries && `Passed ${one.tries.passed} of ${one.tries.of}${one.tries.why ? `. ${one.tries.why}` : ""}.`, one.why && `It counts, because ${one.why}.`, one.tries && load(one.load)].filter(Boolean).join(" ")}`,
  `    ${one.first}`,
].join("\n");

/** The report on what failed, with what is real first. `unnamed` has the steps in which nothing can run again, each with the tests that failed there if it named them. */
export function verdict(failures, earlier, unnamed) {
  const [real, untried, held, chance] = ["real", "untried", "held", "chance"].map(is => failures.filter(one => one.is === is));
  const [alone, silent] = [unnamed.filter(one => one.tests.length > 0), unnamed.filter(one => one.tests.length === 0)], those = alone.flatMap(({ name, tests }) => tests.map(test => `${name} › ${test}`));
  const all = [...chance, ...earlier], red = [
    real.length > 0 && `${count(real, "test")} failed again, which is real`,
    those.length > 0 && `${those.length} test${those.length === 1 ? "" : "s"} failed where none can run again`,
    silent.length > 0 && `${count(silent.map(one => one.name), "step")} failed without the name of a test`,
    untried.length > 0 && `${count(untried, "test")} did not run again`,
    held.length > 0 && `${count(held, "test")} passed in all tries, and still counts`,
  ].filter(Boolean);
  if (red.length + all.length === 0) return undefined;
  const part = (title, some, how = line) => some.length > 0 ? [title, ...some.map(how)] : [];
  return [
    `The verdict: ${red.length > 0 ? `FAILED: ${red.join(". ")}` : passedWith(all)}`,
    ...part("Real, because it failed again:", real),
    ...part("Failed where no test can run again:", those, one => `  ${one}`),
    ...part("Failed without the name of a test, so nothing could run again:", silent, ({ name }) => `  ${name}`),
    ...part("Failed, and did not run again:", untried),
    ...part("Red, although all tries passed:", held),
    ...part("Failed once. Each gets an issue with merge.mjs chance:", chance),
    ...part("Failed once at an earlier commit of this joint change:", earlier),
  ].join("\n");
}
