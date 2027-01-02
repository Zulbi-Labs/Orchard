import { randomUUID } from "node:crypto";
import { readFileSync } from "node:fs";
import type * as T from "../src/api/types.ts";
import { requestNeedsYou } from "../src/ui/asked.ts";
import { AGAIN, changesSaid, conditionSaid, counting, fixedNow, holds, partOf, ruleSaid, within, wrong, type Scope } from "../src/ui/kinds.ts";
import { actsMore } from "../src/ui/words.ts";
import { at as differentAt, unsureAt, look, placesOf } from "./different.ts";
import { asPanel } from "./panel.ts";

// Stands in for the store, the Host and two artifact types with their programs: a pull request and a feature flag.

const at = (minutes: number) => new Date(Date.now() - minutes * 60_000).toISOString();
const file = (name: string) => readFileSync(new URL(name, import.meta.url), "utf8");
const PULL = "orchard/pull-request";
const FLAG = "orchard/flag-file";
const PLACE = "orchard/deployment";
const HERE = "https://github.example/orchard/orchard/pull/482";

interface Step { title: string; shows?: string; reached: T.Condition[][] }

/** What stands in the `artifact-type.json` of an artifact type, as far as the mock reads it. */
interface Manifest extends Pick<T.Kind, "version" | "title" | "icon" | "description" | "reaches" | "finds"> {
  name: string; place?: T.KindPlace; parts?: T.KindParts; command: string[]; token?: string[]; contains?: boolean; moments?: string[]; creates?: Pick<T.KindAction, "title" | "says" | "changes" | "risk" | "seenByOthers" | "canBeUndone"> & { input: Pick<T.KindInput, "name" | "title" | "type">[] };
  fields: (Pick<T.KindField, "name" | "title" | "type"> & { values?: string[]; valueTitles?: Record<string, string>; tones?: Record<string, T.Tone> })[];
  steps?: Step[];
  draft?: { field: string; ever: string; again: string; ends: string };
  entries?: T.KindEntry[];
  events: T.KindEvent[];
  actions?: (Omit<T.KindAction, "input" | "suggests" | "always" | "possibleIf" | "canAsk" | "later" | keyof typeof PLAIN> & { canAsk?: boolean; choices?: T.KindChoice[]; later?: { minutes?: number }; input: (Omit<T.KindInput, "values" | "valueTitles" | "optional" | "entries"> & { values?: string[]; valueTitles?: Record<string, string>; optional?: boolean; entries?: string[] })[]; suggests?: T.Condition[]; always?: T.Condition[]; possibleIf?: T.Condition[]; sets?: string[] })[];
}
/** An action about which the owner changed nothing. */
const PLAIN = { shown: "", fixed: [], starts: [], from: {}, choices: [] };
const manifest = (name: string) => JSON.parse(file(`../../artifact-types/${name}/artifact-type.json`)) as Manifest;

/** How the artifact type of pull requests opens one. That is no action of `Kind.actions`, because those are for what is there. */
function creates(): T.KindAction {
  const { input, title, says, changes, risk, seenByOthers, canBeUndone } = manifest("pull-request").creates!;
  const plain = { values: [], valueTitles: {}, optional: false, entries: [] };
  return { ...PLAIN, name: "create", shown: "files-of-pull-request", title, says, changes, ...(risk !== undefined && { risk }), seenByOthers, canBeUndone, protects: "The commit that the owner accepted.", canAsk: false, suggests: [], always: [], possibleIf: [], input: input.map((one) => ({ ...plain, ...one })) };
}
const withCreate = (kind: T.Kind): T.Kind => (kind.creates ? { ...kind, actions: [...kind.actions, creates()] } : kind);

/** One of the artifact types that come with Orchard, from its own file. */
function own(name: string): T.Kind {
  const { version, title, icon, description, reaches, finds, fields, entries = [], events, actions = [], command, token, moments = [], place, parts, creates, contains, draft, name: id } = manifest(name);
  return {
    id, version, title, description, reaches, own: true, uses: [], folder: `/Users/you/orchard/artifact-types/${name}`, command: command.join(" "), shown: `files-of-${name}`, hasPanel: `orchard/${name}` in PANELS, changed: [], people: [], everyone: false, contains: contains === true,
    agreedAt: at(6000), yesAt: at(6000), moments, creates: creates !== undefined, finds: finds.map(({ says, example, starts }) => ({ says, example, starts })), entries, settings: [], ...(place && { place }), ...(parts && { parts }), ...(icon !== undefined && { icon }), ...(token && { token: token.join(" ") }),
    fields: fields.map(({ name: field, title: called, type, values = [], valueTitles = {} }) => ({ name: field, title: called, type, values, valueTitles, closed: type !== "text" && type !== "link" })),
    events: events.map(({ name: event, says, suggests }) => ({ name: event, says, suggests })),
    actions: actions.map(({ input, suggests = [], always = [], possibleIf = [], sets: _, canAsk = false, choices = [], later, ...rest }) => ({ ...PLAIN, ...rest, ...(draft?.ends === rest.name && { onlyYou: true }), choices, ...(later && { later: { minutes: later.minutes ?? 60 } }), shown: `files-of-${name}`, canAsk, suggests, always, possibleIf, input: input.map(({ values = [], valueTitles = {}, optional = false, entries: sorts = [], ...one }) => ({ ...one, values, valueTitles, optional, entries: entries.filter((sort) => sorts.includes(sort.name)).map((sort) => sort.title) })) })),
  };
}

function kinds(): T.Kind[] {
  return [own("pull-request"), own("flag-file"), {
    id: "acme/ticket", title: "Ticket", icon: "ticket", version: "0.3.1", description: "Tickets of a tracker, with who has them.", own: false,
    folder: "/Users/you/.orchard/artifact-types/ticket", command: "python3 ./ticket.py", token: "acme token", reaches: ["Reads and moves tickets at tracker.example.com."],
    shown: "k-ticket-1", hasPanel: true, contains: false, changed: [], people: [], everyone: false, uses: [], settings: [], moments: [], creates: false, finds: [{ says: "The address of a ticket", example: "https://tracker.example.com/T-1204", starts: ["https://tracker.example.com/"] }],
    fields: [{ name: "column", title: "Column", type: "choice", closed: true, values: ["todo", "doing", "done"], valueTitles: { todo: "to do", doing: "in work" } }], entries: [], events: [],
    actions: [{ ...PLAIN, shown: "k-ticket-1", canAsk: false, name: "move", title: "Move it", says: "Puts it into another column.", changes: "It stands under “{column}”.", protects: "Nothing.", seenByOthers: true, canBeUndone: true, suggests: [], always: [], possibleIf: [], input: [{ name: "column", title: "Column", type: "choice", values: ["todo", "doing", "done"], valueTitles: { todo: "to do", doing: "in work" }, optional: false, entries: [], startsWith: "column" }] }],
  }];
}

const OWN = ["pull-request", "flag-file", "deployment"];
/** Its way, as its artifact type says it. The mock knows no way of an artifact type of somebody else. */
const STEPS = Object.fromEntries(OWN.map((name) => [manifest(name).name, manifest(name).steps ?? []]));
function stepsOf({ kindId, fields, reading }: Pick<T.ArtifactSummary, "kindId" | "fields" | "reading">): T.ArtifactStep[] {
  const steps = reading === 0 ? [] : STEPS[kindId] ?? [];
  const is = ({ reached }: Step) => reached.some((all) => all.every((one) => holds(fields, one) === true));
  const over = steps.length > 0 && is(steps.at(-1)!);
  return steps.map((step) => ({ title: step.title, reached: over || is(step), ...(step.shows !== undefined && { shows: step.shows }) }));
}

/** How an artifact type says that one of its artifacts is a draft, and which action ends that. */
const DRAFTS = Object.fromEntries(OWN.map((name) => [manifest(name).name, manifest(name).draft]));

const TONES = Object.fromEntries(OWN.map((name) => [manifest(name).name, Object.fromEntries(manifest(name).fields.map((field) => [field.name, field.tones ?? {}]))]));

