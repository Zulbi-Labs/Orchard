// Says which checks a list of changed files needs. Whatever it does not know needs all of them.
// The rows are tried in order, and the first that fits a file counts.

import { execFileSync } from "node:child_process";
import { existsSync, readdirSync } from "node:fs";

/** Each file with browser tests, by its name, the tests against a real Host, and those of a panel's closed frame. */
export const EVERY_SPEC = [
  ...readdirSync(new URL("../web/tests/browser", import.meta.url))
    .filter(name => name.endsWith(".spec.ts")).map(name => name.slice(0, -".spec.ts".length)),
  "host",
  "panel",
];

/** The artifact types that have tests of their own, in `check.mjs` of their folder. */
export const EVERY_KIND = readdirSync(new URL("../artifact-types", import.meta.url))
  .filter(name => existsSync(new URL(`../artifact-types/${name}/check.mjs`, import.meta.url)));

/** The Rust tests that read files of the page. Nothing else in Rust can break when only those change. */
export const READS_THE_PAGE = ["-p", "orchard-host", "-p", "orchard-packs", "--lib", "--test", "contract", "--test", "sign-in"];

export const hostSource = file => /^crates\/host\/src\/.*\.(rs|sql)$/.test(file);
export const pageSource = file => /^crates\/(host\/src\/types(\.rs$|\/)|store\/src\/threads\/limit\.rs$|page\/)/.test(file);

/**
 * `rust` names crates. Those that depend on them are added. `browser` names files of web/tests.
 * `kinds` names those whose own tests run.
 * `page` is for `READS_THE_PAGE`, unless `rust` has all of it.
 * `killed` is for `killed-host`, which takes the longest by far. So it only runs for what a Host
 * needs that comes back after its death.
 */
