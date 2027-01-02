import type { AcceptNeed, Account, ActsThen, Check, HelpRequest, InboxItem, InitiativeState, InitiativeSummary, Message, Pack, Phase, PhaseStatus, Priority, Run, Steered, SuggestedAccept, Task, Thread, Try, Untouched, WaitsThere } from "../api/types.ts";
import { plain } from "../text/inert.ts";

// Everything Orchard says about a state, in one place, so it uses the same words everywhere.

export const phaseWord: Record<PhaseStatus, string> = {
  blocked: "Not yet",
  ready: "Ready to start",
  working: "Working",
  asks: "Has a question",
  stopped: "Stopped",
  continue: "Ready to continue",
  result: "Result ready",
  done: "Done",
  left_out: "Left out by you",
  waits: "Waiting for updates",
};

/** Nothing more happens in it, unless the owner goes back. */
export const isFinished = ({ status }: { status: PhaseStatus }): boolean => status === "done" || status === "left_out";

/** What follows a word such as "accepted" for a task that the owner went on with. Nothing if they left out no phase. */
export function withoutOf(phases: { name: string; status: PhaseStatus }[]): string {
  const left = phases.filter(({ status }) => status === "left_out");
  return left.length ? `, without ${list([...new Set(left.map(({ name }) => name))])}` : "";
}

/** What has to hold before the Lead can accept a result. */
export const needWord: Record<AcceptNeed, string> = { checks_passed: "every check passed", independent_review: "an independent review says that it is clear" };

/** Whom a workflow suggests to accept a result. */
export const suggestionWords = ({ by, needs }: SuggestedAccept): string =>
  `${by === "lead" ? "the Lead accepts" : "the Lead accepts, and you when it is unsure"}${needs.length ? `, only if ${list(needs.map((need) => needWord[need]))}` : ", without a condition"}.`;

/** What the owner let the Lead do with the result of a phase, where somebody starts it. */
export const leadAccepts = (needs: AcceptNeed[]): string =>
  `You let the Lead accept the result${needs.length ? ` if ${list(needs.map((need) => needWord[need]))}` : ", also if nothing was tried"}. If Orchard or the Lead has a doubt, it comes to you.`;

/** What an item of the inbox asks for. Only the Host knows whether the yes is to a design. */
export const itemWord = ({ kind, isDesign }: Pick<InboxItem, "kind" | "isDesign">): string => (isDesign ? "Design to approve" : stateWord[kind]);

/** What a task is at, or what it needs. */
export const stateWord: Record<InboxItem["kind"] | "on_its_way" | "dropped", string> = {
  question: "Question",
  result: "Result ready",
  stopped: "Stopped",
  continue: "Ready to continue",
  accept_brief: "Brief to send",
  // It can be the brief of a task where no agent designs.
  approve_design: "Ready to approve",
  start: "Ready to start",
  working: "Working",
  waiting: "Waiting",
  lead_answered: "The Lead answered",
  on_its_way: "Accepted, not finished yet",
  done: "Done",
  branch: "Not in your repository",
  pull_request: "Pull request not finished",
  wish: "Pull request asked for",
  to_open: "Pull request to open",
  to_merge: "Ready to merge",
  to_settle: "Merged or not",
  rollout: "Flag waits for you",
  action: "Something to send",
  news: "Updates",
  dropped: "Dropped",
};

export const priorityWord: Record<Priority, string> = { urgent: "Urgent", high: "High", normal: "Normal", low: "Low" };

/** Whether an ended run that Orchard still cleans up may wait out of sight. Failure, lost contact, or a question stays in sight. */
export const endingMayWait = (ending: Run["ending"]): boolean =>
  ending !== "failed" && ending !== "lost" && ending !== "asked";

export type ThreadStanding = Pick<Thread, "place" | "status" | "waits" | "isEnding" | "unread" | "back"> & { run?: Pick<Thread["run"], "closing" | "ending"> };
export const threadLabel = { yours: "Open", working: "Working", waiting: "Waiting", snoozed: "Snoozed", settled: "Settled", needs: "Needs you" };

/** Reading an answer or seeing a returned thread never changes what its agent is doing. */
export function threadState({ place, status, waits, isEnding, run }: ThreadStanding, needs = false): keyof typeof threadLabel {
  if (waits !== undefined || needs) return "needs";
  if (place === "working" || status === "working") return "working";
  if (place === "snoozed" || place === "settled") return place;
  if ((place as string) === "waiting" || (isEnding || run?.closing === true) && endingMayWait(run?.ending)) return "waiting";
  return "yours";
}

