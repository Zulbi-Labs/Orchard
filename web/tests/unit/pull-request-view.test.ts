// Guards tap: when a merge is the button that helps next
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { after, before, test } from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { ViteDevServer } from "vite";
import { Host } from "../../src/api/host.ts";
import * as paths from "../../src/api/paths.ts";
import type { Artifact, ArtifactSummary, Changes, PhaseResult } from "../../src/api/types.ts";
import { Mock } from "../../mock/server.ts";
import { diffSnippet, flagSummary, mergeHelps, onItsWay, parsePrData, prNextStep, prState, projectPullLink, reviewCommentParts } from "../../src/screens/pullRequestView.ts";
import { pageLoader } from "./page.ts";
import { tab } from "./tab.ts";

const PATCH = `--- /dev/null
+++ b/scripts/schedule.sh
@@ -0,0 +1,8 @@
+#!/bin/sh
+deadline="$1"
+elapsed=0
+while [ "$elapsed" -lt "$deadline" ]; do
+  sleep 60
+  elapsed=$((elapsed + 60))
+done
+echo "ready"
`;

test("diffSnippet extracts context lines around the target line and omits missing files or lines", () => {
  const changes: Changes = { of: "sent", from: "a", to: "b", files: [{ path: "scripts/schedule.sh", added: 8, removed: 0, patch: PATCH }], more: [] };
  const snippet = diffSnippet(changes, "scripts/schedule.sh", 4, 2);
  assert.ok(snippet);
  assert.deepEqual(snippet.map((l) => [l.newNum, l.target, l.text]), [
    [2, false, 'deadline="$1"'],
    [3, false, "elapsed=0"],
    [4, true, 'while [ "$elapsed" -lt "$deadline" ]; do'],
    [5, false, "  sleep 60"],
    [6, false, "  elapsed=$((elapsed + 60))"],
  ]);
  assert.equal(diffSnippet(changes, "scripts/schedule.sh", 99), undefined);
  assert.equal(diffSnippet(changes, "missing.sh", 4), undefined);
  assert.equal(diffSnippet(undefined, "scripts/schedule.sh", 4), undefined);
});

test("projectPullLink only auto-matches complete pull request links for the project", () => {
  assert.equal(projectPullLink("https://github.com/tide/timer/pull/12", "github.com", "tide/timer"), "https://github.com/tide/timer/pull/12");
  assert.equal(projectPullLink("  https://github.com/tide/timer/pull/7  ", "github.com", "tide/timer"), "https://github.com/tide/timer/pull/7");
  assert.equal(projectPullLink("https://github.com/tide/timer/pull/", "github.com", "tide/timer"), undefined);
  assert.equal(projectPullLink("https://github.com/other/repo/pull/12", "github.com", "tide/timer"), undefined);
  assert.equal(projectPullLink("https://github.com/tide/timer/pull/12/files", "github.com", "tide/timer"), undefined);
});

test("reviewCommentParts pairs summary, findings, and gaps cleanly", () => {
  const result: PhaseResult = {
    id: "r1", commit: "abc", publication: 1, revision: 1, at: "2026-12-26T00:00:00Z", summary: "Summary",
    gaps: ["Not checked"],
    findings: [{ weight: "blocks", place: { file: "scripts/schedule.sh", line: 4 }, text: "Drift", evidence: "Line 4" }],
  };
  const parts = reviewCommentParts(result, [
    { read: "Summary", text: "Summary" },
    { read: "Finding", text: "Finding link" },
    { read: "Gaps", text: "Gaps" },
  ]);
  assert.deepEqual(parts.map((p) => p.kind), ["summary", "finding", "gaps"]);
  assert.equal(parts[1]!.kind === "finding" && parts[1]!.finding.place?.line, 4);
});

function prArtifact(fields: Record<string, string | number | boolean | undefined>, data?: object, actions: Artifact["actions"] = []): Pick<Artifact, "fields" | "actions" | "rules" | "data"> {
  return {
    fields: Object.entries(fields).flatMap(([name, value]) => (value === undefined ? [] : [{ name, title: name, type: typeof value === "boolean" ? "yes_no" : typeof value === "number" ? "number" : "text", value }])),
    actions,
    rules: [],
    data: data ? JSON.stringify(data) : "",
  };
}

