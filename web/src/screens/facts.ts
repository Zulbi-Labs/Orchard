import type { Account, Agent, HelpRequest, Id, Message, OlderChecks, Phase, PhaseResult, Project, Steered, Task, UsageLimit } from "../api/types.ts";
import { plain } from "../text/inert.ts";
import { nameOf, newerIn, textAt } from "../ui/design.ts";
import { same } from "../ui/shown.ts";
import { list } from "../ui/words.ts";

// Facts that several decisions rest on, and how to say that they changed.

/** The checks of a task that keeps older ones than its project has now. */
export const olderOf = (task: Pick<Task, "id">, project: Project | undefined): OlderChecks | undefined => project?.olderChecks?.find((o) => o.taskId === task.id);

/** A yes of the owner that work rests on. */
export interface Approved {
  number: number;
  revision: number;
  /** Of a design, such as "v2". */
  design?: string;
  /** It is one to a brief that an agent designs from. */
  accepted?: true;
}

/** The yes that lets agents build. */
export function approved(task: Task): Approved | undefined {
  const { publication } = task.design;
  return publication && { number: publication.number, revision: publication.revision, ...(task.designing && { design: nameOf(task, publication.revision) }) };
}

/** Any step that designs, because all of them work from the same yes. */
export const DESIGNS = { designs: true } as const;

/** The yes that the work of this step rests on. An agent that designs has the one to the brief, because nobody approved a design yet. */
export function yesFor(task: Task, phase: Pick<Phase, "designs">): Approved | undefined {
  if (!phase.designs) return approved(task);
  const yes = task.designing?.accepted;
  return yes && { number: yes.number, revision: yes.revision, accepted: true };
}

export function designChanged(was: Approved | undefined, now: Approved | undefined): string {
  const { design, accepted } = now ?? was ?? {};
  const [what, done] = [design === undefined ? "the brief" : "the design", accepted ? "sent" : "approved"];
  const name = (one: Approved) => one.design ?? `r${one.revision}`;
  if (!was || !now) return accepted ? `your yes to ${what}` : `the approval of ${what}`;
  return was.revision === now.revision ? `${what}, ${done} again at ${name(now)}` : `${what}, ${done} at ${name(was)} and now at ${name(now)}`;
}

/** While a newer text waits for the owner: what goes on meanwhile goes on with the one that has their yes. */
export function goesOnWithOlder(task: Pick<Task, "design" | "designing">, short = false): string {
  const { at, word, newest, yes } = textAt(task, newerIn(task) ?? "design");
  const name = (revision: number | undefined) => (revision === undefined ? "" : nameOf(task, revision));
  return `${name(newest?.number)} of the ${word} waits for you. ${short ? "This" : at === "brief" ? "The design" : "The work"} goes on with ${name(yes?.revision)}${short ? "" : " until then"}.`;
}

/** Whether the pause of its project counts for this task. It does not for one that the owner lets go on. */
export const isHeld = ({ id, stage }: Pick<Task, "id" | "stage">, project: Project | undefined): boolean =>
  project?.paused !== undefined && stage !== "dropped" && !project.paused.goesOn.includes(id);

/** What a tap that starts something knew about the pause, as it is sent. Without a task it is about the Lead. */
export interface InThePause {
  pause: number;
  pace?: number;
}
export const pauseFor = (project: Project | undefined, task?: Task): InThePause | undefined =>
  project?.paused && { pause: project.paused.number, ...(task && { pace: task.pace }) };

/** The branches that work starts from, as a tap that lets something start later sends them. Without the project there is no such tap. */
export const branchesOf = (project: Project | undefined) => project && { startsFrom: project.startsFrom };
export const NO_BRANCHES = "Off until the project has loaded.";
/** Another agent of the project is no news to an owner who took one themselves. */
export const agentChanged = ({ picked }: { picked: boolean }) => (picked ? () => undefined : "the agent that it starts with");
/** The Lead suggested only the account, so it is asked for what the project asks that one for. */
export const suggestedChanged = (accountId: Id) => (was: Agent | undefined, now: Agent | undefined): string | undefined => {
  const [before, after] = [was, now].map((one) => (one?.accountId === accountId ? one?.asks ?? {} : {}));
  return same(before, after) ? undefined : "the model or the effort that it starts with";
};
export const BRANCHES_CHANGED = "the branches that work in this project starts from";

export function pauseChanged(was: InThePause | undefined, now: InThePause | undefined): string {
  if (!now) return "that the project is not paused any more";
  if (was?.pause !== now.pause) return "that the project is paused now";
  return "what you said about this task while its project is paused";
}

/** The phases that the owner went on without. */
export const leftOut = ({ leftOut: one, phaseDetails }: Task) => one && { id: one.id, phases: phaseDetails.filter((p) => one.phaseIds.includes(p.id)).map((p) => p.name) };
/** What a tap that ends it says about it. */
export const LEFT_OUT = "which phases you went on without";

/** The result that waits for the owner's decision. Anything they write to the worker makes it outdated. */
export const undecided = ({ status, result }: Phase) =>
  (status === "result" && result && !result.decision ? { id: result.id, commit: result.commit } : undefined);

/** That somebody wrote is news, once for each plugin. That Orchard cannot tell is none. */
export function steeredChanged(was: Steered | undefined, now: Steered | undefined): string | undefined {
  const known = was?.word === "yes" ? was.plugins : [];
  return now?.word === "yes" && now.plugins.some((id) => !known.includes(id)) ? "whether somebody also wrote to this agent" : undefined;
}

