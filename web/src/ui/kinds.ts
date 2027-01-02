import type { ActionRule, Artifact, ArtifactSummary, ArtifactAction, ArtifactEntry, ArtifactField, Again, Condition, FieldType, How, FromYou, InputLimit, InputValue, Kind, KindAction, KindField, KindInput, KindOverride, RuleHere, WhoMay } from "../api/types.ts";
import { timeNow } from "./settings.ts";
import { numberOf } from "./tabs.ts";
import { list } from "./words.ts";

// How the page says what an artifact type told Orchard: its fields, its inputs and the rules of the owner.
// contracts/artifact has the meaning of each. The Host decides; this is for what the owner is still choosing.

type Value = string | number | boolean;

/** A version is a commit or a long number. Its beginning is enough to tell it from another one. */
export const versionSaid = (version: string | undefined): string | undefined => (version === undefined ? undefined : version.length > 12 ? version.slice(0, 7) : version);

export const whoWord: Record<WhoMay, string> = { owner: "Only me", lead: "The Lead", worker: "The worker", by_itself: "By itself" };
export const whoLabel: Record<WhoMay, string> = { owner: "Only you", lead: "You and the Lead", worker: "You and the worker", by_itself: "By itself" };
export const howWord: Record<How, string> = { wake: "Ends a wait", batch: "With the next messages", observe: "Only on this page" };

const TONE_RANK: Record<string, number> = { bad: 0, warn: 1, good: 2 };

/** What needs attention comes first, then known facts, then empty ones. */
export function orderedFields(fields: ArtifactField[]): ArtifactField[] {
  return [...fields].sort((a, b) => {
    const ra = a.tone !== undefined ? TONE_RANK[a.tone] ?? 3 : a.value === undefined || a.value === false ? 4 : 3;
    const rb = b.tone !== undefined ? TONE_RANK[b.tone] ?? 3 : b.value === undefined || b.value === false ? 4 : 3;
    return ra - rb;
  });
}

/** Where it stands, in at most three facts: what stands on top of an artifact and in its line in a list. */
export const firstFields = (fields: ArtifactField[]): ArtifactField[] => orderedFields(fields).filter(({ value }) => value !== undefined && value !== false).slice(0, 3);

/** Plain-English description of what values a fact can hold, for someone who never saw JSON. */
export function fieldTypeWord(field: Pick<KindField, "type" | "values" | "valueTitles">): string {
  if (field.type === "yes_no") return "Yes or no";
  if (field.type === "number") return "Number";
  if (field.type === "time") return "Date and time";
  if (field.type === "link") return "Link";
  if (field.type === "choice" && field.values.length > 0) {
    const words = field.values.map((one) => within(field, one));
    return words.length <= 5 ? words.join(" · ") : `${words.slice(0, 4).join(" · ")} · +${words.length - 4} more`;
  }
  return "Text";
}

/** Replaces legacy "news" wording from the Host so the word never appears on the page. */
export function updateWords(text: string): string {
  return text
    .replace(/^News from outside$/, "Update from outside")
    .replace(/^News about /, "Update on ")
    .replace(/^One piece of news waits for you\.$/, "One update waits for you.")
    .replace(/^(\d+) pieces of news wait for you\.$/, "$1 updates wait for you.")
    .replace(/(\d+) news\b/g, "$1 updates");
}

/** Who let an action happen. */
export function allowedBy({ by, decidedBy, rule }: Pick<ArtifactAction, "by" | "decidedBy" | "rule">): string {
  if (!rule) return decidedBy === undefined ? "" : "by you";
  return by === "rule" ? "by your rule" : `by the ${by === "lead" ? "Lead" : "worker"}, allowed by your rule`;
}

type Worded = { type: FieldType; valueTitles?: Record<string, string> };

/** A value inside a sentence: in the words that the artifact type has for it, or as it is. What is sent is always the value. */
export const within = (of: Worded | undefined, value: Value): string => {
  if (typeof value === "boolean") return value ? "yes" : "no";
  const text = String(value);
  if (of?.valueTitles && Object.hasOwn(of.valueTitles, text)) return of.valueTitles[text]!;
  return of?.type === "time" ? timeNow(text) : of?.type === "choice" ? text.replaceAll("_", " ") : text;
};

