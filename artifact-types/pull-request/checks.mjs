// Which automatic checks count for a pull request, and what they come to.
import { send, textOf } from "./github.mjs";

const OUTCOMES = { SUCCESS: "passed", NEUTRAL: "skipped", SKIPPED: "skipped", PENDING: "running", EXPECTED: "running" };

/** Rules that want results of checks without saying here which ones. */
const UNNAMED = ["WORKFLOWS", "REQUIRED_WORKFLOW_STATUS_CHECKS", "CODE_SCANNING", "CODE_QUALITY", "CODE_COVERAGE", "SECRET_SCANNING", "LICENSE_COMPLIANCE_SCANNING", "UNKNOWN"];

/** The checks that have to pass, and from which app if a rule names one. `whole` only if there can be no other. */
export function requirementsOf(baseRef, hidden) {
  const { branchProtectionRule, refUpdateRule, rules } = baseRef ?? {};
  const older = branchProtectionRule?.requiredStatusChecks;
  // Who is no administrator gets only names from an older rule, and not whose checks they have to be.
  const names = refUpdateRule?.requiredStatusCheckContexts ?? [];
  const all = [
    ...(older ?? names.map((context) => ({ context }))).map(({ context, app }) => ({ name: context, app: app?.databaseId ?? null })),
    ...(rules?.nodes ?? []).flatMap(({ parameters }) => parameters?.requiredStatusChecks ?? []).map(({ context, integrationId }) => ({ name: context, app: integrationId ?? null })),
  ];
  return {
    required: [...new Map(all.map((one) => [JSON.stringify(one), one])).values()],
    whole: Boolean(rules) && !rules.pageInfo.hasNextPage && !rules.nodes.some(({ type }) => UNNAMED.includes(type))
      && Boolean(older || !names.length) && !(hidden.has("branchProtectionRule") && !refUpdateRule)
      && !["refUpdateRule", "rules", "requiredStatusChecks"].some((name) => hidden.has(name)),
  };
}

/** GitHub counts the jobs of a workflow only if one of these started it: https://docs.github.com/en/pull-requests/how-tos/merge-and-close-pull-requests/troubleshooting-required-status-checks */
const EVENTS = ["push", "pull_request", "pull_request_review", "pull_request_target", "deployment", "deployment_status"];

const run = (check) => check.checkSuite?.workflowRun;
const called = (check) => check.context ?? check.name;
const sameWorkflow = (one, other) => one.workflow.databaseId === other.workflow.databaseId;
const sameEvent = (one, other) => sameWorkflow(one, other) && one.event === other.event;
const runKey = (one) => JSON.stringify([one.workflow.databaseId, one.event, one.runNumber]);
// A run keeps its number on a retry. An attempt can finish after one that started later.
const later = (one, other) => (Date.parse(one.at) - Date.parse(other.at) || one.runNumber - other.runNumber) > 0;
const pending = (check) => check.status !== "COMPLETED";
const replied = (check) => !pending(check) && OUTCOMES[check.conclusion] !== "skipped";

/**
 * What counts on one commit, whose `suites` are unknown without a list. It is not `whole` if a run that counts shows no
 * check. `stopped` has the workflows of those that ended so, such as one that waits for somebody's yes.
 */