/** The sidebar already names the folded groups. Chips and tabs give the full state. */
export function threadWord(thread: ThreadStanding, state = threadState(thread), full = false): string | undefined {
  const news: string[] = [];
  if (thread.unread) news.push("New answer");
  if (thread.back !== undefined) news.push("Back from a snooze");
  const word = thread.waits !== undefined ? "Your message waits" : threadLabel[state];
  const named = full || state === "needs" || state === "working" || state === "waiting" && !news.length;
  const [first, ...rest] = named ? [word, ...news] : news;
  return first ? [first, ...rest.map((one) => one.toLowerCase())].join(", ") : undefined;
}

const INITIATIVE: Record<InitiativeState, string> = {
  empty: "No tasks yet",
  under_way: "Under way",
  asks: "Is it complete?",
  open_again: "Open again",
  completing: "Being completed",
  completed: "Complete",
};
/** One without a task is empty, and so is one whose tasks were all dropped. */
export const initiativeWord = ({ state, tasks }: Pick<InitiativeSummary, "state" | "tasks">): string =>
  (state === "empty" && tasks.length > 0 ? "Everything in it was dropped" : INITIATIVE[state]);

/** What the status means for the owner: act, watch, wait or nothing. */
export const phaseTone: Record<PhaseStatus, "act" | "live" | "wait" | "done"> = {
  blocked: "wait",
  ready: "act",
  working: "live",
  asks: "act",
  stopped: "act",
  continue: "act",
  result: "act",
  done: "done",
  left_out: "wait",
  waits: "wait",
};

export const checkWord: Record<Check["state"], string> = {
  waiting: "Not run yet",
  running: "Running",
  pass: "Passed",
  fail: "Failed",
  cancelled: "Cancelled",
  skipped: "Skipped",
  unknown: "Result unknown",
};

/** A name in quotes that nothing in it can end, or its rest would stand there as Orchard's own words. It changes what it quotes, so it is not for a text on which the owner decides. */
export const quoted = (name: string): string => `“${name.replace(/["“”„‟«»＂″❝❞〝〞ˮ]/g, "'")}”`;

/** Whose words a pack is made of. */
export const packFrom: Record<Pack["from"], string> = {
  orchard: "Comes with Orchard",
  bundle: "From the bundle",
  folder: "From your folder",
};

export const messageWord: Record<Message["kind"], string> = {
  decision: "Your decision",
  interpretation: "The Lead’s reading, not your decision",
  note: "Your note",
  check: "Check result",
  design: "Brief change",
  question: "A worker’s question",
  artifact: "Artifact update",
};

export const requestWord: Record<HelpRequest["kind"], string> = {
  clarification: "Asks what was meant",
  decision: "Needs a decision",
  permission: "Asks for permission",
  dependency: "Needs something else first",
  environment: "Needs its setup fixed",
  failure: "Something failed",
};

/** The same once it is answered or closed, so that nothing sounds as if it still waited. */
export const askedWord: Record<HelpRequest["kind"], string> = {
  clarification: "Asked what was meant",
  decision: "Asked for a decision",
  permission: "Asked for permission",
  dependency: "Needed something else first",
  environment: "Needed its setup fixed",
  failure: "Something failed",
};

export const budgetWord: Record<Account["budget"], string> = {
  not_set: "No budget chosen",
  no_limit: "No limit, chosen by you",
  left: "Within budget",
  spent: "Budget used up",
};

const endingWord: Record<NonNullable<Run["ending"]>, string> = {
  finished: "Finished",
  asked: "Ended with a question",
  stopped: "Stopped",
  failed: "Failed",
  lost: "Lost contact",
};

const endedWord: Record<NonNullable<Run["ending"]>, string> = {
  finished: "finished",
  asked: "ended with a question",
  stopped: "was stopped",
  failed: "failed",
  lost: "lost contact",
};

/**
 * The owner or Orchard stopped it, and Orchard still cleans up. Something of it may work on. Or it is gone and only its edits are not kept yet. So the words for it say neither.
 */
export const isStopping = ({ ending, closing }: Run) => ending === "stopped" && closing === true;

/** Whether something went wrong. A plan that is used up is no failure of the work. */
export const hasFailed = ({ ending, atLimit }: Run) => ending === "failed" && !atLimit;

/** The owner interrupted it, and its agent goes on by itself in a moment. */
export const isGoingOn = (run: Run | undefined) => run?.interrupted?.goesOn === true;
export const GOES_ON_SOON = "It goes on with your words as soon as its end is confirmed.";
/** What came of the owner's interrupt of this run, if no other run began with that. */
export const afterInterrupt = ({ interrupted }: Run) => interrupted && (interrupted.goesOn ? interrupted.why ?? GOES_ON_SOON : `It did not go on. ${interrupted.why ?? ""}`.trim());

