import type { ArtifactAction, AskedOutside, AskedStop, AskedWhy, Kind } from "../api/types.ts";
import { list } from "./words.ts";

// What came of an action that only asks for something, such as a comment that asks a bot to merge. It never reads as done.

const NO_ANSWER: Partial<Record<AskedWhy, string>> = {
  silent: "was asked for, and nobody answered in time", unknown: "was asked for, and nobody can tell what became of it",
  unended: "was asked for. Somebody began, and it never ended", passed: "was asked for. Its job passed, but the change is not there",
};

/** After the name of the action, in place of "it was done". */
export function requestSaid({ state, why, stopped }: Pick<AskedOutside, "state" | "why" | "stopped">): string {
  if (state === "no_answer") return NO_ANSWER[why ?? "silent"] ?? NO_ANSWER.silent!;
  if (state === "failed" && stopped === "settled") return "did not happen, as you said";
  return {
    sending: "is on its way", asked: "was asked for, and nobody answered yet", running: "was asked for, and somebody is at work on it", happened: "was asked for, and it happened", failed: "was asked for, and it failed",
  }[state];
}

/** Its dot in what happened, beside the words: at work until there is an end, and done only if it happened. */
export function actionColor({ state, request }: { state: ArtifactAction["state"]; request?: Pick<AskedOutside, "state"> }): string {
  if (state === "did" || request?.state === "happened") return "bg-done";
  return (state === "running" || state === "asked") && request?.state !== "failed" && request?.state !== "no_answer" ? "bg-working" : "bg-destructive";
}

const WHY: Partial<Record<AskedWhy, string>> = { real: "Another try would fail as well.", flaky: "It looks like a fault of the machines.", unknown: "Nobody can tell why." };
const STOPPED: Partial<Record<AskedStop, string>> = {
  new_version: "There is another version now, so the count begins anew.", condition: "Something that it needs is not so any more.", no_rule: "Only you can ask again.", last_try: "There is no try left.",
  kind: "What this action does has changed since, so only you can ask again for this version.", place: "It is somewhere else now, or nobody knows for sure where, so only you can ask again for this version.", rule: "The rule has changed since, so only you can ask again for this version.",
};

/** How the job itself ended, in the words of the artifact type. */
export const outcomeSaid = (outcome: string | undefined, kind: Pick<Kind, "parts"> | undefined): string => {
  const words = kind?.parts?.outcomes ?? {};
  return outcome === undefined ? "failed" : Object.hasOwn(words, outcome) ? words[outcome]! : outcome.replaceAll("_", " ");
};

/** The rest of what is known, one sentence each. */
export function requestFacts({ state, why, stopped, part, outcome, also, retryWaits }: AskedOutside, kind: Pick<Kind, "parts"> | undefined): string[] {
  if (state !== "failed" || stopped === "settled") return [];
  return [
    part !== undefined && outcome !== undefined && `“${part}” ${outcomeSaid(outcome, kind)}.`,
    also.length > 0 && `${list(also.map((one) => `“${one}”`))} did not pass either.`,
    why && WHY[why], stopped && STOPPED[stopped], retryWaits,
  ].filter((one): one is string => Boolean(one));
}

/** Nobody but the owner can go on: nothing answered, or every try is used up. A newer one of the same action has the tries. */
export const requestNeedsYou = ({ state, stopped, tries }: AskedOutside): boolean => tries.length > 0 && (state === "no_answer" || (state === "failed" && stopped === "last_try"));

const OPEN: AskedOutside["state"][] = ["sending", "asked", "running", "no_answer"];

/** The one that still has no end. Until then nobody can ask a second time. */
export const openRequest = (actions: ArtifactAction[], action: string): ArtifactAction | undefined =>
  actions.find(({ action: name, request }) => name === action && request && request.tries.length > 0 && OPEN.includes(request.state));
