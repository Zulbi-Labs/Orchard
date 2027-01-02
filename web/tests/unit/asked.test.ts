// Guards tap, data: what an agent asks for is sent as it was shown, and once
import assert from "node:assert/strict";
import { test } from "node:test";
import type { ActsThen, ArtifactAction, AskedOutside } from "../../src/api/types.ts";
import { actionColor, openRequest, requestFacts, requestNeedsYou, requestSaid } from "../../src/ui/asked.ts";
import { actsMore, actsThen } from "../../src/ui/words.ts";
import { ruleSaid, standing, whoIn, withWho } from "../../src/ui/kinds.ts";

const request = (more: Partial<AskedOutside>): AskedOutside => ({ state: "asked", also: [], tries: [{ actionId: "a", at: "2026-12-01T08:00:00Z", state: "asked" }], ...more });
const kind = { parts: { title: "Check", outcomes: { timed_out: "ran out of time" } } };

test("what was only asked for never reads as done, and no answer is no failure", () => {
  const states = ["sending", "asked", "running", "no_answer", "failed"] as const;
  for (const state of states) assert.doesNotMatch(requestSaid({ state }), /happened|done/);
  assert.match(requestSaid({ state: "happened" }), /happened/);
  assert.doesNotMatch(requestSaid({ state: "no_answer", why: "silent" }), /fail/);
  assert.match(requestSaid({ state: "no_answer", why: "silent" }), /nobody answered in time/);
  assert.match(requestSaid({ state: "no_answer", why: "unknown" }), /nobody can tell what became of it/);
  assert.match(requestSaid({ state: "no_answer", why: "unended" }), /never ended/);
  assert.match(requestSaid({ state: "no_answer", why: "passed" }), /passed, but the change is not there/);
  assert.equal(requestSaid({ state: "failed", stopped: "settled" }), "did not happen, as you said");
});

test("a failure says which job it was, in the words of the artifact type, and why nobody tries again", () => {
  const failed = request({ state: "failed", part: "acme/merge", outcome: "timed_out", also: ["acme/smoke"], why: "flaky", stopped: "last_try" });
  assert.deepEqual(requestFacts(failed, kind), ["“acme/merge” ran out of time.", "“acme/smoke” did not pass either.", "It looks like a fault of the machines.", "There is no try left."]);
  assert.deepEqual(requestFacts(request({ state: "failed", part: "x", outcome: "startup_failure", why: "real", stopped: "real" }), undefined), ["“x” startup failure.", "Another try would fail as well."]);
  const retryWaits = "The retry waits for the task to come back.";
  assert.deepEqual(requestFacts(request({ state: "failed", retryWaits }), kind), [retryWaits]);
  assert.deepEqual(requestFacts(request({}), kind), []);
});

test("only no answer and a last failure need the owner, and only the newest one", () => {
  assert.equal(requestNeedsYou(request({ state: "no_answer" })), true);
  assert.equal(requestNeedsYou(request({ state: "failed", stopped: "last_try" })), true);
  assert.equal(requestNeedsYou(request({ state: "failed", stopped: "real" })), false);
  assert.equal(requestNeedsYou(request({ state: "asked" })), false);
  assert.equal(requestNeedsYou(request({ state: "no_answer", tries: [] })), false);
});

test("one that has no end keeps a second one away, and only for its own action", () => {
  const action = (name: string, of: AskedOutside) => ({ id: name, action: name, request: of }) as ArtifactAction;
  const all = [action("merge", request({ state: "failed" })), action("ci", request({ state: "running" })), action("old", request({ tries: [] }))];
  assert.equal(openRequest(all, "merge"), undefined);
  assert.equal(openRequest(all, "ci")?.id, "ci");
  assert.equal(openRequest(all, "old"), undefined);
  // It can still happen.
  assert.equal(openRequest([action("late", request({ state: "no_answer" }))], "late")?.id, "late");
});

test("a rule says how often it asks, in the words of the Host", () => {
  const says = (tries: number, minutes: number) => ruleSaid({ fields: [] }, { title: "Merge", input: [] }, { who: "by_itself", conditions: [{ field: "part acme/e2e", is: "passed" }], input: [], again: { tries, minutes }, scope: "project" });
  const all = "Orchard does “Merge” by itself as soon as “acme/e2e” is “passed”. It does it for exactly the version that it checked, and once for each version.";
  assert.equal(says(3, 5), `${all} If that fails, it tries again after 5 minutes and then after longer pauses, 3 times in all.`);
  assert.equal(says(2, 1), `${all} If that fails, it tries once more after a minute.`);
  assert.equal(says(1, 5), `${all} If that fails, it does not try again.`);
});

test("a ready-made choice, the tries and a named part stay what they are in the text of the owner", () => {
  const who = { who: "by_itself" as const, when: "all_agreed", again: { tries: 3, minutes: 5 }, conditions: [{ field: "part acme/e2e", is: "passed" }], input: [], everyHours: undefined };
  const text = withWho({ id: "k" }, "merge", who);
  assert.deepEqual(JSON.parse(text).defaults.actions.merge.who, { may: "by_itself", when: "all_agreed", again: { tries: 3, minutes: 5 }, conditions: [{ part: "acme/e2e", is: "passed" }] });
  assert.deepEqual(whoIn({ override: { text } as never }, "merge"), who);
});