/** The same where it stands alone. What somebody wrote or named themselves stays as it is. */
export const valueSaid = (of: Worded | undefined, value: Value | undefined): string => {
  // An artifact type leaves out a text that it does not know, and one that is not there.
  if (value === undefined) return of?.type === "text" || of?.type === "link" ? "None given" : "Not known";
  const said = within(of, value);
  return typeof value === "boolean" || of?.type === "choice" ? said.charAt(0).toUpperCase() + said.slice(1) : said;
};

/** A field in one short word, where its title has no room. An artifact type writes a unit behind the title: "Share (%)". */
export const fieldSaid = ({ type, value, valueTitle, title }: ArtifactField): string =>
  valueSaid({ type, ...(valueTitle !== undefined && { valueTitles: { [String(value)]: valueTitle } }) }, value) + (type === "number" && value !== undefined ? /\((\S{1,3})\)$/.exec(title)?.[1] ?? "" : "");

const compares = (a: Value | undefined, b: Value) => (typeof a === typeof b ? (a! < b ? -1 : a! > b ? 1 : 0) : undefined);

/** Whether one condition holds for these fields. Absent if nobody knows it. */
export function holds(fields: ArtifactField[], { field, is, atLeast, atMost }: Condition): boolean | undefined {
  const now = fields.find(({ name }) => name === field)?.value;
  if (now === undefined) return undefined;
  if (is !== undefined) return now === is;
  const [low, high] = [atLeast === undefined ? 0 : compares(now, atLeast), atMost === undefined ? 0 : compares(now, atMost)];
  return low === undefined || high === undefined ? undefined : low >= 0 && high <= 0;
}

/** Why an action cannot work now, as far as anybody knows. What nobody knows keeps nothing away from the owner. */
export function impossible({ possibleIf, rests }: Pick<KindAction, "possibleIf" | "rests">, { fields, state }: Pick<Artifact, "fields" | "state">): string | undefined {
  if (rests !== undefined) return rests;
  if (state !== "known") return undefined;
  const no = possibleIf.find((one) => holds(fields, one) === false);
  const now = no && fields.find(({ name }) => name === no.field);
  return now && isNow(now);
}

const isNow = ({ title, type, value, valueTitle }: ArtifactField): string => {
  const said = within({ type, ...(valueTitle !== undefined && { valueTitles: { [String(value)]: valueTitle } }) }, value!);
  return `“${title}” is ${typeof value === "number" ? value : `“${said}”`} now.`;
};

/** What every rule for this action asks for and is not so now, or nobody knows. The owner may act all the same. */
export const notSo = ({ always }: Pick<KindAction, "always">, { fields, state, kindFields }: Pick<Artifact, "fields" | "state" | "kindFields">): string[] => always.flatMap((one) => {
  const so = state === "known" ? holds(fields, one) : undefined;
  return so ? [] : [so === false ? isNow(fields.find(({ name }) => name === one.field)!) : `Nobody knows whether ${conditionSaid(kindFields, one)}.`];
});

/** The same action with only the choices that its source takes now, if the reading names them. */
export const possible = (action: KindAction, fields: ArtifactField[]): KindAction => ({ ...action, input: action.input.map((one) => {
  const named = one.valuesFrom === undefined ? undefined : fields.find(({ name }) => name === one.valuesFrom)?.value;
  const now = typeof named === "string" ? named.split(",").map((each) => each.trim()) : [];
  const values = one.values.filter((each) => now.includes(each));
  return values.length ? { ...one, values } : one;
}) });

/** A condition can also be about a named part, such as one automatic check. */
const PART = "part ";
export const partOf = (field: string): string | undefined => (field.startsWith(PART) ? field.slice(PART.length) : undefined);

