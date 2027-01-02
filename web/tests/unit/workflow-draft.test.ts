// Guards tap: a comparison keeps the edits and the required roles
import assert from "node:assert/strict";
import { test } from "node:test";
import type { Workflow } from "../../src/api/types.ts";
import { changesIn, comparedWith, copyOf, edit } from "../../src/screens/workflowDraft.ts";

const step = (name: string, partOf: string) => ({ name, partOf, purpose: "Read it", proof: "Show it", readOnly: true, skills: [] });
const flow = {
  id: "engineering/build-a-change", name: "Build a change", version: "1", fingerprint: "f1", description: "", designTemplate: "",
  phases: [
    { ...step("Draft", "Design"), designs: true },
    { ...step("Check", "Design"), designs: true, review: true },
    { ...step("Implement", "Build"), readOnly: false, sharesAgent: true, skills: ["implement"] },
    step("Verify", "Build"),
    { ...step("Review", "Build"), review: true },
  ],
} satisfies Workflow;

test("instructions and proof follow a step without changing anything else on the source or the copy", () => {
  const source = { ...flow, phases: flow.phases.map((one) => ({ ...one, suggestion: { model: "small" } })) };
  const before = structuredClone(source);
  const draft = copyOf(source);
  const { key } = draft.lanes[1]!.steps[0]!;
  const written = edit(edit(draft, { key, field: "purpose", text: "Build it" }), { key, field: "proof", text: "First\nSecond" });
  const moved = edit(written, { key, move: 1 });
  assert.deepEqual(moved.lanes[1]!.steps[1], { key, source: before.phases[2], step: { ...before.phases[2], purpose: "Build it", proof: "First\nSecond" } });
  assert.deepEqual(changesIn(moved), [
    { name: "Build", was: "Implement\nVerify\nReview", now: "Verify\nImplement\nReview" },
    { name: "Implement · Instruction", was: "Read it", now: "Build it" },
    { name: "Implement · Done when", was: "Show it", now: "First\nSecond" },
  ]);
  assert.deepEqual(edit(moved, { key, move: -1 }), written);
  assert.deepEqual(source, before);
  assert.deepEqual(changesIn(draft), []);
});

test("neither end of a lane moves out of it, and every supplied step stays, including Verify", () => {
  const draft = copyOf(flow);
  for (const { steps } of draft.lanes) {
    assert.deepEqual(edit(draft, { key: steps[0]!.key, move: -1 }), draft);
    assert.deepEqual(edit(draft, { key: steps.at(-1)!.key, move: 1 }), draft);
    for (const { key } of steps) assert.deepEqual(edit(draft, { key, remove: true }), draft);
  }
});

test("only a new read-only step can be removed, even after a move, and its key never comes back", () => {
  for (const [i, add] of ["Design", "Build"].entries()) {
    const draft = edit(copyOf(flow), { add });
    const { key, step } = draft.lanes[i]!.steps.at(-1)!;
    assert.deepEqual(step, { name: "Read through", partOf: add, readOnly: true, skills: [], purpose: "", proof: "", ...(i === 0 && { designs: true }) });
    const written = edit(draft, { key, field: "purpose", text: "Read the tests" });
    const moved = edit(written, { key, move: -1 });
    assert.deepEqual(changesIn(moved).slice(1), [
      { name: "Read through · Instruction", now: "Read the tests" },
      { name: "Read through · Done when", now: "" },
    ]);
    const removed = edit(moved, { key, remove: true });
    assert.deepEqual(changesIn(removed), []);
    const other = edit(removed, { add });
    assert.notEqual(other.lanes[i]!.steps.at(-1)!.key, key);
    assert.deepEqual(edit(other, { key, remove: true }), other);
  }
});

test("new step names are distinct across both phases and the supplied steps", () => {
  const source = { ...flow, phases: [step("Read through", "Design"), ...flow.phases] };
  const draft = edit(edit(copyOf(source), { add: "Build" }), { add: "Design" });
  assert.deepEqual(draft.lanes.map(({ steps }) => steps.at(-1)!.step.name), ["Read through 3", "Read through 2"]);
});

