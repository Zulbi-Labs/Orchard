// Guards tap: what a tap sends is what the boxes show
import assert from "node:assert/strict";
import { test } from "node:test";
import type { ChosenOptional, OffStep, Optional, Phase, Task } from "../../src/api/types.ts";
import { canChooseAgain, chosenOf, everyStep, isLapsed, isOn, missingReviewer, reviewRuns, standsAt } from "../../src/ui/optional.ts";

const steps = [{ name: "Build", partOf: "Build" }, { name: "Switch it on", partOf: "Rollout" }, { name: "Log check", partOf: "Rollout" }];
const one = (part: Optional["part"], name: string, more: Partial<Optional> = {}): Optional => ({ part, name, worth: "", may: "", on: false, ...more });
const said = (chosen: ChosenOptional[]) => chosen.map(({ name, on }) => `${name} ${on ? "on" : "off"}`).join(", ");
const yes = { on: true, why: "It is worth it." };

test("a switch stands at the owner’s choice, then at the last approval, then at the advice, and is off without any", () => {
  assert.equal(standsAt(one("phase", "Rollout"), {}, false), false);
  assert.equal(standsAt(one("phase", "Rollout", { advice: yes }), {}, false), true);
  assert.equal(standsAt(one("phase", "Rollout", { advice: yes }), {}, true), false, "an approval that left it out counts more than the advice");
  assert.equal(standsAt(one("phase", "Rollout", { advice: yes }), { "phase Rollout": false }, false), false);
  assert.equal(standsAt(one("phase", "Rollout", { fixed: "Too late." }), { "phase Rollout": true }, true), false, "nobody can switch what is fixed");
});

test("a step is never on in a phase that is off, and a phase and a step with one name are two things", () => {
  const all = [one("phase", "Rollout", { advice: yes }), one("step", "Log check", { advice: yes })];
  assert.equal(said(chosenOf(all, {}, false, steps)), "Rollout on, Log check on");
  assert.equal(said(chosenOf(all, { "phase Rollout": false }, false, steps)), "Rollout off, Log check off");
  assert.equal(said(chosenOf(all, { "step Log check": false }, false, steps)), "Rollout on, Log check off");
  const same = [one("phase", "Build"), one("step", "Build", { advice: yes })];
  assert.equal(isOn(chosenOf([same[1]!], {}, false, steps), steps[0]!), true);
  assert.equal(isOn([{ part: "phase", name: "Build", on: false }, { part: "step", name: "Build", on: true }], steps[0]!), false);
});

test("a step stays only where its own choice and that of its phase leave it on", () => {
  const on = (chosen: ChosenOptional[]) => steps.filter((step) => isOn(chosen, step)).map(({ name }) => name);
  assert.deepEqual(on([]), ["Build", "Switch it on", "Log check"]);
  assert.deepEqual(on([{ part: "phase", name: "Rollout", on: false }]), ["Build"]);
  assert.deepEqual(on([{ part: "phase", name: "Rollout", on: true }, { part: "step", name: "Log check", on: false }]), ["Build", "Switch it on"]);
});

test("the steps that are off have their place among the others", () => {
  const phase = (id: string) => ({ id, name: id }) as Phase;
  const off = (id: string, after: number): OffStep => ({ id, name: id, after, generation: 0, readOnly: true });
  const names = everyStep({ phaseDetails: [phase("b"), phase("d")], offSteps: [off("a", 0), off("c", 1), off("e", 2), off("f", 2)] }).map(({ id }) => id);
  assert.deepEqual(names, ["a", "b", "c", "d", "e", "f"]);
  assert.deepEqual(everyStep({ phaseDetails: [phase("b")] }).map(({ id }) => id), ["b"]);
});

test("an approved design can be approved again with other parts until there is a newer design, and a newer brief is none", () => {
  const can = (designs: number[], newest: number) => canChooseAgain({
    stage: "open", optional: [one("phase", "Rollout")],
    design: { publication: { number: 1, revision: 2 }, latest: { number: newest }, revisions: [] },
    designing: { brief: { number: 1 }, design: { number: designs.at(-1) }, versions: designs.map((revision) => ({ revision })) },
  } as unknown as Task);
  assert.equal(can([2], 2), true);
  assert.equal(can([2], 3), true);
  assert.equal(can([2, 4], 4), false);
});

test("what was switched counts until the next approval, and not for a later one", () => {
  const at = (number?: number) => ({ ...(number !== undefined && { publication: { number, revision: 1 } }) }) as Parameters<typeof isLapsed>[1];
  const kept = (number?: number) => ({ switched: { "phase Rollout": true }, revision: 1, approval: number === undefined ? undefined : { number, revision: 1 } });
  assert.equal(isLapsed(kept(), at()), false);
  assert.equal(isLapsed(kept(), at(1)), true, "the first approval ends it");
  assert.equal(isLapsed(kept(1), at(1)), false);
  assert.equal(isLapsed(kept(1), at(2)), true, "and so does one of the same revision");
});

test("a review round uses one try for every reviewer of the approval together", () => {
  const reviewers = ["Code", "Tests", "Docs"].map((name) => one("step", name, { reviewGroup: "Review" }));
  const all = chosenOf(reviewers, {}, false, []);
  assert.equal(said(all), "Code on, Tests on, Docs on");
  assert.equal(said(chosenOf(reviewers, { "step Code": false }, false, [])), "Code off, Tests on, Docs on");
  assert.equal(missingReviewer(reviewers, all), undefined);
  assert.equal(missingReviewer(reviewers, []), "Choose at least one reviewer for Review.");
  assert.equal(standsAt(reviewers[0]!, {}, true), false);
  assert.deepEqual(reviewRuns(reviewers, ["Build", "Code", "Tests", "Docs"], 2), { reviewers: 3, runs: 9, total: 10 });
  assert.deepEqual(reviewRuns(reviewers, ["Build", "Tests"], 3), { reviewers: 1, runs: 4, total: 5 });
  assert.deepEqual(reviewRuns(reviewers, ["Build"], 2), { reviewers: 0, runs: 0, total: 3 });
  const several = [...reviewers, one("step", "Size", { reviewGroup: "Check" })];
  assert.deepEqual(reviewRuns(several, ["Tests", "Docs", "Size"], 1), { reviewers: 3, runs: 5, total: 5 });
});

test("a changed permission can be approved again with no optional steps", () => {
  const task = {
    stage: "open",
    design: { publication: { number: 1, revision: 1 }, latest: { number: 1 }, revisions: [] },
  } as unknown as Task;
  assert.equal(canChooseAgain(task), false);
  const changed = { ...task, limits: { rows: [], changed: "An account changed." } };
  assert.equal(canChooseAgain(changed), true);
  assert.equal(canChooseAgain({ ...changed, stage: "dropped" }), false);
});
