import type * as T from "../src/api/types.ts";
import { AGAIN, ruleSaid, whoIn, type Choosing } from "../src/ui/kinds.ts";

// What is different for the owner at an artifact type, as far as the page can see a difference. The rules themselves are in
// `crates/core/src/effective.rs`, and nothing here is a second home of them.

type Value = string | number | boolean;
interface Said { hide?: boolean; title?: string; says?: string; does?: string; with?: Record<string, Value>; starts?: Record<string, Value>; later?: { part?: string; minutes?: number }; who?: { may: T.WhoMay } }
interface Layer { actions?: Record<string, Said>; fields?: Record<string, { title?: string; valueTitles?: Record<string, string> }> }
interface Text { artifactType?: string; kind?: string; defaults?: Layer; places?: Record<string, Layer> }

const layersOf = (text: string | undefined, place: string | undefined): [T.FromYou, Layer][] => {
  const { defaults, places = {} } = (text === undefined ? {} : JSON.parse(text)) as Partial<Text>;
  const there = place === undefined ? undefined : places[place];
  return [...(defaults ? [["everywhere", defaults] as [T.FromYou, Layer]] : []), ...(there ? [["place", there] as [T.FromYou, Layer]] : [])];
};

/** The actions and fields of an artifact type at a place, with the choices that stand there. */
export function at(kind: T.Kind, text: string | undefined, place?: string): { actions: T.KindAction[]; fields: T.KindField[]; who: Map<string, Choosing>; runs: Map<string, string> } {
  const layers = layersOf(text, place);
  const who = new Map<string, Choosing>();
  const runs = new Map<string, string>();
  const actions = [...new Set([...kind.actions.map(({ name }) => name), ...layers.flatMap(([, { actions: all = {} }]) => Object.keys(all))])].flatMap((name): T.KindAction[] => {
    let said: Said = {};
    let from: T.KindAction["from"] = {};
    for (const [layer, { actions: all }] of layers) {
      const next = all?.[name];
      if (!next) continue;
      if (next.does !== undefined && next.does !== (said.does ?? name)) [said, from] = [{}, {}];
      said = { ...said, ...next, with: { ...said.with, ...next.with }, starts: { ...said.starts, ...next.starts }, ...((said.later || next.later) && { later: { ...said.later, ...next.later } }) };
      for (const key of ["title", "says", "does", "later", "who"] as const) if (next[key] !== undefined) from = { ...from, [key]: layer };
      for (const key of ["with", "starts"] as const) for (const one of Object.keys(next[key] ?? {})) from = { ...from, [`${key}.${one}`]: layer };
    }
    const own = kind.actions.find((one) => one.name === name);
    const base = kind.actions.find((one) => one.name === (said.does ?? name));
    if (!base || said.hide) return [];
    runs.set(name, base.name);
    const replaced = own && own !== base ? own : undefined;
    const fixed = base.input.filter((one) => said.with?.[one.name] !== undefined).map((one) => ({ name: one.name, title: one.title, value: said.with![one.name]! }));
    const { who: chosen, ...rest } = said;
    const title = said.title ?? own?.title ?? base.title;
    const choices = replaced ? replaced.choices : base.choices;
    if (chosen && text !== undefined) {
      const mine = whoIn({ override: { text } as T.KindOverride }, name, from.who === "place" ? place : undefined)!;
      const ready = choices.find((one) => one.name === mine.when)?.conditions ?? [];
      who.set(name, { ...mine, conditions: [...ready, ...mine.conditions], ...(said.later && mine.who === "by_itself" && { again: mine.again ?? AGAIN }), scope: from.who! });
    }
    return [{
      ...base, name, title, choices, ...(said.later && { later: { minutes: said.later.minutes ?? 60, ...(said.later.part !== undefined && { part: said.later.part }) } }), says: said.says ?? base.says, fixed, from, starts: Object.entries(said.starts ?? {}).map(([key, value]) => ({ name: key, value })), input: base.input.filter((one) => !fixed.some((each) => each.name === one.name)),
      shown: Object.values(rest).some((one) => one !== undefined && (typeof one !== "object" || Object.keys(one).length)) ? `${kind.shown} ${JSON.stringify(rest)}` : kind.shown,
      ...(replaced && { standsInFor: replaced.title, always: [...replaced.always, ...base.always], possibleIf: [...replaced.possibleIf, ...base.possibleIf], suggests: replaced.suggests, canBeUndone: base.canBeUndone && replaced.canBeUndone, unprotected: `“${title}” then happens with whatever is there when it runs.` }),
    }];
  });
  const fields = kind.fields.map((field) => layers.reduce((now, [, { fields: all }]) => ({ ...now, ...(all?.[field.name]?.title && { title: all[field.name]!.title! }), valueTitles: { ...now.valueTitles, ...all?.[field.name]?.valueTitles } }), field));
  return { actions, fields, who, runs };
}

