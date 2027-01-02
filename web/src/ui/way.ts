import type { Designing, Phase, Project, Task } from "../api/types.ts";
import { isDesign, newerIn, type TextAt } from "./design.ts";
import { isFinished, isRunning } from "./words.ts";

/** A place on the way of a task, as it stands in the address: `show=design`, `show=ok`, or `phase=` with its ID. */
export type At = TextAt | "ok" | "pull-request" | "reviewers" | "merged" | { phase: string };

export interface WayStep {
  at: At;
  /** For a list and for `id`. */
  key: string;
  word: string;
  /** `left` is a phase that the owner went on without. */
  is: "past" | "now" | "later" | "left";
}

export const keyOf = (at: At): string => (typeof at === "string" ? at : `phase-${at.phase}`);

/** Whether the owner says yes to a text there, which stands in a part of its own. */
export const isText = (at: At): at is TextAt => at === "brief" || at === "design";

/** The phases that somebody still has to do, or that nobody did. */
const open = (task: Task) => task.phaseDetails.filter((phase) => !isFinished(phase));
export function lastOf(task: Task): Phase | undefined {
  const result = task.afterAcceptance?.endsWith ?? task.acceptedResult;
  if (result) return task.phaseDetails.find((phase) => phase.result?.id === result);
  const last = task.phaseDetails.findLast((phase) => phase.status !== "left_out") ?? task.phaseDetails.at(-1);
  // Older sequential tasks have no explicit final result. In a group only the Host knows it.
  if (last?.result && task.optional?.some((step) => step.reviewGroup && step.name === last.name)) return undefined;
  return last;
}

export const afterAccepting = (task: Task, id: string) => {
  const after = task.afterAcceptance;
  return after?.endsWith && after.endsWith !== id ? undefined : after;
};

/** The last result of a task waits for the owner under "Your OK". Any other one stands with its phase. */
export const isLast = (task: Task, phase: Phase): boolean => lastOf(task)?.id === phase.id;

/** Whether what is accepted goes to the repository. What only reads, and a review of somebody else's work, changes nothing there. */
export const isSent = (task: Pick<Task, "onlyReads" | "review">): boolean => !task.onlyReads && !task.review;

const isMerged = (task: Task): boolean => {
  const result = lastOf(task)?.result?.id;
  return result !== undefined && task.plan.merged.includes(result);
};

/** What a task is at until its first design is approved. One that the owner wrote themselves waits for no agent. */
function designAt(task: Task, { accepted, versions, reviewAgain }: Designing): At {
  if (!accepted) return "brief";
  // Nobody has to review a design again that was repaired after a review.
  const next = open(task).find(({ id, designs }) => designs && id !== reviewAgain);
  const newest = versions.at(-1);
  return next && !(newest?.forBrief && !newest.wrote) ? { phase: next.id } : "design";
}

/** What the task is at now, whoever has to do something there. */
export function nowAt(task: Task, project: Project | undefined): At {
  if (!task.design.publication) return task.designing ? designAt(task, task.designing) : "design";
  const next = open(task)[0];
  if (next) return next.status === "result" && isLast(task, next) ? "ok" : { phase: next.id };
  if (!isSent(task)) return "ok";
  if (isMerged(task) || task.stage === "done") return "merged";
  if (task.pullRequest?.state === "opened" && task.pullRequest.holdsAccepted) return "reviewers";
  return task.pullRequest || project?.upstream ? "pull-request" : "merged";
}

/** Every step of the task's own workflow, and what follows it. */
export function wayOf(task: Task, project: Project | undefined): WayStep[] {
  const byPull = task.pullRequest !== undefined || project?.upstream !== undefined;
  const stepOf = (phase: Phase) => ({ at: { phase: phase.id }, word: phase.name });
  const steps: { at: At; word: string }[] = [
    ...(task.designing
      ? [{ at: "brief", word: "Brief" } as const, ...task.phaseDetails.filter(({ designs }) => designs).map(stepOf), { at: "design", word: "Design" } as const]
      : [{ at: "design", word: "Brief" } as const]),
    ...task.phaseDetails.filter(({ designs }) => !designs).map(stepOf),
    { at: "ok", word: "Your OK" },
    ...(isSent(task) ? [
      ...(byPull ? [{ at: "pull-request", word: "Pull request" }, { at: "reviewers", word: "Checks and reviewers" }] as const : []),
      { at: "merged", word: "Merged" } as const,
    ] : []),
  ];
  const now = keyOf(nowAt(task, project));
  const place = steps.findIndex(({ at }) => keyOf(at) === now);
  // Nothing follows these, so they are behind the owner too.
  const over = open(task).length === 0 && (now === "ok" || (now === "merged" && (isMerged(task) || task.stage === "done")));
  return steps.map(({ at, word }, i) => {
    const phase = typeof at === "string" ? undefined : task.phaseDetails.find(({ id }) => id === at.phase);
    // The owner wrote the design themselves, so no agent did this step.
    const byHand = phase?.designs === true && !phase.run && i < place;
    // Nobody said yet that the design does without its review.
    if (byHand && phase.id === task.designing?.needsReview) return { at, word, key: keyOf(at), is: "later" };
    return { at, word, key: keyOf(at), is: phase?.status === "left_out" || byHand ? "left" : i < place || (i === place && over) ? "past" : i === place ? "now" : "later" };
  });
}

