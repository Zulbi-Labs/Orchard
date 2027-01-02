// Guards leaves, rights: local address recognition matches only installed artifact types without spoofing, and linking text states only what the Host allows
import assert from "node:assert/strict";
import { test } from "node:test";
import type { ActsThen, ArtifactSummary, Kind, Project } from "../../src/api/types.ts";
import { asFound, classifyAddress, knownForProject, linkMeaning, matchKinds, mayKnow, shortKindName } from "../../src/ui/linkArtifact.ts";

const makeKind = (id: string, title: string, icon: string | undefined, finds: Kind["finds"], agreed = true): Kind => ({
  id, title, version: "1.0.0", description: "", folder: "/artifact-types", own: true, command: "node ./main.mjs", reaches: [], shown: "s1",
  finds, fields: [], entries: [], events: [], actions: [], moments: [], creates: false, hasPanel: false, contains: false, changed: [],
  people: [], everyone: false, uses: [], settings: [], ...(agreed && { agreedAt: "2026-12-20T00:00:00Z" }), ...(icon !== undefined && { icon }),
});

const PULL = makeKind("orchard/pull-request", "Pull request", "pull_request", [
  { says: "Its link on github.com", example: "https://github.com/cafe/shop/pull/12", starts: ["https://github.com/", "github.com/"] },
  { says: "Its link on a GitHub of your company", example: "https://git.cafe.example/kitchen/menu/pull/12", starts: ["https://"] },
]);
const DEPLOY = makeKind("orchard/deployment", "Deployment", "deployment", [
  { says: "The page of its place on github.com", example: "https://github.com/cafe/shop/deployments/production", starts: ["https://github.com/", "github.com/"] },
  { says: "The same on a GitHub of your company", example: "https://git.cafe.example/kitchen/menu/deployments/production", starts: ["https://"] },
]);
const JIRA = makeKind("orchard/jira-ticket", "Jira ticket", "ticket", [
  { says: "Its link in Jira", example: "https://acme.atlassian.net/browse/SHOP-12", starts: ["https://"] },
]);
const FLAG = makeKind("orchard/flag-file", "Local flagd flag", "flag", [
  { says: "Full file path, then # and the flag name.", example: "/home/kim/flags.json#menu", starts: ["/", "~/"] },
]);
const NUMBER = makeKind("orchard/number-file", "Number in a file", "chart", [
  { says: "Path ending with .jsonl", example: "/home/kim/shop/errors.jsonl", starts: ["/", "~/"] },
]);
const SLACK = makeKind("orchard/slack-thread", "Slack thread", "page", [
  { says: "Message link in Slack", example: "https://acme.slack.com/archives/C123ABC456/p1482960137003543", starts: ["https://"] },
]);
const CUSTOM = makeKind("acme/ticket", "Ticket", "ticket", [
  { says: "The address of a ticket", example: "https://tracker.example.com/T-1204", starts: ["https://tracker.example.com/"] },
], false);

const ALL = [PULL, DEPLOY, JIRA, FLAG, NUMBER, SLACK, CUSTOM];

test("short names match chips for built-in and custom artifact types", () => {
  assert.equal(shortKindName(PULL), "Pull request");
  assert.equal(shortKindName(FLAG), "Flag");
  assert.equal(shortKindName(JIRA), "Ticket");
  assert.equal(shortKindName(DEPLOY), "Deployment");
  assert.equal(shortKindName(NUMBER), "Number in a file");
  assert.equal(shortKindName(SLACK), "Slack thread");
  assert.equal(shortKindName(CUSTOM), "Ticket");
});

test("addresses match only the artifact types that this Orchard actually has", () => {
  const ids = (address: string, kinds = ALL) => matchKinds(address, kinds).map((k) => k.id);

  assert.deepEqual(ids("https://github.com/cafe/shop/pull/42"), ["orchard/pull-request"]);
  assert.deepEqual(ids("github.com/cafe/shop/pull/42"), ["orchard/pull-request"]);
  assert.deepEqual(ids("https://git.cafe.example/kitchen/menu/pull/12/files"), ["orchard/pull-request"]);
  assert.deepEqual(ids("https://github.com/cafe/shop/deployments/production"), ["orchard/deployment"]);
  assert.deepEqual(ids("https://github.com/cafe/shop/deployments/activity_log?environment=staging"), ["orchard/deployment"]);
  assert.deepEqual(ids("https://acme.atlassian.net/browse/SHOP-12"), ["orchard/jira-ticket"]);
  assert.deepEqual(ids("https://jira.cafe.example/jira/software/projects/SHOP/boards/1?selectedIssue=SHOP-12"), ["orchard/jira-ticket"]);
  assert.deepEqual(ids("https://acme.atlassian.net/issues/SHOP-9"), ["orchard/jira-ticket"]);
  assert.deepEqual(ids("/home/kim/flags.json#menu"), ["orchard/flag-file"]);
  assert.deepEqual(ids("~/flags.json#new-checkout"), ["orchard/flag-file"]);
  assert.deepEqual(ids("/home/kim/shop/errors.jsonl"), ["orchard/number-file"]);
  assert.deepEqual(ids("https://acme.slack.com/archives/C123ABC456/p1482960137003543"), ["orchard/slack-thread"]);
  assert.deepEqual(ids("https://tracker.example.com/T-7"), ["acme/ticket"]);

  // An artifact type that is absent from this Orchard is never guessed.
  assert.deepEqual(ids("https://github.com/cafe/shop/deployments/production", [PULL, FLAG]), []);
  assert.deepEqual(ids("https://acme.atlassian.net/browse/SHOP-12", [PULL, FLAG]), []);
  assert.deepEqual(ids("https://tracker.example.com/T-7", [PULL, FLAG]), []);
});

