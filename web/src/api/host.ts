import { eventReader } from "./events.ts";
import { ANSWER, inOf, isTap, isWish, keptNowhere, partsOf, startOf, turnOf, WISH_IN, wordsOf, type Kept, type Parts, type Whose, type Written } from "./kept.ts";
import { inMemory, type Keep } from "./key.ts";
import { knowsAll, typeAt } from "./known.ts";
import { read } from "./paths.ts";
import type { Artifact, ArtifactSummary, Command, LogLine, LookAtRule, Project, Refusal, RuleLook, Session } from "./types.ts";

/** The path of a read, with the type of its answer. */
export type Read<T> = string & { readonly answer?: T };

export interface Loaded<T> {
  value?: T;
  refusal?: Refusal;
  /** Newer lines of this log are still on their way. */
  behind?: boolean;
}

export type Outcome<T> =
  | { kind: "done"; value: T }
  | { kind: "refused"; refusal: Refusal }
  /** The Host did not answer, so nobody can say yet whether it acted. */
  | { kind: "unknown" }
  /** Not sent: the same tap is already on its way, or Orchard is offline. */
  | { kind: "ignored" };

export type Phase =
  | { kind: "opening" }
  | { kind: "unreachable" }
  /**
   * `ended` says that it did not end here: by itself, or because the owner signed out in another tab.
   * `problem` says why the last code did not sign the owner in, also one from a link.
   */
  | { kind: "signed_out"; ended?: "itself" | "elsewhere"; problem?: string }
  /** `session` tells one session from the next, so nothing on screen can outlive its own. */
  | { kind: "signed_in"; owner: string; session: number; demo: boolean };

export interface Status {
  phase: Phase;
  /**
   * False from the moment the event stream is gone until it is back and everything on screen was
   * loaded again. Actions are off meanwhile and are never kept for later.
   */
  online: boolean;
  /** When the Host last answered, once everything on screen was loaded. */
  heardAt?: Date;
  /** When the page last found that it cannot reach the Host. Without it, a page that is not online only loads for the first time. */
  failedAt?: Date;
  /**
   * This page is older than its session, and waits with loading again because the owner is writing something. Or the
   * Host said something that this page does not know, and then the owner loads it, because loading may not help.
   */
  old?: boolean;
}

interface Entry {
  users: number;
  /** The load on its way. Says whether the Host answered. */
  loading?: Promise<boolean>;
  /** The last load ended without an answer, so what is here is from before it. */
  unanswered?: boolean;
  /** Something changed while loading, so the answer may already be old. */
  again: boolean;
  /** Goes up when answers on their way must not be shown any more. */
  round: number;
  /** How many changes of the owner's went out before it was asked for what is here. */
  after: number;
  loaded: Loaded<unknown>;
}

/**
 * The owner signed out of this session. It has the page's half of the key, which every tab can read in the browser anyway, so
 * that a word that comes late never ends a newer one. What was written in a session that `began` later stays too.
 */
interface Left { left: string; began: number | undefined; demo: boolean }

interface Options {
  fetch?: typeof fetch;
  wait?: (ms: number) => Promise<void>;
  newId?: () => string;
  now?: () => Date;
  /** How long the Host may stay silent, in milliseconds, before it counts as gone. */
  silence?: number;
  /** The same for a change that makes the Host ask GitHub several things first. The event stream says whether the Host is there. */
  patience?: number;
  /** The same for a change that makes the Host copy a repository first. It gives that ten minutes itself. */
  copying?: number;
  /** Reaches the other tabs. It carries that a session began, `Left`, or that the browser forgot the words for something new. */
  tabs?: Pick<BroadcastChannel, "postMessage" | "onmessage">;
  /** Loads the page again, from the Host that runs now. */
  renew?: () => void;
  /** Where the page's half of the sign-in stays while no page is open. */
  keep?: Keep;
  /** Where the words for a new task stay while no page is open. */
  words?: Kept;
  /** The same for begun answers to workers. */
  answers?: Kept;
}

const NOTHING: Loaded<never> = {};

export const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

/** The key of a session that began in another tab comes some milliseconds after the news of it, or never, if the browser keeps none. */
const KEY_COMES = 1000;
const NOT_IN: Outcome<never> = { kind: "refused", refusal: { error: "signed_out", message: "That code did not work." } };
/** So that a day of looking at results does not fill the memory. */
const MOST_FILES = 40;

/**
 * Several reads that only make sense together. It has a value once all of them have one. Until then it
 * says what a refused one says, also while others are on their way, and otherwise nothing.
 */
export function together<T extends object>(reads: { [Name in keyof T]: Loaded<T[Name]> }): Loaded<T> {
  const all = Object.entries(reads) as [string, Loaded<unknown>][];
  const refusal = all.find(([, { value, refusal }]) => value === undefined && refusal)?.[1].refusal;
  if (refusal) return { refusal };
  return all.some(([, { value }]) => value === undefined) ? NOTHING : { value: Object.fromEntries(all.map(([name, { value }]) => [name, value])) as T };
}
const isLog = (path: string) => path.endsWith("/log");
/** The Host asks GitHub for it each time, so what happens in Orchard loads it no second time. Its page asks for that. */
const asksOutside = (path: string) => path.includes("/diff?") || /\/(pull-request(\/finish|\?(link|result)=.*)?|may-create|may-draft)$/.test(path);

/**
 * A look at somebody else's pull request can take a minute, and the Host keeps only the last one of a project. So once
 * there is an answer, only the owner has it look again. Nothing in Orchard changes what it says.
 */
const isLook = (path: string) => /\/pull-request\?link=|\/artifacts\/(find|[^/]+\/diff)\?/.test(path);

/** What one line of a log holds never changes. */
const isLine = (path: string) => /\/log\/\d+$/.test(path);

/** It waits for the program of an artifact type, which has a minute, and then maybe for the next look. */
const runsKind = (path: string) => path.endsWith("/decide-changes") || /^\/api\/artifacts(\/[^/]+\/(act|look|confirm-merge|review-merge))?$/.test(path);

/** The Host may have to ask a tool first, and that one can hang. */
const asksTool = (path: string) => path.startsWith("/api/step-plan?") || /^\/api\/accounts\/[^/]+\/models$/.test(path);

function withoutCounts<T extends ArtifactSummary>(artifact: T, sections: string[]): T {
  const counts = { ...artifact.reviewCounts };
  if (sections.includes("checks")) {
    delete counts.failed;
    delete counts.waiting;
    delete counts.stopped;
    delete counts.running;
    delete counts.passed;
  }
  if (sections.includes("votes")) {
    delete counts.approved;
    delete counts.opposed;
  }
  return { ...artifact, reviewCounts: counts };
}

export function withoutSections(artifact: Artifact, sections?: string[]): Artifact {
  if (!sections?.length) return artifact;
  const next = withoutCounts(artifact, sections);
  let parts: Record<string, unknown> = {};
  try { parts = JSON.parse(artifact.details ?? "{}").parts ?? {}; } catch { /* Unreadable evidence stays hidden. */ }
  for (const name of sections) parts[name] = { status: "denied" };
  next.details = JSON.stringify({ parts });
  if (sections.includes("discussion")) {
    next.entries = artifact.entries.filter((entry) => entry.reviewRequested);
    next.reviewEntries = next.entries.filter(({ id }) => artifact.reviewEntries?.includes(id)).map(({ id }) => id);
    next.news = artifact.news.filter(({ entry }) => !entry || entry.reviewRequested);
  }
  return next;
}