/** Such as “Checks” is “all passed”: Orchard's words around the artifact type's. */
export function conditionSaid(fields: Pick<KindField, "name" | "title" | "type" | "valueTitles">[], { field, is, atLeast, atMost }: Condition): string {
  const of = fields.find(({ name }) => name === field);
  const name = `“${of?.title ?? partOf(field) ?? field}”`;
  if (is !== undefined) return `${name} is ${typeof is === "number" ? is : `“${within(of, is)}”`}`;
  return `${name} is ${[atLeast !== undefined && `at least ${valueSaid(of, atLeast)}`, atMost !== undefined && `at most ${valueSaid(of, atMost)}`].filter(Boolean).join(" and ")}`;
}

export interface Choosing { who: WhoMay; conditions: Condition[]; input: InputLimit[]; everyHours?: number | undefined; when?: string | undefined; again?: Again | undefined; scope: Scope }
/** The last two stand in what is different for the owner, and count where the project has no choice of its own. */
export type Scope = "one" | "task" | "project" | "place" | "everywhere";
export const scopeWord = (scope: Scope, place = ""): string => ({ project: "In the whole project", task: "Only for this task", one: "Only for this one", place: `In ${place}`, everywhere: "Everywhere" }[scope]);
export const whereWord = (scope: Scope, place = ""): string => ({ project: "", task: " for this task", one: " for this one", place: ` for ${place}`, everywhere: " everywhere" }[scope]);

const limitSaid = (of: KindInput, fields: KindField[], { is, from, step, atLeast, atMost }: Omit<InputLimit, "name">): string => {
  const { title } = of;
  if (is !== undefined) return `“${within(of, is)}” as “${title}”`;
  const ends = [atLeast !== undefined && `at least ${atLeast}`, atMost !== undefined && `at most ${atMost}`].filter(Boolean).join(" and ");
  if (from !== undefined) return `“${title}” ${Math.abs(Number(step))} ${Number(step) < 0 ? "below" : "above"} “${fields.find((one) => one.name === from)?.title ?? from}”${ends && `, ${ends}`}`;
  return ends ? `“${title}” ${ends}` : `any “${title}”`;
};

/** What counts if the owner says nothing else. */
export const AGAIN: Again = { tries: 3, minutes: 5 };

function againSaid({ tries, minutes }: Again): string {
  const pause = minutes === 1 ? "a minute" : `${minutes} minutes`;
  if (tries === 1) return " If that fails, it does not try again.";
  return tries === 2 ? ` If that fails, it tries once more after ${pause}.` : ` If that fails, it tries again after ${pause} and then after longer pauses, ${tries} times in all.`;
}

/** The whole rule read aloud, while the owner chooses it. The Host saves the same words: `says` in `crates/core/src/artifact.rs`. */
export function ruleSaid(kind: Pick<Kind, "fields">, action: Pick<KindAction, "title" | "input">, { who, conditions, input, everyHours, again, scope }: Choosing, place?: string): string {
  const what = `“${action.title}”`;
  const where = whereWord(scope, place);
  if (who === "owner") return `${what} waits for you each time${where}.`;
  // What the owner says nothing about is up to an agent, and by itself it is left out.
  const how = list(action.input.flatMap((one) => {
    const limit = input.find(({ name }) => name === one.name);
    return limit || who !== "by_itself" ? [limitSaid(one, kind.fields, limit ?? {})] : [];
  }));
  const only = conditions.length ? list(conditions.map((one) => conditionSaid(kind.fields, one))) : "";
  const every = everyHours ? `, at most every ${everyHours === 1 ? "hour" : `${everyHours} hours`}` : "";
  if (who === "by_itself") {
    return `Orchard does ${what} by itself${where}${how && `, with ${how},`} as soon as ${only || "something that you choose is true"}. It does it for exactly the version that it checked, and once for each version${every}.${again ? againSaid(again) : ""}`;
  }
  const whom = who === "lead" ? "The Lead" : scope === "task" || scope === "one" ? "The worker" : "The worker of a linked task";
  return `${whom} may do ${what}${where} without asking you${how && `, with ${how}`}${only && `, if ${only}`}${every}. Otherwise it is a draft for you.`;
}