/** Completes "The last worker …". */
export const howItEnded = (run: Run) => (isStopping(run) ? "was told to stop" : run.atLimit ? "reached the limit of its account" : run.ending ? endedWord[run.ending] : "ended");

export function runWord(run: Run): string {
  if (!run.endedAt) return "Working now";
  if (isStopping(run)) return "Told to stop";
  if (run.atLimit) return "Reached the limit of its account";
  return run.ending ? endingWord[run.ending] : "Ended";
}

/** What works on an account, whatever the owner called it. Not for one of a plugin: there `kind` says who paid, and nobody knows the tool. */
export const toolWord: Record<Account["kind"], string> = {
  codex: "Codex", claude: "Claude Code", antigravity: "Antigravity", stand_in: "The stand-in",
};

/** Which model worked. Never a guess: a tool can be asked for one and use another. */
export function modelWord({ models, asks }: Run): string | undefined {
  const names = (answered: boolean) => (models ?? []).filter((one) => one.answered === answered).map((one) => one.name);
  const [worked, asked] = [names(true), names(false)];
  const row = (all: string[]) => all.join(", then ");
  if (worked.length) {
    const others = asked.filter((name) => !worked.includes(name));
    return others.length ? `Asked for the model ${row(others)}, but ${row(worked)} answered` : `Model: ${row(worked)}`;
  }
  // What a tool names is more exact than the short name that the owner chose.
  if (!asked.length && asks?.model !== undefined) asked.push(asks.model);
  if (asked.length) return `Asked for the model ${row(asked)}. Nobody said which one answered`;
  return models && "Model not known";
}

/** Nothing more comes into its log. The last lines of an agent can still be on their way once it ended. */
export const isOver = (run: Run) => run.endedAt !== undefined && !run.closing;

export const isRunning = (phase: Phase) => phase.run !== undefined && phase.run.endedAt === undefined;

/** The one that the newest run belongs to. Only the Host knows that. */
export const currentTry = ({ tries }: Phase): Try | undefined => tries?.all.find(({ generation }) => generation === tries.now);

export const accountName = (accounts: Account[] | undefined, id: string) =>
  accounts?.find((a) => a.id === id)?.name ?? id;

export const short = (commit: string) => plain(commit).slice(0, 7);

export function list(items: string[]): string {
  return items.length < 2 ? (items[0] ?? "") : `${items.slice(0, -1).join(", ")} and ${items.at(-1)}`;
}

/** The Host names the task and decides what its rule allows with these exact words. */
export function actsThen(all: ActsThen[]): string {
  return [...new Set(all.map(({ decision, title, waitsForLink }) => waitsForLink
    ? `${title} asks you first because of an unconfirmed link. Without that link, your rule can merge this by itself.`
    : decision ?? title))].join(" ");
}

/** Whether something can happen by itself that the owner did not read. One less is no news to whoever said yes to it. */
export const actsMore = (read: ActsThen[], now: ActsThen[]): boolean =>
  now.some(({ action, shown, who, permission, taskId, decision, asks, asksToMerge }) => !read.some((one) => one.action === action && one.shown === shown && one.who === who && one.permission === permission && one.taskId === taskId && one.decision === decision && (asks || (!one.asks && (!one.asksToMerge || asksToMerge)))));

/** Whether somebody else wrote to the agents of a result, which a plugin could let them do. No more than that: it says nothing about another session that changed the same files. */
export function steeredSays({ word, products }: Steered): string {
  const says = { yes: "Somebody also wrote", unknown: "Orchard cannot tell whether somebody also wrote" }[word];
  return `${says} to this agent in ${word === "yes" ? list(products) : products.join(" or ")}.`;
}

/** What nobody has written yet in a brief or a design. Only a remark: whoever approves it may want it like that. */
export const stillTemplate = ({ sections, all }: Untouched, word: "brief" | "design" = "brief") => (all ? `This ${word} is still the template. The agent gets it as it is.`
  : sections.length === 1 ? `${sections[0]} still has the words of the template. The agent gets it as it is.`
  : `${list(sections)} still have the words of the template. The agent gets them as they are.`);