test("unrecognized, malformed, and spoofed addresses match no artifact type", () => {
  for (const bad of [
    "",
    "   ",
    "not an address",
    "https://example.com/plain/page",
    "http://github.com/cafe/shop/pull/12",
    "git.cafe.example/kitchen/menu/pull/12",
    "git.cafe.example/kitchen/menu/deployments/production",
    "https://github.com/cafe/shop/issues/12",
    "https://user:pass@github.com/cafe/shop/pull/12",
    "https://github.com@evil.example/cafe/shop/pull/12",
    "https://user:pass@acme.atlassian.net/browse/SHOP-12",
    "https://user:pass@acme.slack.com/archives/C123ABC456/p1482960137003543",
    "https://github.com/cafe/shop/deployments/",
    "https://github.com/cafe/shop/deployments/activity_log",
    "https://github.com/cafe/shop/deployments/%E0%A4%A",
    "https://acme.slack.com/archives/D123456/p1482960137003543",
    "~/flags.json",
    "/home/kim/flags.json#",
    "/home/../flags.json#menu",
    "/#menu",
    "/.jsonl",
    "/home/../errors.jsonl",
    "https://tracker.example.com/",
    "https://tracker.example.com.evil.example/T-7",
    "javascript:alert(1)",
    "https://github.com/cafe/shop/pull/12\nsecond-line",
  ]) {
    const res = classifyAddress(bad, ALL);
    assert.equal(res.state, bad.trim() ? "none" : "empty", bad);
    assert.deepEqual(matchKinds(bad, ALL), [], bad);
  }
});

test("custom artifact types with generic starts treat another host or extension as uncertain instead of saying nothing fits", () => {
  const genericUrl = makeKind("team/doc", "Team doc", "page", [
    { says: "A doc on docs.cafe.example", example: "https://docs.cafe.example/spec/1", starts: ["https://"] },
  ]);
  const genericFile = makeKind("example/switch-file", "Switch in a file", "switch", [
    { says: "Full path of switch file", example: "/home/kim/shop/new-menu.switch.json", starts: ["/"] },
  ]);

  assert.deepEqual(classifyAddress("https://docs.cafe.example/spec/9", [genericUrl]), { state: "matched", kinds: [genericUrl] });
  // Another host still matches `starts: ["https://"]`, so the Host will ask `team/doc` — never claim nothing fits.
  assert.deepEqual(classifyAddress("https://other.example/spec/9", [genericUrl]), { state: "uncertain", kinds: [genericUrl] });
  // Credentials are still rejected, and non-URLs still fit nothing.
  assert.deepEqual(classifyAddress("https://user:pass@other.example/spec/9", [genericUrl]), { state: "none", kinds: [] });
  assert.deepEqual(classifyAddress("not a url", [genericUrl]), { state: "none", kinds: [] });
  // Definite built-in match wins ahead of a generic-start custom artifact type.
  assert.deepEqual(classifyAddress("https://github.com/cafe/shop/pull/12", [PULL, genericUrl]), { state: "matched", kinds: [PULL] });

  assert.deepEqual(classifyAddress("/home/kim/other.switch.json", [genericFile]), { state: "matched", kinds: [genericFile] });
  assert.deepEqual(classifyAddress("/home/kim/other.txt", [genericFile]), { state: "uncertain", kinds: [genericFile] });
  assert.deepEqual(classifyAddress("/home/../other.txt", [genericFile]), { state: "none", kinds: [] });

  const noSlashPrefix = makeKind("team/noslash", "No slash", "ticket", [
    { says: "Ticket link", example: "https://tracker.example.com/T-1", starts: ["https://tracker.example.com"] },
  ]);
  assert.deepEqual(matchKinds("https://tracker.example.com/T-9", [noSlashPrefix]).map((k) => k.id), ["team/noslash"]);
  assert.deepEqual(classifyAddress("https://tracker.example.com.evil.example/T-9", [noSlashPrefix]), { state: "none", kinds: [] });
  assert.equal(mayKnow(genericFile, "relative/other.switch.json"), false);
});