/** Why the owner cannot correct the Lead's answer now. The Host refuses it for the same two reasons. */
export function whyFinal(request: HelpRequest, phase: Phase, task: Task): string | undefined {
  if (task.stage === "dropped") return "This task is dropped. To correct this answer, take the task up again first.";
  const older = phase.yes !== request.publication;
  // The work rests on the approved design by now, and no agent designs any more.
  if (phase.designs && task.design.publication) return "You approved a design since, so this can no longer be corrected here.";
  const newer = phase.designs ? "you sent another brief since" : `the ${task.designing ? "design" : "brief"} has a newer approval`;
  if (phase.status !== "done") return older ? `${newer[0]!.toUpperCase()}${newer.slice(1)}, so this can no longer be corrected here. Leave the worker a note instead.` : undefined;
  return older ? `${phase.name} is accepted and ${newer}, so this can no longer be corrected here. To change it, reopen ${phase.name} and say what should change.`
    : `${phase.name} is accepted, so this answer is final for now. To correct it, reopen ${phase.name} first.`;
}

/** The newest worker of a phase, who gets what the owner writes if it is at work. */
export const worker = ({ run, status }: Phase) => ({ generation: run?.generation ?? 0, working: status === "working" });
type Worker = ReturnType<typeof worker>;

export function workerChanged(was: Worker, now: Worker): string {
  if (was.generation !== now.generation) return now.working ? `who gets it: worker ${now.generation} is at work now` : `the worker, and ${now.generation} is the last one now`;
  return now.working ? `who gets it: worker ${now.generation} is at work` : `who gets it: worker ${now.generation} is not at work any more`;
}

/** What the next worker gets, as shown. Results of checks may still come in and change nothing. */
export const instructions = (waiting: Message[]) =>
  waiting.filter((m) => m.kind !== "check").map(({ id, kind, text }) => ({ id, kind, text }));

/** Why nothing can start on an account now. At a usage limit the owner may still try, because it can end early. */
export const notReady = ({ available, why, limit }: Account) =>
  (available || limit ? undefined : why ? plain(why) : "This account is not available.");

/** Whether a run on it uses the owner's Claude plan. Of an account whose settings Orchard could not read, nobody knows who pays. */
export const onClaudePlan = ({ kind, billed }: Account) => kind === "claude" && billed === "plan";

/** What an account costs and may do, as shown before a start. */
export type Terms = Pick<Account, "id" | "name" | "pays" | "billed" | "reach" | "budget" | "starts" | "runsAs"> & {
  /** Absent while Orchard is still asking its tool. Nobody could rely on anything until then. */
  ready?: { commandWarning?: string; available: boolean; why: string | undefined; limit: UsageLimit | undefined };
  /** A mark of who is signed in. The page never shows it. */
  signedIn?: string;
};

export const terms = ({ id, name, available, commandWarning, why, pays, billed, reach, budget, starts, runsAs, signedIn, asking, limit }: Account): Terms =>
  ({ id, name, pays, billed, reach, budget, starts, ...(runsAs !== undefined && { runsAs }), ...(signedIn !== undefined && { signedIn }), ...(asking ? {} : { ready: { available, why, limit, ...(commandWarning && { commandWarning }) } }) });

/** The account of a tap, for whoever was signed in on screen. */
export const chosenAccount = ({ id, signedIn }: Terms) => ({ accountId: id, ...(signedIn !== undefined && { signedIn }) });

/** Whether anything changed that the owner could rely on. The first answer of a tool is no such change. */
export const termsChanged = (was: Terms | undefined, now: Terms | undefined) =>
  (was && now && !was.ready ? !same(withoutAnswer(was), withoutAnswer(now)) : !same(was, now));

/** Who gets another bill now. That has to be read also before anything is written, because the word beside the field says only that there is one. */
export const billChanged = (was: Terms | undefined, now: Terms | undefined): string | undefined =>
  (was && now && was.id === now.id && was.pays !== now.pays && now.billed !== "plan" && now.billed !== "nobody" ? `what ${now.name} costs or may do` : undefined);

/** Who gets the owner's words and on what terms, as `Act` wants it, with all that the page says about it. */
export const whoGets = (account: Terms | undefined, ...more: unknown[]): string => JSON.stringify([account, ...more]);

/** What does not come from the tool itself. Who could pay stands in `pays` before it answers. */
const withoutAnswer = ({ ready: _, signedIn: __, billed: ___, ...rests }: Terms) => rests;

const withoutWho = ({ signedIn: _, runsAs: __, ...rests }: Terms) => rests;

/** With `chosen`, only that one counts: what the others cost is read when one of them is chosen. */
export function accountsChanged(was: Terms[], now: Terms[], chosen?: string): string | undefined {
  const all = [...now, ...was.filter((a) => !now.some((b) => b.id === a.id))].filter((a) => chosen === undefined || a.id === chosen);
  const changed = all.flatMap(({ id, name }) => {
    const [before, after] = [was, now].map((terms) => terms.find((a) => a.id === id));
    if (!termsChanged(before, after)) return [];
    const onlyMark = before && after && same(withoutWho(before), withoutWho(after));
    return [{ name, what: onlyMark ? "who" : "costs" }];
  });
  const [costs, people] = ["costs", "who"].map((what) => list(changed.filter((a) => a.what === what).map((a) => a.name)));
  return [costs && `what ${costs} costs or may do`, people && `who is signed in to ${people}`].filter(Boolean).join(" and ") || undefined;
}

/** Whether what they say now is news for a yes. That they passed is none. */
export const requestChecksChanged = (_: unknown, now: PhaseResult["requestChecks"]) => (now?.passed ? undefined : "what the checks of the pull request say");