const TABLE = [
  // Rust tests read these pages.
  [/^docs\/(decisions\/005-join\.md|orchard\.service)$/, { rust: ["orchard-host"] }],
  // A unit test of the page compares its commands with this one.
  [/^docs\/first-tasks\/README\.md$/, { web: true }],
  [/^contracts\//, { contracts: true, web: true, rust: ["orchard-core", "orchard-runner", "orchard-page"] }],
  [/^packs\//, { contracts: true, pack: true, rust: ["orchard-packs"] }],
  [/^extensions\/.*\//, { contracts: true, killed: true, rust: ["orchard-packs", "orchard-runner"] }],
  // `check-repo.mjs` looks at every page, and it always runs.
  [/^docs\/|^([^/]+\/)?[^/]+\.md$|^crates\/[^/]+\/[^/]+\.md$/, {}],

  // The page's mock reads the artifact types as they are, in every test.
  [/^(?:artifact-types|kinds)\/([^/]+)/, ([, name]) => ({ contracts: true, web: true, kinds: [name], rust: ["orchard-packs"], browser: EVERY_SPEC })],

  // The policy of the frame and Orchard's own lines in it, which the mock sends too.
  [/^crates\/host\/src\/panel/, { killed: true, web: true, rust: ["orchard-host"], browser: EVERY_SPEC }],
  [/^crates\/host\/demo\//, { killed: true, contracts: true, rust: ["orchard-host"], browser: ["host"] }],
  [/^crates\/host\//, { killed: true, rust: ["orchard-host"], browser: ["host"] }],
  [/^crates\/runner\//, { killed: true, rust: ["orchard-runner"] }],
  [/^crates\/store\/src\/((schema|host)\.sql|(read|runs|workers)\.rs)$/, { killed: true, rust: ["orchard-store"] }],
  [/^crates\/(core|packs|store)\//, ([, name]) => ({ rust: ["orchard-" + name] })],
  // The other crates have their own journeys, and the Host has the rest.
  [/^journeys\//, { killed: true, contracts: true, rust: ["orchard-store", "orchard-host"] }],

  [/^scripts\/(check-contracts\.py(\.lock)?|bundle_rules\.py)$/, { contracts: true }],
  [/^scripts\/(try|wait)(\.test)?\.mjs$/, { join: true }],
  [/^scripts\/tidy(\.test)?\.mjs$/, { tidy: true }],
  [/^scripts\/((merge|lane|failed-pages)(\.test)?\.mjs|(strict|guards|quick|chance|first-wrong|chance-issues|macs-part|what-ran|rust-files)\.mjs|divide\.mjs|weights\.json|light|github\/.+)$|^\.github\//, { join: true }],
  [/^scripts\/pack-engineering\.py$/, { pack: true }],
  [/^scripts\/callers(\.test)?\.mjs$/, { callers: true }],
  [/^scripts\/trunk\.mjs$/, { join: true, tidy: true }],
  [/^scripts\/programs\.mjs$/, { join: true }],
  // Its tests always run.
  [/^scripts\/((check-repo|worker-tests)\.mjs|(budget|nearest)(\.test)?\.mjs|(first-wrong|chance|quick|strict|guards)\.test\.mjs|near\.mjs|measure\.py)$/, {}],

  [/^web\/tests\/browser\/([\w-]+)\.spec\.ts$/, ([, name]) => ({ web: true, browser: [name] })],
  [/^web\/tests\/merge-cases\.json$/, { web: true, rust: ["orchard-host"], browser: EVERY_SPEC }],
  [/^web\/tests\/host\//, { web: true, browser: ["host"] }],
  [/^web\/playwright\.panel\.config\.ts$/, { join: true, web: true, browser: ["panel", "artifacts"] }],
  [/^web\/(tests\/panel\/|scripts\/try-panel\.ts$)/, { web: true, browser: ["panel", "artifacts"] }],
  [/^web\/tests\/unit\//, { web: true }],
  // Nothing in Rust reads how Playwright runs. The Host's settings are made of the others. `join` has the test of what these record.
  [/^web\/playwright\.config\.ts$/, { join: true, web: true, browser: EVERY_SPEC }],
  [/^web\/playwright\.host\.config\.ts$/, { join: true, web: true, browser: ["host"] }],
  // The Host's types and answers, and the packs' list of hidden characters.
  [/^web\/src\/(api|text)\//, { web: true, page: true, browser: EVERY_SPEC }],
  [/^web\/(components|mock|public|src|tests)\//, { web: true, browser: EVERY_SPEC }],
];

/** What differs in `folder` from the commit `since`, also what nobody committed yet. A file that moved counts at both
 * places, because what its old one needed can be broken too. */
export const changedFiles = (folder, since) => [
  ["diff", "--name-only", "--no-renames", "-z", since],
  ["ls-files", "--others", "--exclude-standard", "-z"],
].flatMap(args => execFileSync("git", args, { cwd: folder, encoding: "utf8", maxBuffer: 1 << 28 }).split("\0").filter(Boolean));

/** What a Mac runs beside the tests with a mark: programs that ask for the system. */
export const MACS_PART = { join: true, tidy: true };

/** Whether a program of tests runs whole for what changed, so that the Mac's part need not repeat it. */
export const runsAnyway = (need, { crate, target }) =>
  need.rust.includes(crate) && (target !== "killed-host" || need.killed) || need.tests.some(one => one.target === target);

/**
 * `uses` maps each crate to the crates of the workspace that it depends on. `testsWith` says which
 * programs of tests a file of a journey is part of, see `rust-files.mjs`. `needsAMac` says whether a
 * file has to be tried on a Mac, see `on-a-mac.mjs`. `mac` has those files, because only a Mac can do it.
 */
export function whatToCheck(files, uses, testsWith = () => [], needsAMac = () => false) {
  const need = { mac: files.filter(file => needsAMac(file)), unknown: [], tests: [], contracts: false, pack: false, callers: false, join: false, tidy: false, web: false, page: false, killed: false, kinds: new Set(), rust: new Set(), browser: new Set() };
  for (const file of files) {
    // The store's repair test scans both source trees, including files outside Rust's module graph.
    if (hostSource(file)) need.rust.add("orchard-store");
    if (pageSource(file)) {
      need.killed = need.web = need.page = true;
      for (const name of ["orchard-host", "orchard-page", "orchard-store"]) need.rust.add(name);
      for (const spec of EVERY_SPEC) need.browser.add(spec);
      continue;
    }
    // Only the programs that it is part of can break.
    const tests = file.startsWith("journeys/") && file.endsWith(".rs") ? testsWith(file) : [];
    if (tests.length > 0) {
      need.tests.push(...tests);
      continue;
    }
    const [pattern, says] = TABLE.find(([pattern]) => pattern.test(file)) ?? [];
    if (!pattern) {
      need.unknown.push(file);
      continue;
    }
    const { kinds = [], rust = [], browser = [], ...others } = typeof says === "function" ? says(file.match(pattern)) : says;
    Object.assign(need, others);
    // One that is gone, or has no tests of its own, needs only the others.
    kinds.filter(name => EVERY_KIND.includes(name)).forEach(name => need.kinds.add(name));
    rust.forEach(name => need.rust.add(name));
    browser.forEach(name => need.browser.add(name));
  }
  if (need.unknown.length > 0) {
    need.mac = [...new Set([...need.mac, ...need.unknown])];
    need.contracts = need.pack = need.callers = need.join = need.tidy = need.web = need.page = need.killed = true;
    need.kinds = new Set(EVERY_KIND);
    need.rust = new Set(Object.keys(uses));
    need.browser = new Set(EVERY_SPEC);
  }
  if (need.tests.some(one => one.target === "killed-host")) need.killed = true;
  // `test:panel` runs these too, in Safari's engine.
  if (need.browser.has("artifacts")) need.browser.add("panel");
  // Together with others there is one list of crates, so all their tests run.
  if (need.rust.size > 0) for (const { crate } of need.tests.splice(0)) need.rust.add(crate);
  // A set also visits what is added on the way.
  for (const name of need.rust) {
    for (const other in uses) if (uses[other].includes(name)) need.rust.add(other);
  }
  return { ...need, kinds: [...need.kinds].sort(), rust: [...need.rust].sort(), browser: [...need.browser].sort() };
}

/** Whether nothing that has tests reads what changed. */
export const needsNoTest = need => Object.values(need).every(one => Array.isArray(one) ? one.length === 0 : !one);

/**
 * What a check after a repair goes by, see `check.mjs --after`. `--changed` may leave out what a change seldom breaks,
 * and this may not: it has all that a change can break. A step that stands in no row always runs.
 */
const REACHED = [
  [/^Rust: in the documentation$/, need => need.rust.length > 0],
  [/^Rust: lint$/, need => need.rust.length + need.tests.length > 0],
  [/^Contracts$/, need => need.contracts],
  [/^Kind: (.+)$/, (need, name) => need.kinds.includes(name)],
  [/^Skill pack$/, need => need.pack],
  [/^Script: (callers|tidy)$/, (need, name) => need[name]],
  [/^Script: (merge|try)$/, need => need.join],
  [/^Web$/, need => need.web],
  // These start the real Host.
  [/^Browser: test:host/, need => need.browser.includes("host") || need.rust.includes("orchard-host")],
  [/^Browser: test:panel/, need => need.browser.includes("panel")],
  [/^web\/tests\/browser\/([\w-]+)\.spec\.ts$/, (need, name) => need.browser.includes(name)],
];
/** Files that decide what runs and how. After a change of one, nothing from before counts. */
const TOOLS = /^scripts\/|(^|\/)(Cargo\.toml|build\.rs)$/;

export const reachesAll = (need, files) => need.unknown.length > 0 || files.some(file => TOOLS.test(file));

export function reaches(need, step) {
  const [pattern, says] = REACHED.find(([pattern]) => pattern.test(step)) ?? [];
  return !pattern || Boolean(says(need, step.match(pattern)[1]));
}

/** The same for a program of Rust tests. */
export const reachesProgram = (need, { crate, target, kind }) => need.rust.includes(crate)
  || need.tests.some(one => one.crate === crate && one.target === target)
  || need.page && READS_THE_PAGE.includes(crate) && READS_THE_PAGE.includes(kind === "lib" ? "--lib" : target);