export function countedOn(suites, contexts) {
  const counted = (suites?.nodes ?? []).filter(({ workflowRun }) => EVENTS.includes(workflowRun?.event));
  const jobs = contexts.filter((check) => EVENTS.includes(run(check)?.event));
  const visible = Map.groupBy(jobs, (check) => runKey(run(check)));
  const runs = counted.map(({ workflowRun, updatedAt, conclusion }) => {
    const own = visible.get(runKey(workflowRun)) ?? [];
    const starts = own.map((job) => job.startedAt).filter(Boolean);
    return { ...workflowRun, at: starts.sort()[0] ?? updatedAt, conclusion, own };
  });
  const byRun = new Map(runs.map((one) => [runKey(one), one]));
  const newest = (one, all) => !all.some((other) => sameWorkflow(one, other) && later(other, byRun.get(runKey(one)) ?? one));
  const attempt = (check) => ({ ...run(check), at: check.startedAt ?? check.completedAt ?? byRun.get(runKey(run(check)))?.at });
  // GitHub can record the cancellation after it queues the replacement, before that run has any job.
  // Only a higher number of this workflow and event replaces the cancellation, even if its job names differ.
  const replaced = (one) => runs.some((other) => sameEvent(one, other) && other.runNumber > one.runNumber
    && (!other.conclusion || (other.conclusion === "SUCCESS" && other.own.some(replied))));
  const cancelled = new Set(runs.filter((one) => one.conclusion === "CANCELLED" && replaced(one)).map(runKey));
  const counting = runs.filter((one) => !cancelled.has(runKey(one)));
  const selected = new Map();
  const skipped = [];
  const key = (check) => JSON.stringify([run(check).workflow.databaseId, run(check).event, check.checkSuite.app?.databaseId, called(check)]);
  const remaining = jobs.filter((check) => check.conclusion !== "CANCELLED" || !replaced(run(check)));
  for (const same of Map.groupBy(remaining, key).values()) {
    const latest = same.filter((check) => !cancelled.has(runKey(run(check))) && newest(run(check), counting.filter(({ event }) => event === run(check).event)));
    const current = latest.some((check) => newest(run(check), counting));
    // A skipped job leaves the previous answer in place. A job still running can give another answer yet.
    const done = same.filter(replied);
    const last = done.map(attempt).reduce((last, one) => !last || later(one, last) ? one : last, null);
    const idle = !last && !same.some(pending);
    if (idle) skipped.push(...same.map(attempt));
    for (const check of same) {
      const running = pending(check);
      const answered = last && replied(check) && !later(last, attempt(check));
      const missing = !latest.length && check.conclusion === "SUCCESS";
      if (running || (answered && !missing) || (idle && (latest.length ? latest.includes(check) : check === same[0]))) selected.set(check, current);
    }
  }
  // A workflow can be queued or between jobs. A stopped one with no job needs an answer of its own event.
  const silent = counting.filter((one) => {
    if (!one.conclusion) return !one.own.some(pending);
    if (one.own.length || ["passed", "skipped"].includes(OUTCOMES[one.conclusion])) return false;
    if (one.conclusion === "CANCELLED") return true;
    // With no names on the stopped run, any job that only skipped could be the one that stopped.
    if (skipped.some((job) => sameEvent(job, one) && later(job, one))) return true;
    return !counting.some((other) => sameEvent(other, one) && later(other, one) && other.conclusion && other.own.some(replied));
  });
  return {
    checks: contexts.filter((check) => !run(check) || selected.has(check)).map((check) => ({ ...check, current: selected.get(check) ?? true })),
    running: silent.filter(({ conclusion }) => !conclusion).length,
    stopped: silent.filter(({ conclusion }) => conclusion).map((one) => one.workflow.name),
    whole: !silent.length && suites?.pageInfo.hasNextPage === false,
  };
}