test("enabled artifact types sort ahead of unagreed artifact types when both match", () => {
  const enabledCustom = makeKind("team/tracker", "Team ticket", "ticket", [
    { says: "Ticket link", example: "https://tracker.example.com/T-1", starts: ["https://tracker.example.com/"] },
  ]);
  assert.deepEqual(matchKinds("https://tracker.example.com/T-9", [CUSTOM, enabledCustom]).map((k) => k.id), ["team/tracker", "acme/ticket"]);
});

const artifact = (more: Partial<ArtifactSummary> = {}, dropLink = false): ArtifactSummary => {
  const base: ArtifactSummary = {
    id: "a1", kindId: "orchard/pull-request", theirs: "cafe/shop#12", kind: "Pull request", icon: "pull_request",
    title: "Add menu search", ...(dropLink ? {} : { link: "https://github.com/cafe/shop/pull/12" }), place: "github.com/cafe/shop",
    state: "known", reading: 2, fields: [], steps: [], links: [], asks: 0, unseen: 0, ...more,
  };
  return base;
};

const project: Pick<Project, "repo" | "git" | "upstream"> = {
  repo: "/code/shop", git: "/code/shop", upstream: { host: "github.com", repository: "cafe/shop", branch: "main" },
};

test("guided choice lists only artifacts Orchard read before for this project, excluding unread, gone, other projects, and already linked", () => {
  const projectTasks = new Set(["t-this", "t-other"]);
  const onOtherTask = artifact({ id: "a-other-task", links: [{ id: "l1", taskId: "t-other", role: "PR", wants: [], by: "owner", confirmed: true, number: 1 }] });
  const unlinkedSameUpstream = artifact({ id: "a-unlinked", theirs: "cafe/shop#14", title: "Speed up build", link: "https://github.com/cafe/shop/pull/14", links: [] });
  const unknownReadableBefore = artifact({ id: "a-unknown", theirs: "cafe/shop#15", state: "unknown", reading: 1, links: [{ id: "l2", taskId: "t-other", role: "PR", wants: [], by: "owner", confirmed: true, number: 1 }] });
  const alreadyHere = artifact({ id: "a-here", theirs: "cafe/shop#16", links: [{ id: "l3", taskId: "t-this", role: "PR", wants: [], by: "owner", confirmed: true, number: 1 }] });
  const neverRead = artifact({ id: "a-unread", theirs: "cafe/shop#17", state: "new", reading: 0, links: [{ id: "l4", taskId: "t-other", role: "PR", wants: [], by: "owner", confirmed: true, number: 1 }] });
  const gone = artifact({ id: "a-gone", theirs: "cafe/shop#18", state: "gone", reading: 3, links: [{ id: "l5", taskId: "t-other", role: "PR", wants: [], by: "owner", confirmed: true, number: 1 }] });
  const otherProject = artifact({ id: "a-elsewhere", theirs: "other/repo#1", link: "https://github.com/other/repo/pull/1", place: "github.com/other/repo", links: [{ id: "l6", taskId: "t-foreign", role: "PR", wants: [], by: "owner", confirmed: true, number: 1 }] });
  const localFlag = artifact({ id: "a-flag", kindId: "orchard/flag-file", theirs: "/code/shop/flags.json#search", kind: "Local flagd flag", icon: "flag", title: "search", place: "/code/shop/flags.json", links: [] }, true);
  const foreignFlag = artifact({ id: "a-flag-other", kindId: "orchard/flag-file", theirs: "/code/shop-two/flags.json#x", kind: "Local flagd flag", icon: "flag", title: "x", place: "/code/shop-two/flags.json", links: [] }, true);

  const all = [unknownReadableBefore, onOtherTask, unlinkedSameUpstream, alreadyHere, neverRead, gone, otherProject, localFlag, foreignFlag];
  const prRes = knownForProject(all, "orchard/pull-request", { id: "t-this", artifacts: [] }, project, projectTasks);
  assert.deepEqual(prRes.available.map((a) => a.id), ["a-other-task", "a-unlinked", "a-unknown"], "known before unknown, excluding unread/gone/other-project/already-on-task");
  assert.deepEqual(prRes.alreadyOnTask.map((a) => a.id), ["a-here"]);

  const flagRes = knownForProject(all, "orchard/flag-file", { id: "t-this", artifacts: [] }, project, projectTasks);
  assert.deepEqual(flagRes.available.map((a) => a.id), ["a-flag"], "local file inside repo matches, sibling prefix folder does not");

  assert.deepEqual(asFound(localFlag), {
    kindId: "orchard/flag-file", theirs: "/code/shop/flags.json#search", title: "search", place: "/code/shop/flags.json", artifactId: "a-flag",
  });
});

