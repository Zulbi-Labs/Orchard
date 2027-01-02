// Guards tap: which actions the owner can take
import assert from "node:assert/strict";
import { test } from "node:test";
import type { ActionRule, ArtifactEntry, ArtifactField, Kind, KindAction, KindField, KindInput } from "../../src/api/types.ts";
import { actionOverride, actionPlaces, canEdit, changesSaid, clean, counting, editedAction, entriesFor, extraOverrideActions, fieldOverride, fieldTypeWord, firstFields, hiddenDefaultActions, holds, impossible, orderedFields, overridePlaces, possible, ruleSaid, starts, updateWords, usesOldSelector, valueSaid, whatItIs, whoIn, widerAction, withActionOverride, withFieldReset, withoutActionOverrides, withWho, wrong } from "../../src/ui/kinds.ts";

const field = (name: string, value?: string | number | boolean): ArtifactField => ({ name, title: name, type: typeof value === "number" ? "number" : "choice", ...(value !== undefined && { value }) }) as ArtifactField;
const fields = [field("checks", "passed"), field("percent", 15), field("approved")];

test("a condition holds, does not hold, or nobody knows", () => {
  assert.equal(holds(fields, { field: "checks", is: "passed" }), true);
  assert.equal(holds(fields, { field: "checks", is: "failed" }), false);
  assert.equal(holds(fields, { field: "percent", atLeast: 10, atMost: 15 }), true);
  assert.equal(holds(fields, { field: "percent", atMost: 14 }), false);
  // Not known is never a yes: a value is missing, the field is gone, or it has another type now.
  assert.equal(holds(fields, { field: "approved", is: "yes" }), undefined);
  assert.equal(holds(fields, { field: "other", is: "yes" }), undefined);
  assert.equal(holds(fields, { field: "checks", atLeast: 1 }), undefined);
});

test("an action is kept from the owner only if it is known that it cannot work", () => {
  const says = (possibleIf: KindAction["possibleIf"], state: "known" | "unknown" = "known") => impossible({ possibleIf }, { fields, state });
  assert.equal(says([]), undefined);
  assert.equal(says([{ field: "checks", is: "passed" }, { field: "checks", is: "failed" }]), "“checks” is “passed” now.");
  assert.equal(says([{ field: "percent", atMost: 10 }]), "“percent” is 15 now.");
  // Nobody knows it, or what is known is old.
  assert.equal(says([{ field: "approved", is: "yes" }]), undefined);
  assert.equal(says([{ field: "checks", is: "failed" }], "unknown"), undefined);
});

test("only the choices that the source takes now are there, and all of them if it does not say", () => {
  const values = (now: string | undefined, valuesFrom: string | undefined = "ways") => possible({ input: [{ name: "how", type: "choice", values: ["squash", "merge", "rebase"], ...(valuesFrom && { valuesFrom }) }] } as unknown as KindAction, [field("ways", now)]).input[0]!.values;
  assert.deepEqual(values("merge, squash"), ["squash", "merge"]);
  assert.deepEqual(values("rebase"), ["rebase"]);
  assert.deepEqual(values(undefined), ["squash", "merge", "rebase"]);
  assert.deepEqual(values("something new"), ["squash", "merge", "rebase"]);
  assert.deepEqual(values("rebase", ""), ["squash", "merge", "rebase"]);
});

const kind = { fields: [{ name: "checks", title: "Checks", type: "choice" }, { name: "percent", title: "New", type: "number" }] as KindField[] };
const percent = { name: "percent", title: "Percent", type: "number", values: [], optional: false, entries: [], atLeast: 0, atMost: 100 } as unknown as KindInput;
const action = { title: "Set the share", input: [percent] };

