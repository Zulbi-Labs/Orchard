import type { Account, Answer, Continues, HelpRequest, MoreAnswer, Phase, Project, Task } from "../api/types.ts";
import { same, useShown, type Names } from "../ui/shown.ts";
import { list } from "../ui/words.ts";
import { accountsChanged, BRANCHES_CHANGED, branchesOf, chosenAccount, pauseChanged, pauseFor, terms, undecided, worker, workerChanged } from "./facts.ts";

// What an answer rests on, what follows it, and what is sent, wherever the owner taps it.

/** Everything of a question that an answer, or giving it to someone else, rests on. */
export const wording = (r: HelpRequest) => ({
  version: r.version, publication: r.publication, revision: r.revision, state: r.state, with: r.with,
  ask: r.ask, situation: r.situation, scope: r.requestedScope, note: r.leadNote, because: r.ownerBecause, suggestion: r.recommendation, otherwise: r.safeDefault,
  options: r.options, original: r.original, answer: r.answer?.at,
});
type Wording = ReturnType<typeof wording>;

/** The version goes up with every change, so say which one it was. */
export function questionChanged(was: Wording, now: Wording): string {
  const same = (...keys: (keyof Wording)[]) => keys.every((key) => JSON.stringify(was[key]) === JSON.stringify(now[key]));
  return !same("ask", "situation", "scope", "note", "because", "otherwise", "options", "original") ? "the words of the question"
    : !same("suggestion") ? "what is suggested"
    : !same("with", "state") ? "who the question is with"
    : "the question";
}

/** All that one agent asked at once, in its order. */
export const askedWith = ({ phaseId, generation }: HelpRequest, { requests }: Pick<Task, "requests">): HelpRequest[] =>
  requests.filter((one) => one.phaseId === phaseId && one.generation === generation);

/** Of several questions it says which ones, by the numbers that stand before them. */
function questionsChanged(was: Asks[], now: Asks[]): string {
  if (now.length === 1 && was.length === 1) return questionChanged(was[0]!, now[0]!);
  return list(now.flatMap((one, i) => (same(was[i], one) ? [] : `question ${i + 1}`)));
}

/**
 * What follows an answer, or a result that is sent back. It `continues` only the run that this is from, for whomever that
 * worked. `older` is for another one, `asks` leaves the next start to the owner, and until everything `loads`, nobody knows
 * who would pay. Nothing starts on the account of a plugin any more, so there the owner chooses another one.
 */
export function goesOn(from: number, { run, status }: Phase, account: Account | undefined, loaded: boolean): "continues" | "loads" | "older" | "asks" {
  if (!run || status === "working" || run.generation !== from) return "older";
  if (!loaded) return "loads";
  if (!account || account.plugin !== undefined) return "asks";
  // A tool that names nobody at the moment is asked again before the start. One that never does says so.
  const same = account.signedIn === undefined ? run.signedIn !== undefined || account.runsAs !== undefined : run.signedIn === account.signedIn;
  return same ? "continues" : "asks";
}

/** What letting the last worker of this phase go on rests on, beside the words that it gets. */
export function factsToGoOn(phase: Phase, task: Task, project: Project | undefined, accounts: Account[] | undefined) {
  const { run } = phase;
  const account = accounts?.find(({ id }) => id === run?.accountId);
  // Before the project is there, nobody knows whether a pause holds it or which branches it goes on from.
  const loaded = accounts !== undefined && project !== undefined;
  return {
    warning: project?.limits?.warning, run: run && { accountId: run.accountId, ...(run.asks && { asks: run.asks }) }, plan: task.plan.version, account: account && terms(account),
    newest: task.design.latest.number, without: phase.startsWithout?.says, pause: loaded ? { now: pauseFor(project, task) } : undefined, from: loaded ? branchesOf(project) : undefined,
  };
}
type ToGoOn = ReturnType<typeof factsToGoOn>;

/** Without `goes` the tap lets nobody go on, so only who made it counts. */
export const namesToGoOn = (goes: boolean, word: string): Names<ToGoOn> => ({
  warning: () => (goes ? "the project’s token limit" : undefined), run: "the last worker", plan: () => (goes ? "what this task waits for" : undefined),
  account: (was, now) => (goes && was && now ? accountsChanged([was], [now]) : undefined),
  newest: () => (goes ? `the newest revision of the ${word}` : undefined), without: (_, now) => (goes && now !== undefined ? "which merged code it may not get" : undefined),
  pause: (was, now) => (goes && was && now ? pauseChanged(was.now, now.now) : undefined),
  from: (was, now) => (goes && was && now ? BRANCHES_CHANGED : undefined),
});

/** The same tap lets the worker go on. */
export const continuing = ({ run, account, plan, newest, without, pause, from, warning }: ToGoOn): { continues: Continues } | undefined =>
  (run && account && from && { continues: { ...(warning && { warning }), ...run, ...chosenAccount(account), plan, newest, ...(without !== undefined && { without }), ...pause?.now, ...from } });