/** A sentence of the artifact type with the inputs in it. None as long as one of them is missing. */
export function changesSaid(changes: string, input: InputValue[], of: KindInput[]): string | undefined {
  let missing = false;
  const said = changes.replace(/\{(\w+)\}/g, (all, name: string, at: number) => {
    const [value, one] = [input.find((each) => each.name === name)?.value, of.find((each) => each.name === name)];
    if (!one) return all;
    if (value === undefined) { missing = true; return all; }
    return at ? within(one, value) : valueSaid(one, value);
  });
  return missing ? undefined : said;
}

/** The entries that this input can name. */
export const entriesFor = ({ entries: sorts }: Pick<KindInput, "entries">, entries: ArtifactEntry[]): ArtifactEntry[] => entries.filter(({ sort }) => sorts.includes(sort));

/** Why this input cannot be sent, with the entries that are there now. */
export function wrong(of: KindInput[], input: InputValue[], there: ArtifactEntry[] = []): string | undefined {
  for (const one of of) {
    const { name, title, type, values, optional, atLeast, atMost, entries } = one;
    const value = input.find((one) => one.name === name)?.value;
    if (value === undefined || value === "") {
      if (optional) continue;
      return type === "choice" || entries.length ? `Choose “${title}” first.` : `Fill in “${title}” first.`;
    }
    const kind = type === "number" ? "number" : type === "yes_no" ? "boolean" : "string";
    if (typeof value !== kind || (type === "number" && !Number.isFinite(value))) return `“${title}” is not ${type === "number" ? "a number" : type === "yes_no" ? "yes or no" : "a text"}.`;
    if (type === "choice" && !values.includes(String(value))) return `“${title}” has no such choice.`;
    if (entries.length && !entriesFor(one, there).some(({ id }) => id === value)) return `“${title}” is not there any more. Choose another one.`;
    if (atLeast !== undefined && value < atLeast) return `“${title}” is at least ${atLeast}.`;
    if (atMost !== undefined && value > atMost) return `“${title}” is at most ${atMost}.`;
  }
  return undefined;
}

/** Only what the action asks for, and nothing that was left empty. */
export const clean = (of: KindInput[], input: InputValue[]): InputValue[] =>
  of.flatMap(({ name }) => input.filter((one) => one.name === name && one.value !== "").slice(0, 1));

/** Which rule counts for a task: the one for this artifact, or else for the task, or else for the project. */
export function counting(rules: ActionRule[], { action, kindId, artifactId, taskId }: { action: string; kindId: string; artifactId: string; taskId: string | undefined }): { rule: ActionRule; scope: Scope } | undefined {
  const all = rules.filter((one) => one.action === action && one.kindId === kindId);
  const one = all.find((rule) => rule.artifactId === artifactId);
  if (one) return { rule: one, scope: "one" };
  const task = taskId === undefined ? undefined : all.find((rule) => rule.taskId === taskId);
  if (task) return { rule: task, scope: "task" };
  const project = all.find((rule) => rule.taskId === undefined && rule.artifactId === undefined);
  return project && { rule: project, scope: "project" };
}

/** Each condition of a rule in the Host's words, and what is there now if it does not hold. One that does not count any more is left out. */
export const standing = ({ conditions, waitsFor }: Pick<RuleHere, "conditions" | "waitsFor">): (RuleHere["conditions"][number] & { now?: string })[] => conditions.flatMap((one) => {
  if (one.holds) return [one];
  const needed = waitsFor.find(({ title, needs }) => one.says === `“${title}” is ${needs}`);
  return needed ? [{ ...one, now: needed.is ?? "not known" }] : [];
});

