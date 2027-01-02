// Guards data: partial readings never mean no evidence, and display names cannot join accounts.
import assert from "node:assert/strict";
import { test } from "node:test";
import { checksOf, currentVote, outcomes, partNotice, postingAs, reviewGroups, reviewsOf, waiting } from "../../src/ui/review.ts";

test("the review view distinguishes missing, denied, partial and complete checks", () => {
  assert.equal(partNotice("checks", undefined), "Couldn’t read checks.");
  assert.equal(partNotice("checks", { status: "unknown" }), "Couldn’t read checks.");
  assert.equal(partNotice("checks", { status: "denied" }), "This account can’t read checks.");
  assert.equal(partNotice("checks", { status: "unsupported" }), undefined);
  assert.equal(partNotice("checks", { status: "partial", items: [] }), "Only some checks are shown.");
  assert.equal(partNotice("checks", { status: "complete", items: [] }), undefined);
  assert.equal(partNotice("diff", { status: "unsupported" }), "This source doesn’t report a diff.");
});

test("the review view matches only known IDs and keeps requests distinct from votes", () => {
  const person = { type: "person", id: "12" } as const;
  const team = { type: "team", id: "12" } as const;
  const rows = reviewsOf({
    reviewers: { status: "complete", items: [{ subject: person, requested: true }, { subject: team, requested: false, required: "yes" }] },
    votes: { status: "complete", items: [{ voterType: "person", voter: "12", vote: "approved", version: "old" }, { voterType: "person", voter: "13", vote: "opposed" }, { vote: "approved" }, { vote: "commented" }] },
  }, [], new Map([["person/12", "blue"], ["person/13", "blue"]]));
  assert.deepEqual(rows.map((row) => row.name), ["blue", "12", "blue", "Unknown reviewer", "Unknown reviewer"]);
  assert.equal(waiting(rows[0]!.pending), "waiting");
  assert.equal(rows[0]!.type, "person");
  assert.equal(rows[1]!.type, "team");
  assert.equal(rows[0]!.votes[0]!.version, "old");
  assert.equal(waiting(rows[1]!.pending), "required");
  assert.equal(waiting({ requested: true, required: "yes" }, true), "required · waiting · approval owed");
  assert.equal(rows[1]!.votes.length, 0);
  assert.equal(waiting({ required: "yes" }), "required");
  assert.equal(waiting({ requested: true }, false), "waiting");
  assert.equal(waiting(undefined, true), "approval owed");
});

test("the review view folds long lists of successes and places failures first", () => {
  const passed = Array.from({ length: 5 }, () => ({ result: "passed" }));
  assert.equal(checksOf(passed).folded.length, 0);
  const checks = checksOf([...passed, { result: "passed" }, { result: "running" }, { result: "failed" }]);
  assert.deepEqual(checks.visible.map(({ result }) => result), ["failed", "running"]);
  assert.equal(checks.folded.length, 6);
});

test("the review view and the card put failures first and never turn an outage into zero", () => {
  const reviewCounts = { passed: 12, failed: 1, running: 2, approved: 2, opposed: 1 };
  const artifact = { state: "known" as const, reviewCounts };
  assert.deepEqual(outcomes(artifact, "checks"), [
    { label: "failed", count: 1, bad: true }, { label: "running", count: 2 }, { label: "passed", count: 12 },
  ]);
  assert.deepEqual(outcomes(artifact, "review"), [
    { label: "asks for changes", count: 1, bad: true }, { label: "approved", count: 2 },
  ]);
  assert.deepEqual(outcomes({ state: "known", reviewCounts: { opposed: 2 } }, "review"), [{ label: "ask for changes", count: 2, bad: true }]);
  assert.deepEqual(outcomes({ state: "known", reviewCounts: { passed: 12 } }, "checks"), [{ label: "passed", count: 12 }]);
  for (const field of ["checks", "review"]) {
    assert.deepEqual(outcomes({ state: "unknown", reviewCounts }, field), []);
    assert.deepEqual(outcomes({ state: "known" }, field), []);
  }
  assert.deepEqual(checksOf([{ result: "passed" }, { result: "failed" }]).visible, [{ result: "failed" }]);
});

test("the review view keeps objections and pending requests open above folded approvals", () => {
  const rows = reviewsOf({
    reviewers: { status: "complete", items: [{ subject: { type: "person", id: "a" }, requested: true }] },
    votes: { status: "complete", items: [
      { voterType: "person", voter: "a", vote: "approved" }, { voterType: "person", voter: "b", vote: "approved" }, { voterType: "person", voter: "c", vote: "opposed" },
    ] },
  }, [], new Map());
  assert.deepEqual(reviewGroups(rows, "now").folded, []);
  for (const row of rows) Object.assign(row.votes[0]!, { version: "now", counts: "yes" });
  rows[1]!.votes.push({ vote: "opposed", version: "now", counts: "no" });
  const { visible, folded } = reviewGroups(rows, "now");
  assert.deepEqual(visible.map(({ name }) => name), ["c", "a"]);
  assert.deepEqual(folded.map(({ name }) => name), ["b"]);
});


test("the review view distinguishes a past request from an open one and an approval owed", () => {
  const team = { type: "team", id: "12" } as const;
  const previous = { id: "yesterday", at: "2026-01-01T00:00:00Z", sort: "Request", edited: false, ours: false, text: "", reviewRequested: true, recipient: JSON.stringify(team) };
  const reviewers = { status: "complete" as const, items: [{ subject: team, required: "yes", requested: false }] };
  const [row] = reviewsOf({ reviewers }, [previous], new Map());
  assert.deepEqual(row!.requests, [previous]);
  assert.equal(waiting(row!.pending), "required");
  assert.equal(waiting({ ...row!.pending, requested: true }, false), "required · waiting");
  assert.equal(waiting({ ...row!.pending, requested: false }, true), "required · approval owed");
});

test("a voter needs a verified actor type to share a name or request", () => {
  const items = [{ voter: "7" }, ...(["person", "app", "team"] as const).map((voterType) => ({ voter: "7", voterType }))];
  const rows = reviewsOf({ votes: { status: "complete", items } }, [], new Map([["app/7", "helper"], ["person/7", "reader"]]));
  assert.deepEqual(rows.map(({ type, name }) => [type, name]), [[undefined, "7"], ["person", "reader"], ["app", "helper"], ["team", "7"]]);
});

test("only GitHub carries a current objection across revisions", () => {
  const earlier = { vote: "opposed", version: "before", counts: "yes" } as const;
  assert.equal(currentVote(earlier, "now", false), false);
  assert.equal(currentVote(earlier, "now", true), true);
  assert.equal(currentVote({ ...earlier, counts: "no" }, "now", true), false);
  assert.equal(currentVote({ ...earlier, vote: "approved" }, "now", true), false);
});

test("only GitHub supplies a posting login for its own account", () => {
  const data = JSON.stringify({ postingName: "writer" });
  assert.equal(postingAs({ kindId: "example/proposal", actsAs: "id", data }), "id");
  assert.equal(postingAs({ kindId: "orchard/pull-request", data }), undefined);
  assert.equal(postingAs({ kindId: "orchard/pull-request", data: "null", actsAs: "id" }), "id");
});