test("link meaning faithfully reflects the Host's WouldAct answer and never misstates rights", () => {
  const act = (action: string, title: string, shown = "s1"): ActsThen => ({ action, title, shown, decision: `Market · A — The ${action === "merge" ? "Lead" : "worker"} may do “${title}”.` });
  const writableKind = { ...PULL, actions: [{ name: "comment", title: "Write a comment" } as Kind["actions"][number]] };
  const readOnlyKind = { ...DEPLOY, actions: [] };
  const overriddenEmptyKind = { ...DEPLOY, actions: [], override: { number: 1, text: "{}", changes: [], rests: [], unusedPlaces: [], by: "owner", at: "2026-12-20T00:00:00Z" } };

  const changed = linkMeaning({ kind: writableKind, would: { endsYes: true, byItself: [act("merge", "Merge")], lead: [], worker: [] } });
  assert.match(changed.summary, /need your approval again/);
  assert.deepEqual(changed.agentNotes, []);
  const conditional = linkMeaning({ kind: writableKind, would: {
    byItself: [],
    lead: [{ ...act("comment", "Comment"), asksToMerge: true, decision: "The Lead needs Comment. Orchard asks you before a merge." }],
    worker: [{ ...act("merge", "Merge"), asks: true, decision: "Orchard asks you before “Merge”." }],
  } });
  assert.deepEqual(conditional.agentNotes, ["The Lead needs Comment. Orchard asks you before a merge.", "Orchard asks you before “Merge”."]);

  const defaultWritable = linkMeaning({ kind: writableKind, would: { byItself: [], lead: [], worker: [] } });
  assert.equal(defaultWritable.summary, "Orchard may read it and show updates here. Nothing more is allowed by linking — any change outside waits for your tap.");
  assert.doesNotMatch(defaultWritable.summary, /by itself/);
  assert.deepEqual(defaultWritable.agentNotes, []);

  const defaultReadOnly = linkMeaning({ kind: readOnlyKind, would: { byItself: [], lead: [], worker: [] } });
  assert.equal(defaultReadOnly.summary, "Orchard may read it and show updates here. Nothing more is allowed: this type changes nothing outside.");

  // An artifact type with an override may have place-only actions, so never claim it changes nothing outside.
  const withOverride = linkMeaning({ kind: overriddenEmptyKind, would: { byItself: [], lead: [], worker: [] } });
  assert.match(withOverride.summary, /any change outside waits for your tap/);

  // When only `byItself` rules count, never say "Nothing more is allowed" or "Linking adds no new rights".
  const onlyAuto = linkMeaning({ kind: writableKind, would: { byItself: [act("merge", "Merge")], lead: [], worker: [] } });
  assert.equal(onlyAuto.summary, "Orchard may read it and show updates here.");
  assert.doesNotMatch(onlyAuto.summary, /Nothing more|adds no new rights/);
  assert.deepEqual(onlyAuto.agentNotes, []);

  // When worker rules count, say what the link allows for the worker (deduplicated across places).
  const withWorker = linkMeaning({
    kind: writableKind,
    would: { byItself: [], lead: [], worker: [act("run_ci", "Run CI", "a"), act("run_ci", "Run CI", "b"), act("comment", "Write a comment")] },
  });
  assert.equal(withWorker.summary, "Orchard may read it and show updates here.");
  assert.doesNotMatch(withWorker.summary, /Nothing more|adds no new rights/);
  assert.deepEqual(withWorker.agentNotes, ["Market · A — The worker may do “Run CI”. Market · A — The worker may do “Write a comment”."]);

  const renewal = linkMeaning({
    kind: writableKind,
    would: { endsYes: true, byItself: [], lead: [], worker: [act("comment", "Write a comment")] },
  });
  assert.equal(renewal.summary, "Linking changes the rules you approved. They need your approval again.");
  assert.deepEqual(renewal.agentNotes, ["Market · A — The worker may do “Write a comment”."]);

  // When both Lead and worker rules count, name each separately.
  const withBoth = linkMeaning({
    kind: writableKind,
    would: { byItself: [], lead: [act("merge", "Merge")], worker: [act("comment", "Write a comment")] },
  });
  assert.deepEqual(withBoth.agentNotes, [
    "Market · A — The Lead may do “Merge”.",
    "Market · A — The worker may do “Write a comment”.",
  ]);
});