test("a kept preset can be removed and an edit stays comparable after another save", async () => {
  const { comparedWith } = await import("../../src/screens/workflowDraft.ts");
  const saved = { ...flow, phases: [...flow.phases, step("Read through", "Build")] };
  const draft = copyOf(saved);
  const preset = draft.lanes[1]!.steps.at(-1)!.key;
  const removed = edit(draft, { key: preset, remove: true }, [preset]);
  assert.deepEqual(changesIn(removed), [{ name: "Build", was: "Implement\nVerify\nReview\nRead through", now: "Implement\nVerify\nReview" }]);
  const mine = edit(removed, { key: draft.lanes[1]!.steps[1]!.key, field: "proof", text: "Mine" });
  const theirs = { ...flow, phases: flow.phases.map((s) => s.name === "Verify" ? { ...s, proof: "Theirs" } : s) };
  const latest = comparedWith(mine, theirs);
  assert.ok(typeof latest !== "string");
  assert.deepEqual(changesIn(latest), [{ name: "Verify · Done when", was: "Theirs", now: "Mine" }]);
});

test("a new writer with the name of my read-only step cannot become its source", async () => {
  const { comparedWith } = await import("../../src/screens/workflowDraft.ts");
  const draft = edit(copyOf(flow), { add: "Build" });
  const key = draft.lanes[1]!.steps.at(-1)!.key;
  const mine = edit(edit(draft, { key, field: "purpose", text: "Only read" }), { key, move: -1 });
  const writer = { ...step("Read through", "Build"), readOnly: false, sharesAgent: true };
  const latest = { ...flow, phases: [...flow.phases.slice(0, 4), writer, flow.phases[4]!] };
  const conflict = comparedWith(mine, latest);
  assert.equal(typeof conflict, "string");
  assert.match(String(conflict), /Read through/);
  assert.equal(mine.lanes[1]!.steps[2]!.step.readOnly, true);
  const changed = { ...flow, phases: flow.phases.map((s) => s.name === "Verify" ? { ...s, readOnly: false } : s) };
  assert.match(String(comparedWith(mine, changed)), /Verify/);
  assert.match(String(comparedWith(mine, { ...flow, fingerprint: "another" })), /supplied/);
});

test("a replacement provider or stale pack read cannot lend its name to a copy", async () => {
  const { withCopies } = await import("../../src/screens/workflowDraft.ts");
  const pack = { from: "orchard" as const, name: "engineering", description: "", folder: "", version: "2", skills: [], workflows: [flow] };
  const copy = { scope: "all", revision: 1, source: "old", target: "f1", stepIds: [], changes: [], removable: [], flow: { ...flow, fingerprint: "copy" } };
  assert.deepEqual(withCopies([pack], [copy])[0]!.workflows, [copy.flow]);
  for (const unavailable of [{ ...copy, blocked: "Enable its pack." }, { ...copy, target: "another" }]) {
    assert.deepEqual(withCopies([pack], [unavailable])[0]!.workflows, []);
  }
});

test("asking for a reply changes just that choice and leaves the source alone", () => {
  const actions = ["Reply", "Merge"].map((title) => ({ action: title === "Reply" ? "answer" : "merge", step: "Implement", title, workflow: "No limit", task: "If allowed" }));
  const draft = copyOf({ ...flow, phases: flow.phases.map((one) => one.name === "Implement" ? { ...one, actions } : one) });
  const { key } = draft.lanes[1]!.steps[0]!;
  const next = edit(draft, { key, action: "answer", ask: true });
  assert.deepEqual(changesIn(next), [{ name: "Implement · Reply", was: "No limit", now: "Ask me" }]);
  assert.deepEqual(changesIn(draft), []);
  assert.deepEqual(comparedWith(next, { ...flow, phases: flow.phases.map((one) => one.name === "Implement" ? { ...one, actions } : one) }), next);
  assert.deepEqual(edit(next, { key, action: "answer", ask: false }), draft);
});