/**
 * The only connection to the Host and the only place that holds what it said. Everything on
 * screen comes from here, and all of it is dropped when the session ends.
 */
export class Host {
  #fetch: typeof fetch;
  #wait: (ms: number) => Promise<void>;
  #newId: () => string;
  #now: () => Date;
  #silence: number;
  #patience: number;
  #copying: number;
  #tabs: Options["tabs"];
  #renew: Options["renew"];
  #keep: Keep;

  /** How far the Host's clock is ahead of this device's, in milliseconds. Known from its last answer. */
  #ahead: number | undefined;
  #status: Status = { phase: { kind: "opening" }, online: false };
  /** The page's half of the sign-in. Goes along with every request. */
  #key: string | undefined;
  #entries = new Map<string, Entry>();
  #listeners = new Set<(news: boolean) => void>();
  #drafts = new Map<string, Written>();
  /** Whose drafts these are, and in which session this page is, or was. */
  #whose: (Whose & { began: number | undefined }) | undefined;
  #words: Kept;
  #answers: Kept;
  /**
   * Whether the page was here before the next session. Orchard may have been updated meanwhile, because
   * that ends every session. So the page is loaded again instead of going on with its old script.
   */
  #old = false;
  /** What evidence shows, by the number of the file. Its bytes never change, so each is asked for once. */
  #files = new Map<number, Promise<Blob | undefined>>();
  /** Changes on their way, by address. */
  #busy = new Set<string>();
  /** What goes out with them, as it was. */
  #going = new Map<string, object>();
  /** The tap at "Sign out" that is on its way. */
  #leaving: Promise<unknown> | undefined;
  /** The key that it went out with last, if its answer was lost, until the page knows whether that session is still there. */
  #wished: string | undefined;
  /** The owner wrote on after that. What this page shows stays on it then, though the browser forgets it if they are signed out after all. */
  #stays = false;
  /** Called once this page can read the key that another tab kept. */
  #keyComes: (() => void) | undefined;
  /** The IDs of those changes. Whoever finds another one here was let go, see `happened`. */
  #tries = new Map<string, string>();
  /** Taps whose result is unknown. Repeating one sends the same ID. `sent` is the body as it was. */
  #unsure = new Map<string, { body: string; requestId: string; sent: object }>();
  /** How many changes the owner sent, and up to which of them everything on screen was loaded again. */
  #changes = 0;
  #renewed = 0;
  #news = 0;
  /** Aborted when the session ends. Its identity also tells old answers from new ones. */
  #life = new AbortController();
  /** Whether this page is finding out who is signed in, and whether somebody signed in elsewhere since it asked. */
  #asks = false;
  #asksAgain = false;
  /** That finding out, which every code waits for. */
  #opens: Promise<Outcome<Session>> | undefined;
  /** Codes that the owner opened or typed and that did not go out yet. */
  #codes: string[] = [];
  /** The one that has no answer yet. */
  #sent: string | undefined;
  /** The one that the owner opened last. The page speaks of no other. */
  #last: string | undefined;
  /** Those that they opened before the tap at "Sign out", which takes them back. */
  #before = new Set<string>();
  /** While codes go out, one after the other. */
  #signs: Promise<Outcome<Session>> | undefined;
  /** Aborted when the owner signs out. A session that ends by itself, or one that begins, must not take a code along. */
  #signing = new AbortController();
  /** Whether the page loads again once they are out. */
  #loadsAfter = false;
  /** Whether another tab said that a session began, and this one is not in it yet. */
  #awaits = false;
  /** One event stream and every read made under it. Aborted when the stream is lost. */
  #line = new AbortController();
  #sessions = 0;
  /** Goes up with every question who is signed in, and with every session. An answer from before that decides nothing here. */
  #turn = 0;