/** One command for a shell on a Mac or Linux, word for word. */
export const inShell = (words: string[]) => words.map((word) => (/^[\w@%+=:,./-]+$/.test(word) ? word : `'${word.replaceAll("'", `'\\''`)}'`)).join(" ");

export const count = (n: number, one: string, many = one + "s") => `${n} ${n === 1 ? one : many}`;

/**
 * Beside a start: what a no leads to, and how many runs that can be. `change` names the phases whose checks count, and is
 * empty if none of them is part of this. With `each` it is about several tasks.
 */
export function triesSay({ tries, runs, change, each }: { tries: number; runs: number; change: string[]; each?: "task" | "change" | undefined }): string {
  const when = change.length ? `If a check of ${change.join(" or ")} fails, or an agent ends without a result,` : "If an agent ends without a result,";
  if (tries === 0) return `${when} it waits for you`;
  return `${when} Orchard sends the work back by itself, ${tries === 1 ? "once" : `${tries} times`} at most${each ? ` in each ${each}` : ""}. So up to ${runs} runs`;
}

/** The phase whose checks count for this. An earlier one can leave a failing test on purpose. */
export const lastToChange = <T extends { readOnly: boolean }>(phases: T[]): T | undefined => phases.findLast(({ readOnly }) => !readOnly);

/** What a phase of a flat list is called. */
export const UNNAMED = "Build";

/** What the agent of these steps does with the task, beside its name. A phase with another name can change files only to save a document. */
export const whatItDoes = (task: Pick<Task, "review">, steps: (Pick<Phase, "readOnly" | "designs" | "partOf"> & { review?: boolean })[]): string =>
  steps.some(({ readOnly, partOf = UNNAMED }) => !readOnly && partOf === UNNAMED) ? "Builds it" : steps.some(({ designs, review }) => designs && !review) ? "Designs it" : task.review || (steps.length > 0 && steps.every(({ review }) => review)) ? "Reviews it" : "Works on it";

/** Every one of several. Nobody says "all 2". */
export const every = (n: number) => (n === 2 ? "both" : `all ${n}`);

/** What waits in a paused project. A worker with a question comes first, because only an answer lets it go on. */
export function waitsThere({ questions, others }: Pick<WaitsThere, "questions" | "others">): string {
  const waits = (n: number, what: string) => `${count(n, what)} ${n === 1 ? "waits" : "wait"}`;
  const asks = questions && `${waits(questions, "worker")} for your answer`;
  return asks ? asks + (others ? `, and ${waits(others, "other thing")}` : "") : waits(others, "thing");
}

/**
 * How long a tool has been silent for sure, in milliseconds. The runner reports signs every 5 seconds and the Host
 * tells an open page once a minute, so the last sign can be that much newer than the page knows.
 */
export const sureSilence = (lastSign: string, now: number): number => now - Date.parse(lastSign) - 65_000;

/** The words for it, once it is worth some. */
export function silence(sure: number): string | undefined {
  const minutes = Math.floor(sure / 60_000);
  if (!(minutes >= 5)) return undefined;
  return minutes < 60 ? count(minutes, "minute") : count(Math.floor(minutes / 60), "hour");
}

/** How long something waits or runs, in the largest unit that fits. */
export function howLong(since: string, now = Date.now()): string {
  const minutes = Math.floor((now - Date.parse(since)) / 60_000);
  if (Number.isNaN(minutes)) return "";
  return minutes < 1 ? "now" : minutes < 60 ? `${minutes} min` : minutes < 48 * 60 ? `${Math.floor(minutes / 60)} h` : `${Math.floor(minutes / 60 / 24)} days`;
}

/** How this browser's language writes the time. */
export const usualHours = (): 12 | 24 =>
  (new Intl.DateTimeFormat(undefined, { hour: "numeric" }).resolvedOptions().hourCycle?.startsWith("h1") ? 12 : 24);

/** The names in a calendar: a month with its year, the head of a column, and a day for whoever cannot see its place. */
export const monthName = (at: Date): string => at.toLocaleDateString(undefined, { month: "long", year: "numeric" });
export const weekday = (at: Date): string => at.toLocaleDateString(undefined, { weekday: "short" });
export const dayName = (at: Date): string => at.toLocaleDateString(undefined, { weekday: "long", day: "numeric", month: "long", year: "numeric" });

/** Only the time of day. */
export const clockOnly = (at: Date, hours: 12 | 24 = usualHours()): string => at.toLocaleTimeString(undefined, hours === 12
  ? { hour: "numeric", minute: "2-digit", hourCycle: "h12" } : { hour: "2-digit", minute: "2-digit", hourCycle: "h23" });

/** A component takes `useClock` instead, which knows what the owner chose. */
export function clock(at: string | Date, hours: 12 | 24 = usualHours(), now = new Date()): string {
  const date = new Date(at);
  if (Number.isNaN(date.getTime())) return "at an unknown time";
  const time = clockOnly(date, hours);
  if (date.toDateString() === now.toDateString()) return time;
  const day = date.toLocaleDateString(undefined, { day: "numeric", month: "short" });
  return `${day}, ${time}`;
}

/** The same where there is little room: the time of today, or else only the day. */
export function shortly(at: string | Date, hours: 12 | 24 = usualHours(), now = new Date()): string {
  const date = new Date(at);
  return Number.isNaN(date.getTime()) || date.toDateString() === now.toDateString() ? clock(date, hours, now)
    : date.toLocaleDateString(undefined, { day: "numeric", month: "short" });
}

/** The same to the second, with its day. */
export function exactly(at: string, hours: 12 | 24 = usualHours()): string | undefined {
  const date = new Date(at);
  return Number.isNaN(date.getTime()) ? undefined
    : date.toLocaleString(undefined, { weekday: "long", day: "numeric", month: "long", year: "numeric", hour: "2-digit", minute: "2-digit", second: "2-digit", hourCycle: hours === 12 ? "h12" : "h23" });
}

/** A day such as 2027-01-30, which is the same day wherever one is. */
export function dayOf(day: string): string {
  const [year = 0, month = 0, date = 0] = day.split("-").map(Number);
  return new Date(year, month - 1, date).toLocaleDateString(undefined, { day: "numeric", month: "long", year: "numeric" });
}

/** Splits a typed command into a program and its arguments. Quotes group words. No shell runs it. */
export function splitCommand(line: string): string[] {
  const out: string[] = [];
  let word: string | undefined;
  let quote = "";
  for (const char of line) {
    if (quote) {
      if (char === quote) quote = "";
      else word += char;
    } else if (char === '"' || char === "'") {
      quote = char;
      word ??= "";
    } else if (/\s/.test(char)) {
      if (word !== undefined) out.push(word);
      word = undefined;
    } else word = (word ?? "") + char;
  }
  if (word !== undefined) out.push(word);
  return out;
}

/** Writes a command so that `splitCommand` reads the same words again. */
export function joinCommand(words: string[]): string {
  return words.map((word) => (
    word && !/[\s'"]/.test(word) ? word
    : !word.includes("'") ? `'${word}'`
    : !word.includes('"') ? `"${word}"`
    : `'${word.split("'").join(`'"'"'`)}'`
  )).join(" ");
}

