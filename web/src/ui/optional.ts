import type { ChosenOptional, OffStep, Optional, Phase, Task } from "../api/types.ts";
import { textAt } from "./design.ts";

// A reviewer is proposed by default. Only the owner’s approval switches a step on.

/** What the owner switched on the page so far. */
export type Switched = Record<string, boolean>;

/** The same with the brief that was on screen then. A switch is part of the approval that comes next, and of no later one. */
export interface Switching {
  switched: Switched;
  /** The newest revision then. */
  revision: number;
  /** The approval that counted then, or none. */
  approval: { number: number; revision: number } | undefined;
}

/** Where the draft of these switches is kept. */
export const switchingOf = (task: string): string => `optional ${task}`;

/** Whether the brief was approved since. Then nothing of it counts, or it would be a wish to approve once more that nobody has. */
export const isLapsed = (kept: Switching, { publication }: Task["design"]): boolean => kept.approval?.number !== publication?.number;

interface Step { name: string; partOf?: string }

export const keyOf = ({ part, name }: Pick<Optional, "part" | "name">): string => `${part} ${name}`;

/** Where a step belongs to a phase that is optional too, that phase. */
export const insideOf = (one: Optional, all: Optional[], steps: Step[]): Optional | undefined =>
  (one.part === "step" ? all.find(({ part, name }) => part === "phase" && steps.some((step) => step.name === one.name && step.partOf === name)) : undefined);

/** What the switch stands at: the owner's own choice, or else what the last approval says, or else what the design recommends. */
export const standsAt = (one: Optional, switched: Switched, approved: boolean): boolean =>
  (one.fixed !== undefined ? one.on : switched[keyOf(one)] ?? (approved ? one.on : one.advice?.on ?? one.reviewGroup !== undefined));

/** What a tap says, one choice for each. A step is never on in a phase that is off. */
export function chosenOf(all: Optional[], switched: Switched, approved: boolean, steps: Step[]): ChosenOptional[] {
  return all.map((one) => {
    const inside = insideOf(one, all, steps);
    return { part: one.part, name: one.name, on: standsAt(one, switched, approved) && (!inside || standsAt(inside, switched, approved)) };
  });
}

/** Whether the design that is approved can be approved again with other parts. */
export const canChooseAgain = (task: Pick<Task, "design" | "designing" | "stage" | "optional" | "limits">): boolean =>
  task.stage !== "dropped" && task.design.publication !== undefined && task.design.publication.revision === textAt(task, "design").newest?.number && (Boolean(task.limits?.changed) || (task.optional ?? []).some(({ fixed }) => fixed === undefined));

/** Whether these choices leave a step on. */
export const isOn = (chosen: ChosenOptional[], { name, partOf }: Step): boolean =>
  chosen.every((one) => one.on || (one.part === "phase" ? one.name !== partOf : one.name !== name));

/** Every step of the workflow in order, also those that are off. */
export function everyStep({ phaseDetails, offSteps = [] }: Pick<Task, "phaseDetails" | "offSteps">): (Phase | OffStep)[] {
  const off = (at: number) => offSteps.filter(({ after }) => after === at);
  return [...off(0), ...phaseDetails.flatMap((phase, i) => [phase, ...off(i + 1)])];
}

/** Each try can repeat a single failed step or one full group. The budget is shared by the task. */
export function reviewRuns(parts: Optional[] = [], starts: string[], tries: number) {
  const members = parts.filter((one) => one.reviewGroup !== undefined && starts.includes(one.name));
  const groups = Map.groupBy(members, (one) => one.reviewGroup);
  const largest = Math.max(0, ...[...groups.values()].map((steps) => steps.length));
  return { reviewers: members.length, runs: members.length + largest * tries, total: starts.length + Math.max(1, largest) * tries };
}

export function missingReviewer(parts: Optional[] = [], chosen: ChosenOptional[]): string | undefined {
  const groups = new Set(parts.flatMap((one) => one.reviewGroup === undefined ? [] : [one.reviewGroup]));
  for (const one of parts) {
    if (one.reviewGroup && chosen.some((step) => step.on && step.part === "step" && step.name === one.name)) groups.delete(one.reviewGroup);
  }
  const [missing] = groups;
  return missing && `Choose at least one reviewer for ${missing}.`;
}