test("a rule is one sentence with its conditions, its limits and where it counts", () => {
  const rule = { who: "by_itself" as const, conditions: [{ field: "checks", is: "passed" }], input: [{ name: "percent", from: "percent", step: 10, atMost: 50 }], everyHours: 24, scope: "task" as const };
  assert.equal(ruleSaid(kind, action, rule), "Orchard does “Set the share” by itself for this task, with “Percent” 10 above “New”, at most 50, as soon as “Checks” is “passed”. It does it for exactly the version that it checked, and once for each version, at most every 24 hours.");
  assert.equal(ruleSaid(kind, action, { ...rule, who: "lead", input: [{ name: "percent", atLeast: 5, atMost: 50 }], scope: "project" }), "The Lead may do “Set the share” without asking you, with “Percent” at least 5 and at most 50, if “Checks” is “passed”, at most every 24 hours. Otherwise it is a draft for you.");
  // What the owner says nothing about is up to the agent.
  assert.equal(ruleSaid(kind, action, { who: "worker", conditions: [], input: [], scope: "project" }), "The worker of a linked task may do “Set the share” without asking you, with any “Percent”. Otherwise it is a draft for you.");
  assert.equal(ruleSaid(kind, action, { ...rule, input: [], everyHours: 1 }), "Orchard does “Set the share” by itself for this task as soon as “Checks” is “passed”. It does it for exactly the version that it checked, and once for each version, at most every hour.");
  assert.equal(ruleSaid(kind, action, { ...rule, who: "owner" }), "“Set the share” waits for you each time for this task.");
});

test("the narrowest rule counts, and only for its own kind, action and place", () => {
  const rule = (number: number, place: Partial<ActionRule>) => ({ number, action: "set", kindId: "k", ...place }) as ActionRule;
  const rules = [rule(1, {}), rule(2, { taskId: "t" }), rule(3, { artifactId: "a" }), rule(4, { action: "other" }), rule(5, { kindId: "l", artifactId: "b" })];
  const at = (artifactId: string, taskId?: string) => { const found = counting(rules, { action: "set", kindId: "k", artifactId, taskId }); return [found?.rule.number, found?.scope]; };
  assert.deepEqual(at("a", "t"), [3, "one"]);
  assert.deepEqual(at("b", "t"), [2, "task"]);
  assert.deepEqual(at("b", "u"), [1, "project"]);
  assert.deepEqual(at("b"), [1, "project"]);
  assert.equal(counting([], { action: "set", kindId: "k", artifactId: "a", taskId: "t" }), undefined);
});

test("an input is checked before it is sent, and nothing else goes along", () => {
  const says = (value?: string | number | boolean) => wrong([percent], value === undefined ? [] : [{ name: "percent", value }]);
  assert.equal(says(25), undefined);
  assert.equal(says(), "Fill in “Percent” first.");
  assert.equal(says("25"), "“Percent” is not a number.");
  assert.equal(says(Number.NaN), "“Percent” is not a number.");
  assert.equal(says(-1), "“Percent” is at least 0.");
  assert.equal(says(101), "“Percent” is at most 100.");
  assert.deepEqual(clean([percent], [{ name: "hidden", value: "x" }, { name: "percent", value: 5 }, { name: "percent", value: 6 }]), [{ name: "percent", value: 5 }]);
});

test("an input that names an entry takes only one of its sort that is there", () => {
  const about = { name: "about", title: "About", type: "text", values: [], optional: false, entries: ["Comment"] } as unknown as KindInput;
  const there = [{ id: "c1", sort: "Comment" }, { id: "r1", sort: "Review" }] as ArtifactEntry[];
  const says = (value?: string, of = about) => wrong([of], value === undefined ? [] : [{ name: "about", value }], there);
  assert.deepEqual(entriesFor(about, there), [there[0]]);
  assert.equal(says("c1"), undefined);
  assert.equal(says(), "Choose “About” first.");
  assert.equal(says(undefined, { ...about, optional: true }), undefined);
  for (const id of ["c2", "r1"]) assert.equal(says(id), "“About” is not there any more. Choose another one.");
});

test("a sentence of the artifact type has the inputs in it, or there is none yet", () => {
  assert.equal(changesSaid("{percent} % get it", [{ name: "percent", value: 25 }], [percent]), "25 % get it");
  assert.equal(changesSaid("{percent} % get it", [], [percent]), undefined);
});