/** The fields of a reading, in the order and with the words of its artifact type. */
const reading = (kindId: string, values: Record<string, string | number | boolean | undefined>): T.ArtifactField[] =>
  [...kinds(), own("deployment")].find(({ id }) => id === kindId)!.fields.map(({ name, title, type, valueTitles }) => {
    const draft = DRAFTS[kindId];
    const value = values[name] ?? (name === draft?.ever ? values[draft.field] : name === draft?.again ? 0 : undefined);
    const valueTitle = valueTitles[String(value)];
    const tone = TONES[kindId]?.[name]?.[String(value)];
    return { name, title, type, ...(value !== undefined && { value }), ...(valueTitle !== undefined && { valueTitle }), ...(tone && { tone }) };
  });

/** In the words of the Host. */
const whyHeld = ({ own, there, unknown }: T.MergeHold): string | undefined =>
  (own ? `${own.by} put this on hold in Orchard. Take the hold away first if you want it merged.`
  : there !== undefined ? `It is on hold: ${there}. Take the hold away first if you want it merged.`
  : unknown ? "Nobody can tell now whether somebody holds this merge, so it waits. Look at it again." : undefined);

type Kept = Omit<T.Artifact, "kindFields" | "rulesRest" | "rules" | "can" | "panel" | "asks" | "steps" | "unseen" | "afterDraft" | "hold"> & {
  /** The owner holds its merge. */
  held?: NonNullable<T.MergeHold["own"]>;
  seen: number;
  /** It was a draft once, and `yes` is the version that the owner said yes to after that. */
  wasDraft?: boolean;
  yes?: string;
  /** News up to this one waits for nobody. To see news settles nothing, so this stays. */
  over: number;
};

const entry = (id: string, sort: string, by: string, minutes: number, text: string, more: Partial<T.ArtifactEntry> = {}): T.ArtifactEntry =>
  ({ id, sort, by, byId: `github.com/${by.length * 17}`, at: at(minutes), text, edited: false, ours: false, link: `${HERE}#${id}`, ...more });

const VERSION = "9f31c2e7ab04d6c1f7e0b2a95d3c8841aa6f0e27";
const OLDER = "41c0aa2f9d10b7e3c85a6f21d09e4b37cc18f562";

function pullRequest(): Kept {
  const long = entry("line-501", "Comment on a line", "mira", 40, "Does this still fit with a <b>very</b> long account name? It ran over the button for me at 360 px.", { place: "web/src/screens/Limit.tsx:48" });
  const nit = entry("line-502", "Comment on a line", "jonas", 31, "The name says plan, but this holds the account.", { place: "crates/host/src/data.rs:112" });
  const review = entry("review-77", "Review", "mira", 38, "Approved\nReads well now. Two small things inline.");
  const comment = manifest("pull-request").actions!.find(({ name }) => name === "answer")!;
  const text = "Good catch. A long name now wraps cleanly at 360 px. See 9f31c2e.";
  return {
    kept: [],
    id: "art-pull", kindId: PULL, theirs: "orchard/orchard#482", kind: "Pull request", icon: "pull_request", title: "Show who pays before every start", link: HERE, place: "github.example/orchard/orchard", state: "known", reading: 14, readAt: at(1), version: VERSION, actsAs: "drew", seen: 3, over: 3,
    fields: reading(PULL, {
      state: "open", draft: false, checks: "waiting", checks_ended_well: false, merge: "not_allowed_yet", review: "approved", approvals: 1, older_approvals: 0, changes_requested: 0, reviews_awaited: 1, asked_without_approval: 1, open_conversations: 2, conflicts: false, behind: 0, stacked: false,
      in_queue: false, auto_merge: false, on_hold: false, from_fork: false, files: 6, added: 214, removed: 38, number: 482, repository: "orchard/orchard", base: "main", head: "orchard/show-who-pays", author: "drew", labels: "page", merge_methods: "squash, merge",
    }),
    links: [{ id: "link-pull", taskId: "t-pays", role: "The pull request of this task", wants: [{ event: "checks_failed", how: "wake" }, { event: "line_comment_written", how: "wake" }, { event: "new_commits", how: "observe" }], by: "owner", confirmed: true, number: 1 }],
    contains: [], entries: [nit, review, long, entry("line-490", "Comment on a line", "mira", 190, "Could this be a constant?", { place: "web/src/screens/Limit.tsx:20", olderVersion: OLDER })], more: false,
    news: [
      { id: 5, event: "line_comment_written", says: "Somebody wrote about a line", at: at(31), reading: 14, entry: nit },
      { id: 4, event: "review_written", says: "Somebody reviewed it, or a review was dismissed", at: at(38), reading: 13, entry: review },
      { id: 3, event: "new_commits", says: "It has other commits", at: at(55), reading: 11, version: VERSION, was: OLDER, is: VERSION },
      { id: 2, event: "checks_failed", says: "A check failed", at: at(180), reading: 8, version: OLDER, was: "waiting", is: "failed" },
    ],
    actions: [{
      id: "act-draft", artifactId: "art-pull", artifact: "Show who pays before every start", action: "answer", title: comment.title, state: "asks", by: "agent", taskId: "t-pays", at: at(12), version: VERSION,
      input: [{ name: "comment", value: "line-501" }, { name: "text", value: text }],
      changes: comment.changes, protects: comment.protects, ...(comment.risk && { risk: comment.risk }), seenByOthers: comment.seenByOthers, canBeUndone: comment.canBeUndone, actsAs: "drew",
      why: "mira asked whether a long account name still fits. The change is in the last commit.",
    }],
    dataLinks: [HERE, ...[1, 2, 3, 4].map((n) => `${HERE}/checks?run=${n}`), `${HERE}#review-77`],
    data: JSON.stringify({
      checks: [
        { name: "Rust checks", on: "head", app: "GitHub Actions", workflow: "CI", state: "passed", required: true, says: "success", link: `${HERE}/checks?run=1`, started: at(56), finished: at(54.8) }, { name: "Lint", on: "head", app: "GitHub Actions", workflow: "CI", state: "passed", required: true, says: "success", link: `${HERE}/checks?run=2`, started: at(56), finished: at(55.7) },
        { name: "Typecheck", on: "head", app: "GitHub Actions", workflow: "CI", state: "passed", required: false, says: "success", link: `${HERE}/checks?run=3`, started: at(56), finished: at(55.6) }, { name: "UI checks", on: "head", app: "GitHub Actions", workflow: "CI", state: "running", required: true, says: "pending", link: `${HERE}/checks?run=4`, started: at(4), finished: null },
      ],
      files: [["web/src/screens/Limit.tsx", 92, 21], ["web/src/ui/parts.tsx", 61, 0], ["crates/host/src/data.rs", 34, 9], ["crates/host/src/types/account.rs", 18, 4], ["web/src/ui/words.ts", 7, 4], ["web/AGENTS.md", 2, 0]].map(([path, added, removed]) => ({ path, change: "modified", added, removed })),
      sums: { checks: { failed: 0, missing: 0, running: 1, skipped: 0, passed: 3 }, conversations: { open: 2, resolved: 1 } }, cut: [],
      reviews: [{ id: "review-77", by: "mira", app: false, state: "approved", may_approve: true, current: true, at: at(38), link: `${HERE}#review-77` }],
      awaited: [{ name: "jonas", code_owner: true }],
      conversations: [
        { file: "web/src/screens/Limit.tsx", line: 48, resolved: false, outdated: false, comments: ["line-501"] }, { file: "crates/host/src/data.rs", line: 112, resolved: false, outdated: false, comments: ["line-502"] },
        { file: "web/src/screens/Limit.tsx", line: null, resolved: true, outdated: true, comments: ["line-490"] },
      ],
      chain: [{ number: 482, title: "Show who pays before every start", link: HERE, head: "orchard/show-who-pays", base: "main", draft: false, here: true }], queue: null,
    }),
  };
}

/** What the program of the flag reads out of its file. */
const shares = (percent: number) => ({
  variants: { new: true, classic: false }, shares: [["new", percent], ["classic", 100 - percent]],
  targeting: { fractional: [{ var: "targetingKey" }, ["new", percent], ["classic", 100 - percent]] },
});
const variants = "new: true, classic: false";
const flagFields = (state: string, percent: number) => reading(FLAG, { state, default_variant: "classic", targeting: "fractional", variant: "new", percent, variants });