test("each condition that does not hold has what is there now, and one that counts no more is gone", () => {
  const conditions = [{ says: "“Checks” is “passed”", holds: false }, { says: "“Open” is “yes”", holds: true }, { says: "“acme/merge” is “missing”", holds: false }, { says: "“acme/e2e” is “passed”" }];
  assert.deepEqual(standing({ conditions, waitsFor: [{ title: "Checks", needs: "“passed”", is: "failed" }, { title: "acme/e2e", needs: "“passed”" }] }).map(({ says, now }) => [says, now]),
    [["“Checks” is “passed”", "failed"], ["“Open” is “yes”", undefined], ["“acme/e2e” is “passed”", "not known"]]);
});

test("the exact decision appears once for each task, action and actor", () => {
  const act = (title: string, decision: string, taskId = "a"): ActsThen => ({ action: title.toLowerCase(), title, shown: "k1", taskId, decision });
  const merge = act("Merge", "Market · A — Orchard can merge.");
  const other = act("Merge", "Shop · B — Only you can merge.", "b");
  const close = act("Close", "Market · A — The Lead can close.");
  const comment = act("Comment", "Market · A — The Lead needs Comment.");
  const worker = act("Close", "Market · A — The worker needs Change.");
  assert.equal(actsThen([]), "");
  assert.equal(actsThen([merge]), merge.decision);
  assert.equal(actsThen([close, merge]), "Market · A — The Lead can close. Market · A — Orchard can merge.");
  assert.equal(actsThen([merge, merge]), merge.decision);
  assert.equal(actsThen([merge, other, { ...close, who: "lead" }, { ...comment, who: "lead" }, { ...worker, who: "worker" }]),
    "Market · A — Orchard can merge. Shop · B — Only you can merge. Market · A — The Lead can close. Market · A — The Lead needs Comment. Market · A — The worker needs Change.");
  assert.equal(actsMore([merge], [{ ...merge, taskId: "b" }]), true);
  assert.equal(actsMore([merge], [{ ...merge, decision: other.decision! }]), true);
});

test("personal decisions and merge warnings stay with the action and actor the Host named", () => {
  const merge: ActsThen = { action: "merge", title: "Merge", shown: "k1", asks: true, decision: "Merge asks you first, because you chose that it needs a person there." };
  const comment: ActsThen = { action: "comment", title: "Comment", shown: "k2", who: "worker", asksToMerge: true, decision: "The worker needs Comment. Orchard asks you before a merge." };
  const close: ActsThen = { action: "close", title: "Close", shown: "k3", who: "lead", decision: "The Lead can close." };
  assert.equal(actsThen([merge]), "Merge asks you first, because you chose that it needs a person there.");
  assert.equal(actsThen([comment]), "The worker needs Comment. Orchard asks you before a merge.");
  assert.equal(actsThen([close, merge, merge, comment]), "The Lead can close. Merge asks you first, because you chose that it needs a person there. The worker needs Comment. Orchard asks you before a merge.");
  assert.equal(actsThen([{ action: "merge", title: "Merge", shown: "k1", asks: true }]), "Merge");
});

test("only more that can happen by itself is news, or the same action if it does something else", () => {
  const [close, merge] = ["close", "merge"].map((action) => ({ action, title: action, shown: "k1" })) as [ActsThen, ActsThen];
  assert.equal(actsMore([close, merge], [merge]), false);
  assert.equal(actsMore([], []), false);
  assert.equal(actsMore([{ ...merge, asksToMerge: true }], [merge]), true);
  assert.equal(actsMore([{ ...merge, asksToMerge: true }], [{ ...merge, asks: true }]), false);
  assert.equal(actsMore([{ ...merge, asks: true }], [{ ...merge, asksToMerge: true }]), true);
  assert.equal(actsMore([{ ...merge, asks: true }], [merge]), true);
  assert.equal(actsMore([merge], [{ ...merge, asks: true }]), false);
  assert.equal(actsMore([merge], [close, merge]), true);
  assert.equal(actsMore([merge], [close]), true);
  assert.equal(actsMore([merge], [{ ...merge, shown: "k2" }]), true);
  assert.equal(actsMore([{ ...merge, who: "lead" }], [merge]), true);
  assert.equal(actsMore([{ ...merge, who: "lead" }], [{ ...merge, who: "lead" }]), false);
});

test("an action has the color of work until it ends, and that of a failure only if it did not happen", () => {
  assert.equal(actionColor({ state: "running" }), "bg-working");
  assert.equal(actionColor({ state: "asked" }), "bg-working");
  for (const state of ["sending", "asked", "running"] as const) assert.equal(actionColor({ state: "asked", request: { state } }), "bg-working", state);
  assert.equal(actionColor({ state: "did" }), "bg-done");
  assert.equal(actionColor({ state: "asked", request: { state: "happened" } }), "bg-done");
  for (const state of ["failed", "no_answer"] as const) assert.equal(actionColor({ state: "asked", request: { state } }), "bg-destructive", state);
  for (const state of ["refused", "unsure", "did_not"] as const) assert.equal(actionColor({ state, request: { state: "sending" } }), "bg-destructive", state);
});