/** What became of the phase that the tap let go on. */
export function wentOn(now: Task, { id, name }: Phase): string {
  const goes = now.phaseDetails.find((p) => p.id === id)?.goesOn;
  return goes?.stuck ? `${name} waits: ${goes.stuck}` : goes && !goes.holds ? goes.says : `${name} goes on.`;
}

export interface Answered {
  /** What the owner reads: all that the agent asked at once. */
  asked: HelpRequest[];
  /** Which of them the tap answers. */
  answers: string[];
  phase: Phase;
  task: Task;
  project: Project | undefined;
  accounts: Account[] | undefined;
  /** Whether it takes the place of an answer of the Lead. That makes a result that waits outdated. */
  replaces?: boolean;
}

/** Whether somebody `receives` the answer at once or with their first start, and else who goes on after it. It `waits` for the other questions that stay open, and `later` says what follows the last of them. */
export function follows({ asked, answers, phase, task, project, accounts }: Answered) {
  const account = accounts?.find((a) => a.id === phase.run?.accountId);
  // Before the project is there, nobody knows whether a pause holds it or which branches it goes on from.
  const next = goesOn(asked[0]!.generation, phase, account, accounts !== undefined && project !== undefined);
  const waits = next !== "older" && task.requests.some((one) => one.phaseId === phase.id && one.state === "open" && !answers.includes(one.id));
  return { account, next: waits ? "waits" as const : next, later: next, receives: worker(phase).working || !phase.run };
}
export type Next = ReturnType<typeof follows>["next"];

const asks = (request: HelpRequest) => ({ id: request.id, ...wording(request) });
type Asks = ReturnType<typeof asks>;

function factsOf(of: Answered) {
  const { asked, phase, task, project, accounts } = of;
  const { run } = phase;
  const { account } = follows(of);
  const loaded = accounts !== undefined && project !== undefined;
  return {
    questions: asked.map(asks), receiver: worker(phase), outdates: undecided(phase), plan: task.plan.version, newest: task.design.latest.number, without: phase.startsWithout?.says,
    warning: project?.limits?.warning, run: run && { accountId: run.accountId, ...(run.asks && { asks: run.asks }) }, account: account && terms(account), pause: loaded ? { now: pauseFor(project, task) } : undefined, from: loaded ? branchesOf(project) : undefined,
  };
}
export type Facts = ReturnType<typeof factsOf>;

/** What the owner had read before a tap of their own on some of these questions, which begins the button anew. */
export interface ReadBefore { facts: Facts; own: readonly string[] }

/** What they did themselves is no news. Whatever else came with it, or was news already, still is. */
export const stillRead = ({ facts, own }: ReadBefore, now: Facts): Facts => ({
  ...facts, outdates: now.outdates, questions: now.questions.map((one) => (own.includes(one.id) ? one : facts.questions.find(({ id }) => id === one.id) ?? one)),
});

/** What the tap rests on. Without anything to answer nothing can be tapped. */
export function useAnswering(of: Answered | undefined, before?: ReadBefore) {
  const { next, receives } = of ? follows(of) : { next: "older", receives: true };
  const now = of && factsOf(of);
  return useShown(now, {
    warning: () => (next === "continues" ? "the project’s token limit" : undefined), questions: questionsChanged, receiver: workerChanged, outdates: () => (of?.replaces ? "the result that waits for you" : undefined), run: "the last worker",
    // One at work gets the answer, whatever it costs and waits for.
    plan: (_, now) => (receives ? undefined : now === undefined ? undefined : "what this task waits for"),
    newest: () => (next === "continues" ? "the newest revision" : undefined),
    without: (_, now) => (receives || now === undefined ? undefined : "which merged code it may not get"),
    pause: (was, now) => (next !== "continues" || !was || !now ? undefined : pauseChanged(was.now, now.now)),
    from: (was, now) => (next === "continues" && was && now ? BRANCHES_CHANGED : undefined),
    account: (was, now) => (receives || !was || !now ? undefined : accountsChanged([was], [now])),
  }, now && before && stillRead(before, now));
}

/** What the owner says to one question. Without a `wording` it is about the newest one. */
export interface Said extends Pick<MoreAnswer, "wording" | "responseId" | "note"> { id: string }

/**
 * One tap answers one question or several, and all of them or none. Everything else that it sends is from what was read. With
 * `continues` the same tap lets the worker go on.
 */
export function answering({ questions, receiver, outdates, run, plan, newest, without, account, pause, from, warning }: Facts, next: Next, said: [Said, ...Said[]], replaces = false): Omit<Answer, "requestId"> {
  const [first, ...more] = said.map(({ id, ...says }) => {
    const { version, publication } = questions.find((one) => one.id === id)!;
    return { id, says: { version, publication, ...says } };
  });
  return {
    ...first!.says, ...receiver, ...(more.length > 0 && { more: more.map(({ id, says }) => ({ questionId: id, ...says })) }), ...(replaces && outdates && { outdates: outdates.id }),
    ...(next === "continues" && continuing({ run, account, plan, newest, without, pause, from, warning })),
  };
}