/** What the form begins with, as far as nobody gave it: what the owner chose for it, what the artifact has now if the artifact type says so, else the first choice, or no. */
export function starts({ input: of, starts: mine = [] }: Pick<KindAction, "input"> & Partial<Pick<KindAction, "starts">>, fields: ArtifactField[], given: InputValue[] = []): InputValue[] {
  return of.flatMap((one): InputValue[] => {
    const { name, type, values, optional, startsWith } = one;
    const there = given.find((each) => each.name === name) ?? mine.find((each) => each.name === name);
    if (there) return [there];
    const value = startsWith === undefined ? undefined : fields.find((each) => each.name === startsWith)?.value;
    if (value !== undefined && wrong([one], [{ name, value }]) === undefined) return [{ name, value }];
    if (optional) return [];
    return type === "choice" ? [{ name, value: values[0]! }] : type === "yes_no" ? [{ name, value: false }] : [];
  });
}

/** The fixed values of an action, as they go out with this version. */
export const fixedNow = ({ fixed }: Pick<KindAction, "fixed">, version = ""): KindAction["fixed"] =>
  fixed.map((one) => (typeof one.value === "string" ? { ...one, value: one.value.replaceAll("{version}", version) } : one));

export const fromWord = (from: FromYou | undefined, place = "this place"): string => (from === undefined ? "from the artifact type" : from === "everywhere" ? "from you, everywhere" : `from you, for ${place}`);

/** What of an action the owner changed, and where they said so. */
export function differs({ from, input, fixed }: Pick<KindAction, "from" | "input" | "fixed">, place?: string): string[] {
  const words: Record<string, string> = { does: "what it does", title: "its name", says: "its description", who: "who may trigger it" };
  const rank = (key: string) => (key in words ? Object.keys(words).indexOf(key) : 9);
  const word = (key: string) => {
    const name = key.slice(key.indexOf(".") + 1);
    return words[key] ?? `“${[...input, ...fixed].find((one) => one.name === name)?.title ?? name}”`;
  };
  return (["everywhere", "place"] as const).flatMap((layer) => {
    const keys = Object.keys(from).filter((key) => from[key] === layer).sort((a, b) => rank(a) - rank(b));
    return keys.length ? `${fromWord(layer, place).replace("from", "From")}: ${list(keys.map(word))}.` : [];
  });
}

/** An agent that may write anything can also write what a bot obeys. */
export const alsoOrders = ({ canAsk, input, title }: Pick<KindAction, "canAsk" | "input" | "title">, who: WhoMay): string | undefined =>
  (canAsk && (who === "lead" || who === "worker") && input.some(({ type }) => type === "text" || type === "long_text") ? `With “${title}” an agent can also give orders to bots that listen there.` : undefined);

export type OverrideAction = {
  hide?: boolean;
  title?: string;
  says?: string;
  does?: string;
  with?: Record<string, Value>;
  starts?: Record<string, Value>;
  later?: { part?: string; minutes?: number };
  who?: Who;
};
export type OverrideField = { title?: string; valueTitles?: Record<string, string> };
export type OverrideLayer = {
  actions?: Record<string, OverrideAction>;
  fields?: Record<string, OverrideField>;
  settings?: Record<string, Value>;
} & Record<string, unknown>;
/** In this text a part has a key of its own. */
type SaidCondition = Omit<Condition, "field"> & ({ field: string } | { part: string });
type Who = { may: WhoMay; when?: string; again?: Partial<Again>; conditions?: SaidCondition[]; input?: Record<string, Omit<InputLimit, "name">>; everyHours?: number };
export type OverrideDoc = { defaults?: OverrideLayer; places?: Record<string, OverrideLayer> } & Record<string, unknown>;

/** All that the words of the owner are read from. */
type Written = { override?: Pick<KindOverride, "text"> };

function overrideText(text: string): OverrideDoc | undefined {
  try {
    const parsed = JSON.parse(text) as unknown;
    if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) return parsed as OverrideDoc;
  } catch {
    // Then the Host lets every action of the artifact type rest, and says why.
  }
  return undefined;
}

export const usesOldSelector = (text: string) => Object.hasOwn(overrideText(text) ?? {}, "kind");

