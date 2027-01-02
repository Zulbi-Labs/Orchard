import type * as T from "../src/api/types.ts";
import type { Mock } from "./server.ts";
import { isFinished } from "../src/ui/words.ts";

// A task with several changes. The tasks of the story have one each, so a test or a picture asks for it.

/** Where a change stands and what it waits for, as `how_it_stands` in the Host's `show.rs`. */
export function changeNow(task: T.Task, change: T.TaskChange, merged: string[]): T.TaskChange {
  if (change.out) return change;
  const steps = task.phaseDetails.filter(({ id }) => change.phaseIds.includes(id));
  const result = steps.findLast(({ status }) => status === "done")?.result?.id;
  const sent = change.pullRequest;
  const below = task.changes!.find(({ id }) => id === change.standsOn);
  const is = (state: T.ChangeState, says: string): T.TaskChange => ({ ...change, state, says, stage: state === "merged" ? "done" : state === "accepted" ? "on_its_way" : "open" });
  if (steps.every(isFinished)) {
    if (result !== undefined && merged.includes(result)) return is("merged", "Merged.");
    let first = "";
    if (below && below.state !== "merged") {
      first = below.pullRequest?.stands === "merged" ? ` Work on “${below.title}” is open again.` : ` “${below.title}” has to be merged before it.`;
    }
    return is("accepted", (sent?.stands === "open" ? `Accepted. Pull request #${sent.number} is open.` : "Accepted, and not merged.") + first);
  }
  const next = steps.find((step) => !isFinished(step))!;
  const word = { working: "is being worked on", waits: "is being worked on", result: "has a result", asks: "has a question", ready: "can start" }[next.status as string];
  if (next.status === "blocked") {
    const waitsForWork = (lower?: T.TaskChange) => lower && lower.state !== "accepted" && lower.state !== "merged";
    if (below && waitsForWork(below)) return is("waits", `Waits until “${below.title}” is accepted.`);
    const first = task.changes!.find((one) => !one.out && !waitsForWork(task.changes!.find(({ id }) => id === one.standsOn)) &&
      task.phaseDetails.find((step) => one.phaseIds.includes(step.id) && !isFinished(step))?.status === "blocked");
    return is("waits", first?.id === change.id ? "Next, once the agent is free." : "Waits for the agent.");
  }
  return is(next.status === "working" || next.status === "waits" ? "working" : "yours", `${next.name} ${word ?? "is not finished"}.`);
}

/** `t-late` with one change that is merged, one on top of it whose result waits, and one that has not begun. */
export function several(mock: Mock): T.Task {
  const upstream = { host: "github.com", repository: "tide/timer", branch: "next", readAt: "2026-12-21T09:00:00Z" };
  mock.project("prj-orchard").upstream = upstream;
  const task = mock.task("t-late");
  const steps = (of: T.Phase[], change: string, more: (step: T.Phase) => Partial<T.Phase>): T.Phase[] => of.map((step) => {
    const one = structuredClone(step);
    return { ...one, id: `${task.id}-${change}-${one.name.toLowerCase()}`, taskId: task.id, ...more(one) };
  });
  const own = task.phaseDetails;
  const data = steps(mock.task("t-index").phaseDetails, "data", ({ result }) => ({ result: { ...result!, id: `${result!.id}-data` } }));
  const watch = steps(own, "watch", ({ name }) => ({
    status: "blocked", run: undefined, result: undefined, save: undefined, branch: undefined, history: [], checks: [], evidence: [],
    blockedBy: name === "Build" ? "“Refuse them on the page” has to be accepted first." : "Build has to be accepted first.",
  } as unknown as Partial<T.Phase>)).map((step) => JSON.parse(JSON.stringify(step)) as T.Phase);
  task.phaseDetails = [...data, ...own, ...watch];
  const ids = (all: T.Phase[]) => all.map(({ id }) => id);
  const [last] = data.slice(-1);
  const change = (n: number, title: string, phases: T.Phase[], more: Partial<T.TaskChange> = {}): T.TaskChange => ({ id: `${task.id}-${n}`, title, state: "waits", stage: "open", says: "", phaseIds: ids(phases), ...more });
  task.changes = [
    change(1, "Refuse them in the data", data, { pullRequest: {
      shown: { id: "sent-data", tries: 1 }, state: "opened", stands: "merged", resultId: last!.result!.id, work: last!.result!.commit, host: upstream.host, repository: upstream.repository, base: "next",
      branch: "orchard/t-late-1", commit: "c7", title: "Refuse them in the data", sentAt: "2026-12-21T09:00:00Z", number: 7, address: "https://github.com/tide/timer/pull/7", letBe: false, left: [], changed: false, onto: false, draft: false, beforeYes: false, holdsAccepted: true, notLinked: false,
    } }),
    change(2, "Refuse them on the page", own, { standsOn: `${task.id}-1` }),
    change(3, "Say how many came late", watch, { standsOn: `${task.id}-2` }),
  ];
  task.plan.words.push({ number: 1, by: "repository", point: "merged", reached: true, resultId: last!.result!.id, at: "2026-12-21T09:00:00Z", readAt: "2026-12-21T09:00:00Z", fresh: true, proof: "The base branch contains its commit." });
  mock.changed([task.id], [task.projectId]);
  return task;
}