function flag(): Kept {
  const { title, protects, changes } = manifest("flag-file").actions!.find(({ name }) => name === "advance")!;
  return {
    kept: [],
    id: "art-flag", kindId: FLAG, theirs: "/Users/you/shop/flags.json#who-pays", kind: manifest("flag-file").title, icon: "flag", title: "who-pays", place: "/Users/you/shop/flags.json", state: "known", reading: 7, readAt: at(1), version: "v7", seen: 9, over: 9,
    fields: flagFields("on", 15), data: JSON.stringify(shares(15)),
    links: [{ id: "link-flag", taskId: "t-pays", role: "Turns it on for people", wants: [{ event: "full", how: "wake" }], by: "owner", confirmed: true, number: 1 }],
    contains: [], entries: [], more: false, news: [[130, 5, 15], [1500, 1, 5], [2900, 0, 1]].map(([minutes, was, is], i) => ({ id: 9 - i, event: "split_changed", says: "The share for the first variant changed", at: at(minutes!), reading: 7 - i, version: `v${7 - i}`, was: was!, is: is! })),
    actions: [{
      id: "act-flag", artifactId: "art-flag", artifact: "who-pays", action: "advance", title, state: "did", by: "owner", taskId: "t-pays", at: at(131), decidedAt: at(131), decidedBy: "drew", endedAt: at(130), version: "v6",
      input: [{ name: "variant", value: "new" }, { name: "percent", value: 15 }], changes, protects, seenByOthers: true, canBeUndone: false, says: "The flag has the requested setting.",
    }],
  };
}

const RUNS = "4e2a8c1f0b7d6935aa21c4de8f7b60913c5d2e18";
const PLACES = "https://github.example/orchard/orchard";

/** Where the merge of that task runs, or not. */
function deployment(): Kept {
  const one = (id: number, minutes: number, says: string, commit: string) => entry(`deployment-${id}`, "Deployment", "release-bot", minutes, `${says}: ${commit.slice(0, 7)}`, { link: `${PLACES}/commit/${commit}` });
  return {
    kept: [],
    id: "art-place", kindId: PLACE, theirs: "github.example/orchard/orchard/production", kind: "Deployment", icon: "deployment", title: "production of orchard", link: `${PLACES}/deployments/production`, place: "github.example/orchard/orchard", state: "known", reading: 9, readAt: at(1), version: RUNS, seen: 0, over: 0,
    fields: reading(PLACE, { state: "runs", commit: RUNS, since: at(18), address: "https://orchard.example/", went_back: false, newest: "succeeded", environment: "production", repository: "orchard/orchard" }),
    links: [{ id: "link-place", taskId: "t-pays", role: "Where it runs", wants: [], by: "owner", confirmed: true, number: 1 }],
    contains: [{ taskId: "t-pays", version: VERSION, is: "yes", says: `Deployment 9002 with commit ${RUNS.slice(0, 7)} is there, and its history has this change.`, link: `${PLACES}/compare/${VERSION}...${RUNS}` }],
    entries: [one(9002, 20, "Succeeded", RUNS), one(9001, 1500, "Succeeded, and is not active any more", OLDER)], more: false,
    news: [{ id: 2, event: "change.arrived", says: "It contains the change of this task now", at: at(18), reading: 9, version: RUNS, is: VERSION }], actions: [], data: "null",
  };
}

const PANELS: Record<string, string> = { [PULL]: "../../artifact-types/pull-request/panel.html", [FLAG]: "../../artifact-types/flag-file/panel.html" };

const needs = ({ state, request }: T.ArtifactAction): boolean => state === "asks" || state === "unsure" || (request !== undefined && requestNeedsYou(request));

const ONLY_YOU = "Only you can do this now, because your rules act there from then on.";
const RESTS = {
  still: "It is a draft, and nothing happens at a draft by itself.",
  unapproved: "It was a draft, or can have been one. It acts here only after your yes to exactly what is there now.",
};

type Refuse = (error: T.Refusal["error"], message: string) => Error;

export class Artifacts {
  kinds = kinds();
  refused: T.Refused[] = [];
  /** What the owner can name to bring in, by its path. */
  readonly folders = new Map<string, T.Kind>();
  /** Empty, so that the story of the tests is about its tasks. */
  readonly all = new Map<string, Kept>();
  readonly mergeReviews = new Map<string, T.MergeReview>();
  /** By project. */
  readonly #rules = new Map<string, T.ActionRule[]>();
  #number = 0;
  /** Their open addresses. Nobody can guess one, and each is good for one artifact. */
  readonly #panels = new Map<string, string>();
  /** What the panel of an artifact type is instead, for a test. */
  readonly files = new Map<string, string>();
  /** How an action ends the next time. */
  ends: { state: "did" | "asked" | "refused" | "unsure"; says: string } | undefined;
  /** The owner's name. */
  owner = "drew";
  readonly #refuse: Refuse;
  readonly #tell: (change: { tasks: string[]; projects: string[]; artifacts: string[] }) => void;
  readonly #projectOf: (task: string) => string;
  /** For what would happen at a task. */
  titleOf: (task: string) => string = (task) => task;
  isOver: (task: string) => boolean = () => false;

  constructor(refuse: Refuse, tell: (change: { tasks: string[]; projects: string[]; artifacts: string[] }) => void, projectOf: (task: string) => string) {
    this.#refuse = refuse;
    this.#tell = tell;
    this.#projectOf = projectOf;
  }

  /** A pull request and a flag at one task. */
  fill(): this {
    for (const one of [pullRequest(), flag()]) this.all.set(one.id, one);
    return this;
  }

  /** Where the work of that task runs. Its artifact type is there only with it. */
  deploys(): Kept {
    if (!this.kinds.some(({ id }) => id === PLACE)) this.kinds.push(own("deployment"));
    const one = deployment();
    this.all.set(one.id, one);
    return one;
  }

  /** Adds a built-in kind such as `jira-ticket` or `deployment` for tests and demos. */
  withKind(name: "deployment" | "jira-ticket" | "number-file" | "slack-thread"): T.Kind {
    const added = own(name);
    if (!this.kinds.some(({ id }) => id === added.id)) this.kinds.push(added);
    return this.kind(added.id);
  }

  /** What of it needs the owner. */
  inbox(titleOf: (task: string) => string | undefined): Omit<T.InboxItem, "id" | "project">[] {
    return [...this.all.values()].flatMap((one) => [
      ...one.actions.filter((action) => needs(action) && action.taskId !== undefined).map((action) => ({
        section: "needs_you" as const, kind: "action" as const, title: one.title === titleOf(action.taskId!) ? action.title : `${action.title}: ${one.title}`, detail: action.why ?? action.changes, taskId: action.taskId!, artifactId: one.id, actionId: action.id, at: action.at,
      })),
      ...one.links.flatMap(({ taskId, id }) => this.of(taskId).filter(({ linkId, held }) => linkId === id && held.length > 0).map(({ held }) => ({
        section: "needs_you" as const, kind: "news" as const, title: one.title === titleOf(taskId) ? "News from outside" : `News about ${one.title}`, detail: `${held.length === 1 ? held[0]!.says : `${held.length} news`} at “${one.title}”`, taskId, artifactId: one.id, at: held[0]!.at,
      }))),
    ]);
  }

  get(id: string): Kept {
    return this.#found(this.all.get(id));
  }

