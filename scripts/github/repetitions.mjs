// Only the review job, on the trusted base, may supply credits. The result job checks them against the
// ordinary run. A green dispatch alone says nothing about its tests.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { appendFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { keyOfPage, testsInReport } from "../budget.mjs";
import { ORIGINS, TRUNK } from "../trunk.mjs";
import { logOf } from "./logs.mjs";

export const digest = key => createHash("sha256").update(key).digest("hex");
// A serial group has to stay together even when a try covered just one member.
export function remainingPages(all, verified, keyOf, groupOf) {
  const needed = new Set(all.filter(item => !verified.has(digest(keyOf(item)))).map(groupOf));
  return all.filter(item => needed.has(groupOf(item)));
}

const clean = end => end.is === "tried" && end.code === 0 && end.failed === 0 && end.skipped === 0 && end.isNothing === false
  && end.notTriedCount === 0 && end.more === 0 && [end.unmet, end.notTried, end.tests].every(one => Array.isArray(one) && !one.length);

// Only the join can confirm a screen-specific skip against the ordinary run and the other screen.
// A standalone try has no such evidence.
export function cleanPages(report, allowScreenSkip = false) {
  const cleanTest = ({ status, expectedStatus, results, annotations }) => {
    if (results.length !== 1 || results[0].retry !== 0 || results[0].status !== expectedStatus) return false;
    return status === "expected" && expectedStatus === "passed"
      || allowScreenSkip && status === "skipped" && expectedStatus === "skipped" && annotations?.some(one => one.type === "skip");
  };
  const bad = suite => suite.specs?.some(spec => !spec.tests.every(cleanTest)) || suite.suites?.some(bad);
  return !report.suites.some(bad);
}

// try-panel.ts probes WebKit before each run. A shorter report alone never changes the list.
const unavailable = said => /(?:^|\n)Not tried: Safari's engine, because WebKit does not start on this computer: .+ To get what it needs, with the rights of root: mise exec -- pnpm --dir web exec playwright install-deps webkit\s*$/.test(said)
  && said.match(/Not tried: /gi).length === 1;
export function chromeOnly(first, again) {
  return first?.is === "pass" && first.share?.projects?.length === 1 && first.share.projects[0] === "chrome"
    && unavailable(first.said) && unavailable(again.said);
}

export function evidence(commit, { times, kind }, end, report) {
  if (times !== 20 || !clean(end)) return;
  let ran;
  if (kind === "rust") {
    const { share } = report;
    if (report.isWhole !== true || share.late.length || share.untried.length || new Set(share.all).size !== share.all.length
      || share.all.some(key => !share.ran.includes(key)) || share.ran.some(key => !share.all.includes(key))) return;
    ran = share.ran;
  } else if (kind === "page" || kind === "host") {
    if (!cleanPages(report)) return;
    ran = testsInReport(process.cwd(), report).map(keyOfPage);
  } else return;
  const counts = Map.groupBy(ran, key => key);
  if (!ran.length || end.passed !== ran.length || [...counts.values()].some(group => group.length !== times)) return;
  return { commit, times, keys: [...counts.keys()].map(digest) };
}

const validKey = key => typeof key === "string" && /^[a-f0-9]{64}$/.test(key);
const successful = one => one.status === "completed" && one.conclusion === "success";
export const missingSkips = ({ name, share }) => name.startsWith("Browser: ") && share?.ran?.length > 0 && !Array.isArray(share.skipped);
// Only the result job of a check may report repetitions. Its input already passed the normal join.
export function repeated(told, commit, tree) {
  const steps = told.flatMap(one => one.steps).filter(step => step.name.endsWith(", 20 times") && step.share);
  if (steps.some(missingSkips) || steps.some(({ is, share, said }) => !["pass", "none"].includes(is) || share.skipped?.length || share.untried?.length || /Not tried: /i.test(said))) return;
  const ran = Map.groupBy(steps.flatMap(step => step.share.ran), key => key);
  if (!ran.size || [...ran.values()].some(group => group.length !== 20)) return;
  return { commit, tree, times: 20, keys: [...ran.keys()].map(digest) };
}

