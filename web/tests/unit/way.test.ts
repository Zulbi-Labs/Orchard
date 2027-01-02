// Guards nothing
import assert from "node:assert/strict";
import { test } from "node:test";
import type { Project, Task } from "../../src/api/types.ts";
import { keyOf, nextIn, nowAt, placeIn, wayOf } from "../../src/ui/way.ts";

type Phase = { id: string; name: string; status: string; result?: { id: string } };
const phase = (id: string, status: string): Phase => ({ id, name: id[0]!.toUpperCase() + id.slice(1), status, ...(["result", "done"].includes(status) && { result: { id: `res-${id}` } }) });
/** A task whose design is approved, with these phases. */
const task = (phases: Phase[], more: object = {}) => ({
  id: "t", stage: "open", onlyReads: false, design: { latest: { number: 1 }, publication: { revision: 1 } }, plan: { merged: [] }, requests: [], phaseDetails: phases, ...more,
}) as unknown as Task;
const github = { upstream: { host: "github.com" } } as Project;
const now = (of: Task, project?: Project) => keyOf(nowAt(of, project));
const at = (of: Task, address: string, project?: Project) => {
  const { at, named, leads, made } = placeIn(of, project, new URLSearchParams(address));
  return [keyOf(at), made ? `${made.what} of ${made.phase.id}` : [leads, named?.id].filter(Boolean).join(" ")];
};

test("a task is at one step, from its design to its merge", () => {
  const opened = { state: "opened", resultId: "res-review", holdsAccepted: true };
  const done = [phase("build", "done"), phase("review", "done")];
  assert.equal(now(task([phase("build", "blocked")], { design: { latest: { number: 1 } } })), "design");
  assert.equal(now(task([phase("build", "working"), phase("review", "blocked")])), "phase-build");
  assert.equal(now(task([phase("build", "result"), phase("review", "blocked")])), "phase-build", "only the last result is about the whole task");
  assert.equal(now(task([phase("build", "done"), phase("review", "result")])), "ok");
  assert.equal(now(task([phase("build", "result"), phase("review", "left_out")])), "ok", "nobody does the last phase");
  assert.equal(now(task(done), github), "pull-request");
  assert.equal(now(task(done)), "merged", "without a place at GitHub there is nothing to send");
  assert.equal(now(task(done, { pullRequest: { state: "half", resultId: "res-review" } }), github), "pull-request");
  assert.equal(now(task(done, { pullRequest: opened }), github), "reviewers");
  assert.equal(now(task(done, { pullRequest: { ...opened, resultId: "res-before" } }), github), "reviewers", "the same files were reviewed again");
  assert.equal(now(task(done, { pullRequest: { ...opened, resultId: "res-before", holdsAccepted: false } }), github), "pull-request", "the one there has an older result");
  assert.equal(now(task(done, { pullRequest: opened, plan: { merged: ["res-review"] } }), github), "merged");
  assert.equal(now(task(done, { onlyReads: true }), github), "ok", "what changed nothing goes nowhere");
});

test("the way has the task's own phases and only what follows them", () => {
  const words = (of: Task, project?: Project) => wayOf(of, project).map(({ word, is }) => `${word} ${is}`);
  const half = task([phase("build", "done"), phase("review", "result")]);
  assert.deepEqual(words(half, github), ["Brief past", "Build past", "Review past", "Your OK now", "Pull request later", "Checks and reviewers later", "Merged later"]);
  assert.deepEqual(words(half), ["Brief past", "Build past", "Review past", "Your OK now", "Merged later"]);
  assert.deepEqual(words(task([phase("read", "done")], { onlyReads: true }), github), ["Brief past", "Read past", "Your OK past"]);
  assert.deepEqual(words(task([phase("build", "done"), phase("review", "left_out")], { stage: "done" })), ["Brief past", "Build past", "Review left", "Your OK past", "Merged past"]);
  assert.deepEqual(nextIn(wayOf(half, github)).map(({ word }) => word), ["Pull request", "Checks and reviewers", "Merged"]);
});