export const parseOverride = ({ override }: Written): OverrideDoc => {
  const doc = overrideText(override?.text ?? "{}") ?? {};
  if (Object.hasOwn(doc, "kind") && !Object.hasOwn(doc, "artifactType")) {
    const { kind, ...rest } = doc;
    return { ...rest, artifactType: kind };
  }
  return doc;
};
/** The Host does not tell upper from lower case here either. */
const keyOf = (places: Record<string, OverrideLayer>, place: string) => Object.keys(places).find((one) => one.toLowerCase() === place.toLowerCase()) ?? place;

/** Whether an edit can keep all that the owner wrote there. What cannot be read would be gone with it. */
export const canEdit = ({ override }: Pick<Kind, "override">): boolean => overrideText(override?.text ?? "{}") !== undefined;

/** Every place that has its own overrides in this artifact type. */
export const overridePlaces = (kind: Pick<Kind, "override">): string[] => Object.keys(parseOverride(kind).places ?? {});

/** What the owner changed about one action, everywhere or at one place. */
export function actionOverride(kind: Written, action: string, place?: string): OverrideAction | undefined {
  const { defaults, places = {} } = parseOverride(kind);
  return (place === undefined ? defaults : places[keyOf(places, place)])?.actions?.[action];
}

/** Every place that has an override for this action. */
export function actionPlaces(kind: Pick<Kind, "override">, action: string): string[] {
  const { places = {} } = parseOverride(kind);
  return Object.keys(places).filter((place) => places[place]?.actions?.[action] !== undefined);
}

/** Actions hidden in defaults (omitted from `kind.actions` by the Host) so the owner can still see and restore them. */
export function hiddenDefaultActions(kind: Pick<Kind, "actions" | "override">): string[] {
  const { defaults } = parseOverride(kind);
  return Object.entries(defaults?.actions ?? {})
    .filter(([name, said]) => said.hide === true && !kind.actions.some((one) => one.name === name))
    .map(([name]) => name);
}

/** Custom or place-only action names not present in `kind.actions` and not hidden in defaults. */
export function extraOverrideActions(kind: Pick<Kind, "actions" | "override">): string[] {
  const { places = {} } = parseOverride(kind);
  const known = new Set([...kind.actions.map(({ name }) => name), ...hiddenDefaultActions(kind)]);
  const extra = new Set<string>();
  for (const layer of Object.values(places)) {
    for (const name of Object.keys(layer.actions ?? {})) if (!known.has(name)) extra.add(name);
  }
  return [...extra];
}

/** Field overrides, everywhere or at one place. */
export function fieldOverride(kind: Pick<Kind, "override">, field: string, place?: string): OverrideField | undefined {
  const { defaults, places = {} } = parseOverride(kind);
  return (place === undefined ? defaults : places[keyOf(places, place)])?.fields?.[field];
}

/** Who may trigger an action in the text of the owner, everywhere or at one place. */
export function whoIn(kind: Written, action: string, place?: string): Omit<Choosing, "scope"> | undefined {
  const who = actionOverride(kind, action, place)?.who;
  return who && { who: who.may, ...(who.when !== undefined && { when: who.when }), ...(who.again && { again: { ...AGAIN, ...who.again } }), conditions: (who.conditions ?? []).map((one) => { if (!("part" in one)) return one; const { part, ...rest } = one; return { field: `${PART}${part}`, ...rest }; }), input: Object.entries(who.input ?? {}).map(([name, limit]) => ({ name, ...limit })), everyHours: who.everyHours };
}