test("a value has the words of its artifact type, also inside a sentence, and stays the same value", () => {
  const how = { name: "how", title: "How", type: "choice", values: ["squash", "in_turn", "ci"], valueTitles: { squash: "as one commit", ci: "CI decides" }, optional: false, entries: [] } as KindInput;
  assert.equal(valueSaid(how, "squash"), "As one commit");
  assert.equal(valueSaid(how, "in_turn"), "In turn");
  assert.equal(valueSaid(how, "constructor"), "Constructor");
  assert.equal(valueSaid({ type: "text" }, "main"), "main");
  assert.equal(valueSaid({ type: "text" }, undefined), "None given");
  assert.equal(valueSaid(how, undefined), "Not known");
  assert.equal(changesSaid("It goes in {how}.", [{ name: "how", value: "squash" }], [how]), "It goes in as one commit.");
  assert.equal(changesSaid("It goes in: {how}.", [{ name: "how", value: "ci" }], [how]), "It goes in: CI decides.");
  assert.equal(changesSaid("{how}, then it is gone.", [{ name: "how", value: "squash" }], [how]), "As one commit, then it is gone.");
  // What somebody named themselves is never changed.
  assert.equal(changesSaid("It is in {to}.", [{ name: "to", value: "Main" }], [{ ...how, name: "to", type: "text", valueTitles: {} }]), "It is in Main.");
});

test("a form begins with what the artifact has now, and never with what the input does not take", () => {
  const to = { name: "to", title: "To", type: "text", values: [], valueTitles: {}, optional: false, entries: [], startsWith: "base" } as KindInput;
  const has = [{ name: "base", title: "Base", type: "text", value: "main" }, { name: "percent", title: "Share", type: "number", value: 15 }] as ArtifactField[];
  assert.deepEqual(starts({ input: [to] }, has), [{ name: "to", value: "main" }]);
  assert.deepEqual(starts({ input: [{ ...to, optional: true }] }, has), [{ name: "to", value: "main" }]);
  assert.deepEqual(starts({ input: [to] }, has, [{ name: "to", value: "next" }, { name: "other", value: 1 }]), [{ name: "to", value: "next" }]);
  assert.deepEqual(starts({ input: [to] }, []), []);
  assert.deepEqual(starts({ input: [{ ...percent, startsWith: "percent" }] }, has), [{ name: "percent", value: 15 }]);
  assert.deepEqual(starts({ input: [{ ...percent, startsWith: "percent", atMost: 10 }] }, has), []);
});

test("a choice for everywhere or a place changes nothing else in the text of the owner", () => {
  const who = { who: "worker" as const, conditions: [{ field: "state", is: "on" }], input: [{ name: "percent", atMost: 50 }], everyHours: undefined };
  const mine = { format: 1, artifactType: "acme/ticket", defaults: { settings: { done: "Shipped" }, actions: { move: { title: "Put it" } } }, places: { "acme/Shop": { actions: { move: { hide: true } } } } };
  const legacy = JSON.stringify(mine).replace('"artifactType":', '"kind":');
  const saved = { id: "acme/ticket", override: { text: legacy } as Kind["override"] & object };
  assert.deepEqual(JSON.parse(withActionOverride(saved, "inspect", { title: "Look" })!), {
    ...mine, defaults: { ...mine.defaults, actions: { ...mine.defaults.actions, inspect: { title: "Look" } } },
  });
  assert.equal(saved.override.text, legacy);
  const kind = { id: "acme/ticket", override: { text: JSON.stringify(mine) } as Kind["override"] & object };
  const said = { may: "worker", conditions: [{ field: "state", is: "on" }], input: { percent: { atMost: 50 } } };
  const everywhere = withWho(kind, "move", who);
  assert.deepEqual(JSON.parse(everywhere), { ...mine, defaults: { settings: { done: "Shipped" }, actions: { move: { title: "Put it", who: said } } } });
  assert.deepEqual(whoIn({ override: { ...kind.override, text: everywhere } }, "move"), who);
  // The Host says the place in its own case, and that is no second one.
  assert.deepEqual(JSON.parse(withWho(kind, "move", who, "ACME/shop")), { ...mine, places: { "acme/Shop": { actions: { move: { hide: true, who: said } } } } });
  assert.deepEqual(JSON.parse(withWho({ id: "acme/ticket" }, "move", { ...who, conditions: [], input: [] }, "acme/new")), { format: 1, artifactType: "acme/ticket", places: { "acme/new": { actions: { move: { who: { may: "worker" } } } } } });
});

test("a rule for everywhere or a place says so, in the words of the Host", () => {
  const rule = { who: "worker" as const, conditions: [], input: [] };
  assert.equal(ruleSaid(kind, { title: "Merge", input: [] }, { ...rule, scope: "everywhere" }), "The worker of a linked task may do “Merge” everywhere without asking you. Otherwise it is a draft for you.");
  assert.equal(ruleSaid(kind, { title: "Merge", input: [] }, { ...rule, who: "owner", scope: "place" }, "acme/shop"), "“Merge” waits for you each time for acme/shop.");
});