export const ORDER = ["failed", "missing", "running", "skipped", "passed"];
const web = (link) => (/^https?:\/\//i.test(link ?? "") ? link : null);

/** Check runs and commit statuses of the newest commit and of GitHub's test merge, with required ones that are missing. */
export function checksOf(head, test, required) {
  const meets = (check, { name, app }) => check.current && called(check) === name && (app === null || check.checkSuite?.app?.databaseId === app);
  const all = [...head.map((check) => ({ ...check, on: "head" })), ...test.map((check) => ({ ...check, on: "test_merge" }))];
  const checks = all.map((check) => {
    const done = check.context ? check.state : check.status === "COMPLETED" ? check.conclusion : "PENDING";
    const wanted = required.filter(({ name }) => name === called(check));
    return {
      name: called(check),
      on: check.on,
      app: check.checkSuite?.app?.name ?? null,
      workflow: run(check)?.workflow.name ?? null,
      state: OUTCOMES[done] ?? "failed",
      ...(!OUTCOMES[done] && { ended: done.toLowerCase() }),
      // GitHub does not say if its own answer looks at the app.
      required: wanted.length && !check.context ? wanted.some((one) => meets(check, one)) : check.isRequired,
      says: check.description ?? done.toLowerCase(),
      link: web(check.context ? check.targetUrl : check.detailsUrl ?? check.url),
      started: check.startedAt ?? check.createdAt ?? null,
      finished: check.completedAt ?? null,
    };
  });
  // If the test merge has checks at all, GitHub wants the required ones there.
  const where = test.length ? "test_merge" : "head";
  const open = required.filter((one) => !all.some((check) => check.on === where && meets(check, one)));
  // GitHub does not say which app wrote a commit status, so one of this name may be the right one. The same goes for one that is only on the other commit.
  const unclear = open.filter((one) => all.some((check) => check.context === one.name || (check.on !== where && meets(check, one))));
  const missing = open.filter((one) => !unclear.includes(one)).map(({ name }) => ({
    name, on: where, app: null, workflow: null, state: "missing", required: true,
    says: checks.some((check) => check.name === name) ? "Only another app or an older run reported under this name." : "It did not report yet.",
    link: null, started: null, finished: null,
  }));
  return {
    checks: [...checks, ...missing].sort((one, other) => ORDER.indexOf(one.state) - ORDER.indexOf(other.state) || other.required - one.required),
    clear: !unclear.length,
  };
}

/** `known` is whether these are all that have to pass. */
export function outcome(checks, known) {
  if (checks.some(({ state }) => state === "failed")) return "failed";
  if (checks.some(({ state }) => state === "running" || state === "missing")) return "waiting";
  if (!known) return null;
  if (!checks.length) return "none";
  const required = checks.filter((check) => check.required);
  return (required.length ? required : checks).every(({ state }) => state === "passed") ? "passed" : "passed_some_skipped";
}

/** One name for a check wherever it is named, so that the same one can be found again. Nothing in it looks like the end of one. */
const named = ({ name, on }) => `${name.replace(/;/g, ",").replace(/[\s\p{C}]+/gu, " ").trim().slice(0, 80).trim() || "a check without a name"}${on === "test_merge" ? " (test merge)" : ""}`;

/** Orchard cuts a field at 500 characters. So only whole names are there, and how many more there are. */
function listed(names) {
  const text = (most) => [...names.slice(0, most), ...(names.length > most ? [`and ${names.length - most} more`] : [])].join("; ");
  let most = Math.min(names.length, 20);
  while (text(most).length > 500) most -= 1;
  return text(most);
}

/** The names of those that did not pass, for the question before a merge. */
export function notPassed(checks) {
  return listed(checks.filter(({ state }) => ["failed", "missing", "running"].includes(state)).map(named));
}

/** Only this says no to the work. After any other end somebody has to look, such as after a cancelled run or a service that broke. */
const SAYS_NO = "failure";

/**
 * What did not pass, by the reason. With `whole` false there can be more that nobody saw, so an empty list is unknown then.
 * `workflows` ended without any check, so there is no other name for what they would have checked.
 * One name can be there twice, such as after a second run for another event. The worst of them counts.
 */
export function apart(checks, workflows, whole, between = 0) {
  const left = { failed: [], stopped: [...new Set(workflows.map((name) => named({ name })))], not_run: [] };
  for (const check of checks) {
    const { state, ended } = check;
    const where = state === "failed" ? (ended === SAYS_NO ? "failed" : "stopped") : ["missing", "skipped"].includes(state) ? "not_run" : null;
    if (where && !left[where].includes(named(check))) left[where].push(named(check));
  }
  const running = between + checks.filter(({ state }) => state === "running").length;
  return {
    checks_running: whole || running ? running : null,
    checks_failed: whole || left.failed.length ? listed(left.failed) : null,
    checks_stopped: whole || left.stopped.length ? listed(left.stopped) : null,
    checks_not_run: whole ? listed(left.not_run) : null,
  };
}

/** How many failed checks it tells about, and how much of a log it reads and says. */
const MOST_FAILED = 3;
const LONGEST_SAID = 4_000;

/**
 * The end of the log of each job that failed. Only a job of GitHub Actions has one that GitHub gives out. The words
 * are those of whatever ran there, so they are nothing but text. That it failed is no word about why.
 */
export async function whyFailed(host, repository, checks) {
  const job = new RegExp(`^https://[^/]+/${repository.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}/actions/runs/\\d+/job/(\\d+)$`, "i");
  const failed = checks.filter(({ ended }) => ended === SAYS_NO);
  const first = failed.filter((check, at) => failed.findIndex((one) => named(one) === named(check)) === at);
  const all = [];
  for (const check of first.slice(0, MOST_FAILED)) {
    const { says, link, ended } = check;
    const [, id] = link?.match(job) ?? [];
    const log = id && await textOf(host, `/repos/${repository}/actions/jobs/${id}/logs`).catch((error) => {
      if (error.invalidSignIn) throw error;
      return null;
    });
    const end = log ? endOf(log) : says !== ended && says;
    if (end) all.push({ name: named(check), says: end });
  }
  return all;
}

/** What a job printed until its last error. Behind that GitHub only cleans up. */
function endOf(log) {
  const lines = log.split(/\r?\n/).map((line) => line.replace(/^\uFEFF?\d{4}-\d\d-\d\dT[\d:.]+Z /, "").replace(/\x1b\[[\d;]*[A-Za-z]/g, ""));
  const last = lines.findLastIndex((line) => line.startsWith("##[error]"));
  const text = lines.slice(0, last < 0 ? lines.length : last + 1).join("\n").trim();
  return text.length > LONGEST_SAID ? `…${text.slice(1 - LONGEST_SAID)}` : text;
}

/** One that did not begin is newer than any time, and what GitHub lists first is the newer one of the same second. */
const QUEUED = "~";

/** Every run of the checks with one of these names on one commit, the newest first and 20 of each at most. None is left out, also if GitHub does not count it. */
export async function partsOf(host, repository, version, names) {
  const commit = `/repos/${repository}/commits/${version}`;
  const list = async (path, of = (page) => page) => {
    const all = [];
    for (let page = 1; page <= 10; page += 1) {
      const some = of(await send(host, "GET", `${commit}/${path}per_page=100&page=${page}`));
      all.push(...some);
      if (some.length < 100) return all;
    }
    throw new Error("This commit has too many checks to be sure about one.");
  };
  const statuses = await list("statuses?");
  const parts = [];
  for (const name of names) {
    const runs = (await list(`check-runs?check_name=${encodeURIComponent(name)}&filter=all&`, (page) => page.check_runs)).filter((one) => one.name === name);
    const messages = statuses.filter(({ context }) => context === name);
    parts.push(...[
      ...runs.map((one) => ({ run: `check-${one.id}`, at: one.started_at ?? QUEUED, said: one.status === "completed" ? one.conclusion : "pending", link: one.details_url ?? one.html_url })),
      // Each message about a commit has its own number, so a "pending" is over once another one follows.
      ...messages.filter(({ state }, at) => state !== "pending" || at === 0).map((one) => ({ run: `status-${one.id}`, at: one.created_at, said: one.state, link: one.target_url })),
    ].sort((one, other) => (one.at === other.at ? 0 : one.at < other.at ? 1 : -1)).slice(0, 20).map(({ run: id, said, link }) => {
      const state = OUTCOMES[said.toUpperCase()] ?? "failed";
      return { name, version, run: id, state, ...(["failed", "skipped"].includes(state) && { outcome: said }), ...(web(link) && { link }) };
    }));
  }
  return parts;
}