/** Drops empty nested records and returns `undefined` when no overrides remain in the whole document. */
function finalizeOverride(doc: OverrideDoc): string | undefined {
  const cleanLayer = (layer: OverrideLayer | undefined): OverrideLayer | undefined => {
    if (!layer) return undefined;
    const next: OverrideLayer = { ...layer };
    if (next.actions) {
      const kept = Object.fromEntries(Object.entries(next.actions).filter(([, v]) => v && Object.keys(v).length > 0));
      if (Object.keys(kept).length) next.actions = kept;
      else delete next.actions;
    }
    if (next.fields) {
      const kept = Object.fromEntries(Object.entries(next.fields).filter(([, v]) => v && Object.keys(v).length > 0));
      if (Object.keys(kept).length) next.fields = kept;
      else delete next.fields;
    }
    if (next.settings && !Object.keys(next.settings).length) delete next.settings;
    return Object.keys(next).length ? next : undefined;
  };
  const out: OverrideDoc = { ...doc };
  const defaults = cleanLayer(out.defaults);
  if (defaults) out.defaults = defaults;
  else delete out.defaults;
  if (out.places) {
    const places = Object.fromEntries(Object.entries(out.places).flatMap(([p, layer]) => {
      const clean = cleanLayer(layer);
      return clean ? [[p, clean] as const] : [];
    }));
    if (Object.keys(places).length) out.places = places;
    else delete out.places;
  }
  const hasAnything = Object.keys(out).some((key) => key !== "format" && key !== "artifactType");
  return hasAnything ? JSON.stringify(out, null, 2) : undefined;
}

/** Updates or removes one action's override, returning `undefined` if nothing differs from Orchard's version any more. */
export function withActionOverride(kind: Pick<Kind, "id" | "override">, action: string, next: OverrideAction | undefined, place?: string): string | undefined {
  const all: OverrideDoc = { format: 1, artifactType: kind.id, ...parseOverride(kind) };
  const clean = next ? Object.fromEntries(Object.entries(next).filter(([, v]) => v !== undefined && (typeof v !== "object" || v === null || Object.keys(v).length > 0))) as OverrideAction : undefined;
  const put = (layer: OverrideLayer = {}): OverrideLayer => {
    const actions = { ...layer.actions };
    if (!clean || !Object.keys(clean).length) delete actions[action];
    else actions[action] = clean;
    return { ...layer, actions };
  };
  if (place === undefined) all.defaults = put(all.defaults);
  else {
    const key = keyOf(all.places ?? {}, place);
    all.places = { ...all.places, [key]: put(all.places?.[key]) };
  }
  return finalizeOverride(all);
}

/** What the owner changed in a form, and nothing about what they did not touch. */
export interface ActionEdit {
  /** Begins from nothing, so what the form does not show goes too. */
  original?: true;
  hide?: boolean;
  /** Empty for the one that counts without it. */
  title?: string;
  /** Without one, what counts in a wider layer. */
  who?: WhoMay | "";
  /** `null` for one that is not fixed any more. */
  with?: Record<string, Value | null>;
}

/** What a place takes over from everywhere. An action that does something else there begins anew. */
export function widerAction(kind: Pick<Kind, "override">, action: string, place: string | undefined): OverrideAction | undefined {
  const wide = place === undefined ? undefined : actionOverride(kind, action);
  const does = actionOverride(kind, action, place)?.does;
  return wide && does !== undefined && does !== (wide.does ?? action) ? (wide.hide === undefined ? undefined : { hide: wide.hide }) : wide;
}

/** The rule whose limits another agent would take over. */
export const limitsFrom = (own: Who | undefined, wider: Who | undefined): Who | undefined => (own && own.may !== "owner" ? own : wider);

/** What the owner wrote for an action with this edit in it. All that the edit does not name stays as it is. */
export function editedAction(saved: OverrideAction | undefined, wider: OverrideAction | undefined, { original, hide, title, who, with: fixed = {} }: ActionEdit): OverrideAction | undefined {
  const next: OverrideAction = original ? {} : { ...saved };
  if (hide !== undefined && hide !== (next.hide ?? wider?.hide ?? false)) {
    if (hide) next.hide = true;
    else if (wider?.hide) next.hide = false;
    else delete next.hide;
  }
  if (title !== undefined) {
    if (title.trim()) next.title = title.trim();
    else delete next.title;
  }
  if (who === "") delete next.who;
  else if (who !== undefined && who !== next.who?.may) {
    // Limits hold for whoever acts, so another agent does not get rid of them, nor does an exception for a place.
    const from = limitsFrom(next.who, wider?.who);
    const { conditions, input, everyHours } = from ?? {};
    // Those of a rule by itself mean nothing for an agent. So nobody gets it by this.
    next.who = who === "owner" || from?.may === "by_itself" ? { may: "owner" } : { may: who, ...(conditions && { conditions }), ...(input && { input }), ...(everyHours !== undefined && { everyHours }) };
  }
  const values = Object.entries({ ...next.with, ...fixed }).flatMap(([name, value]) => (value === null ? [] : [[name, value] as const]));
  if (values.length) next.with = Object.fromEntries(values);
  else delete next.with;
  return Object.keys(next).length ? next : undefined;
}