test("prState and prNextStep separate optional check failures, reviewer waits, and bot waits, and omit unknown state", () => {
  const unknown = prArtifact({});
  assert.equal(prState(unknown), undefined);
  assert.equal(prNextStep(unknown, undefined), undefined);

  const draft = prArtifact({ state: "open", draft: true, base: "main" });
  assert.equal(prState(draft), "draft");
  assert.equal(prNextStep(draft, undefined), "Not ready for review yet.");

  const merged = prArtifact({ state: "merged", base: "next" });
  assert.equal(prState(merged), "merged");
  assert.equal(prNextStep(merged, undefined), "Into next.");

  const open = prArtifact({ state: "open", draft: false, merge: "ready", base: "main" });
  assert.equal(prNextStep(open, undefined), "Ready to merge into main.");
  const no = { unknown: false, underWay: false };
  assert.equal(prNextStep({ ...open, hold: no }, undefined), "Ready to merge into main.");
  assert.equal(prNextStep({ ...open, hold: { ...no, there: "" } }, undefined), "On hold.");
  assert.equal(prNextStep({ ...open, hold: { ...no, own: { number: 1, by: "owner", at: "2026-12-28T10:00:00Z" } } }, undefined), "On hold.");

  assert.equal(prNextStep({ ...open, hold: { ...no, there: "hold", underWay: true } }, undefined), "It can still be merged outside Orchard.");

  const closed = prArtifact({ state: "closed" });
  assert.equal(prState(closed), "closed");
  assert.equal(prNextStep(closed, undefined), "Not merged.");

  const mixed = prArtifact(
    { state: "open", draft: false, checks: "failed", review: "approved", asked_without_approval: 1, open_conversations: 0, merge: "ready_without_all_checks", base: "main" },
    {
      checks: [
        { name: "Lint", state: "passed", required: true },
        { name: "Docs", state: "failed", required: false },
      ],
      reviews: [{ id: "r1", by: "jo", app: false, state: "commented", current: true }],
      awaited: [],
      unapproved: ["jo"],
    },
  );
  assert.equal(prNextStep(mixed, parsePrData(mixed.data)), "1 optional check failed · Waiting for jo's approval.");

  const waitingBot = prArtifact(
    { state: "open", draft: false, base: "main" },
    undefined,
    [{ id: "a1", artifactId: "p1", artifact: "PR", action: "merge", title: "Merge with the bot", input: [], changes: "", protects: "", version: "v1", state: "asked", by: "owner", at: "2026-12-26T00:00:00Z", seenByOthers: true, canBeUndone: false, request: { state: "running", also: [], tries: [{ actionId: "a1", at: "2026-12-26T00:00:00Z", state: "running" }] } }],
  );
  assert.equal(prNextStep(waitingBot, undefined), "Waiting for “Merge with the bot” to happen.");
});

test("the line of a pull request never says more than what was read", () => {
  const says = (fields: Parameters<typeof prArtifact>[0], data?: object) => { const one = prArtifact({ state: "open", draft: false, base: "main", ...fields }, data); return prNextStep(one, parsePrData(one.data)); };
  // A check that is missing does not run, and a list that is not whole is not counted.
  assert.equal(says({}, { checks: [{ name: "CI", state: "missing", required: true }] }), "1 required check did not start.");
  assert.equal(says({ checks: "failed" }, { checks: [{ name: "CI", state: "failed", required: true }], cut: ["checks"] }), "A check failed.");
  // Not every check passed, and nobody read which.
  assert.equal(says({ merge: "ready_without_all_checks" }), undefined);
  assert.equal(says({ merge: "not_allowed_yet" }), undefined);
  assert.equal(says({ merge: "ready" }), "Ready to merge into main.");
  assert.equal(parsePrData("null"), undefined);
  assert.equal(parsePrData("[]"), undefined);
  assert.deepEqual(parsePrData('{"checks":[null,{"name":1}],"unapproved":[2,"jo"],"queue":null}'), { checks: [], reviews: [], awaited: [], unapproved: ["jo"], cut: [] });
});

test("a merge helps next only while nothing stands in red, whatever GitHub would take", () => {
  const helps = (fields: Parameters<typeof prArtifact>[0], data?: object) => { const one = prArtifact({ state: "open", draft: false, merge: "ready", ...fields }, data); return mergeHelps(one, parsePrData(one.data)); };
  assert.equal(helps({ checks: "passed", changes_requested: 0 }), true);
  assert.equal(helps({ changes_requested: 1 }), false);
  assert.equal(helps({ checks: "failed" }), false);
  assert.equal(helps({}, { checks: [{ name: "Docs", state: "failed", required: false }] }), false);
  assert.equal(helps({ merge: "ready_without_all_checks" }), false);
  assert.equal(helps({ draft: true }), false);
  assert.equal(helps({ state: "merged" }), false);
});

test("flagSummary shows live share and delta when known, and omits unknown state", () => {
  assert.equal(flagSummary({ fields: [], news: [], rules: [] }), undefined);
  assert.equal(flagSummary({ fields: [{ name: "state", title: "State", type: "choice", value: "off" }], news: [], rules: [] }), "Off");
  assert.equal(flagSummary({
    fields: [
      { name: "state", title: "State", type: "choice", value: "on" },
      { name: "targeting", title: "Targeting", type: "choice", value: "fractional" },
      { name: "percent", title: "Percent", type: "number", value: 25 },
    ],
    news: [{ id: 1, event: "split_changed", says: "Changed", at: "2026-12-26T00:00:00Z", reading: 2, was: 15, is: 25 }],
    rules: [],
  }), "25% live · up from 15%");
});

let vite: ViteDevServer;
before(async () => {
  vite = await pageLoader();
});
after(() => vite.close());

const textOf = (html: string) => html.replace(/<[^>]+>/g, "");