/** The Host's own words for a text that it would refuse, and counted as it does. */
/** How long something took, in words short enough for a line of a list. */
export function took(ms: number): string {
  const s = Math.max(0, Math.round(ms / 1000));
  if (s < 60) return `${s} sec`;
  const min = Math.round(s / 60);
  return min < 60 ? `${min} min` : `${Math.floor(min / 60)} h${min % 60 ? ` ${min % 60} min` : ""}`;
}

export const tooLong = (what: string, text: string, most: number): string | undefined =>
  text.length > most ? `${what} has ${text.length} characters. At most ${most} are possible.` : undefined;

/** Beside a step of a workflow. A step without it is for the agent that its phase has already. */
export const NEW_AGENT = "New agent";

/** For whoever writes a design. A check that passes says nothing about these, so somebody has to try them. */
export const ONLY_YOU = "Checks run in a closed room. They reach neither the internet nor programs that run outside it. So write under Acceptance what only you can try, for example what needs a browser and a server, a device or an account.";

/** As the Host counts them, a thousand to each step. */
export function sayBytes(bytes: number): string {
  const [MB, GB] = [1e6, 1e9];
  if (bytes < MB) return "less than 1 MB";
  if (Math.round(bytes / MB) < 1000) return `${Math.round(bytes / MB)} MB`;
  return bytes < 10 * GB ? `${(bytes / GB).toFixed(1)} GB` : `${Math.round(bytes / GB)} GB`;
}

const WHOLE = new Intl.NumberFormat("en");
export const tokenCount = (total: string) => WHOLE.format(BigInt(total));
const SHORT = new Intl.NumberFormat("en", { notation: "compact", maximumFractionDigits: 1 });
const FULL = new Intl.NumberFormat("en", { maximumSignificantDigits: 6 });
export const sayNumber = (value: number): string => FULL.format(value);
/** All numbers of one axis in one style. */
export const sayTicks = (ticks: number[]): string[] => ticks.map((tick) => (ticks.some((one) => Math.abs(one) >= 10_000) ? SHORT : FULL).format(tick));
