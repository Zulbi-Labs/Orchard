// A comparison after the decision. Nothing here writes a status or chooses the live matrix.
import { execFileSync } from "node:child_process";
import { appendFileSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { SHARES } from "./mac.mjs";
import { linux, selection } from "./affected.mjs";
const minutes = ms => Math.round(ms / 600) / 100;
const rollback = "Set ORCHARD_FULL=yes to run all jobs and repeats. Every main push keeps its own full run.";
const invalid = reason => ({ mode: "shadow", rollback, reason, missed: null, comparable: false });
export function compare(plan, { jobs, run, commit, needs, decision }) {
  const gaps = [], misses = new Set(), failures = new Set(), played = [];
  let retries = 0;
  for (const [platform, first, retry, names] of [["Linux", "linux", "retry", linux], ["Mac", "mac", "second", plan.mac ? SHARES : []]]) {
    if (!names.length) continue;
    const again = needs[retry].result !== "skipped";
    for (const key of again ? [first, retry] : [first]) {
      const prefix = "Group on " + platform + (key === retry ? " again" : "") + " / ";
      const { outputs, result } = needs[key];
      if (key === retry) retries++;
      if (outputs.commit !== commit || outputs.state !== "success" || result !== "success"
        || platform === "Linux" && !/^[1-9]\d*$/.test(outputs.passed)) gaps.push(key);
      const red = platform === "Linux" && outputs.red ? JSON.parse(Buffer.from(outputs.red, "base64")) : [];
      if (platform === "Linux" && (!outputs.red || red.some(name => !linux.includes(name === "build" ? "Build" : name)))) gaps.push(key + " reports");
      for (const name of names) {
        const label = prefix + name, rows = jobs.filter(job => job.name === label);
        const job = rows[0], start = Date.parse(job?.started_at), end = Date.parse(job?.completed_at);
        if (rows.length !== 1 || job.run_id !== run || job.head_sha !== commit || job.status !== "completed" || !Number.isFinite(start) || !(end >= start)) {
          gaps.push(label);
          continue;
        }
        const skip = platform === "Linux" && plan.skip.includes(name);
        if (job.conclusion === "failure" || red.includes(name === "Build" ? "build" : name)) {
          failures.add(label);
          if (skip) misses.add(label);
        }
        if (job.conclusion !== "success") gaps.push(label);
        played.push({ start, end, skip });
      }
    }
  }
  const comparable = decision === "success" && !gaps.length;
  const time = some => some.reduce((sum, job) => sum + job.end - job.start, 0);
  const end = some => Math.max(...some.map(job => job.end));
  const kept = played.filter(job => !job.skip);
  return { mode: "shadow", rollback, ...plan, retries, comparable, gaps, failures: [...failures],
    missed: misses.size || comparable ? [...misses] : null,
    ...(comparable && { runnerMinutes: minutes(time(played)), estimatedRunnerMinutesSaved: minutes(time(played) - time(kept)),
      estimatedMinutesSaved: minutes(end(played) - end(kept)) }) };
}

export function summarize(reports) {
  const samples = reports.filter(one => one.comparable), merged = samples.filter(one => Number.isFinite(one.mergeMinutes));
  const median = value => {
    const sorted = merged.map(value).sort((a, b) => a - b);
    return sorted.length ? (sorted[Math.floor(sorted.length / 2)] + sorted[Math.floor((sorted.length - 1) / 2)]) / 2 : null;
  };
  const total = field => samples.reduce((sum, one) => sum + one[field], 0);
  const runnerMinutes = total("runnerMinutes"), saved = total("estimatedRunnerMinutesSaved");
  return { groups: reports.length, comparable: samples.length, merged: merged.length, unknown: reports.filter(one => one.missed === null).length,
    misses: reports.filter(one => one.missed?.length).map(one => one.commit), retries: reports.reduce((sum, one) => sum + (one.retries ?? 0), 0),
    runnerMinutes, estimatedRunnerMinutes: runnerMinutes - saved, estimatedRunnerMinutesSaved: saved,
    medianMergeMinutes: median(one => one.mergeMinutes), estimatedMedianMergeMinutes: median(one => one.mergeMinutes - one.estimatedMinutesSaved) };
}

const get = path => JSON.parse(execFileSync("gh", ["api", "repos/{owner}/{repo}/" + path], { encoding: "utf8", timeout: 15000, maxBuffer: 1 << 24 }));
function observe({ JOBS, SCOPE, DECISION, GITHUB_RUN_ATTEMPT, GITHUB_RUN_ID, GITHUB_SHA: commit }) {
  const needs = JSON.parse(JOBS), review = needs.review.outputs;
  if (needs.review.result !== "success" || !SCOPE || !review.scope) return invalid("queue changed or review incomplete");
  const chain = JSON.parse(review.chain), last = chain.links.at(-1);
  if (last.commit !== commit || review.division !== "group" || review.judge !== chain.judge
    || review.parent !== (chain.links.at(-2)?.commit ?? chain.judge)) return invalid("stale group");
  if (!["yes", "no"].includes(review.mac)) return invalid("missing platform decision");
  const scope = [...JSON.parse(review.scope), ...JSON.parse(SCOPE)];
  if (review.mac === "yes") scope.push("mac");
  const plan = selection(chain, scope);
  const run = Number(GITHUB_RUN_ID), attempt = Number(GITHUB_RUN_ATTEMPT);
  const { jobs, total_count } = get(`actions/runs/${run}/attempts/${attempt}/jobs?per_page=100`);
  if (jobs.length !== total_count) return invalid("incomplete list of jobs");
  return { runId: run, attempt, commit, chain, scope: [...new Set(scope)], ...compare(plan, { jobs, run, commit, needs, decision: DECISION }) };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  if (process.argv.length > 2) {
    const reports = process.argv.slice(2).map(file => JSON.parse(readFileSync(file, "utf8")));
    for (const report of reports.filter(one => one.comparable)) {
      // Count setup and decision jobs too, which are still running when the comparison is written.
      const { jobs, total_count } = get(`actions/runs/${report.runId}/attempts/${report.attempt}/jobs?per_page=100`);
      if (jobs.length !== total_count || jobs.some(job => job.head_sha !== report.commit || job.status !== "completed"))
        throw new Error("Incomplete job history for run " + report.runId);
      report.runnerMinutes = minutes(jobs.filter(job => job.conclusion !== "skipped")
        .reduce((sum, job) => sum + Date.parse(job.completed_at) - Date.parse(job.started_at), 0));
      const pull = get("pulls/" + report.chain.links.at(-1).number);
      if (pull.merged_at && pull.merge_commit_sha === report.commit)
        report.mergeMinutes = minutes(Date.parse(pull.merged_at) - Date.parse(get("actions/runs/" + report.runId).created_at));
    }
    console.log(JSON.stringify(summarize(reports), null, 2));
  } else {
    let report;
    try { report = observe(process.env); } catch { report = invalid("missing evidence"); }
    const line = JSON.stringify(report);
    console.log("SHADOW " + line);
    appendFileSync(process.env.GITHUB_STEP_SUMMARY, "### Affected jobs (shadow only)\n\n    " + line + "\n");
  }
}
