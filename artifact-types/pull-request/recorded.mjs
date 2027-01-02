// The jobs GitHub reported when one run replaced another on the same commit.
import { readFileSync } from "node:fs";
import { countedOn, checksOf, apart, outcome } from "./checks.mjs";

// All ten commits have only completed jobs from GitHub Actions for pull_request. Each workflow name
// identifies exactly one workflow. Rebuild the repeated fields of the two lists from that one copy.
const commits = JSON.parse(readFileSync(new URL("./replaced.json", import.meta.url), "utf8"));

export function recorded(commit) {
  const { runs, statuses } = commits[commit];
  const nodes = runs.map(({ workflow, runNumber, conclusion, updatedAt }) => ({
    workflowRun: { runNumber, event: "pull_request", workflow: { name: workflow, databaseId: workflow } },
    conclusion, updatedAt,
  }));
  const jobs = runs.flatMap(({ jobs }, index) => jobs.map(([name, conclusion, startedAt]) => ({
    name, conclusion, startedAt, status: "COMPLETED", checkSuite: { workflowRun: nodes[index].workflowRun, app: { databaseId: 15368 } },
  })));
  const head = countedOn({ nodes, pageInfo: { hasNextPage: false } }, [...jobs, ...statuses]);
  const { checks } = checksOf(head.checks, [], []);
  return { checks: outcome(checks, head.whole), ...apart(checks, head.stopped, head.whole, head.running) };
}