async function renderScreen(file: string, name: string, props: object, watched: string[], answers: Record<string, unknown>): Promise<string> {
  const screen = (await vite.ssrLoadModule(`/src/screens/${file}.tsx`))[name] as (props: object) => null;
  const { HostContext } = (await vite.ssrLoadModule("/src/ui/use.ts")) as typeof import("../../src/ui/use.ts");
  const host = new Host({
    tabs: tab(),
    fetch: ((path: string, { signal }: RequestInit) => path === "/api/events" ? new Promise((_, lost) => signal?.addEventListener("abort", lost))
      : Promise.resolve(path in answers ? Response.json(answers[path]) : Response.json({ error: "not_found", message: `No mock for ${path}` }, { status: 404 }))) as typeof fetch,
  });
  await host.open();
  for (const path of watched) host.watch(path);
  await new Promise((done) => setTimeout(done, 15));
  return renderToStaticMarkup(createElement(HostContext, { value: host }, createElement(screen, props)));
}

test("screens 13, 14, and 15 render calmly with real mock data and zero broken values", async () => {
  const mock = new Mock();
  mock.artifacts.fill();
  mock.project("prj-orchard").upstream = { host: "github.com", repository: "tide/timer", branch: "next", readAt: "2026-12-21T09:00:00Z" };
  const link = "https://github.com/tide/timer/pull/12";
  const incoming = {
    look: "l1", host: "github.com", id: { scope: "tide/timer", name: "12" }, version: "a".repeat(40), readAt: "2026-12-26T10:00:00Z",
    link, title: "Adjust schedule drift after sleep", text: "## Summary\n\nRecalculate wakeup from the wall clock.", textCut: false,
    onto: "next", base: "b".repeat(40), whose: "others_copy", copy: "sam/timer", author: "sam", more: 0, steering: 1,
    files: [{ path: "AGENTS.md", was: "changed", holds: "ordinary", steers: true }, { path: "scripts/schedule.sh", was: "added", holds: "program", steers: false }],
    design: "## Outcome\nReview #12", checks: ["Repository checks"], keptOut: [],
  };
  const session = { signedIn: true, owner: "Drew" };
  const baseAnswers = {
    "/api/session": session,
    [paths.read.projects]: mock.world.projects,
    [paths.read.accounts]: mock.world.accounts,
    [paths.read.artifacts]: mock.artifacts.list(),
    [paths.read.kinds]: mock.artifacts.allKinds(),
  };

  // Screen 13: ReviewPage
  const reviewHtml = await renderScreen("Review", "ReviewPage", { projectId: "prj-orchard", link },
    [paths.read.projects, paths.read.accounts, paths.read.artifacts, paths.read.incoming("prj-orchard", link)],
    { ...baseAnswers, [paths.read.incoming("prj-orchard", link)]: incoming });
  const reviewText = textOf(reviewHtml);
  assert.match(reviewText, /Review #12 with Codex/);
  assert.doesNotMatch(reviewText, /Look at it/);
  assert.match(reviewText, /Run checks on sam’s code/);
  assert.doesNotMatch(reviewHtml, /undefined|NaN|\[object/);

  // Screen 13b: ReviewTextPart (accepted fork review shows GitHub-style comments with code context and unchecked Include)
  const reviewTask = {
    ...mock.task("t-index"),
    id: "t-rev",
    review: { host: "github.com", id: { scope: "tide/timer", name: "12" }, version: "a".repeat(40), base: "b".repeat(40), link, readAt: "2026-12-26T10:00:00Z", whose: "others_copy" as const, author: "sam", copy: "sam/timer", checks: [] },
    phaseDetails: [{
      ...mock.task("t-index").phaseDetails[0]!,
      id: "t-rev-0",
      result: {
        id: "res-rev", commit: "c1234567", publication: 1, revision: 1, at: "2026-12-26T10:05:00Z",
        summary: "Wall-clock recovery works.", gaps: [],
        findings: [{ weight: "blocks" as const, place: { file: "scripts/schedule.sh", line: 4 }, text: "Drift after sleep.", evidence: "Line 4 adds sleep." }],
        review: { word: "findings" as const, generation: 1 },
        decision: { kind: "accepted" as const, by: "Drew", at: "2026-12-26T10:06:00Z" },
      },
    }],
  };
  const replyPayload = {
    start: "**Review of commit aaaaaaa.**",
    parts: [
      { read: "Wall-clock recovery works.", text: "Wall-clock recovery works." },
      { read: "**Blocks** `scripts/schedule.sh`, line 4\n\nDrift after sleep.", text: "**Blocks** [`scripts/schedule.sh`, line 4](https://github.com/tide/timer/blob/aaa/scripts/schedule.sh#L4)\n\nDrift after sleep." },
    ],
    end: "A model wrote this review with Orchard. I read it before I sent it.",
  };
  const replyChanges: Changes = { of: "c1234567", from: "b", to: "c1234567", files: [{ path: "scripts/schedule.sh", added: 8, removed: 0, patch: PATCH }], more: [] };
  const replyHtml = await renderScreen("ReviewText", "ReviewTextPart", { task: reviewTask },
    [paths.read.reviewText(reviewTask.id), paths.read.changes("t-rev-0", "c1234567")],
    { ...baseAnswers, [paths.read.reviewText(reviewTask.id)]: replyPayload, [paths.read.changes("t-rev-0", "c1234567")]: replyChanges });
  const replyText = textOf(replyHtml);
  assert.match(replyText, /scripts\/schedule\.sh:4/);
  assert.match(replyText, /while \[ &quot;\$elapsed&quot; -lt &quot;\$deadline&quot; \]; do|while \[ "\$elapsed" -lt "\$deadline" \]; do/);
  assert.match(replyText, /Include/);
  assert.match(replyText, /Copy review/);
  assert.doesNotMatch(replyHtml, /type="checkbox"[^>]*checked=""/);
  assert.doesNotMatch(replyHtml, /undefined|NaN|\[object/);

  // Screen 14: PullRequestPart (pre-filled form directly visible)
  const task = mock.task("t-index");
  task.stage = "on_its_way";
  task.plan.words = [];
  const proposed = {
    sends: {
      resultId: "res-index-r", host: "github.com", repository: "tide/timer", public: false, internal: false, base: "next",
      branch: "orchard/t-index", parent: "66714c6e02ab", author: "Drew <drew@example.com>", credit: "Made with Orchard by Codex and Claude Code",
      programs: [], notPassed: [],
    },
    baseCommit: "a4576e12c3d4", baseReadAt: "2026-12-26T10:00:00Z", conflicts: [],
    changes: { of: "sent", from: "66714c6e02ab", to: "b7c4410e9d2f", files: mock.world.changes.get("b7c4410e9d2f")!, more: [] },
    title: task.title, text: "Summary text", leaves: [],
  };
  const prFormHtml = await renderScreen("PullRequest", "PullRequestPart", {
    task, project: mock.project("prj-orchard"), looking: undefined, look: () => {}, chosen: undefined, open: () => {}, to: () => "#",
  }, [paths.read.pullRequest(task.id)], { ...baseAnswers, [paths.read.pullRequest(task.id)]: proposed });
  const prFormText = textOf(prFormHtml);
  // Its button is in the bar of the page, which only a browser draws.
  assert.match(prFormText, /tide\/timer · Private · Drew/);
  assert.match(prFormHtml, /value="next"/);
  assert.doesNotMatch(prFormText, /No file conflicts|With this tap it leaves your computer|Everybody can read this/);
  assert.doesNotMatch(prFormHtml, /undefined|NaN|\[object/);

  // Screen 15: ArtifactView (PR & Flag)
  const pullArt = mock.artifacts.shown("art-pull");
  const pullHtml = await renderScreen("Artifact", "ArtifactView", { id: "art-pull", task: mock.task("t-pays") },
    [paths.read.artifact("art-pull"), paths.read.kinds],
    { ...baseAnswers, [paths.read.artifact("art-pull")]: pullArt });
  const pullText = textOf(pullHtml);
  assert.match(pullHtml, />Open</);
  assert.match(pullText, /1 check running/);
  assert.match(pullText, /Waiting for jonas(&#x27;|')s approval/);
  assert.match(pullText, /Rust checks/);
  assert.match(pullText, /mira/);
  assert.match(pullText, /Send reply/);
  assert.match(pullHtml, /More actions/);
  assert.doesNotMatch(pullText, /How it is now/);
  assert.doesNotMatch(pullHtml, /undefined|NaN|\[object/);

  const flagArt = mock.artifacts.shown("art-flag");
  const flagHtml = await renderScreen("Artifact", "ArtifactView", { id: "art-flag", task: mock.task("t-pays") },
    [paths.read.artifact("art-flag"), paths.read.kinds],
    { ...baseAnswers, [paths.read.artifact("art-flag")]: flagArt });
  assert.match(textOf(flagHtml), /15% live · up from 5%/);
  assert.doesNotMatch(flagHtml, /undefined|NaN|\[object/);
});

test("onItsWay reports live pull request or flag status when known, and nothing otherwise", () => {
  const link = (taskId: string) => ({ id: "l1", taskId, role: "Pull request", wants: [], by: "owner" as const, confirmed: true, number: 1 });
  type Fields = { name: string; value: string | number | boolean }[];
  const pr = (fields: Fields, state: "known" | "unknown" = "known") => ({
    id: "a1", kindId: "orchard/pull-request", theirs: "cafe/shop#1", kind: "Pull request", title: "PR", state, reading: 1, steps: [], asks: 0, unseen: 0,
    links: [link("t1")],
    fields: fields.map((one) => ({ ...one, title: one.name, type: "text" as const })),
  });
  const waiting = [{ name: "state", value: "open" }, { name: "checks", value: "waiting" }];
  assert.deepEqual(onItsWay("t1", [pr([...waiting, { name: "checks_running", value: 1 }])]), { says: "Checks running" });
  assert.deepEqual(onItsWay("t1", [pr(waiting)]), { says: "Checks pending" });
  const old = JSON.parse(readFileSync(new URL("../../../artifact-types/pull-request/cases/old-run.json", import.meta.url), "utf8"));
  const reading = old.steps[0].answers[0].reading;
  const pending = pr(Object.entries<string | number | boolean>(reading.fields).flatMap(([name, value]) => value === null ? [] : [{ name, value }]));
  assert.deepEqual(onItsWay("t1", [pending]), { says: "Checks pending" });
  assert.match(prNextStep({ ...pending, actions: [], rules: [] }, parsePrData(JSON.stringify(reading.data))) ?? "", /1 required check did not start/);
  assert.deepEqual(onItsWay("t1", [pr([{ name: "state", value: "open" }, { name: "checks", value: "failed" }])]), { says: "A check failed", wrong: true });
  assert.deepEqual(onItsWay("t1", [pr([{ name: "state", value: "open" }, { name: "review", value: "needed" }])]), { says: "Waiting for approval" });
  assert.deepEqual(onItsWay("t1", [pr([{ name: "state", value: "open" }, { name: "draft", value: true }])]), { says: "Not ready for review yet" });
  // Red only stands beside words that name what failed.
  const failed = { name: "checks", value: "failed" };
  assert.deepEqual(onItsWay("t1", [pr([{ name: "state", value: "open" }, { name: "draft", value: true }, failed])]), { says: "Not ready for review yet" });
  assert.deepEqual(onItsWay("t1", [pr([{ name: "state", value: "open" }, { name: "in_queue", value: true }, failed])]), { says: "In merge queue" });
  assert.deepEqual(onItsWay("t1", [pr([{ name: "state", value: "open" }, { name: "conflicts", value: true }, failed])]), { says: "Has merge conflicts" });
  const ready = { ...pr([{ name: "state", value: "open" }, { name: "merge", value: "ready" }]), reviewFiles: "read" };
  assert.deepEqual(onItsWay("t1", [ready]), { says: "Open pull request" });
  const reached = (value: string) => ({
    ...ready, fields: [...ready.fields, { name: "checks", title: "Checks", type: "choice" as const, value }],
    steps: [{ title: "Checks", shows: "checks", reached: true }],
  });
  assert.deepEqual(onItsWay("t1", [reached("none")]), { says: "Open pull request" });
  assert.deepEqual(onItsWay("t1", [reached("passed")]), { says: "Checks passed, not merged" });
  assert.deepEqual(onItsWay("t1", [pr([{ name: "state", value: "open" }, { name: "merge", value: "ready" }])]), { says: "Checks passed, not merged" });
  assert.deepEqual(onItsWay("t1", [pr([{ name: "state", value: "open" }])]), { says: "Open pull request" });
  assert.equal(onItsWay("t1", [pr([{ name: "state", value: "open" }, { name: "checks", value: "waiting" }], "unknown")]), undefined);
  assert.equal(onItsWay("t2", [pr([{ name: "state", value: "open" }, { name: "checks", value: "waiting" }])]), undefined);
  const flag: ArtifactSummary = {
    id: "a2", kindId: "orchard/flag-file", theirs: "/flags.json#f", kind: "Flag", title: "f", state: "known", reading: 1, steps: [], asks: 0, unseen: 0,
    links: [link("t1")],
    fields: [
      { name: "state", title: "State", type: "text", value: "on" },
      { name: "targeting", title: "Targeting", type: "text", value: "fractional" },
      { name: "percent", title: "Percent", type: "number", value: 25 },
    ],
  };
  assert.deepEqual(onItsWay("t1", [flag]), { says: "25% live" });

  // A link that nobody confirmed says nothing about the task.
  const open: Fields = [{ name: "state", value: "open" }, { name: "checks", value: "failed" }];
  const offered = { ...pr(open), links: [{ ...link("t1"), confirmed: false }] };
  assert.equal(onItsWay("t1", [offered]), undefined);
  assert.deepEqual(onItsWay("t1", [offered, flag]), { says: "25% live" });
  // With several, none of them speaks for the task, in whatever order they come.
  const closed = pr([{ name: "state", value: "closed" }]);
  assert.equal(onItsWay("t1", [pr(open), closed]), undefined);
  assert.equal(onItsWay("t1", [closed, pr(open), flag]), undefined);
  assert.equal(onItsWay("t1", [flag, { ...flag, id: "a3" }]), undefined);
  // What is live says nothing while the work is not in, or nobody knows whether it is.
  assert.deepEqual(onItsWay("t1", [flag, closed]), { says: "Closed without merging" });
  assert.equal(onItsWay("t1", [flag, pr(open, "unknown")]), undefined);
  assert.deepEqual(onItsWay("t1", [flag, pr([{ name: "state", value: "merged" }])]), { says: "25% live" });
});

test("check and review names stay when the Host offers no link", () => {
  const link = "https://shop.test/result";
  const raw = JSON.stringify({ checks: [{ name: "Build", state: "passed", link }], reviews: [{ by: "A", state: "approved", link }] });
  const plain = parsePrData(raw);
  assert.deepEqual(plain?.checks, [{ name: "Build", state: "passed" }]);
  assert.deepEqual(plain?.reviews, [{ by: "A", state: "approved" }]);
  const shown = parsePrData(raw, [link]);
  assert.equal(shown?.checks[0]?.link, link);
  assert.equal(shown?.reviews[0]?.link, link);
});

test("only an outage offers the last reading on the task card", async () => {
  const mock = new Mock();
  mock.artifacts.fill();
  const artifact = mock.artifacts.shown("art-pull");
  artifact.state = "unknown";
  const draw = () => renderScreen("OutsideCard", "OutsideCard", {
    of: { artifact, held: [] }, taskId: artifact.links[0]!.taskId, to: () => "#", open: () => {},
  }, [], { "/api/session": { signedIn: true, owner: "owner" } });
  assert.match(await draw(), /This is how it was last/);
  artifact.accessDenied = true;
  artifact.title = "Access denied";
  artifact.fields = [];
  artifact.steps = [];
  const denied = await draw();
  assert.match(denied, /Access denied/);
  assert.doesNotMatch(denied, /This is how it was last/);
});

test("a failed check on the review card never gets a tick, even after merge", async () => {
  const mock = new Mock();
  mock.artifacts.fill();
  const artifact = mock.artifacts.shown("art-pull");
  const taskId = artifact.links[0]!.taskId;
  const draw = () => renderScreen("OutsideCard", "OutsideCard", {
    of: { artifact, held: [] }, taskId, to: () => "#", open: () => {},
  }, [], { "/api/session": { signedIn: true, owner: "owner" } });
  artifact.reviewFiles = "approved";
  artifact.fields = [
    { name: "state", title: "State", type: "choice", value: "open" },
    { name: "drafts_again", title: "Times it became a draft again", type: "number", value: 7 },
    { name: "checks", title: "Checks", type: "choice", value: "failed" },
  ];
  for (const merged of [false, true]) {
    artifact.fields[0]!.value = merged ? "merged" : "open";
    artifact.steps = [{ title: "Checks", shows: "checks", reached: merged }];
    const card = await draw();
    const bar = card.match(/<ol\b.*?<\/ol>/s)![0];
    assert.doesNotMatch(card, /Times it became a draft|>State</);
    assert.match(bar, /text-destructive"><span class="inert"[^>]*>Failed<\/span>/);
    assert.doesNotMatch(bar, /<svg|bg-done/);
  }
  artifact.reviewCounts = { failed: 1, running: 2, passed: 12, opposed: 1, approved: 2 };
  artifact.steps.push({ title: "Reviews", shows: "review", reached: true });
  const counts = (await draw()).match(/<ol\b.*?<\/ol>/s)![0];
  assert.match(counts, /text-destructive">1 failed<.*2 running.*12 passed/);
  assert.match(counts, /text-destructive">1 asks for changes<.*2 approved/);
  assert.doesNotMatch(counts, /<svg|bg-done/);
  delete artifact.reviewFiles;
  const legacy = await draw();
  assert.match(legacy, /Times it became a draft/);
  assert.doesNotMatch(legacy, /12 passed/);
});

test("a comment keeps the outstanding approval visible beside the reviewer", async () => {
  const mock = new Mock();
  mock.artifacts.fill();
  const artifact = mock.artifacts.shown("art-pull");
  artifact.version = "head";
  artifact.details = JSON.stringify({ parts: {
    reviewers: { status: "complete", items: [] },
    votes: { status: "complete", items: [{ voterType: "person", voter: "account", vote: "commented", version: "head", counts: "no" }] },
  } });
  const draw = (waiting: boolean) => {
    artifact.data = JSON.stringify({ accounts: [{ id: "person/account", name: "reader7", waiting }] });
    return renderScreen("ArtifactReview", "ArtifactReview", {
      artifact, support: { family: "change_request", parts: ["reviewers", "votes"], terminal: [] },
      retry: () => {}, stateShown: false,
    }, [], { "/api/session": { signedIn: true, owner: "owner" } });
  };
  const asked = await draw(true);
  assert.match(asked, /aria-label="Reviewers"/);
  assert.match(textOf(asked), /reader7.*Commented · approval needed/);
  assert.doesNotMatch(textOf(await draw(false)), /approval needed/);
});

test("the review headings lead with failures while successes fold below the open rows", async () => {
  const mock = new Mock();
  mock.artifacts.fill();
  const artifact = mock.artifacts.shown("art-pull");
  artifact.version = "head";
  artifact.reviewCounts = { failed: 1, passed: 12, opposed: 1, approved: 2 };
  artifact.details = JSON.stringify({ parts: {
    checks: { status: "complete", items: [
      ...Array.from({ length: 12 }, (_, index) => ({ title: `Passed test ${index}`, result: "passed", version: artifact.version })),
      { title: "Order total", result: "failed", version: artifact.version },
    ] },
    votes: { status: "complete", items: [
      { voter: "berry", vote: "approved", version: artifact.version, counts: "yes" },
      { voter: "sage", vote: "approved", version: artifact.version, counts: "yes" },
      { voter: "mint", vote: "opposed", version: artifact.version, counts: "yes" },
    ] },
  } });
  const html = await renderScreen("ArtifactReview", "ArtifactReview", {
    artifact, support: { family: "change_request", parts: ["checks", "votes"], terminal: [] },
    retry: () => {}, stateShown: false,
  }, [], { "/api/session": { signedIn: true, owner: "owner" } });
  const headings = html.match(/<h3\b.*?<\/h3>/gs) ?? [];
  assert.equal(headings.length, 2);
  assert.match(headings[0]!, /Reviews.*text-destructive">1 asks for changes<.* · .*2 approved/);
  assert.match(headings[1]!, /Checks.*text-destructive">1 failed<.* · .*12 passed/);
  assert.match(html, /mint.*<summary[^>]*font-normal.*Approvals/s);
  assert.match(html, /Order total.*<summary[^>]*font-normal.*Passed checks/s);
  assert.doesNotMatch(html, /Passed test 0|berry|sage/);
});

test("review evidence stays visible without inventing a revision or hiding the destination", async () => {
  const mock = new Mock();
  mock.artifacts.fill();
  const artifact = mock.artifacts.shown("art-pull");
  const destination = "https://unrelated.example.org/comment/17";
  artifact.entries = [{ id: "late", text: "Latest warning", link: destination, sort: "Comment", edited: false, ours: false }];
  artifact.entries.push(...["first", "earlier"].map((id) => ({ id, text: id + " remark", sort: "Comment", edited: false, ours: false })));
  artifact.entries.push({ id: "asked", text: "An old request", sort: "Request", reviewRequested: true,
    recipient: JSON.stringify({ type: "team", id: "earlier team" }), edited: false, ours: false });
  artifact.reviewEntries = ["late", "first"];
  artifact.kindId = "orchard/pull-request";
  artifact.data = JSON.stringify({ accounts: [{ id: "app/7", name: "helper" }, { id: "person/7", name: "reader" }] });
  const parts = {
    checks: { status: "complete", items: [{ title: "Build", testMerge: true, version: "trial", result: "failed" }] },
    votes: { status: "complete", items: [
      { voter: "7", voterType: "app", vote: "approved", counts: "no" },
      { voter: "7", vote: "approved" },
    ] },
  };
  artifact.reviewCounts = { failed: 1 };
  const draw = (discussion?: object) => {
    artifact.details = JSON.stringify({ parts: { ...parts, discussion } });
    return renderScreen("ArtifactReview", "ArtifactReview", {
      artifact, support: { parts: ["checks", "votes", "discussion"] }, retry: () => {},
    }, [], { "/api/session": { signedIn: true, owner: "owner" } });
  };
  for (const section of [undefined, { status: "partial", items: [] }]) {
    const text = await draw(section);
    assert.match(text, /Latest warning/);
    assert.equal(text.split(destination).length, 3);
    assert.match(text, /test merge/);
    assert.match(text, /version unknown/);
    assert.doesNotMatch(text, /older version/);
    assert.match(text, /1 failed/);
  }
  const shown = await draw({ status: "complete", items: [{ entry: "first" }] });
  assert.match(shown, /first remark.*Other entries.*Latest warning.*Earlier/s);
  assert.doesNotMatch(shown, /earlier remark|earlier team|An old request/);
  assert.match(shown, /App <\/span>.*helper/s);
  assert.doesNotMatch(shown, /Person |reader/);
  assert.doesNotMatch(await draw({ status: "denied" }), /Latest warning|first remark|Earlier/);
  parts.checks.status = "partial";
  parts.checks.items[0]!.testMerge = false;
  delete artifact.reviewCounts;
  const partial = await draw();
  assert.match(partial, /Only some checks are shown.*Build.*failed/s);
  assert.doesNotMatch(partial, /1 passed|1 failed|test merge/);
});

test("a standing request for changes stays red after a push with its own revision", async () => {
  const mock = new Mock();
  mock.artifacts.fill();
  const artifact = mock.artifacts.shown("art-pull");
  artifact.version = "new";
  artifact.reviewCounts = { opposed: 1 };
  artifact.details = JSON.stringify({ parts: { votes: { status: "complete", items: [
    { voter: "one", vote: "approved", version: "old", counts: "no" },
    { voter: "two", vote: "opposed", version: "old", counts: "yes" },
  ] } } });
  const html = await renderScreen("ArtifactReview", "ArtifactReview", {
    artifact, support: { family: "change_request", parts: ["votes"], terminal: [] },
    retry: () => {}, stateShown: false,
  }, [], { "/api/session": { signedIn: true, owner: "owner" } });
  assert.match(html, /font-semibold text-destructive"><span class="inert"[^>]*>asks for changes<\/span>/);
  assert.ok(html.indexOf(">two<") < html.indexOf(">one<"));
  assert.match(textOf(html), /asks for changes.*old/);
});

test("the checks step distinguishes skipped, absent and unread results", async () => {
  const mock = new Mock();
  mock.artifacts.fill();
  const of = mock.artifacts.shown("art-pull");
  of.reviewFiles = "allowed";
  const draw = async (value?: string, valueTitle?: string) => {
    of.steps = [{ title: "Checks", shows: "checks", reached: value !== undefined && value !== "waiting" }, { title: "Merged", reached: false }];
    of.fields = value ? [{ name: "checks", title: "Checks", type: "choice", value, ...(valueTitle && { valueTitle }) }] : [];
    return renderScreen("StepBar", "StepBar", { of }, [], { "/api/session": { signedIn: true, owner: "owner" } });
  };
  const skipped = await draw("passed_some_skipped", "passed, some skipped");
  assert.match(skipped, /Passed, some skipped/);
  assert.match(skipped, /<svg/);
  const none = await draw("none", "none");
  assert.match(none, /No checks/);
  assert.doesNotMatch(none, /<svg|bg-done|Unknown/);
  const current = none.split("</li>").find((step) => step.includes('aria-current="step"'));
  assert.match(current ?? "", />Merged</);
  assert.match(await draw(), /Unknown/);
  of.reviewCounts = { passed: 2 };
  const passed = await draw("passed", "passed");
  assert.match(textOf(passed), /Checks\s*Passed \(2\)/);
  assert.match(passed, /<svg/);
  assert.match(textOf(await draw("passed_some_skipped", "passed, some skipped")), /Passed, some skipped \(2 passed\)/);
  for (const state of ["waiting", "stopped"] as const) {
    of.reviewCounts = { passed: 2, [state]: 1 };
    const html = await draw("waiting");
    assert.match(textOf(html), new RegExp(`1 ${state}.*2 passed`));
    assert.doesNotMatch(html, /<svg|bg-done/);
  }
});

test("a draft shows the GitHub login and falls back to the exact account ID", async () => {
  const mock = new Mock();
  mock.artifacts.fill();
  const artifact = mock.artifacts.shown("art-pull");
  const id = "example.org/account-7";
  artifact.actsAs = id;
  const draw = async (data: object) => {
    artifact.data = JSON.stringify(data);
    return textOf(await renderScreen("Artifact", "ArtifactView", { id: artifact.id, task: mock.task("t-pays") },
      [paths.read.artifact(artifact.id), paths.read.kinds],
      { "/api/session": { signedIn: true, owner: "owner" }, [paths.read.kinds]: mock.artifacts.allKinds(), [paths.read.artifact(artifact.id)]: artifact }));
  };
  assert.match(await draw({ postingName: "writer", account: "account-7" }), /goes out as writer/);
  for (const postingName of [undefined, "", "  ", 7]) {
    assert.ok((await draw({ postingName })).includes("goes out as " + id));
  }
  assert.equal(artifact.actsAs, id);
});

test("a missing comparison revision hides a cached patch until the source supplies it", async () => {
  const mock = new Mock();
  mock.artifacts.fill();
  const artifact = mock.artifacts.shown("art-pull");
  artifact.version = "head";
  const path = paths.read.artifactDiff(artifact.id, "link", artifact.reading);
  const draw = (base: string) => {
    artifact.fields = [{ name: "target", type: "text", title: "Target", value: base }];
    return renderScreen("ArtifactReview", "ArtifactReview", {
      artifact, support: { family: "change_request", parts: ["diff"], basis: "target" }, link: "link", retry: () => {}, stateShown: true,
    }, [path], { "/api/session": { signedIn: true, owner: "owner" }, [path]: {
      part: JSON.stringify({ status: "complete", items: [{ path: "prices.txt", patch: "+3" }] }),
    } });
  };
  const missing = textOf(await draw(" "));
  assert.match(missing, /Couldn’t read diff.*Try again/);
  assert.doesNotMatch(missing, /prices.txt/);
  assert.match(textOf(await draw("base")), /prices.txt/);
});

test("the review renders an allowed patch without sections refused by the same comparison", async () => {
  const mock = new Mock();
  mock.artifacts.fill();
  const artifact = mock.artifacts.shown("art-pull");
  const sample = JSON.parse(readFileSync(new URL("../../../contracts/artifact/readings/outside-git.json", import.meta.url), "utf8"));
  const { entries, details: { parts } } = sample.answers[0].reading;
  const { diff, ...saved } = parts;
  Object.assign(artifact, { kindId: "sample/proposal", entries: [{ ...entries[0], by: entries[0].by.name, sort: "Comment" }], reviewEntries: ["m2"], details: JSON.stringify({ parts: saved }) });
  const path = paths.read.artifactDiff(artifact.id, "link", artifact.reading);
  const html = await renderScreen("ArtifactReview", "ArtifactReview", {
    artifact, support: sample.manifest.supports, link: "link", retry: () => {}, stateShown: true,
  }, [path], { "/api/session": { signedIn: true, owner: "owner" }, [path]: { part: JSON.stringify({ ...diff, withheld: ["discussion", "targets"] }) } });
  assert.match(textOf(html), /Seasonal/);
  assert.match(textOf(html), /can’t read comments/);
  assert.doesNotMatch(textOf(html), /Labels only|Change the label/);
});