test("a review of a design is left out only once the owner says so", () => {
  const steps = [phase("draft", "stopped"), phase("read", "blocked")].map((one) => ({ ...one, designs: true }));
  const own = (needsReview?: string) => task(steps, { design: { latest: { number: 2 } }, designing: { accepted: { number: 1, revision: 1 }, versions: [{ revision: 2, forBrief: true, reviews: [] }], needsReview } });
  const words = (of: Task) => wayOf(of, undefined).slice(0, 4).map(({ word, is }) => `${word} ${is}`);
  assert.deepEqual(words(own("read")), ["Brief past", "Draft left", "Read later", "Design now"]);
  assert.deepEqual(words(own()), ["Brief past", "Draft left", "Read left", "Design now"]);
});

test("every address that a task ever had leads to its place", () => {
  const of = task([phase("build", "done"), phase("review", "result")], { requests: [{ id: "q", phaseId: "build" }] });
  for (const [address, leads] of [
    ["", ""], ["phase=build", "changes build"], ["phase=review", "review"], ["phase=gone", ""], ["question=q", "build"], ["phase=build&question=q&correct=1", "build"], ["question=gone", ""],
    ...["show", "view", "beside"].flatMap((word) => [
      [`${word}=design`, "design"], [`${word}=changes`, "changes of review"], [`${word}=checks&phase=build`, "checks of build"],
      [`${word}=log`, "talk of review"], [`${word}=overview`, ""], [`${word}=nothing`, ""], [`${word}=constructor`, ""],
    ] as const),
    ["show=ok", ""], ["show=merged", "changes"], ["show=pull-request", "changes"], ["show=build", "changes"], ["show=rollout", "rollout"], ["send=one.1", ""], ["text=1", ""],
  ] as const) assert.deepEqual(at(of, address, github), ["ok", leads], address);
});

test("only the design that waits or that the owner edits takes the bar, whatever the address says", () => {
  const edit = { design: { latest: { number: 2 }, publication: { revision: 1 }, edit: {} } };
  const asks = [phase("build", "asks"), phase("review", "blocked")];
  const place = (of: Task, address: string, edits: ("brief" | "design")[] = []) => { const { at, leads } = placeIn(of, github, new URLSearchParams(address), edits); return [keyOf(at), leads]; };
  assert.deepEqual(place(task(asks), "show=design"), ["phase-build", "design"], "an approved one is only there to read");
  assert.deepEqual(place(task(asks), "show=design", ["design"]), ["design", undefined]);
  assert.deepEqual(place(task(asks, edit), "show=design"), ["design", undefined]);
  assert.deepEqual(place(task(asks, edit), "show=design&rev=1"), ["design", "design"], "an older one is not what is asked");
  assert.deepEqual(place(task(asks, { ...edit, stage: "dropped" }), "show=design", ["design"]), ["phase-build", "design"]);
});

test("a newer revision of the design comes first, unless the worker needs the owner", () => {
  const edit = { design: { latest: { number: 2 }, publication: { revision: 1 }, edit: {} } };
  for (const [status, place] of [["working", "design"], ["ready", "design"], ["asks", "phase-build"], ["result", "phase-build"], ["stopped", "phase-build"]] as const) {
    assert.equal(at(task([phase("build", status), phase("review", "blocked")], edit), "")[0], place, status);
  }
  assert.equal(at(task([phase("build", "working")], { ...edit, stage: "dropped" }), "")[0], "phase-build");
  const done = task([phase("build", "done")], edit);
  assert.deepEqual([at(done, "", github)[0], at(done, "send=one.1", github)[0]], ["design", "pull-request"], "whoever came to send it gets the form");
  assert.equal(at(task([phase("build", "working")], edit), "send=one.1", github)[0], "design", "there is nothing to send");
});