test("facts put what needs attention first, and the first three say where it stands", () => {
  const list: ArtifactField[] = [
    { name: "author", title: "Author", type: "text", value: "drew" },
    { name: "missing", title: "Notes", type: "text" },
    { name: "review", title: "Review", type: "choice", value: "approved", valueTitle: "yes", tone: "good" },
    { name: "checks", title: "Checks", type: "choice", value: "failed", valueTitle: "one failed", tone: "bad" },
    { name: "merge", title: "Merge", type: "choice", value: "not_allowed_yet", valueTitle: "not yet", tone: "warn" },
  ];
  assert.deepEqual(orderedFields(list).map((f) => f.name), ["checks", "merge", "review", "author", "missing"]);
  assert.deepEqual(firstFields(list).map((f) => f.name), ["checks", "merge", "review"]);
  assert.deepEqual(firstFields([{ name: "missing", title: "Notes", type: "text" }]), []);
});

test("fact types and legacy news words read in plain English without jargon or news", () => {
  assert.equal(fieldTypeWord({ type: "yes_no", values: [], valueTitles: {} }), "Yes or no");
  assert.equal(fieldTypeWord({ type: "number", values: [], valueTitles: {} }), "Number");
  assert.equal(fieldTypeWord({ type: "time", values: [], valueTitles: {} }), "Date and time");
  assert.equal(fieldTypeWord({ type: "link", values: [], valueTitles: {} }), "Link");
  assert.equal(fieldTypeWord({ type: "choice", values: ["a", "b", "c"], valueTitles: { a: "first", b: "second, with comma" } }), "first · second, with comma · c");
  assert.equal(fieldTypeWord({ type: "choice", values: ["1", "2", "3", "4", "5", "6"], valueTitles: {} }), "1 · 2 · 3 · 4 · +2 more");
  assert.equal(updateWords("News from outside"), "Update from outside");
  assert.equal(updateWords("News about who-pays"), "Update on who-pays");
  assert.equal(updateWords("One piece of news waits for you."), "One update waits for you.");
  assert.equal(updateWords("3 pieces of news wait for you."), "3 updates wait for you.");
  assert.equal(updateWords("2 news at “PR”"), "2 updates at “PR”");
});

test("action and field overrides are edited and reset cleanly without leaving empty JSON behind", () => {
  const base = { id: "orchard/pull-request" };
  const first = withActionOverride(base, "comment", { who: { may: "lead" } });
  assert.deepEqual(JSON.parse(first!), { format: 1, artifactType: "orchard/pull-request", defaults: { actions: { comment: { who: { may: "lead" } } } } });

  const withPlace = withActionOverride({ ...base, override: { text: first! } as Kind["override"] & object }, "comment", { with: { text: "/ci go" } }, "github.com/acme/site");
  const k = { ...base, actions: [{ name: "comment" } as KindAction], override: { text: withPlace! } as Kind["override"] & object };
  assert.deepEqual(overridePlaces(k), ["github.com/acme/site"]);
  assert.deepEqual(actionPlaces(k, "comment"), ["github.com/acme/site"]);
  assert.deepEqual(actionOverride(k, "comment", "GITHUB.COM/ACME/SITE"), { with: { text: "/ci go" } });

  // Resetting the only action across both scopes removes the override completely.
  assert.equal(withoutActionOverrides(k, "comment"), undefined);

  // Hidden default actions and custom place-only actions are discovered for display & reset.
  const complex = {
    id: "orchard/pull-request",
    actions: [{ name: "comment" } as KindAction],
    override: {
      text: JSON.stringify({
        format: 1,
        artifactType: "orchard/pull-request",
        defaults: { actions: { close: { hide: true } }, fields: { state: { title: "Status" } } },
        places: { "github.com/acme/site": { actions: { run_ci: { does: "comment", with: { text: "/ci" } } } } },
      }),
    } as Kind["override"] & object,
  };
  assert.deepEqual(hiddenDefaultActions(complex), ["close"]);
  assert.deepEqual(extraOverrideActions(complex), ["run_ci"]);
  assert.deepEqual(fieldOverride(complex, "state"), { title: "Status" });

  // Resetting the field keeps the action overrides intact.
  const withoutField = withFieldReset(complex, "state");
  assert.equal(fieldOverride({ override: { text: withoutField! } as Kind["override"] & object }, "state"), undefined);
  assert.deepEqual(hiddenDefaultActions({ actions: complex.actions, override: { text: withoutField! } as Kind["override"] & object }), ["close"]);
});