/** What comes after the step that the task is at. */
export const nextIn = (way: WayStep[]): WayStep[] => way.filter(({ is }) => is === "later");

const STEPS = ["ok", "pull-request", "reviewers", "merged"] as const;
/** What had the place of the page once and stands beside it now, by its name in the address. */
const MADE = { changes: "changes", checks: "checks", log: "talk" } as const;

export interface Placed {
  /** What the task is at. Only this has the bar at the bottom. */
  at: At;
  phase: Phase | undefined;
  /** The phase that the address names. */
  named?: Phase | undefined;
  /** The part of the page that the address leads to, unless that is what is asked of the owner. */
  leads?: TextAt | "changes" | "rollout" | undefined;
  /** What the address wants beside the page. */
  made?: { what: (typeof MADE)[keyof typeof MADE]; phase: Phase };
}

/** Behind `show` in an address: somebody wants to read a question that was answered, and not what came of it. */
export const ASKED_THERE = "asked";

/**
 * Whether the owner can say yes to a design that its agent did not hand in, because it stopped or asks something, or to one from
 * before the brief that they accepted since. They have to come for it, since what the agent needs comes first.
 */
const canTake = ({ design, designing, phaseDetails }: Task): boolean =>
  !design.publication && designing?.accepted !== undefined && designing.versions.length > 0 && !phaseDetails.some((phase) => phase.designs && isRunning(phase));

/** The text that an address names. Before there is a design, its address leads to the brief that it is made from. */
function textIn(task: Task, show: TextAt, rev: number | undefined): TextAt {
  if (!task.designing) return "design";
  if (rev !== undefined) return isDesign(task, rev) ? "design" : "brief";
  return task.designing.accepted || task.designing.design ? show : "brief";
}

/** Where an address leads. Every address that a task ever had still leads somewhere. A text that the owner `edits` can have the bar. */
export function placeIn(task: Task, project: Project | undefined, params: URLSearchParams, edits: readonly TextAt[] = []): Placed {
  const named = task.phaseDetails.find((phase) => phase.id === params.get("phase"));
  const asked = task.requests.find((request) => request.id === params.get("question"));
  const asking = asked && task.phaseDetails.find((phase) => phase.id === asked.phaseId);
  const now = nowAt(task, project);
  const own = named ?? asking;
  const phase = open(task)[0] ?? lastOf(task);
  // Both were names of what is on the page now.
  const show = params.get("show") ?? params.get("view") ?? params.get("beside");
  if (show !== null && Object.hasOwn(MADE, show)) {
    const about = own ?? phase;
    if (about) return { at: now, phase, named, made: { what: MADE[show as keyof typeof MADE], phase: about } };
  }
  const newer = task.stage === "dropped" ? undefined : newerIn(task);
  // The owner asks for another review, which the task does not wait for.
  if (named && named.id === task.designing?.reviewAgain && show === null && task.stage !== "dropped") return { at: { phase: named.id }, phase: named, named };
  if (show === "design" || show === "brief") {
    const text = textIn(task, show, Number(params.get("rev")) || undefined);
    const at = newer === text || task.stage !== "dropped" && (edits.includes(text) || text === "design" && canTake(task)) ? text : now;
    return { at, phase, named, leads: at === text && !params.has("rev") && !params.has("read") ? undefined : text };
  }
  // The design is what the task is at, and somebody comes for its agent: for what that asked, or because it still needs them.
  // The address of a question is also where the owner waits after their own answer, and there the design takes its place.
  const reads = asking && (show === ASKED_THERE || show === null && asked!.with === "lead");
  if (now === "design" && own?.designs && task.stage !== "dropped" && (reads || show === null && ["asks", "stopped", "ready", "continue"].includes(own.status))) return { at: { phase: own.id }, phase: own, named: own };
  // A newer revision waits. Whatever the worker needs from the owner comes first, and so does a pull request that they came to send.
  const waits = newer && !own && show === null && !(params.has("send") && ["pull-request", "reviewers"].includes(now as string)) && !["asks", "result", "stopped"].includes(phase?.status ?? "");
  const at = waits ? newer : now;
  if (show === "rollout") return { at, phase, named, leads: "rollout" };
  const step = STEPS.find((one) => one === show);
  const over = own && !asking && (own.id !== phase?.id || own.result?.decision) && (own.result || own.save);
  // What somebody who designs made is the design.
  const made = over && own.designs && show !== "build" ? textIn(task, "design", undefined) : over || show === "build" || step && step !== at ? "changes" : undefined;
  return { at, phase, named: own, leads: made === at ? undefined : made };
}