/** Removes all overrides for one action (both everywhere and every place), returning `undefined` if nothing else differs. */
export function withoutActionOverrides(kind: Pick<Kind, "id" | "override">, action: string): string | undefined {
  const all: OverrideDoc = { format: 1, artifactType: kind.id, ...parseOverride(kind) };
  if (all.defaults?.actions) {
    const actions = { ...all.defaults.actions };
    delete actions[action];
    all.defaults = { ...all.defaults, actions };
  }
  if (all.places) {
    all.places = Object.fromEntries(Object.entries(all.places).map(([place, layer]) => {
      if (!layer.actions) return [place, layer];
      const actions = { ...layer.actions };
      delete actions[action];
      return [place, { ...layer, actions }];
    }));
  }
  return finalizeOverride(all);
}

/** Removes one field's override, returning `undefined` if nothing differs from Orchard's version any more. */
export function withFieldReset(kind: Pick<Kind, "id" | "override">, field: string, place?: string): string | undefined {
  const all: OverrideDoc = { format: 1, artifactType: kind.id, ...parseOverride(kind) };
  const drop = (layer: OverrideLayer = {}): OverrideLayer => {
    const fields = { ...layer.fields };
    delete fields[field];
    return { ...layer, fields };
  };
  if (place === undefined) all.defaults = drop(all.defaults);
  else {
    const key = keyOf(all.places ?? {}, place);
    all.places = { ...all.places, [key]: drop(all.places?.[key]) };
  }
  return finalizeOverride(all);
}

/** The same text with only this choice changed. */
export function withWho(kind: Pick<Kind, "id" | "override">, action: string, { who, conditions, input, everyHours, when, again }: Omit<Choosing, "scope">, place?: string): string {
  const all: OverrideDoc = { format: 1, artifactType: kind.id, ...parseOverride(kind) };
  const said: Who = {
    may: who, ...(when !== undefined && { when }), ...(conditions.length && { conditions: conditions.map(({ field, ...rest }) => { const part = partOf(field); return part === undefined ? { field, ...rest } : { part, ...rest }; }) }), ...(again && { again }), ...(everyHours !== undefined && { everyHours }),
    ...(input.length && { input: Object.fromEntries(input.map(({ name, ...limit }) => [name, limit])) }),
  };
  const put = (layer: OverrideLayer = {}): OverrideLayer => ({ ...layer, actions: { ...layer.actions, [action]: { ...layer.actions?.[action], who: said } } });
  if (place === undefined) all.defaults = put(all.defaults);
  else all.places = { ...all.places, [keyOf(all.places ?? {}, place)]: put(all.places?.[keyOf(all.places, place)]) };
  return JSON.stringify(all, null, 2);
}

/** What people call a thing, whichever tool it lives in. */
const THINGS: Record<string, string> = { pull_request: "Pull request", flag: "Flag", ticket: "Ticket", deployment: "Deployment" };

export const thingWord = ({ icon, kind }: { icon?: string | undefined; kind: string }): string => (icon !== undefined && Object.hasOwn(THINGS, icon) ? THINGS[icon] : undefined) ?? kind;

/** What a thing is, to stand before its title: "Flag", or "Pull request #212". Nothing if the title begins with it. */
export function whatItIs({ icon, kind, link, title }: Pick<ArtifactSummary, "icon" | "kind" | "link" | "title">): string | undefined {
  const thing = thingWord({ icon, kind });
  if (title.toLowerCase().startsWith(thing.toLowerCase())) return undefined;
  const number = icon === "pull_request" ? numberOf(link) : undefined;
  return number === undefined || title.includes(number) ? thing : `${thing} ${number}`;
}