export function verified({ judge, head, commit, repository, git, runs, jobs, log, pulls = [] }) {
  const tree = git("rev-parse", commit + "^{tree}");
  if (!/^[a-f0-9]{40}$/.test(tree) || git("rev-parse", head + "^{tree}") !== tree) return;
  const found = [];
  for (const run of runs.filter(one => one.display_title?.startsWith("Try " + head + " in place ")).slice(0, 6)) {
    if (!successful(run) || run.repository?.full_name !== repository || run.event !== "workflow_dispatch" || run.head_branch !== TRUNK
      || run.head_sha !== judge || run.path !== ".github/workflows/try.yml" || run.run_attempt !== 1 || !Number.isSafeInteger(run.id)) continue;
    const [job, other] = jobs(run.id);
    if (!job || other || job.run_id !== run.id || !Number.isSafeInteger(job.id) || job.head_sha !== judge || job.name !== "Try, which is no check"
      || !successful(job) || !["Fetch", "Tools", "Try"].every(name => job.steps.some(step => step.name === name && step.conclusion === "success"))) continue;
    // Refuse ambiguity even if a test printed a convincing result before the wrapper finished.
    const lines = log(job.id).split("\n").map(line => line.replace(/^\S+Z /, "")).filter(line => line.startsWith("TRIED "));
    if (lines.length !== 1) continue;
    let end;
    try { end = JSON.parse(lines[0].slice(6)); } catch { continue; }
    const proof = end?.proof;
    if (proof?.commit !== head || proof.times !== 20 || !clean(end) || !Array.isArray(proof.keys) || !proof.keys.length
      || end.passed !== 20 * proof.keys.length || new Set(proof.keys).size !== proof.keys.length || !proof.keys.every(validKey)) continue;
    found.push({ id: run.id, keys: proof.keys });
  }
  for (const run of pulls.slice(0, 3)) {
    if (!successful(run) || run.repository?.full_name !== repository || run.head_repository?.full_name !== repository
      || run.event !== "pull_request" || run.head_sha !== head || run.path !== ".github/workflows/github.yml"
      || run.run_attempt !== 1 || !Number.isSafeInteger(run.id) || !run.pull_requests?.some(pull => pull.head.sha === head && pull.base.sha === judge)) continue;
    const [job, other] = jobs(run.id).filter(job => job.name === "Result");
    if (!job || other || job.run_id !== run.id || !Number.isSafeInteger(job.id) || job.head_sha !== head || !successful(job)
      || !job.steps.some(step => step.name === "Join" && step.conclusion === "success")) continue;
    const lines = log(job.id).split("\n").map(line => line.replace(/^\S+Z /, "")).filter(line => line.startsWith("REPEATED "));
    if (lines.length !== 1) continue;
    let proof;
    try { proof = JSON.parse(lines[0].slice(9)); } catch { continue; }
    if (proof?.commit !== head || proof.tree !== tree || proof.times !== 20 || !Array.isArray(proof.keys) || !proof.keys.length
      || !proof.keys.every(validKey) || new Set(proof.keys).size !== proof.keys.length) continue;
    found.push({ id: run.id, keys: proof.keys });
  }
  if (found.length) return { commit, tree, runs: found };
}

export function credits(proof, commit, tree) {
  if (!proof || proof.commit !== commit || proof.tree !== tree || !Array.isArray(proof.runs)
    || !proof.runs.every(run => Number.isSafeInteger(run?.id) && Array.isArray(run.keys) && run.keys.every(validKey))) return [];
  return proof.runs.flatMap(run => run.keys);
}
const git = (...args) => execFileSync("git", args, { encoding: "utf8" }).trim();
export function forGroup(env) {
  if (!(env.GITHUB_EVENT_NAME === "merge_group" || env.GITHUB_EVENT_NAME === "pull_request" && env.QUEUED === "true") || !env.REPETITIONS) return [];
  try { return credits(JSON.parse(env.REPETITIONS), env.SHA, git("rev-parse", env.SHA + "^{tree}")); }
  catch { return []; }
}

function review({ judge, links }, pull) {
  const { head, commit } = links.at(-1), repository = process.env.GITHUB_REPOSITORY;
  // A change of the tools, workflow or build settings needs its own repeats.
  if (git("rev-parse", "HEAD") !== (pull ? head : judge) || git("diff", "--name-only", judge, commit, "--", "scripts", ".github", ".config", ".cargo",
    ".mise*", "mise*", ".tool-versions", ".npmrc", "web/scripts", "web/package.json", "web/*config*", "*Cargo.toml", "*build.rs")) return;
  const until = Date.now() + 25_000;
  const ask = args => {
    const timeout = until - Date.now();
    if (timeout <= 0) throw new Error("Time is up.");
    return execFileSync("gh", args, { timeout, encoding: "utf8", maxBuffer: 1 << 24, stdio: ["ignore", "pipe", "pipe"] });
  };
  const get = path => JSON.parse(ask(["api", "repos/" + repository + "/actions/" + path]));
  const runs = get("workflows/try.yml/runs?event=workflow_dispatch&per_page=100").workflow_runs;
  let pulls = [];
  if (!pull) {
    try { pulls = get("workflows/github.yml/runs?event=pull_request&head_sha=" + head).workflow_runs; }
    catch { console.log("No pull request evidence."); }
  }
  const proof = verified({ judge, commit, head, git, repository, runs, pulls, jobs: id => get("runs/" + id + "/attempts/1/jobs").jobs, log: id => logOf(ask, id) });
  if (!proof || JSON.stringify(proof).length > 48000) return;
  console.log("Twenty passes on this tree in runs " + proof.runs.map(one => one.id).join(", "));
  appendFileSync(process.env.GITHUB_OUTPUT, "proof=" + JSON.stringify(proof) + "\n");
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  try {
    const pull = process.env.GITHUB_EVENT_NAME === "pull_request", head = process.env.SHA;
    review(pull ? { judge: git("rev-parse", ORIGINS), links: [{ head, commit: head }] } : JSON.parse(process.env.CHAIN), pull);
  }
  catch { console.log("Could not verify earlier repeats. Repeat here."); }
}