  constructor(options: Options = {}) {
    this.#fetch = options.fetch ?? ((input, init) => fetch(input, init));
    this.#wait = options.wait ?? ((ms) => new Promise((done) => setTimeout(done, ms)));
    this.#newId = options.newId ?? (() => crypto.randomUUID());
    this.#now = options.now ?? (() => new Date());
    this.#silence = options.silence ?? 40_000;
    this.#patience = options.patience ?? 300_000;
    this.#copying = options.copying ?? 660_000;
    this.#tabs = options.tabs;
    this.#renew = options.renew;
    this.#keep = options.keep ?? inMemory();
    this.#words = options.words ?? keptNowhere;
    this.#answers = options.answers ?? keptNowhere;
    if (this.#tabs) {
      this.#tabs.onmessage = ({ data }) => {
        const { kind } = this.#status.phase;
        if (typeof data === "object") return this.#hears(data as Left);
        // What this page still holds of them stands nowhere else any more, so it waits with loading again.
        if (data === "forgot") this.#words.isLast();
        if (data === "began" && kind === "signed_in") this.#lost(); // Coming back finds out whose session this is.
        if (data === "began") {
          this.#awaits = true;
          this.#began();
        }
      };
    }
    // Not before the news, which would make the page look a second time whose session it is.
    this.#keep.follow(() => {
      this.#keyComes?.();
      if (this.#awaits) this.#began();
    });
  }

  /** Tells of everything that a read, a draft or the status may say differently now. `news` is false only for what this page did itself. */
  subscribe = (listener: (news: boolean) => void): (() => void) => {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  };

  status = (): Status => this.#status;

  peek<T>(path: Read<T> | undefined): Loaded<T> {
    return ((path !== undefined && this.#entries.get(path)?.loaded) || NOTHING) as Loaded<T>;
  }

  /** Keeps a path loaded for as long as something shows it. What is on screen already is up to date. */
  watch(path: string): () => void {
    const entry = this.#entry(path);
    if (entry.users++ === 0 || (entry.loaded.value === undefined && !entry.loading)) void this.#load(path, entry);
    return () => {
      if (--entry.users === 0 && path.includes("/diff?")) this.#entries.delete(path);
    };
  }

  /**
   * Text the owner is still writing. It survives refusals, new answers and a session that ended by itself. What is for a new
   * task or initiative, or answers a worker, also survives the page, see `kept.ts`. It goes when the owner signs out, or when
   * somebody else signs in.
   */
  draft<T>(key: string): T | undefined {
    return this.#drafts.get(key)?.value as T | undefined;
  }

  /**
   * Shows what another window wrote in the place of these words since, with what it chose for them. What this page could not
   * write there is only here, and what stands there is older. When returning a tap, keep its choices
   * where the other window made none, also after a reload that left only the tap.
   */
  catchUp(key: string, returning?: string): void {
    const words = wordsOf(key);
    const theirs = this.#whose && this.#keptAt(key)?.catchUp(this.#whose, words, this.#parts(words));
    const tap = returning === undefined ? undefined : this.#drafts.get(returning);
    if (theirs) {
      for (const one of partsOf(words)) {
        if (isTap(one)) continue;
        const part = theirs.get(one);
        if (part) this.#drafts.set(one, part);
        else if (!tap || (one !== startOf(words) && one !== turnOf(words))) this.#drafts.delete(one);
      }
    }
    if (tap?.choices) {
      for (const [one, value] of [[startOf(words), tap.choices.start], [turnOf(words), tap.choices.turn]] as const) {
        if (value !== undefined && !this.#drafts.has(one)) this.#drafts.set(one, { value, mark: tap.mark, began: tap.began });
      }
    }
    if (theirs || tap?.choices) this.#tell();
  }

  setDraft(key: string, value: unknown): void {
    const words = wordsOf(key);
    if (value !== undefined) {
      this.#put(key, words, value);
      if (this.#wished !== undefined) [this.#wished, this.#stays] = [undefined, true];
    } else if (!this.#drafts.delete(key)) return;
    if (this.#whose) this.#keptAt(key)?.write(this.#whose, words, this.#parts(words), key === inOf(words));
    this.#tell(false);
  }

  /**
   * Whoever writes words goes on with what was chosen for them, and a tap sends both. So these get the same mark, and what
   * arrived takes only them. All of it is of the session in which the owner wrote or chose any of it last. A page says by itself
   * for which project words are, so that alone does not make them those of another session.
   */
  #put(key: string, words: string, value: unknown): void {
    const [was, rest] = [this.#drafts.get(key), [...this.#parts(words)].filter(([one]) => one !== key)];
    // The same tap once more took nothing else along.
    const again = isTap(key) && was !== undefined && JSON.stringify(was.value) === JSON.stringify(value);
    const mark = again ? was.mark : Math.random().toString(36).slice(2);
    const began = key === inOf(words) && rest[0] ? rest[0][1].began : this.#whose?.began;
    const takes = again ? [] : key === words ? [startOf(words)] : isTap(key) ? [words, startOf(words)] : [];
    for (const [one, part] of rest) this.#drafts.set(one, { ...part, began, mark: takes.includes(one) ? mark : part.mark });
    const [start, turn] = [this.draft(startOf(words)), this.draft(turnOf(words))];
    const choices = again ? was.choices : isTap(key) && (start !== undefined || turn !== undefined) ? { start, turn } : undefined;
    this.#drafts.set(key, { value, began, mark, ...(choices && { choices }) });
  }

  /** What the page has of all that belongs to these words. */
  #parts = (words: string): Parts => new Map(partsOf(words).flatMap((key) => { const one = this.#drafts.get(key); return one ? [[key, one] as const] : []; }));

  /** Whether this went out with that tap, and nobody wrote it anew since. Undefined if both are from before there were marks. */
  wentWith(key: string, tap: string): boolean | undefined {
    const [one, other] = [this.#drafts.get(key), this.#drafts.get(tap)];
    if (!one || !other) return false;
    return one.mark === undefined && other.mark === undefined ? undefined : one.mark === other.mark;
  }

  #keptAt = (key: string): Kept | undefined => (isWish(key) ? this.#words : key.startsWith(ANSWER) || key.startsWith("preference ") || resultWords(key) ? this.#answers : undefined);

  /** Another window changed what the browser keeps, so what this one says about that may be wrong now. */
  keptChanged = (): void => this.#tell();

  /** An action can publish an intermediate reading before its final look. Never start a comparison on that reading. */
  comparisonPath({ id, reading }: Pick<Artifact, "id" | "reading">, link: string) {
    const path = read.artifactDiff(id, link, reading);
    const item = read.artifact(id);
    const current = this.peek(item).value?.reading;
    if (current !== undefined && current !== reading) return undefined;
    if (this.#entries.get(path)?.users) return path;
    if (this.isRenewing() || ["act", "confirm-merge", "look"].some((action) => this.isBusy(`${item}/${action}`))) return undefined;
    return path;
  }

  /** A new reading loads its own comparison. An unchanged one still has the old refusal. */
  retryOutdatedDiff({ id, reading, state }: Pick<Artifact, "id" | "reading" | "state">, link: string) {
    const path = read.artifactDiff(id, link, reading);
    if (state === "known" && this.peek(path).refusal?.error === "outdated") void this.again(path);
  }

  /** A comparison can reveal lost access before an ordinary look confirms it. */
  withholdReview(artifact: Artifact, sections?: string[]) {
    const { id, kindId, theirs, kind, links, reading } = artifact;
    const summary = { id, kindId, theirs, kind, links, reading, title: "Access denied", state: "unknown" as const,
      fields: [], steps: [], asks: 0, unseen: 0, accessDenied: true };
    const withheld: Artifact = { ...summary, entries: [], more: false, news: [], can: [], actions: [],
      rules: [], kindFields: [], contains: [], data: "{}", rulesRest: [], kept: [] };
    const replace = (one: ArtifactSummary) => one.id !== id ? one : sections ? withoutCounts(one, sections) : summary;
    const related = new Set<string>([read.artifact(id), read.artifacts, ...links.map(({ taskId }) => read.task(taskId))]);
    for (const [path, entry] of this.#entries) {
      // An older request still in flight must not put the contents back.
      if (related.has(path)) entry.round++;
      if (!sections && path.startsWith(`${read.artifact(id)}/diff?`)) {
        entry.round++;
        entry.loaded = NOTHING;
      }
    }
    this.renew(read.artifact(id), (one) => sections ? withoutSections(one, sections) : withheld);
    this.renew(read.artifacts, (all) => all.map(replace));
    for (const { taskId } of links) {
      this.renew(read.task(taskId), (task) => ({
        ...task,
        artifacts: task.artifacts.map((row) => {
          if (row.artifact.id !== id) return row;
          const artifact = replace(row.artifact);
          if (sections && !sections.includes("discussion")) return { ...row, artifact };
          const { conversations: _comments, conversationCount: _count, ...rest } = row;
          const visible = (one: (typeof row.held)[number]) => sections && (!one.entry || one.entry.reviewRequested);
          return { ...rest, artifact, held: row.held.filter(visible), waiting: row.waiting.filter(visible), conversationsUnread: true };
        }),
      }));
    }
  }

  /** Puts an answer where a read holds it among others. The next load of that read replaces it. */
  renew<T>(path: Read<T>, next: (was: T) => T): void {
    const entry = this.#entries.get(path);
    if (entry?.loaded.value === undefined) return;
    entry.loaded = { ...entry.loaded, ...this.#understood(path, next(entry.loaded.value as T)) };
    this.#tell();
  }

  /** Drops a text that was sent, unless the owner has written more since. */
  dropDraft(key: string, sent: unknown): void {
    if (this.#drafts.get(key)?.value !== sent) return;
    // The tap used only the current passage. Earlier results still have words of their own.
    if (resultWords(key) && sent && typeof sent === "object" && "old" in sent && sent.old) this.setDraft(key, { ...sent, text: "" });
    else this.setDraft(key, undefined);
  }

  /** Whether the owner finds anything again that they were writing. */
  stillHas(): boolean {
    return this.#drafts.size > 0;
  }

  /** Closing the tab also clears its storage. Warn for notes and requests for changes even though they survive a reload. */
  hasDrafts(): boolean {
    const whose = this.#whose;
    return [...this.#drafts.keys()].some((key) => {
      // A preference survives reload in this tab, but closing the tab would lose the edit.
      if (key.startsWith("preference ")) return true;
      const [words, kept] = [wordsOf(key), this.#keptAt(key)];
      // Without words it does not matter for which project they are.
      return key !== WISH_IN && (resultWords(key) || !whose || !kept?.holds(whose, words, this.#parts(words)));
    });
  }

  /**
   * The owner signed in in another tab. This page can hear that before it can read the key, and then asks again with the key.
   * An answer that is on its way can be from before that, so then it asks once more after it.
   */
  #began(): void {
    const { kind } = this.#status.phase;
    if (kind === "signed_in") return;
    if (kind === "signed_out") this.#old = true;
    if (this.#asks) this.#asksAgain = true;
    else void this.open();
  }

  /** Finds out who is signed in, and signs in with a code if there is one. */
  async open(code?: string): Promise<Outcome<Session>> {
    const opens = this.#opens = this.#open();
    if (code === undefined) return opens;
    const signs = this.#sendCode(code), opened = await opens;
    // Whoever is signed in already needed no code.
    return opened.kind === "done" ? signs.then(() => opened) : signs;
  }

  async #open(): Promise<Outcome<Session>> {
    const turn = ++this.#turn;
    this.#asks = true;
    for (let tries = 0; turn === this.#turn; tries++) {
      try {
        this.#asksAgain = false;
        const key = this.#key = this.#keep.read();
        const session = await this.#inTime(async (signal) => {
          const answer = await this.#ask("GET", "/api/session", undefined, signal);
          if (answer.ok) return (await answer.json()) as Session;
          if (answer.status !== 401) throw new Error("No session answer");
          return undefined;
        });
        if (session?.left && key !== undefined) this.#left({ left: key, began: session.began, demo: session.demo === true });
        if (turn !== this.#turn) break;
        if (this.#asksAgain) continue;
        if (session?.signedIn) {
          this.#enter(session, key);
          return { kind: "done", value: session };
        }
        this.#asks = false;
        this.#key = undefined;
        const { phase } = this.#status;
        this.#set({ phase: phase.kind === "signed_out" ? phase : { kind: "signed_out" }, online: true });
        return { kind: "ignored" };
      } catch {
        if (turn !== this.#turn) break;
        this.#old = true;
        this.#set({ phase: { kind: "unreachable" }, online: false });
        await this.#wait(pause(tries));
      }
    }
    return { kind: "ignored" };
  }

  /** Asks about a session. No event stream is there yet that would notice a Host that takes the question and stays silent. */
  async #inTime<T>(ask: (signal: AbortSignal) => Promise<T>, life = this.#life.signal): Promise<T> {
    const patience = new AbortController();
    const timer = setTimeout(() => patience.abort(), this.#silence);
    try {
      return await ask(AbortSignal.any([life, patience.signal]));
    } finally {
      clearTimeout(timer);
    }
  }

  /** Whether this browser lets the owner stay signed in when the page loads again. */
  staysSignedIn(): boolean {
    return this.#keep.works();
  }

  /**
   * Takes a code that the owner opened or typed, on a page that was there already, perhaps for days. Whoever is signed in does
   * not need it, but nobody else should find it working.
   */
  async signIn(code: string): Promise<Outcome<Session>> {
    if (this.#status.phase.kind === "signed_out") this.#old = true;
    return this.#sendCode(code);
  }

  #sendCode(code: string): Promise<Outcome<Session>> {
    this.#didNotSignIn(undefined);
    this.#last = code;
    this.#before.delete(code);
    // The same link opened twice is one code, and the Host would count the second as a wrong one.
    this.#codes = this.#codes.filter((one) => one !== code);
    if (code !== this.#sent) this.#codes.push(code);
    return this.#signs ??= this.#sendEach();
  }

  /** Each goes out once, and after the answer to the one before. */
  async #sendEach(): Promise<Outcome<Session>> {
    let outcome: Outcome<Session> = { kind: "ignored" }, ofLast: Outcome<Session> = outcome;
    this.#loadsAfter = false;
    try {
      while (this.#codes.length > 0) {
        // Until then it stays in the line, so that entering does not load the page again and take it along.
        const first = this.#asks ? this.#opens : this.#leaving;
        if (first) {
          await first;
          continue;
        }
        const isIn = this.#status.phase.kind === "signed_in", { signal: goesOn } = this.#signing;
        const code = this.#sent = this.#codes.shift()!;
        outcome = await this.#send(code, goesOn);
        await this.#leaving; // Entering would take back that the owner signs out.
        this.#sent = undefined;
        // Of a sign-out whose answer was lost nobody knows whether it ended the session, so this must begin none.
        if (goesOn.aborted || this.#wished !== undefined && this.#before.has(code)) outcome = { kind: "ignored" };
        // It found the session that was signed out of meanwhile, and began none.
        if (outcome.kind === "done" && isIn && outcome.value.pageKey === undefined && this.#status.phase.kind === "signed_out") outcome = NOT_IN;
        if (code === this.#last) ofLast = outcome;
        // Whoever was signed in gets another session only if the one here had ended without this page knowing.
        if (outcome.kind === "done" && (!isIn || outcome.value.pageKey !== undefined)) this.#enter(outcome.value);
      }
      if (this.#last === undefined) ofLast = { kind: "ignored" };
      if (ofLast.kind === "refused") this.#didNotSignIn(ofLast.refusal.message);
      if (ofLast.kind === "unknown") this.#didNotSignIn("Orchard did not answer. Check that it is running, then try again.");
      // Only if Orchard was just there, and nothing that the owner did since would be lost. Otherwise the page says that it is old.
      const isThere = outcome.kind === "done" || outcome.kind === "refused";
      if (this.#loadsAfter && isThere && this.#status.phase.kind === "signed_in" && this.#busy.size === 0 && this.#unsure.size === 0 && !this.#leaving && !this.hasDrafts()) this.#renew?.();
      return ofLast;
    } finally {
      this.#signs = undefined;
    }
  }

  async #send(code: string, goesOn: AbortSignal): Promise<Outcome<Session>> {
    try {
      const session = await this.#inTime(async (signal) => {
        const answer = await this.#ask("POST", "/api/session", { code }, signal);
        return answer.ok ? (await answer.json()) as Session : refusalOf(answer);
      }, goesOn);
      if ("error" in session) return { kind: "refused", refusal: session };
      if (!session.signedIn) return NOT_IN;
      return { kind: "done", value: session };
    } catch {
      return { kind: "unknown" };
    }
  }

  #didNotSignIn(problem: string | undefined): void {
    const { phase } = this.#status;
    if (phase.kind !== "signed_out") return;
    const { problem: _, ...rest } = phase;
    this.#set({ ...this.#status, phase: { ...rest, ...(problem !== undefined && { problem }) } });
  }

  /**
   * It rests on nothing that is on screen. So it also counts while the page still loads, or waits for Orchard to come back.
   * It is about this browser: also a session that another tab began meanwhile ends.
   */
  async signOut(): Promise<Outcome<undefined>> {
    if (this.#status.phase.kind !== "signed_in" || this.#leaving) return { kind: "ignored" };
    this.#stays = false;
    this.#before = new Set([this.#last, this.#sent, ...this.#codes].filter((code) => code !== undefined));
    const leaving = this.#signOut(this.#life);
    this.#leaving = leaving;
    this.#tell();
    const outcome = await leaving;
    // Another tab can have signed out first.
    return outcome.kind === "ignored" && this.status().phase.kind === "signed_out" ? { kind: "done", value: undefined } : outcome;
  }

  /** While the tap at "Sign out" is on its way. */
  isLeaving = (): boolean => this.#leaving !== undefined;

  async #signOut(life: AbortController): Promise<Outcome<undefined>> {
    const tried = new Set<string>();
    // The cookie may belong to a newer session by now. With the old key the Host says "signed out", and that one would live on.
    let key = this.#keep.read() ?? this.#key ?? "";
    try {
      for (;;) {
        tried.add(key);
        if (key !== this.#key) this.#awaits = false;
        const said = await this.#inTime(async (signal) => {
          const answer = await this.#ask("DELETE", "/api/session", undefined, signal, { "x-orchard-page-key": key });
          return answer.ok || answer.status === 401 ? answer.ok : refusalOf(answer);
        });
        if (typeof said !== "boolean") {
          this.#lost(); // It can come after the session ended, so the page asks.
          return { kind: "refused", refusal: said };
        }
        if (this.#awaits && tried.has(this.#keep.read() ?? key)) await Promise.race([new Promise<void>((comes) => { this.#keyComes = comes; }), this.#wait(KEY_COMES)]);
        if (life !== this.#life) return { kind: "ignored" };
        const next = [this.#keep.read(), said ? undefined : this.#key].find((one) => one !== undefined && !tried.has(one));
        if (next === undefined) {
          for (const one of this.#goesWith([...tried])) this.#left(one);
          for (const one of tried) this.#keep.drop(one);
          this.#end();
          return { kind: "done", value: undefined };
        }
        key = next;
      }
    } catch {
      if (life !== this.#life) return { kind: "ignored" };
      this.#wished = key;
      this.#lost(); // Coming back finds out whether the session is over, and whether the owner ended it.
      return { kind: "unknown" };
    } finally {
      if (life === this.#life) {
        this.#leaving = undefined;
        this.#tell();
      }
    }
  }

  /** What was written in the sessions with these keys or before them. Of one that another tab began nobody here knows the number, or whether it is a demo, so all goes. */
  #goesWith(keys: string[]): Left[] {
    if (keys.every((key) => key === this.#key)) return keys.map((left) => ({ left, began: this.#whose?.began, demo: this.#whose?.demo === true }));
    return keys.flatMap((left) => [false, true].map((demo) => ({ left, began: Infinity, demo })));
  }

  /**
   * The owner signed out of the session with this key, so nothing that they wrote in it or before it stays in the browser. Only
   * that takes it along: a wish that never arrived, or a session that ended by itself, leaves it.
   */
  #left(said: Left): void {
    this.#forget(said);
    this.#tabs?.postMessage(said);
    // A page from before 2026-12-29 knows only this word, and can stay open for as long as the owner is writing in it.
    this.#tabs?.postMessage("ended");
  }

  #hears(said: Left): void {
    this.#forget(said);
    if (this.#key !== said.left || this.#status.phase.kind !== "signed_in") return;
    this.#end("elsewhere");
    // The next session can be there already, and its key too. Nothing else would make the page ask then.
    if (this.#awaits) this.#began();
  }

  #forget({ began = 0, demo }: Left): void {
    const goes = (one: Pick<Written, "began">) => (one.began ?? 0) <= began;
    if (this.#whose?.demo === demo && !this.#stays) for (const [key, one] of this.#drafts) if (goes(one)) this.#drafts.delete(key);
    for (const kept of [this.#words, this.#answers]) kept.forget({ demo }, goes);
    this.#tell();
  }

  /** A read with the proposed words in the body. It never enters the queue of changes. */
  async previewRule(path: string, body: Omit<LookAtRule, "requestId">, signal: AbortSignal): Promise<RuleLook> {
    const life = this.#life;
    const answer = await this.#ask("POST", path, { ...body, requestId: this.#newId() }, AbortSignal.any([life.signal, signal, AbortSignal.timeout(15000)]));
    if (!answer.ok) {
      const refusal = await refusalOf(answer);
      if (refusal.error === "signed_out" && this.#life === life) this.#lost();
      throw new Error(refusal.message);
    }
    const result = this.#understood(path, await answer.json());
    if (!result.value || life !== this.#life) throw new Error("Read the rule again.");
    return result.value as RuleLook;
  }

  /**
   * Sends one change. A second tap while the first is on its way is ignored. `shows` is the read
   * that has the same shape as the answer, so the screen can use the answer at once. `at` is what a
   * repeat is known by. Where several forms send to one address, each has its own. `copies` says that
   * the Host copies a repository first.
   */
  async change<T, B extends Command>(
    path: string,
    body: Omit<B, "requestId">,
    shows?: Read<T>,
    at: string = path,
    copies = false,
    onSend?: (requestId: string) => void,
  ): Promise<Outcome<T>> {
    if (!this.#status.online || this.#busy.has(at)) return { kind: "ignored" };
    const life = this.#life;
    const text = JSON.stringify(body);
    const unsure = this.#unsure.get(at);
    const requestId = unsure?.body === text ? unsure.requestId : this.#newId();
    this.#busy.add(at);
    this.#going.set(at, body);
    this.#tries.set(at, requestId);
    onSend?.(requestId);
    const isMine = () => life === this.#life && this.#tries.get(at) === requestId;
    this.#tell(false);
    const patience = new AbortController();
    const slow = copies || asksOutside(path) || runsKind(path);
    const timer = setTimeout(() => patience.abort(), copies ? this.#copying : slow ? this.#patience : this.#silence);
    try {
      const answer = await this.#ask("POST", path, { ...body, requestId }, AbortSignal.any([life.signal, patience.signal]));
      if (!answer.ok) {
        const refusal = await refusalOf(answer);
        if (life !== this.#life) return { kind: "ignored" };
        const was = isMine();
        // Nobody looked at this one then, so of a first one nothing more is known than before.
        if (was && refusal.error !== "signed_out") this.#unsure.delete(at);
        if (refusal.error === "signed_out") this.#lost(); // Coming back finds out how it ended.
        else void this.#changed();
        return was ? { kind: "refused", refusal } : { kind: "ignored" };
      }
      const value = (await answer.json()) as T;
      if (!isMine()) return { kind: "ignored" };
      this.#unsure.delete(at);
      void this.#changed();
      if (shows !== undefined) Object.assign(this.#entry(shows), { loaded: this.#understood(shows, value), after: this.#changes });
      return { kind: "done", value };
    } catch {
      if (life !== this.#life) return { kind: "ignored" };
      const was = isMine();
      if (was) this.#unsure.set(at, { body: text, requestId, sent: body });
      // It can be GitHub or the copy that took so long, and that says nothing about the Host.
      if (slow && patience.signal.aborted) void this.#changed();
      else {
        this.#changes += 1;
        this.#lost();
      }
      return { kind: was ? "unknown" : "ignored" };
    } finally {
      clearTimeout(timer);
      if (isMine()) this.#letGo(at);
      this.#tell();
    }
  }

  /** True while nobody knows whether the last change at this address, or of this form, happened. */
  isUnsure(at: string): boolean {
    return this.#unsure.has(at);
  }

  /** For a tap that is written down before it goes out. */
  newId(): string {
    return this.#newId();
  }

  /**
   * What the page wrote down of a tap whose end it does not know, also from before a reload. The very same goes out with the ID
   * that it had, so the Host does it once.
   */
  recall(at: string, sent: object, requestId: string): void {
    this.#unsure.set(at, { body: JSON.stringify(sent), requestId, sent });
    this.#tell();
  }

  /** What was sent with that change. Only the very same goes out with the ID that it had, and anything else is another change. */
  sentTo(at: string): object | undefined {
    return this.#unsure.get(at)?.sent;
  }

  /** The same, and also while it goes out for the first time. Not for sending it: only to know it again when the page shows it. */
  tappedAt(at: string): object | undefined {
    return this.#going.get(at) ?? this.sentTo(at);
  }

  /** What became of the newest look at this path. Undefined once it has an answer. */
  look(path: Read<unknown> | undefined): "asking" | "unanswered" | undefined {
    const entry = path === undefined ? undefined : this.#entries.get(path);
    return entry?.loading ? "asking" : entry?.unanswered ? "unanswered" : undefined;
  }

  /** Waits until nothing is on its way to these paths any more, however that ends. */
  async arrived(paths: readonly Read<unknown>[]): Promise<void> {
    await Promise.all(paths.map((path) => this.#entries.get(path)?.loading));
  }

  /**
   * Waits for the next answer to something on screen, and until it is drawn, because that can ask for more. False if
   * nothing is on its way.
   */
  async nextArrived(): Promise<boolean> {
    const loads = [...this.#entries.values()].flatMap(({ users, loading }) => (users > 0 && loading ? [loading] : []));
    if (!loads.length) return false;
    // An answer is drawn while its read goes on, if something changed again meanwhile.
    let stop = () => {};
    await Promise.race([...loads, new Promise<void>((told) => { stop = this.subscribe(() => told()); })]);
    stop();
    await new Promise((drawn) => setTimeout(drawn));
    return true;
  }

  /** Loads something on screen once more. For what ends by the clock, because no event says so. */
  async again(path: Read<unknown>): Promise<void> {
    const entry = this.#entries.get(path);
    if (entry && entry.users > 0 && this.#status.online) await this.#load(path, entry);
  }

  /**
   * The time by the Host's clock, in Unix milliseconds. This device's own may be wrong. Undefined when nobody knows
   * whether the Host is still there: after this device slept, the page notices a lost connection only later.
   */
  time(): number | undefined {
    const { online, heardAt } = this.#status;
    const now = this.#now().getTime();
    if (!online || !heardAt || this.#ahead === undefined || Math.abs(now - heardAt.getTime()) > this.#silence) return undefined;
    return now + this.#ahead;
  }

  /** The owner moved on, so the next tap here is a new one. */
  forget(at: string): void {
    if (this.#unsure.delete(at)) this.#tell(false);
  }

  /**
   * What was sent here has arrived, as the page itself shows. The next tap is a new one, also while the answer to that
   * one is still on its way. Whatever that answer says, it is about nothing any more.
   */
  happened(at: string): void {
    this.#unsure.delete(at);
    this.#letGo(at);
    this.#tell();
  }

  #letGo(at: string): void {
    this.#busy.delete(at);
    this.#going.delete(at);
    this.#tries.delete(at);
  }

  isBusy(at: string): boolean {
    return this.#busy.has(at);
  }

  async #ask(method: string, path: string, body?: unknown, signal?: AbortSignal, more: Record<string, string> = {}): Promise<Response> {
    const headers: Record<string, string> = { accept: "application/json", ...more };
    if (body !== undefined) headers["content-type"] = "application/json";
    // Empty says that this page knows about the key and has none.
    headers["x-orchard-page-key"] ??= this.#key ?? "";
    const answer = await this.#fetch(path, {
      method,
      headers,
      cache: "no-store",
      credentials: "same-origin",
      redirect: "error",
      signal: signal ?? this.#life.signal,
      ...(body === undefined ? {} : { body: JSON.stringify(body) }),
    });
    const said = Date.parse(answer.headers.get("date") ?? "");
    if (!Number.isNaN(said)) this.#ahead = said - this.#now().getTime();
    return answer;
  }

  #entry(path: string): Entry {
    let entry = this.#entries.get(path);
    if (!entry) {
      entry = { users: 0, again: false, round: 0, after: 0, loaded: NOTHING };
      this.#entries.set(path, entry);
    }
    return entry;
  }

  /** Loads a path, or joins the load on its way and has it look once more. One look at GitHub is enough. */
  #load(path: string, entry: Entry): Promise<boolean> {
    const look = isLook(path);
    if (entry.loading) {
      if (!look) entry.again = true;
      return entry.loading;
    }
    const loading = this.#fill(path, entry).then((answered) => {
      if (entry.loading === loading) delete entry.loading;
      entry.unanswered = !answered;
      if (look) this.#tell();
      return answered;
    });
    entry.loading = loading;
    if (look) this.#tell(false);
    return loading;
  }

  async #fill(path: string, entry: Entry): Promise<boolean> {
    const life = this.#life;
    const line = this.#line;
    try {
      do {
        entry.again = false;
        const [round, after] = [entry.round, this.#changes];
        const next = isLog(path) ? await this.#follow(path, entry, line.signal) : await this.#read(path, line.signal);
        if (life !== this.#life || line !== this.#line) return false;
        if (next === "signed_out") throw new Error("Signed out");
        if (next && round === entry.round) {
          if (this.isRenewing() && entry.loaded.value !== undefined && entry.after === after && !same(entry.loaded, next)) this.#news++;
          entry.loaded = next;
          entry.after = after;
          if (path === read.projects && next.value) void this.#forgetDeleted(next.value as Project[]);
          this.#tell();
        } else if (round !== entry.round && isLook(path)) entry.again = true; // Nothing else asks for a look again.
      } while (entry.again && entry.users > 0);
      // At once, not when whoever waits hears of it: a change between the two would join a load that looks no more.
      delete entry.loading;
      entry.unanswered = false;
      return true;
    } catch {
      if (life === this.#life && line === this.#line) this.#lost();
      return false;
    }
  }

  // An archived project can come back. A failed or superseded read must not erase any drafts.
  async #forgetDeleted(projects: Project[]): Promise<void> {
    const missing = [...this.#drafts.keys()].flatMap((key) => {
      if (!key.startsWith("preference ")) return [];
      const id = key.slice("preference ".length, key.lastIndexOf(" "));
      return projects.some((one) => one.id === id) ? [] : [{ key, id }];
    });
    if (!missing.length) return;
    const archived = await this.#read(read.archived, this.#line.signal).catch(() => undefined);
    if (!archived || archived === "signed_out" || this.peek(read.projects).value !== projects) return;
    const all = archived.value;
    if (!Array.isArray(all)) return;
    const gone = missing.filter(({ id }) => !all.some((one) => one.id === id));
    if (!gone.length) return;
    // A project brought back between the two reads could be absent from both.
    const again = await this.#read(read.projects, this.#line.signal).catch(() => undefined);
    if (!again || again === "signed_out" || this.peek(read.projects).value !== projects) return;
    const active = again.value;
    if (!Array.isArray(active)) return;
    for (const { key, id } of gone) {
      if (active.some((one) => one.id === id)) continue;
      this.forget(key);
      this.setDraft(key, undefined);
    }
  }

  /** Puts the newest page of a log in its entry, and then everything after it. Returns what went wrong. */
  async #follow(path: string, entry: Entry, signal: AbortSignal): Promise<Loaded<unknown> | "signed_out" | undefined> {
    for (;;) {
      const known = entry.loaded.value as LogLine[] | undefined;
      if (known) entry.loaded = { value: known, behind: true };
      const next = await this.#read(known ? `${path}?after=${known.at(-1)?.n ?? 0}` : path, signal);
      if (next === "signed_out" || next.refusal) return next;
      const added = next.value as LogLine[];
      // Read again, because older lines may have arrived meanwhile.
      const now = (entry.loaded.value as LogLine[] | undefined) ?? [];
      if (known && !added.length) {
        entry.loaded = { value: now };
        this.#tell();
        return undefined;
      }
      entry.loaded = { value: [...now, ...added], behind: true };
      this.#tell();
    }
  }

  /** Adds the page before the first line of a log that is on screen. False if it did not come. */
  async older(path: Read<LogLine[]>): Promise<boolean> {
    const entry = this.#entries.get(path);
    const first = (entry?.loaded.value as LogLine[] | undefined)?.[0]?.n ?? 1;
    const asked = `${path}?before=${first}`;
    if (!entry || first <= 1 || this.#busy.has(asked) || !this.#status.online) return false;
    const life = this.#life;
    this.#busy.add(asked);
    try {
      const next = await this.#read(asked, this.#line.signal);
      if (life !== this.#life) return false;
      if (next === "signed_out") throw new Error("Signed out");
      const now = entry.loaded.value as LogLine[] | undefined;
      if (!next.value || now?.[0]?.n !== first) return false;
      entry.loaded = { ...entry.loaded, value: [...(next.value as LogLine[]), ...now] };
      return true;
    } catch {
      if (life === this.#life) this.#lost();
      return false;
    } finally {
      if (life === this.#life) this.#busy.delete(asked);
      this.#tell();
    }
  }

  /** A single page of history. Only the newest messages stay subscribed. */
  async before<T>(path: Read<T[]>, first: number): Promise<T[] | undefined> {
    const life = this.#life;
    try {
      const page = await this.#read(`${path}?before=${first}`, this.#line.signal);
      if (life !== this.#life) return;
      if (page === "signed_out") {
        this.#lost();
        return;
      }
      return page.value as T[] | undefined;
    } catch {
      return undefined;
    }
  }

  /**
   * A file that a worker attached, with the type that the Host gives it. Nothing if it did not come. An address in the
   * page could not ask for it, because only a request of this class carries the key.
   */
  file(id: number): Promise<Blob | undefined> {
    const known = this.#files.get(id);
    if (known) return known;
    const loading = this.#bytes(id);
    this.#files.set(id, loading);
    void loading.then((got) => { if (!got && this.#files.get(id) === loading) this.#files.delete(id); });
    const oldest = this.#files.keys().next().value;
    if (this.#files.size > MOST_FILES && oldest !== undefined) this.#files.delete(oldest);
    return loading;
  }

  async #bytes(id: number): Promise<Blob | undefined> {
    const life = this.#life;
    try {
      const answer = await this.#ask("GET", `/api/evidence/${id}`, undefined, life.signal, { accept: "*/*" });
      if (answer.ok) return await answer.blob();
      if ((await refusalOf(answer)).error === "signed_out" && life === this.#life) this.#lost();
    } catch { /* The event stream notices whether the Host is gone. */ }
    return undefined;
  }

  async #read(path: string, signal: AbortSignal): Promise<Loaded<unknown> | "signed_out"> {
    const answer = await this.#ask("GET", path, undefined, signal);
    if (!answer.ok) {
      const refusal = await refusalOf(answer);
      return refusal.error === "signed_out" ? "signed_out" : { refusal };
    }
    return this.#understood(path, await answer.json());
  }

  /**
   * Every answer passes here before it is on screen. One with a state that this page does not know counts as none, so
   * no button can rest on it, wherever it is.
   */
  #understood(path: string, value: unknown): Loaded<unknown> {
    if (knowsAll(typeAt(path), value)) return { value };
    if (!this.#status.old) this.#set({ ...this.#status, old: true });
    return { refusal: { error: "failed", message: "This page is out of date. Orchard says something here that the page does not know, so nothing is shown and nothing can be decided here until you load the page again." } };
  }

  /**
   * True from a change of the owner's until everything on screen was loaded after it. What still stands there can be from
   * before, so nobody begins to decide on that.
   */
  isRenewing = (): boolean => this.#renewed < this.#changes;

  /**
   * Goes up when, in that time, something is different that was already from after the owner's change. So it comes from
   * somebody else, or from their next tap if its event is here before its answer. Nobody can tell that apart yet, and
   * one word too many costs less than one too few.
   */
  news = (): number => this.#news;

  #changed(): Promise<boolean> {
    this.#changes += 1;
    return this.#renewAll();
  }

  /** After a change, or once the connection is back. */
  async #renewAll(): Promise<boolean> {
    const upTo = this.#changes;
    const all = await this.#reload(true);
    if (all && this.#renewed < upTo) {
      this.#renewed = upTo;
      this.#tell();
    }
    return all;
  }

  /**
   * Loads everything on screen again, and says whether all of it arrived that the Host knows itself. Nothing waits
   * for the rest, or a tool that hangs would turn every button off. After a change, answers already on their way are too old.
   */
  async #reload(discard: boolean): Promise<boolean> {
    const loads: Promise<boolean>[] = [];
    for (const [path, entry] of this.#entries) {
      if (isLook(path) && entry.users > 0 && (entry.loading || entry.loaded !== NOTHING)) continue;
      if (isLine(path) && (entry.loading || entry.loaded.value !== undefined)) continue;
      if (discard && !isLog(path)) entry.round++;
      if (entry.users > 0 && asksOutside(path)) {
        // The Host is there, however long GitHub takes. So nothing waits for this.
        if (discard) void this.#load(path, entry);
      } else if (entry.users > 0) {
        const load = this.#load(path, entry);
        if (!asksTool(path)) loads.push(load);
      }
      else if (!entry.loading) this.#entries.delete(path);
      // Its load goes on for nobody. Whoever comes next must not get what was here before.
      else if (discard) entry.loaded = NOTHING;
    }
    return (await Promise.all(loads)).every(Boolean);
  }

  /** Starts a session from nothing. Of an earlier one only the same owner's drafts are left. */
  #enter(session: Session, key = session.pageKey ?? this.#key): void {
    this.#turn++;
    this.#asks = this.#awaits = this.#stays = false;
    if (session.pageKey !== undefined) {
      this.#keep.write(session.pageKey);
      this.#tabs?.postMessage("began");
    }
    const owner = session.owner ?? "You";
    const whose = { owner, demo: session.demo === true, began: session.began };
    // What is kept of a real one stays while a demo runs in its place. What another owner left goes as soon as it is read.
    if (this.#whose?.owner !== owner || this.#whose.demo !== whose.demo) this.#drafts.clear();
    this.#whose = whose;
    const has = (words: string) => [...this.#parts(words).keys()].some((key) => key !== inOf(words));
    for (const [name, written] of [...this.#words.read(whose, has), ...this.#answers.read(whose, has)]) this.#drafts.set(name, written);
    // Loading a page again that cannot keep its key would only sign the owner out.
    const old = (this.#old || this.#status.phase.kind === "signed_in") && this.#keep.read() === key;
    this.#clear();
    if (old && this.#renew && !this.hasDrafts()) {
      if (this.#sent === undefined && this.#codes.length === 0) return this.#renew();
      this.#loadsAfter = true;
    }
    this.#key = key;
    void this.#listen(this.#life); // First, so that whatever the page asks for belongs to this stream.
    this.#set({ phase: { kind: "signed_in", owner, session: ++this.#sessions, demo: session.demo === true }, online: false, ...(old && { old }) });
  }

  /** Follows the event stream for as long as this session lasts. */
  async #listen(life: AbortController): Promise<void> {
    let cursor: string | undefined;
    for (let failures = 0, first = true; life === this.#life; first = false) {
      const line = new AbortController();
      this.#line = line;
      let silence: ReturnType<typeof setTimeout> | undefined;
      const heard = () => {
        clearTimeout(silence);
        silence = setTimeout(() => line.abort(), this.#silence);
        if (this.#status.online) this.#heard();
      };
      const lost = new Promise<never>((_, reject) => line.signal.addEventListener("abort", () => reject(new Error("Lost"))));
      lost.catch(() => {});
      let onlineSince: number | undefined;
      try {
        heard();
        // The cookie may belong to a newer session by now. Its state and its key are not ours.
        if (!first && !(await this.#stillOurs(line.signal))) return;
        const headers: Record<string, string> = { accept: "text/event-stream" };
        if (cursor !== undefined) headers["last-event-id"] = cursor;
        const answer = await this.#ask("GET", "/api/events", undefined, line.signal, headers);
        if (life !== this.#life) return;
        if (!answer.ok || !answer.body) {
          cursor = undefined; // The Host may no longer know it, or the session. The next round asks, and loads everything.
          throw new Error("No event stream");
        }
        heard();
        const read = eventReader();
        const take = (text: string) => {
          const events = read(text).filter((event) => event.name !== "ping");
          for (const event of events) if (event.id !== undefined) cursor = event.id;
          heard();
          if (events.length) void this.#reload(false);
        };
        const reader = answer.body.pipeThrough(new TextDecoderStream()).getReader();
        // It is read from the start, or a Host that goes away while everything loads would go unnoticed. What it says counts once all is here.
        let early: string[] | undefined = [];
        const ended = (async () => {
          for (let part; !(part = await Promise.race([reader.read(), lost])).done; ) {
            if (life !== this.#life) return;
            if (early) early.push(part.value);
            else take(part.value);
          }
        })();
        if (!(await Promise.race([this.#renewAll(), ended.then(() => false)]))) throw new Error("Not everything was loaded");
        if (life !== this.#life) return;
        onlineSince = this.#now().getTime();
        this.#set({ ...this.#status, online: true });
        const came = early.join("");
        early = undefined;
        if (came) take(came);
        await ended;
      } catch {
        // Handled below: every way of losing the stream is the same.
      } finally {
        clearTimeout(silence);
        line.abort();
      }
      if (life !== this.#life) return;
      this.#set({ ...this.#status, online: false, failedAt: this.#now() });
      // Look again promptly on the first loss, even on a newly opened page. A wrong 401 can break
      // each new stream as soon as it opens, so only a healthy stream resets that streak.
      const whole = onlineSince !== undefined && (first || line.signal.reason !== DOUBT || this.#now().getTime() - onlineSince >= LONGEST_PAUSE);
      if (whole) failures = 0;
      await this.#wait(whole ? 250 : pause(failures++));
    }
  }

  /** Whether the Host still knows this session. If not, the page ends it or enters the new one. */
  async #stillOurs(signal: AbortSignal): Promise<boolean> {
    const life = this.#life;
    const key = this.#keep.read() ?? this.#key;
    const answer = await this.#ask("GET", "/api/session", undefined, signal, { "x-orchard-page-key": key ?? "" });
    if (!answer.ok && answer.status !== 401) throw new Error("No session answer");
    const session: Session = answer.ok ? ((await answer.json()) as Session) : { signedIn: false };
    await this.#leaving; // Going into the newer session would take back that the owner signs out.
    if (life !== this.#life) return false;
    signal.throwIfAborted(); // The answer to that was lost, and this one can be from before.
    if (session.signedIn && key === this.#key) {
      this.#wished = undefined;
      this.#stays = false;
      this.#awaits = false;
      return true;
    }
    if (session.signedIn) this.#enter(session, key);
    else {
      const isWished = key !== undefined && key === this.#wished;
      // Another tab can have begun the newer one that this is about. How this page's own ended, nobody says then.
      if (session.left && key !== undefined) this.#left({ left: key, began: session.began, demo: session.demo === true });
      // The Host can have started again since the tap. Whether it still got it nobody knows, so what stands in other tabs stays there.
      const isSo = isWished && !session.left && !this.#awaits && [undefined, key].includes(this.#keep.read());
      if (isSo) {
        for (const one of this.#goesWith([key])) this.#forget(one);
        this.#tabs?.postMessage("forgot");
      }
      const isOwners = session.left ? isWished || key === this.#key : isSo;
      // Only the tab that signs out throws the key away. Any other one can still read the old key after the next one came, and would drop that.
      if (isWished && isOwners) this.#keep.drop(key);
      this.#end(isOwners ? undefined : "itself");
      // Another one is newer, and what said that the session ended was only late.
      const kept = this.#keep.read();
      if (kept !== undefined && kept !== key) this.#began();
    }
    return false;
  }

  /** A request got no answer, or one that says that the session is over. Trust nothing until the stream is back. */
  #lost(): void {
    if (this.#status.phase.kind !== "signed_in") return;
    if (this.#status.online) this.#set({ ...this.#status, online: false });
    this.#line.abort(DOUBT);
  }

  #heard(): void {
    this.#status = { ...this.#status, heardAt: this.#now() };
  }

  #end(ended?: "itself" | "elsewhere"): void {
    if (ended !== "itself") {
      const goes = (code: string | undefined) => code !== undefined && (ended === "elsewhere" || this.#before.has(code));
      this.#codes = this.#codes.filter((code) => !goes(code));
      if (goes(this.#last)) this.#last = undefined;
      if (goes(this.#sent)) {
        this.#signing.abort();
        this.#signing = new AbortController();
      }
    }
    this.#clear();
    this.#old = true;
    this.#set({ phase: { kind: "signed_out", ...(ended && { ended }) }, online: true });
  }

  /** Forgets everything that belongs to a session except the drafts, and stops whatever is on its way. */
  #clear(): void {
    const [life, line] = [this.#life, this.#line];
    this.#life = new AbortController();
    this.#line = new AbortController();
    this.#key = undefined;
    this.#entries.clear();
    this.#busy.clear();
    this.#going.clear();
    this.#leaving = undefined;
    this.#wished = undefined;
    this.#tries.clear();
    this.#unsure.clear();
    this.#renewed = this.#changes;
    life.abort();
    line.abort();
  }

  #set(status: Status): void {
    this.#status = status.online ? { ...status, heardAt: this.#now() } : status;
    this.#tell();
  }

  #tell(news = true): void {
    for (const listener of this.#listeners) listener(news);
  }
}


const resultWords = (key: string) => /^(back|reopen|tested|note|say) /.test(key);

/** Why the page itself let go of a stream. */
const DOUBT = new DOMException("Lost", "AbortError");

const LONGEST_PAUSE = 5000;
function pause(failures: number): number {
  return Math.min(LONGEST_PAUSE, 500 * 2 ** failures);
}

async function refusalOf(answer: Response): Promise<Refusal> {
  try {
    const body = (await answer.json()) as Partial<Refusal>;
    if (typeof body.message === "string" && typeof body.error === "string") return body as Refusal;
  } catch {
    // Not the Host's own words. Say what is known.
  }
  if (answer.status === 401) return { error: "signed_out", message: "You are signed out." };
  if (answer.status >= 500) throw new Error("No clear answer"); // Something in between failed.
  return { error: "failed", message: `Orchard refused this without a reason (${answer.status}).` };
}