test("a form changes only what the owner touched, and gives nobody more than it says", () => {
  const saved = { does: "comment", says: "Asks the bot", with: { text: "/merge\n", loud: true }, starts: { a: 1 }, later: { part: "acme/merge", also: ["x"] }, who: { may: "lead" as const, conditions: [{ field: "checks", is: "passed" }], everyHours: 2 } };
  assert.deepEqual(editedAction(saved, undefined, {}), saved);
  assert.deepEqual(editedAction(saved, undefined, { title: " Merge it " }), { ...saved, title: "Merge it" });
  assert.deepEqual(editedAction(saved, undefined, { hide: true }), { ...saved, hide: true });
  assert.deepEqual(editedAction(saved, undefined, { with: { loud: false } })?.with, { text: "/merge\n", loud: false });
  assert.deepEqual(editedAction(saved, undefined, { with: { text: null, loud: null } })?.with, undefined);
  // Another agent keeps the limits, and the owner needs none.
  assert.deepEqual(editedAction(saved, undefined, { who: "worker" })?.who, { ...saved.who, may: "worker" });
  assert.deepEqual(editedAction(saved, undefined, { who: "owner" })?.who, { may: "owner" });
  assert.equal(editedAction(saved, undefined, { original: true }), undefined);
  // What is said for a place is an exception from everywhere, and stays one.
  assert.deepEqual(editedAction({ hide: false }, { hide: true }, { title: "Here" }), { hide: false, title: "Here" });
  assert.deepEqual(editedAction(undefined, { hide: true }, { hide: false }), { hide: false });
  assert.equal(editedAction({ who: { may: "owner" } }, { who: { may: "lead" } }, { who: "" }), undefined);
  assert.deepEqual(editedAction(undefined, { who: { may: "lead" } }, { who: "owner" }), { who: { may: "owner" } });

  // An exception for a place begins with the limits that count everywhere.
  assert.deepEqual(editedAction(undefined, saved, { who: "worker" })?.who, { ...saved.who, may: "worker" });
  assert.deepEqual(editedAction({ who: { may: "owner" } }, saved, { who: "lead" })?.who, saved.who);
  const itself = { who: { may: "by_itself" as const, when: "all_agreed" } };
  assert.deepEqual(editedAction(itself, undefined, { who: "lead" })?.who, { may: "owner" });
  assert.deepEqual(editedAction(undefined, itself, { who: "worker" })?.who, { may: "owner" });

  const written = (text: string) => ({ override: { text } as Kind["override"] & object });
  const both = written(JSON.stringify({ defaults: { actions: { merge: { hide: true, title: "All" } } }, places: { here: { actions: { merge: { does: "comment" } } } } }));
  assert.deepEqual(widerAction(both, "merge", "here"), { hide: true });
  assert.deepEqual(widerAction(both, "merge", "there"), { hide: true, title: "All" });
  assert.equal(widerAction(both, "merge", undefined), undefined);
  assert.deepEqual([canEdit({}), canEdit(both), canEdit(written("{"))], [true, true, false]);
});

test("a thing says what it is before its name, without the name of its tool", () => {
  assert.equal(whatItIs({ icon: "flag", kind: "Local flagd flag", title: "free-places" }), "Flag");
  assert.equal(whatItIs({ icon: "ticket", kind: "Jira ticket", title: "WEB-142" }), "Ticket");
  const pull = { icon: "pull_request", kind: "Pull request", link: "https://github.com/acme/site/pull/212" };
  assert.equal(whatItIs({ ...pull, title: "Show free places" }), "Pull request #212");
  assert.equal(whatItIs({ ...pull, title: "#212 Show free places" }), "Pull request");
  assert.equal(whatItIs({ ...pull, title: "Pull request #212" }), undefined);
  assert.equal(whatItIs({ icon: "constructor", kind: "Slack thread", title: "Hello" }), "Slack thread");
});

test("the spelling note belongs only to the selector at the top of the text", () => {
  assert.equal(usesOldSelector('{"kind":"example"}'), true);
  assert.equal(usesOldSelector('{"artifactType":"example","defaults":{"fields":{"kind":{}}}}'), false);
  assert.equal(usesOldSelector('{"kind":'), false);
});