/** Where it is different from everywhere else. */
export const placesOf = (text: string | undefined): string[] => Object.keys((JSON.parse(text ?? "{}") as Partial<Text>).places ?? {});

/** The same where nobody knows the place for sure. */
export function unsureAt(kind: T.Kind, text: string | undefined): ReturnType<typeof at> {
  const now = at(kind, text);
  const places = placesOf(text).map((place) => at(kind, text, place).actions);
  const besides = (one: T.KindAction | undefined) => JSON.stringify({ ...one, from: undefined });
  const unsure = "Nobody knows for sure where this is, and at some places you changed this action. So it can be another one than you would want here.";
  return { ...now, actions: now.actions.map((action) => (places.some((all) => besides(all.find(({ name }) => name === action.name)) !== besides(action)) ? { ...action, unsure } : action)) };
}

/** Why Orchard cannot take a text, or in words what it changes. */
export function look(kind: T.Kind, text: string): Pick<T.OverrideLook, "problems" | "changes"> {
  let all: Text;
  try {
    all = JSON.parse(text) as Text;
  } catch {
    return { problems: [{ at: "Line 1", why: "This is no JSON" }], changes: [] };
  }
  if ((all.artifactType ?? all.kind) !== kind.id) return { problems: [{ at: "Line 1, artifactType", why: `This is for “${(all.artifactType ?? all.kind)}”` }], changes: [] };
  const layers: [string, string | undefined, Layer][] = [["defaults", undefined, all.defaults ?? {}], ...Object.entries(all.places ?? {}).map(([place, layer]) => [`places, ${place}`, place, layer] as [string, string, Layer])];
  const has = (name: string) => kind.actions.some((one) => one.name === name);
  const problems = layers.flatMap(([where, , { actions = {} }]) => Object.entries(actions).filter(([name, { does }]) => !has(does ?? name)).map(([name, { does }]) => ({ at: `Line 1, ${where}, actions, ${name}`, why: `The artifact type has no action \`${does ?? name}\`` })));
  if (problems.length) return { problems, changes: [] };
  const changes = layers.flatMap(([, place, { actions = {} }]) => Object.entries(actions).flatMap(([name, said]) => {
    const before = place === undefined ? "" : `For ${place}: `;
    const { actions: now, fields, who } = at(kind, text, place);
    const own = kind.actions.find((one) => one.name === name);
    const action = now.find((one) => one.name === name);
    if (!action) return [`${before}Nobody can see or trigger “${own?.title ?? name}”, not even you.`];
    const runs = kind.actions.find((one) => one.name === (said.does ?? name))!.title;
    const with_ = action.fixed.length ? ` There ${action.fixed.map(({ title, value }) => `“${title}” is always “${value}”`).join(", and ")}.` : "";
    const chosen = said.who && who.get(name);
    const { part, minutes } = action.later ?? {};
    return [
      ...(action.standsInFor ? [`${before}“${action.title}” takes the place of “${action.standsInFor}”, and nobody can reach that one. It does “${runs}”.${with_} ${action.unprotected}`] : !own ? [`${before}“${action.title}” is new. It does “${runs}”.${with_}`] : said.title ? [`${before}“${own.title}” is called “${action.title}”.`] : []),
      ...(said.later ? [`${before}“${action.title}” only asks for it.${part === undefined ? " After" : ` “${part}” tells how it went, and after`} ${minutes} minutes there is no answer.`] : []),
      ...(chosen ? [ruleSaid({ fields }, action, { ...chosen, conditions: [...action.always, ...chosen.conditions] }, place)] : []),
    ];
  }));
  return { problems: [], changes };
}