  #found<X>(value: X | undefined): X {
    if (value === undefined) throw this.#refuse("not_found", "This is not here any more.");
    return value;
  }

  kind(id: string): T.Kind {
    return this.#found(this.kinds.find((one) => one.id === id));
  }

  changed(one: Kept): void {
    const tasks = one.links.map(({ taskId }) => taskId);
    this.#tell({ tasks, projects: tasks.map(this.#projectOf), artifacts: [one.id] });
  }

  #summary(one: Kept): T.ArtifactSummary {
    const { entries: _, more: _m, news, actions, data: _d, beganAgainAt: _b, over: _o, wasDraft: _w, yes: _y, seen, ...rest } = one;
    return { ...rest, steps: stepsOf(one), asks: actions.filter(needs).length, unseen: news.filter(({ id, actionId }) => actionId === undefined && id > seen).length };
  }

  list = (): T.ArtifactSummary[] => [...this.all.values()].map((one) => this.#summary(one));

  /** News that holds words of others waits for the owner. The rest goes to the next agent. */
  of(taskId: string): T.TaskArtifact[] {
    return [...this.all.values()].flatMap((one) => one.links.filter((link) => link.taskId === taskId).map((link) => {
      const fresh = one.news.filter(({ id, actionId }) => actionId === undefined && !this.settled.has(`${link.id} ${id}`) && id > one.over).reverse();
      const kind = this.kind(one.kindId);
      const passes = (news: T.ArtifactNews) => !news.entry || kind.everyone || kind.people.some(({ id }) => id === news.entry!.byId) || this.settled.has(`${link.id} sent ${news.id}`);
      // Once the task is over, only what failed or went away again still needs a person.
      const asks = (news: T.ArtifactNews) => (this.isOver(taskId) ? ["request.failed", "change.left"].includes(news.event) : !passes(news));
      return { linkId: link.id, ...(link.access && { proposal: link.access }), artifact: this.#summary(one), held: fresh.filter(asks), waiting: fresh.filter((news) => !asks(news)), asksAgain: false };
    }));
  }
  /** News that nobody needs any more, or that the owner sent. */
  readonly settled = new Set<string>();

  rules = (project: string): T.Rules => ({ rules: this.#rules.get(project) ?? [], everywhere: [] });

  /** With the Lead goes what it might do. */
  endLead(project: string): void {
    this.#rules.set(project, this.rules(project).rules.filter(({ who }) => who !== "lead"));
  }

  /** The artifact type with what is different for the owner where this one is. */
  #here(one: Kept) {
    const kind = this.kind(one.kindId);
    const text = kind.override?.text;
    if (one.placeBefore === undefined) return { kind, ...differentAt(kind, text, one.place) };
    return { kind, ...unsureAt(kind, text) };
  }

  /** See `rest` of the mock. */
  resting: T.RulesRest[] = [];

  /** What a rule asked for this task is no question any more. A draft of somebody else still is one. */
  actAgain(task: string): void {
    this.resting = this.resting.filter(({ taskId }) => taskId !== task);
    for (const one of this.all.values()) {
      one.actions = one.actions.filter(({ by, state, taskId }) => !(by === "rule" && state === "asks" && taskId === task));
      this.changed(one);
    }
  }

  /** Whether no rule acts there: it is a draft, or it was one and the owner did not say yes to what is there. */
  #drafted(one: Kept): "still" | "unapproved" | undefined {
    const field = DRAFTS[one.kindId]?.field;
    if (one.fields.some(({ name, value }) => name === field && value === true)) return "still";
    return one.wasDraft && one.yes !== one.version ? "unapproved" : undefined;
  }

  /** Only a pull request can be merged here. */
  #hold(one: Kept): T.MergeHold | undefined {
    const now = (name: string) => (one.state === "known" ? one.fields.find((of) => of.name === name)?.value : undefined);
    if (one.kindId !== PULL || (now("state") === "merged" && !one.held)) return undefined;
    const there = now("on_hold");
    return { unknown: there === undefined, underWay: now("in_queue") === true || now("auto_merge") === true, ...(one.held && { own: one.held }), ...(there === true && { there: String(now("held_by") ?? "") }) };
  }

  /** How often it became a draft again. */
  #again = (one: Kept): number => Number(one.fields.find(({ name }) => name === DRAFTS[one.kindId]?.again)?.value ?? 0);

  rests = (id: string): boolean => this.#drafted(this.get(id)) !== undefined;

  /** What can happen there without another tap once the owner says yes to it, for every task that it belongs to. */
  #thenAfterDraft(one: Kept): T.ActsThen[] {
    const kind = this.kind(one.kindId);
    const all = one.links.filter(({ confirmed }) => confirmed).flatMap(({ taskId }) => (["by_itself", "lead", "worker"] as const).flatMap((whose) => this.#then(taskId, kind, this.#places(kind, one), one, undefined, whose).map(act => whose === "by_itself" ? act : { ...act, who: whose })));
    return all.filter(({ action, shown, who }, at) => all.findIndex((each) => each.action === action && each.shown === shown && each.who === who) === at);
  }

  shown(id: string): T.Artifact {
    const one = this.get(id);
    const { kind, actions, fields, who } = this.#here(one);
    const drafted = this.#drafted(one);
    const tasks = new Set(one.links.map(({ taskId }) => taskId));
    const rules = [...tasks].flatMap((task) => actions.flatMap((action): T.RuleHere[] => {
      const project = this.#projectOf(task);
      const { name } = action;
      const found = counting(this.rules(project).rules, { action: name, kindId: kind.id, artifactId: id, taskId: task });
      const wide = one.placeBefore === undefined ? who.get(name) : undefined;
      const waits = found?.rule.who === "owner" ? undefined : action.onlyYou ? ONLY_YOU : drafted && RESTS[drafted];
      const rule = (found && { ...found.rule, ...(action.unsure !== undefined && { rests: action.unsure }), ...(waits !== undefined && { rests: waits }) }) ?? (wide && { ...wide, number: 0, rests: waits, conditions: [...action.always, ...wide.conditions], says: ruleSaid({ fields }, action, { ...wide, conditions: [...action.always, ...wide.conditions] }, one.place) });
      if (!rule || rule.who === "owner") return [];
      return [{ projectId: project, taskId: task, number: rule.number, action: name, who: rule.who, says: rule.says, ...(!found && { from: action.from.who! }), ...(rule.rests !== undefined && { rests: rule.rests }), conditions: rule.conditions.map((each) => {
        const now = one.state === "known" ? holds(one.fields, each) : undefined;
        return { says: conditionSaid(fields, each), ...(now !== undefined && { holds: now }) };
      }), waitsFor: rule.conditions.filter((each) => holds(one.fields, each) !== true).map((each) => {
        const of = fields.find(({ name: field }) => field === each.field);
        const value = one.fields.find(({ name: field }) => field === each.field)?.value;
        const title = of?.title ?? partOf(each.field) ?? each.field;
        return { title, needs: conditionSaid(fields, each).slice(`“${title}” is `.length), ...(value !== undefined && { is: within(of, value) }) };
      }) }];
    }));
    const { seen: _, over: __, wasDraft: _w, yes: _y, held: _h, ...rest } = one;
    const hold = this.#hold(one);
    const stops = hold && whyHeld(hold);
    const { asks, steps, unseen } = this.#summary(one);
    const panel = kind.hasPanel && kind.agreedAt !== undefined && this.#panelOf(kind.id) !== undefined;
    let address = [...this.#panels].find(([, of]) => of === id)?.[0];
    if (panel && address === undefined) this.#panels.set((address = `/panels/${randomUUID()}`), id);
    const links = one.links.map((link) => {
      if (link.confirmed || drafted) return link;
      const places = this.#places(kind, one);
      const acts = (who: "by_itself" | "lead" | "worker") => this.#then(link.taskId, kind, places, one, undefined, who);
      return { ...link, byItself: acts("by_itself"), lead: acts("lead"), worker: acts("worker") };
    });
    const byItself = this.#thenThere(one);
    const waits = drafted === "still" || (drafted === "unapproved" && rules.some(({ who }) => who !== "owner"));
    return { ...rest, links, ...(byItself.length && { byItself }), ...(waits && { afterDraft: { still: drafted === "still", again: this.#again(one), byItself: this.#thenAfterDraft(one) } }), rulesRest: this.resting.filter(({ taskId }) => links.some((link) => link.taskId === taskId)), asks, steps, unseen, rules, can: actions.map((action) => (stops !== undefined && action.name === "merge" ? { ...action, rests: stops } : action)), ...(hold && { hold }), kindFields: fields, fields: rest.fields.map((field) => ({ ...field, title: fields.find((of) => of.name === field.name)?.title ?? field.title })), ...(panel && { panel: { address: address!, version: kind.shown } }) };
  }

  #panelOf = (kind: string): string | undefined => this.files.get(kind) ?? (PANELS[kind] === undefined ? undefined : file(PANELS[kind]));

  panel(address: string): ReturnType<typeof asPanel> | undefined {
    const id = this.#panels.get(address);
    const text = id === undefined ? undefined : this.#panelOf(this.get(id).kindId);
    return text === undefined ? undefined : asPanel(text);
  }

  /** Whether an artifact type says already with what it found where that is. */
  knowsPlace = true;
  /** Where the first reading of a new one says it is, if that is somewhere else. */
  readAt: string | undefined;

  find(text: string): T.Found {
    const trimmed = text.trim();
    const pull = /^https:\/\/([\w.-]+)\/([\w.-]+\/[\w.-]+)\/pull\/(\d+)/.exec(trimmed);
    const deploy = /^https:\/\/([\w.-]+)\/([\w.-]+\/[\w.-]+)\/deployments\/([^\s?#]+)/.exec(trimmed);
    const jira = /^https:\/\/([\w.-]+)\/browse\/([A-Z][A-Z0-9_]*-\d+)/i.exec(trimmed);
    const named = /^\/[^#]+\.json#(.+)$/.exec(trimmed);
    if (/^https:\/\/tracker\.example\.com\//.test(trimmed)) return { found: [], problems: ["“Ticket” may know this. It waits for your yes in Settings, under Kinds."], hints: [] };
    const [kindId, theirs, title, place, link] = pull ? [PULL, `${pull[2]}#${pull[3]}`, `${pull[2]} #${pull[3]}`, `${pull[1]}/${pull[2]}`, trimmed]
      : deploy && this.kinds.some(({ id }) => id === PLACE) ? [PLACE, `${deploy[1]}/${deploy[2]}/${deploy[3]}`, `${deploy[3]} of ${deploy[2]!.split("/")[1]}`, `${deploy[1]}/${deploy[2]}`, trimmed]
      : jira && this.kinds.some(({ id }) => id === "orchard/jira-ticket") ? ["orchard/jira-ticket", `${jira[1]}/${jira[2]!.toUpperCase()}`, `${jira[2]!.toUpperCase()}: Linked ticket`, `${jira[1]}/${jira[2]!.split("-")[0]!.toUpperCase()}`, trimmed]
      : named ? [FLAG, trimmed, named[1]!, trimmed.split("#")[0]!, undefined] : [];
    if (kindId === undefined) return { found: [], problems: [], hints: /^~?\//.test(text) ? ["Local flagd flag: A flag needs the path of its file, then # and its name, such as /home/kim/flags.json#menu."] : [] };
    if (!this.kind(kindId).agreedAt) return { found: [], problems: [`“${this.kind(kindId).title}” may know this. It waits for your yes in Settings, under Kinds.`], hints: [] };
    const there = [...this.all.values()].find((one) => one.kindId === kindId && (one.theirs === theirs || one.id === `art ${theirs}` || one.link === trimmed));
    return { found: [{ kindId, theirs: theirs!, title: there?.title ?? title!, ...(link !== undefined && { link }), ...(this.knowsPlace && place !== undefined && { place }), ...(there && { artifactId: there.id }) }], problems: [], hints: [] };
  }

  #known = ({ kindId, theirs }: Pick<T.LinkArtifact, "kindId" | "theirs">): Kept | undefined =>
    [...this.all.values()].find((one) => one.kindId === kindId && (one.theirs === theirs || one.id === `art ${theirs}` || one.link?.replace("/pull/", "#").endsWith(`/${theirs}`)));

  /** What the owner's rules allow at it as soon as it is linked to this task. */
  would(taskId: string, kindId: string, theirs: string, place?: string): T.WouldAct {
    const kind = this.kind(kindId);
    const there = this.#known({ kindId, theirs });
    if (there && this.#drafted(there)) return { byItself: [], lead: [], worker: [] };
    const places = this.#places(kind, there, place);
    return {
      byItself: this.#then(taskId, kind, places, there, undefined, "by_itself"),
      lead: this.#then(taskId, kind, places, there, undefined, "lead"),
      worker: this.#then(taskId, kind, places, there, undefined, "worker"),
    };
  }

  /** Where rules can count for one without another word of the owner: where it counts now, or anywhere if nobody knows that. */
  #places(kind: T.Kind, there: Kept | undefined, said?: string) {
    const text = kind.override?.text;
    const counted = there?.placeBefore ?? there?.place ?? said;
    return (counted === undefined ? [undefined, ...placesOf(text)] : [counted]).map((at) => differentAt(kind, text, at));
  }

  /** What can happen by itself once the owner says that it is right where it is now. */
  #thenThere(one: Kept): T.ActsThen[] {
    if (one.placeBefore === undefined || one.place === undefined || this.#drafted(one)) return [];
    const kind = this.kind(one.kindId);
    const all = one.links.filter(({ confirmed }) => confirmed).flatMap(({ taskId }) => this.#then(taskId, kind, [differentAt(kind, kind.override?.text, one.place)], one));
    return all.filter(({ action, shown }, at) => all.findIndex((each) => each.action === action && each.shown === shown) === at);
  }

  #then(taskId: string, { id: kindId }: T.Kind, all: Pick<ReturnType<typeof differentAt>, "actions" | "who">[], there?: Kept, project = this.#projectOf(taskId), wanted: "by_itself" | "lead" | "worker" = "by_itself"): T.ActsThen[] {
    const { rules } = this.rules(project);
    const acts = all.flatMap(({ actions, who }) => actions.filter(({ name }) => {
      const rule = counting(rules, { action: name, kindId, artifactId: there?.id ?? "", taskId })?.rule ?? who.get(name);
      if (!rule || rule.who !== wanted || name === DRAFTS[kindId]?.ends) return false;
      return !("rests" in rule) || rule.rests === undefined || rule.rests === "The project is paused.";
    }));
    const found = new Map(acts.map(({ name, title, shown }) => [`${name} ${shown}`, { action: name, title, shown }]));
    return [...found.values()].sort((a, b) => a.title.localeCompare(b.title)).map((act) => ({
      ...act, taskId, decision: wanted === "by_itself"
        ? `${act.title} can then happen by itself, by your rule, also right away.`
        : `By your rule, the ${wanted === "worker" ? "worker" : "Lead"} may then do “${act.title}” without asking you.`,
    }));
  }

  /** Refuses a tap whose page named less than what can happen by itself now. */
  read(shown: T.ActsThen[] | undefined, now: T.ActsThen[]): void {
    if (actsMore(shown ?? [], now)) throw this.#refuse("outdated", "Your rules let something else happen by itself now. Look at it again.");
  }

  link(body: T.LinkArtifact): string {
    const now = this.would(body.taskId, body.kindId, body.theirs, body.place);
    this.read(body.byItself, now.byItself);
    if (actsMore(body.lead ?? [], now.lead) || actsMore(body.worker ?? [], now.worker)) {
      throw this.#refuse("outdated", "Your rules let an agent do something else now. Look at it again.");
    }
    if (!!body.endsYes !== !!now.endsYes) throw this.#refuse("outdated", "What happens to your approval has changed.");
    return this.#link(body);
  }

  #link(body: T.LinkArtifact): string {
    const base = body.kindId === PULL ? pullRequest() : body.kindId === PLACE ? deployment() : flag();
    const kind = this.kinds.find(({ id }) => id === body.kindId);
    const fallbackTitle = body.kindId === FLAG ? body.theirs.split("#").at(-1)! : body.theirs;
    const [repo, num] = body.kindId === PULL ? body.theirs.split("#") : [];
    const host = body.place?.split("/")[0] ?? "github.example";
    const link = body.kindId === PULL && repo && num ? `https://${host}/${repo}/pull/${num}` : undefined;
    const one: Kept = this.#known(body) ?? { ...base, id: `art ${body.theirs}`, kindId: body.kindId, theirs: body.theirs, kind: kind?.title ?? base.kind, ...(kind?.icon !== undefined && { icon: kind.icon }), title: fallbackTitle, ...(link !== undefined ? { link } : {}), news: [], actions: [], entries: [], links: [], seen: 0, over: 0, ...(body.place !== undefined && { place: this.readAt ?? body.place, ...(this.readAt !== undefined && { placeBefore: body.place }) }) };
    if (one.place === undefined && body.place !== undefined) one.place = body.place;
    if (one.links.some(({ taskId }) => taskId === body.taskId)) throw this.#refuse("blocked", "It is linked to this task already.");
    one.links.push({ id: `link-${randomUUID()}`, taskId: body.taskId, role: body.role, wants: body.wants, by: "owner", confirmed: true, number: 1, ...(body.phaseId !== undefined && { phaseId: body.phaseId }) });
    this.all.set(one.id, one);
    this.changed(one);
    return one.id;
  }

  /** How its artifact type opens one there, with what is different for the owner. Nothing if `gh` does. */
  opening({ opens, host, repository }: T.Upstream): T.KindAction | undefined {
    const one = this.kinds.find(({ id, agreedAt }) => id === PULL && agreedAt !== undefined);
    if (!one?.creates || (opens ?? PULL) !== PULL) return undefined;
    const place = `${host}/${repository}`;
    const here = differentAt(withCreate(one), one.override?.text, place).actions.find(({ name }) => name === "create");
    if (!here) throw this.#refuse("blocked", `You hid “${creates().title}” of the artifact type ${one.title} for ${place}, so nobody can use it there. GitHub's program gh can open it instead, if you choose that in the project's settings under “On GitHub” and look again at what would be sent.`);
    return here;
  }

  /** The artifact type of a pull request that Orchard opens, if it may run. */
  becomes(upstream: T.Upstream, taskId: string, project?: string): T.Becomes | undefined {
    const one = this.kinds.find(({ id, agreedAt }) => id === PULL && agreedAt !== undefined);
    if (!one) return undefined;
    const here = differentAt(one, one.override?.text, `${upstream.host}/${upstream.repository}`);
    const how = this.opening(upstream);
    return { kindId: one.id, title: one.title, opens: how !== undefined, ...(how && { shown: how.shown }), byItself: this.#then(taskId, one, [here], undefined, project) };
  }

  /** What Orchard opened stands at its task, and is confirmed only if the owner's tap named its artifact type. */
  opened(taskId: string, { repository, number, address, branch, base, draft, title, commit }: T.SentPullRequest, confirmed: boolean): string {
    const id = this.#link({ requestId: randomUUID(), kindId: PULL, theirs: `${repository}#${number}`, taskId, role: "The pull request of this work", wants: [] });
    const one = this.get(id);
    const now: Record<string, string | number | boolean> = { state: "open", draft, checks: "waiting", on_hold: false, number: number!, repository, base, head: branch };
    Object.assign(one, { title, link: address, version: commit, reading: 1, fields: reading(PULL, now), wasDraft: draft });
    one.links.at(-1)!.confirmed = confirmed;
    this.changed(one);
    return id;
  }

  /** Something happens outside, and the next look finds it. */
  happens(id: string, event: string, fields: Record<string, string | number | boolean> = {}, more: { entry?: T.ArtifactEntry; data?: object; version?: string } = {}): void {
    const one = this.get(id);
    const says = this.kind(one.kindId).events.find(({ name }) => name === event)?.says ?? event;
    const again = this.#again(one);
    one.fields = one.fields.map(({ tone, ...field }) => {
      const value = fields[field.name];
      if (value === undefined) return { ...field, ...(tone && { tone }) };
      const next = TONES[one.kindId]?.[field.name]?.[String(value)];
      return { ...field, value, ...(next && { tone: next }) };
    });
    if (more.entry) one.entries.unshift(more.entry);
    if (more.data) one.data = JSON.stringify({ ...JSON.parse(one.data) as object, ...more.data });
    if (more.version && more.version !== one.version) {
      one.version = more.version;
      delete one.yes;
    }
    if (this.#again(one) > again) delete one.yes;
    if (this.#drafted(one) === "still") one.wasDraft = true;
    one.reading += 1;
    one.readAt = at(0);
    one.news.unshift({ id: Math.max(0, one.seen, ...one.news.map((each) => each.id)) + 1, event, says, at: at(0), reading: one.reading, ...(more.entry && { entry: more.entry }) });
    this.changed(one);
    this.#fire(one);
  }

  /** What the owner let happen by itself, once every condition holds. */
  #fire(one: Kept): void {
    for (const here of this.shown(one.id).rules) {
      if (here.who !== "by_itself" || here.rests || here.conditions.some((each) => each.holds !== true)) continue;
      if (one.actions.some((each) => each.by === "rule" && each.action === here.action && each.version === one.version)) continue;
      const rule = here.number ? this.rules(here.projectId).rules.find(({ number }) => number === here.number)! : this.#here(one).who.get(here.action)!;
      const input = rule.input.flatMap(({ name, is, from, step, atMost }) => {
        const now = one.fields.find((each) => each.name === from)?.value;
        const value = is ?? (typeof now === "number" ? Math.min(now + Number(step), Number(atMost ?? Infinity)) : undefined);
        return value === undefined ? [] : [{ name, value }];
      });
      this.#does(one, here.action, input, "rule", { rule: here.says });
    }
  }

  /** How the newest request goes on, as the Host says it. */
  answers(id: string, next: Partial<T.AskedOutside>): void {
    const one = this.get(id);
    const { request } = one.actions.find((each) => each.request?.tries.length)!;
    Object.assign(request!, next);
    const { state, outcome, link } = request!;
    Object.assign(request!.tries.at(-1)!, { state, ...(outcome !== undefined && { outcome }), ...(link !== undefined && { link }) });
    this.changed(one);
  }

  /** The pause is over, and the same rule asks again. */
  asksAgain(id: string): void {
    const one = this.get(id);
    const last = one.actions.find((each) => each.request?.tries.length)!;
    this.#does(one, last.action, last.input, last.by, { ...(last.rule !== undefined && { rule: last.rule }) });
  }

  #does(one: Kept, name: string, input: T.InputValue[], by: T.ActionBy, more: Partial<T.ArtifactAction> = {}): T.ArtifactAction {
    const { actions, runs: all } = this.#here(one);
    const runs = all.get(name);
    const action = this.#found(actions.find((each) => each.name === name));
    const fixed = fixedNow(action, one.version);
    const get = (key: string) => [...input, ...fixed].find((each) => each.name === key)?.value;
    const { state, says } = this.ends ?? { state: action.from.later ? "asked" as const : "did" as const, says: action.from.later ? "The comment is there." : "" };
    this.ends = undefined;
    const done: T.ArtifactAction = {
      id: `act-${randomUUID()}`, artifactId: one.id, artifact: one.title, action: name, title: action.title, input: [...input, ...fixed.map(({ name: key, value }) => ({ name: key, value }))], changes: changesSaid(action.changes, [...input, ...fixed], this.kind(one.kindId).actions.find((each) => each.name === runs)!.input) ?? action.title, protects: action.protects, version: one.version ?? "", state, by, at: at(0), decidedAt: at(0), endedAt: at(0),
      ...(by === "owner" && { decidedBy: this.owner }), seenByOthers: action.seenByOthers, canBeUndone: action.canBeUndone, ...(one.actsAs && { actsAs: one.actsAs }), ...(action.risk && { risk: action.risk }), says, ...(one.links[0] && { taskId: one.links[0].taskId }), ...more,
    };
    if (state === "asked") {
      const before = one.actions.find((each) => each.action === name && each.version === one.version && each.request?.tries.length)?.request;
      const { minutes, part } = action.later!;
      done.request = { state: "asked", also: [], since: at(0), until: at(-minutes), ...(part !== undefined && { part }), tries: [...(by === "rule" ? before?.tries ?? [] : []), { actionId: done.id, at: at(0), state: "asked" }] };
      if (before) before.tries = [];
      delete before?.nextAt;
    }
    if (state === "did") {
      const now = (name: string) => one.fields.find((each) => each.name === name)?.value;
      if (one.kindId === FLAG) {
        const was = Number(now("percent"));
        const percent = runs === "set_share" || runs === "advance" ? get("variant") === "new" ? Number(get("percent")) : 100 - Number(get("percent")) : was;
        if (percent !== was) one.news.unshift({ id: Math.max(one.seen, ...one.news.map((each) => each.id)) + 1, event: "split_changed", says: "The share for the first variant changed", at: at(0), reading: one.reading + 1, was, is: percent, actionId: done.id });
        one.fields = runs === "finish_rollout" ? reading(FLAG, { state: now("state"), default_variant: get("variant"), targeting: "static", variants }) : flagFields(String(get("state") ?? now("state")), percent);
        one.data = JSON.stringify(runs === "finish_rollout" ? { ...shares(percent), targeting: null, shares: [] } : shares(percent));
        one.version = `v${Number(one.version!.slice(1)) + 1}`;
        done.says = "The flag has the requested setting.";
      } else if (runs === "merge") {
        one.fields = one.fields.map((field) => (field.name === "state" ? { ...field, value: "merged", tone: "good" as const } : field));
        done.says = `Merged ${one.version?.slice(0, 7)} into main.`;
      } else if (runs === "comment" || runs === "answer") {
        const id = `line-${randomUUID().slice(0, 6)}`;
        const about = one.entries.find((each) => each.id === get("comment"));
        one.entries.unshift(entry(id, runs === "answer" ? "Comment on a line" : "Comment", "drew", 0, String(get("text")), { ours: true, ...(about?.place && { place: about.place, replyTo: about.replyTo ?? about.id }) }));
        const data = JSON.parse(one.data) as { conversations: { comments: string[] }[] };
        data.conversations.find(({ comments }) => comments.includes(String(get("comment"))))?.comments.push(id);
        one.data = JSON.stringify(data);
        done.says = "It stands there now.";
      } else if (runs === DRAFTS[one.kindId]?.ends) {
        one.fields = one.fields.map((field) => (field.name === DRAFTS[one.kindId]!.field ? { ...field, value: false } : field));
        done.says = "It is no draft any more.";
      } else done.says ||= action.changes;
      one.reading += 1;
    }
    one.readAt = at(0);
    one.actions.unshift(done);
    this.changed(one);
    return done;
  }

  change([kind, id = "", part, more]: string[], body: never, project?: string): unknown {
    if (kind === "kinds") {
      if (!id) {
        const { folder } = body as T.BringKind;
        const copy = this.folders.get(folder);
        if (!copy) throw this.#refuse("invalid", `Nothing was copied. ${folder}/artifact-type.json is missing.`);
        const there = this.kinds.find((each) => each.id === copy.id);
        const next = { ...copy, copiedFrom: folder };
        if (there?.agreedAt === undefined) this.kinds = [...this.kinds.filter((each) => each !== there), next];
        else if (there.shown === next.shown) delete there.newer;
        else there.newer = next;
        this.#tell({ tasks: [], projects: [], artifacts: [] });
        return this.allKinds();
      }
      if (part === "take-out") {
        const { shown, uses } = body as T.TakeOutKind;
        const there = this.allKinds().attached.find((each) => each.id === id);
        if (there?.newer?.shown === shown) delete this.kind(id).newer;
        else if (there && (there.shown !== shown || there.uses.map((use) => use.id).join() !== uses.join())) throw this.#refuse("outdated", "Its files or what uses it have changed since.");
        else this.kinds = this.kinds.filter((each) => each.id !== id);
        this.#tell({ tasks: [], projects: [], artifacts: [] });
        return this.allKinds();
      }
      const one = this.kind(id);
      if (part === "override") {
        const { text, after, files } = body as Partial<T.SetOverride>;
        if (more === "look") {
          const own = one.override;
          const { problems, changes } = text === undefined ? { problems: [], changes: [] } : look(withCreate(one), text);
          if (problems.length) return { problems, changes, atOnce: [] };
          if (text === undefined) delete one.override;
          else one.override = { number: 0, text, changes, rests: [], unusedPlaces: [], by: this.owner, at: at(0) };
          const tasks = [...this.all.values()].filter((each) => each.kindId === id && this.shown(each.id).rules.some((rule) => (rule.number === 0 || text === undefined) && rule.who === "by_itself" && rule.conditions.every(({ holds: does }) => does))).flatMap(({ links }) => links.map(({ taskId }) => taskId));
          if (own) one.override = own;
          else delete one.override;
          return { problems, changes, atOnce: tasks.map((taskId) => ({ taskId, title: this.titleOf(taskId) })) };
        }
        if (after !== (one.override?.number ?? 0)) throw this.#refuse("outdated", "What is different for you has changed since the page showed it.");
        if (files !== one.shown) throw this.#refuse("outdated", "The files of its artifact type changed since the page showed them.");
        if (more === "remove" || text === undefined) delete one.override;
        else {
          const { problems, changes } = look(withCreate(one), text);
          if (problems[0]) throw this.#refuse("invalid", `${problems[0].at}: ${problems[0].why}.`);
          const places = placesOf(text);
          one.override = { number: ++this.#number, text, changes, rests: [], unusedPlaces: places.filter((place) => ![...this.all.values()].some((each) => each.place === place)), by: this.owner, at: at(0) };
        }
        for (const each of this.all.values()) if (each.kindId === id) this.#fire(each);
      } else if (part === "agree" && (body as T.AgreeToKind).override !== one.override?.number) {
        throw this.#refuse("outdated", "What is different for you has changed since the page showed it.");
      } else if (part === "agree" && one.newer?.shown === (body as T.AgreeToKind).shown) {
        this.kinds = this.kinds.map((each) => (each === one ? { ...one.newer!, agreedAt: at(0), yesAt: at(0), changed: [] } : each));
      } else if (part === "agree") {
        if (one.shown !== (body as T.AgreeToKind).shown) throw this.#refuse("outdated", "Its files changed since the page showed them.");
        Object.assign(one, { agreedAt: at(0), yesAt: at(0), changed: [] });
      } else if (part === "take-back") {
        delete one.agreedAt;
        delete one.yesAt;
      } else {
        const { person, name = "", choose } = body as T.ChoosePerson;
        if (person === undefined) one.everyone = choose;
        else one.people = one.people.filter((each) => each.id !== person).concat(choose ? { id: person, name } : []);
      }
      const its = [...this.all.values()].filter((each) => each.kindId === id);
      if (its.length) its.forEach((each) => this.changed(each));
      else this.#tell({ tasks: [], projects: [], artifacts: [] });
      return this.allKinds();
    }
    if (kind === "projects") {
      const rules = this.rules(project!).rules;
      if (part === "rules" && more === "end") this.#rules.set(project!, []);
      else {
        const { requestId: _, kindId, action: name, taskId, artifactId, who, conditions, input, everyHours, when, again: tries, number, shown } = body as T.SetRule;
        const mine = (rule: T.ActionRule) => rule.kindId === kindId && rule.action === name && rule.taskId === taskId && rule.artifactId === artifactId;
        const before = rules.find(mine);
        if ((before?.number ?? 0) !== number) throw this.#refuse("outdated", "This rule has changed since the page showed it.");
        const there = [...this.all.values()].find((each) => each.id === artifactId || (artifactId === undefined && each.kindId === kindId));
        const { actions, fields } = there ? this.#here(there) : differentAt(this.kind(kindId), this.kind(kindId).override?.text);
        const action = this.#found(actions.find((each) => each.name === name));
        if (who !== undefined && who !== "owner" && action.onlyYou) throw this.#refuse("blocked", `“${action.title}” is always your own tap, because your rules act there from then on.`);
        if (action.shown !== shown) throw this.#refuse("outdated", "The files of its artifact type changed since the page showed them.");
        const next = rules.filter((rule) => !mine(rule));
        const scope: Scope = artifactId !== undefined ? "one" : taskId !== undefined ? "task" : "project";
        const ready = [...action.always, ...action.choices.find((one) => one.name === when)?.conditions ?? []];
        const every = [...ready, ...conditions.filter((one) => !ready.some((other) => JSON.stringify(other) === JSON.stringify(one)))];
        const again = who === "by_itself" && action.later ? tries ?? AGAIN : undefined;
        if (who === "by_itself" && !every.length) throw this.#refuse("invalid", "Choose at least one condition.");
        if (who) next.push({ kindId, action: name, title: action.title, who, conditions: every, input, says: ruleSaid({ fields }, action, { who, conditions: every, input, everyHours, again, scope }), by: this.owner, at: at(0), number: ++this.#number, ...(taskId !== undefined && { taskId }), ...(artifactId !== undefined && { artifactId }), ...(everyHours !== undefined && { everyHours }), ...(when !== undefined && { when }), ...(again && { again }) });
        this.#rules.set(project!, next);
      }
      for (const one of this.all.values()) {
        this.changed(one);
        this.#fire(one);
      }
      return this.rules(project!);
    }
    if (kind === "links") {
      const one = this.#found([...this.all.values()].find((each) => each.links.some((link) => link.id === id)));
      const link = one.links.find((each) => each.id === id)!;
      if (part === "access") {
        const { number, action, allow, shown } = body as T.SetTaskAccess;
        if (!link.access || link.number !== number || link.access.shown !== shown || (action !== "comment" && action !== "change") || link.access[action] !== !allow) throw this.#refuse("outdated", "This has changed since the page showed it.");
        link.access[action] = allow;
        link.access.shown = randomUUID();
        link.number++;
      } else if (part === "news") {
        const { news, send } = body as T.HandleNews;
        for (const n of news) this.settled.add(send ? `${id} sent ${n}` : `${id} ${n}`);
      } else {
        const { number, ...next } = body as T.ChangeLink;
        if (number !== link.number) throw this.#refuse("outdated", "This has changed since the page showed it.");
        if (part !== "unlink" && !link.confirmed) {
          const current = this.shown(one.id).links.find((each) => each.id === id)!;
          for (const who of ["byItself", "lead", "worker"] as const) this.read(next[who], current[who] ?? []);
        }
        const ends = part === "unlink" ? link.unlinkEndsYes : !link.confirmed && link.confirmEndsYes;
        if (!!next.endsYes !== !!ends) throw this.#refuse("outdated", "What happens to your approval has changed.");
        if (part === "unlink") one.links = one.links.filter((each) => each !== link);
        else Object.assign(link, { role: next.role, wants: next.wants, confirmed: true, number: number + 1, phaseId: next.phaseId });
      }
      this.changed(one);
      this.#tell({ tasks: [link.taskId], projects: [], artifacts: [one.id] });
      return this.shown(one.id);
    }
    if (kind === "actions") {
      const one = this.#found([...this.all.values()].find((each) => each.actions.some((action) => action.id === id)));
      const action = one.actions.find((each) => each.id === id)!;
      if (part === "decline") Object.assign(action, { state: "declined", decidedAt: at(0), decidedBy: this.owner });
      else if (action.request) Object.assign(action.request, (body as T.SettleAction).happened ? { state: "happened" } : { state: "failed", stopped: "settled" });
      else action.state = (body as T.SettleAction).happened ? "did" : "did_not";
      this.changed(one);
      return action;
    }
    const one = this.get(id);
    if (part === "rule") {
      const { actions, fields } = this.#here(one);
      const proposed = body as T.LookAtRule;
      const action = actions.find(({ name }) => name === proposed.action)!;
      const ready = action.choices.find(({ name }) => name === proposed.when);
      const conditions = [...action.always, ...(ready?.conditions ?? []).filter((one) => !action.always.some((fixed) => JSON.stringify(fixed) === JSON.stringify(one))), ...proposed.conditions];
      const rule = ruleSaid({ fields }, action, { ...proposed, scope: proposed.scope as Scope, conditions }, one.place);
      return { decision: "", rule: [rule, proposed.who !== "owner" && action.unprotected].filter(Boolean).join(" ") };
    }
    if (part === "act") {
      const { action, input, version, shown, proposal, byItself } = body as T.ActOnArtifact;
      const { kind: of, actions } = this.#here(one);
      const its = this.#found(actions.find(({ name }) => name === action));
      if (version !== (one.version ?? "")) throw this.#refuse("outdated", "It has changed outside since you read this. Look at it again.");
      const hold = action === "merge" ? this.#hold(one) : undefined;
      const stops = hold && whyHeld(hold);
      if (stops !== undefined) throw this.#refuse("blocked", stops);
      if (shown !== its.shown || !of.agreedAt) throw this.#refuse("outdated", "The files of its artifact type changed since the page showed them.");
      const no = wrong(its.input, input, one.entries);
      if (no) throw this.#refuse("invalid", no);
      const draft = proposal === undefined ? undefined : one.actions.find((each) => each.id === proposal);
      if (proposal !== undefined && draft?.state !== "asks") throw this.#refuse("outdated", "This draft was answered already.");
      if (its.onlyYou) {
        this.read(byItself, this.#thenAfterDraft(one));
        one.wasDraft = true;
        one.yes = one.version ?? "";
      }
      if (draft) one.actions = one.actions.filter((each) => each !== draft);
      const done = this.#does(one, action, input, draft?.by ?? "owner", { decidedBy: this.owner, ...(draft?.why !== undefined && { why: draft.why }) });
      // What the owner did can be what a rule waited for.
      this.#fire(one);
      return done;
    }
    if (part === "seen") one.seen = Math.max(one.seen, (body as T.SeeNews).newest);
    else if (part === "look") one.readAt = at(0);
    else if (part === "hold" && more === "end") {
      if ((body as T.EndHold).number !== one.held?.number) throw this.#refuse("outdated", "This has changed since the page showed it.");
      if ((body as T.EndHold).afterHold !== this.shown(one.id).hold?.afterHold) throw this.#refuse("outdated", "What happens without the hold has changed.");
      delete one.held;
    }
    else if (part === "hold") one.held = one.held?.on === undefined && one.held || { number: ++this.#number, by: this.owner, at: at(0) };
    else if (part === "confirm-merge") {
      const review = this.mergeReviews.get(id);
      if (!review?.shown || review.shown !== (body as T.ConfirmMerge).shown || one.version !== review.head || one.mergeOffer?.waiting) throw this.#refuse("outdated", "This change needs another review.");
      one.mergeOffer = { taskId: review.taskId, number: review.number, waiting: "Waiting for checks.", withdraw: ++this.#number };
    }
    else if (part === "withdraw-merge") {
      const { taskId, number } = body as T.WithdrawMerge;
      if (one.mergeOffer?.withdraw !== number || one.mergeOffer.taskId !== taskId) throw this.#refuse("outdated", "The confirmation has changed.");
      one.mergeOffer = { taskId, number: one.mergeOffer.number };
    }
    else if (part === "after-draft") {
      const { version, again, byItself } = body as T.YesAfterDraft;
      if (version !== (one.version ?? "") || again !== this.#again(one) || this.#drafted(one) !== "unapproved") throw this.#refuse("outdated", "It has changed since the page showed it.");
      this.read(byItself, this.#thenAfterDraft(one));
      one.yes = version;
      this.#fire(one);
    }
    else if (part === "place") {
      if ((body as T.ConfirmPlace).place !== one.place) throw this.#refuse("outdated", "It is somewhere else again since the page showed it.");
      this.read((body as T.ConfirmPlace).byItself, this.#thenThere(one));
      delete one.placeBefore;
      this.#fire(one);
    }
    else throw this.#refuse("not_found", "There is nothing at this address.");
    this.changed(one);
    return this.shown(id);
  }

  /** Only one that can be taken out says what uses it. */
  #uses = (kind: T.Kind): T.KindUse[] => (kind.copiedFrom === undefined ? [] : [
    ...[...this.all.values()].filter((one) => one.kindId === kind.id && one.links.length).map(({ id, title }) => ({ id, says: title, artifactId: id })),
    ...[...this.#rules.values()].flat().filter((rule) => rule.kindId === kind.id && rule.who !== "owner").map(({ number, says }) => ({ id: `rule ${number}`, says })),
  ]);

  allKinds = (): T.Kinds => ({ refused: this.refused, missing: [], attached: this.kinds.map((kind) => {
    const { actions, fields } = differentAt(kind, kind.override?.text);
    return { ...kind, actions, fields, uses: this.#uses(kind) };
  }), folder: "/Users/you/.orchard/artifact-types" });
}
