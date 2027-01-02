// Guards tap, rights: what a tap on one change of a task is about, and that no other change is touched
import type { Page } from "@playwright/test";
import cases from "../merge-cases.json" with { type: "json" };
import type { AcceptanceKind } from "../../src/api/types.ts";
import { several } from "../../mock/changes.ts";
import { audit, dock, expect, more, startLater, test, type Orchard } from "./orchard.ts";

const lines = (page: Page) => page.getByRole("list", { name: "Changes of this task" });
const line = (page: Page, title: string) => lines(page).getByRole("listitem").filter({ has: page.getByText(title, { exact: true }) });

test("the page shows each change as a line, opens the one that needs the owner, and says what else goes on", async ({ page, orchard }) => {
  const task = several(orchard.mock);
  await orchard.open("tasks/t-late");
  await expect(page.locator("#main")).toContainText("1 of 3 merged");
  await expect(lines(page).locator(":scope > li")).toHaveCount(3);
  await expect(line(page, "Refuse them in the data")).toContainText("Merged.");
  await expect(line(page, "Say how many came late")).toContainText("Waits until “Refuse them on the page” is accepted.");
  // The one with a result that waits is open, and the others are a way there.
  await expect(lines(page).getByRole("heading", { name: "Refuse them on the page", exact: true })).toBeVisible();
  await expect(lines(page).getByRole("link", { name: "Refuse them in the data" })).toBeVisible();
  await expect(page.getByRole("list", { name: "The way of this task" })).toContainText("Build");
  // Each title has room for its words, however long the sentence beside it is.
  for (const { title } of task.changes!) {
    const words = (await lines(page).getByText(title, { exact: true }).first().boundingBox())!;
    expect(words.width, title).toBeGreaterThan(100);
    expect(words.height, title).toBeLessThan(60);
  }
  await audit(page);
  if (process.env.PICTURES) await page.screenshot({ path: `${process.env.PICTURES}/changes-${test.info().project.name}.png`, fullPage: true });

  await lines(page).getByRole("link", { name: "Refuse them in the data" }).click();
  await expect(lines(page).getByRole("heading", { name: "Refuse them in the data", exact: true })).toBeVisible();
  await expect(page).toHaveURL(/change=t-late-1/);
  await expect(page.locator("#main")).toContainText("#7");
  // Nothing hides that another one waits.
  const others = page.getByRole("list", { name: "Other changes of this task" });
  await expect(others.getByRole("link", { name: "Refuse them on the page" })).toContainText("Waits for you too");
  await audit(page);
  await others.getByRole("link").click();
  await expect(lines(page).getByRole("heading", { name: "Refuse them on the page", exact: true })).toBeVisible();
});

/** Another version that takes the second change out, whose pull request is open. */
function takesOut({ mock }: Orchard) {
  const task = several(mock);
  mock.addRevision(task, `${task.design.latest.text}\nThe page stays as it is.`, "Sam");
  const [data, page, watch] = task.changes!;
  task.namesChanges = {
    ifStarts: "What you let start by itself counts for the new change too.",
    changes: [
      { name: "data", title: data!.title, says: "Merged already", id: data!.id, merged: true },
      { name: "watch", title: watch!.title, says: `Stays, after “${data!.title}” is accepted`, id: watch!.id, standsOn: data!.title },
      { name: "mail", title: "Say it in the mail", says: "New", anew: true },
    ],
    out: [{ id: page!.id, title: page!.title, says: "Nobody works on it any more. Pull request #8 stays open at GitHub until somebody closes it there.", pullRequest: 8 }],
  };
  return task;
}

test("the owner reads what another version makes of each change, and approves exactly that", async ({ page, orchard }) => {
  const task = takesOut(orchard);
  await orchard.open("tasks/t-late?show=design");
  const approve = page.getByRole("region", { name: "Approve r2" });
  await expect(approve).toContainText("names 3 changes");
  await expect(approve).toContainText("Say how many came late. Stays, after “Refuse them in the data” is accepted.");
  await expect(approve).toContainText("This takes a change out:");
  await expect(approve).toContainText("Refuse them on the page. Nobody works on it any more. Pull request #8 stays open at GitHub");
  await audit(page);
  const button = await startLater(page);

  // It moved while the owner read it.
  task.namesChanges!.out = [{ id: "t-late-2", title: "Refuse them on the page", says: "Nobody works on it any more. Sending it has not finished, so a branch or a pull request of it may be at GitHub.", unfinished: true }];
  orchard.mock.changed([task.id], []);
  await expect(approve).toContainText("Sending it has not finished");
  await expect(button).toBeDisabled();
  await expect(page.locator("#main")).toContainText(/what becomes of its changes/i);
  await dock(page).getByRole("button", { name: "I read what changed" }).click();
  await button.click();
  await expect.poll(() => orchard.sent().at(-1)?.path).toBe("/api/tasks/t-late/approve");
  expect(orchard.sent().at(-1)!.body).toMatchObject({ changes: { named: [{ name: "data", id: "t-late-1", merged: true }, { name: "watch", id: "t-late-3" }, { name: "mail" }], out: [{ id: "t-late-2", unfinished: true }], leftOut: [] } });
});

test("a yes to start counts for a change that comes back, and the owner reads that beside it", async ({ page, orchard }) => {
  const task = takesOut(orchard);
  const names = task.namesChanges!;
  const [, page2, watch] = task.changes!;
  Object.assign(page2!, { state: "out", out: true });
  names.changes = [names.changes[0]!, { name: "page", title: page2!.title, says: "Comes back", id: page2!.id, anew: true }, { name: "watch", title: watch!.title, says: "Stays", id: watch!.id }];
  names.ifStarts = "What you let start by itself counts for the change that comes back too.";
  names.out = [];
  await orchard.open("tasks/t-late?show=design");
  const approve = page.getByRole("region", { name: "Approve r2" });
  await expect(approve).toContainText("Refuse them on the page. Comes back.");
  await expect(approve).toContainText("What you let start by itself counts for the change that comes back too.");
  await expect(approve).not.toContainText("This takes");
  names.ifStarts = "What you let start by itself counts for the new change too.";
  names.changes[1] = { name: "page", title: page2!.title, says: "New", anew: true };
  orchard.mock.changed([task.id], []);
  await expect(approve).toContainText("counts for the new change too.");
});

test("a new accepted result in the same change needs another look before the owner says it is merged", async ({ page, orchard }) => {
  const task = several(orchard.mock);
  const data = task.changes![0]!;
  const last = task.phaseDetails.findLast(({ id }) => data.phaseIds.includes(id))!;
  delete orchard.mock.project(task.projectId).upstream;
  delete data.pullRequest;
  await orchard.open("tasks/t-late?change=t-late-1");
  const merged = line(page, data.title).getByRole("region", { name: "Is it merged?" });
  await expect(line(page, data.title)).toContainText("Merged.");
  await expect(merged).toHaveCount(0);

  last.result = { ...last.result!, id: "res-data-next" };
  orchard.mock.changed([task.id]);
  await merged.getByText("Say it by hand").click();
  const yes = merged.getByRole("radio", { name: "It is merged" });
  await yes.check();
  await merged.getByLabel("Note (optional)").fill("Squashed");
  last.result = { ...last.result, id: "res-data-again" };
  orchard.mock.changed([task.id]);
  const news = merged.getByRole("group", { name: "What changed" });
  await expect(news).toContainText("the accepted result");
  await expect(yes).toBeChecked();
  const say = merged.getByRole("button", { name: "Say so" });
  await expect(say).toHaveAttribute("aria-disabled", "true");
  await expect(merged.getByLabel("Note (optional)")).toHaveValue("");
  await news.getByRole("button", { name: "I read what changed" }).click();
  await say.click();
  await expect.poll(() => orchard.sent().map(({ body }) => body)).toEqual([
    { requestId: expect.any(String), resultId: "res-data-again", newest: 1, point: "merged", reached: true },
  ]);
  await expect(merged).toContainText("Counts as merged.");
});

test("the owner says of one change that it is merged, and of the flag only once each of them is", async ({ page, orchard }) => {
  const task = several(orchard.mock);
  const { plan } = task;
  const [data, onPage, watch] = task.changes!;
  const resultOf = ({ phaseIds }: { phaseIds: string[] }) => task.phaseDetails.findLast(({ id }) => phaseIds.includes(id))!.result!.id;
  Object.assign(plan, { words: [], flag: "late-saves" });
  delete data!.pullRequest;
  await orchard.open("tasks/t-late?change=t-late-1");
  // It is in the menu of the task, and says which change it is about.
  const opens = async () => {
    const panel = await more(page, "Say whether it is merged…");
    await expect(panel).toContainText(`This is about “${data!.title}”.`);
    return panel.getByRole("region", { name: "Is it merged and on?" });
  };
  let merged = await opens();
  await expect(merged).toContainText("That is about all of its changes, so you can say more about it once each of them is merged.");
  await merged.getByText("Say it by hand").click();
  await expect(merged.getByRole("radio")).toHaveCount(2);
  await merged.getByRole("radio", { name: "It is merged", exact: true }).click();
  await audit(page);
  await merged.getByRole("button", { name: "Say so" }).click();
  await expect(page.locator("#main")).toContainText("1 of 3 merged");
  expect(orchard.sent().at(-1)).toMatchObject({ path: "/api/tasks/t-late/points", body: { resultId: resultOf(data!), flag: "late-saves", point: "merged", reached: true } });
  await expect(line(page, data!.title)).toContainText("Merged.");

  // The last one is out, so both that are left are merged now.
  const accept = ({ phaseIds }: { phaseIds: string[] }) => {
    for (const phase of task.phaseDetails.filter(({ id }) => phaseIds.includes(id))) {
      phase.status = "done";
      phase.result ??= { ...task.phaseDetails[0]!.result!, id: `res-${phase.id}` };
      phase.result.decision = { kind: "accepted", at: "2026-12-21T09:00:00Z", by: "Sam", note: "" } as never;
    }
  };
  accept(onPage!);
  Object.assign(watch!, { state: "out", out: true });
  plan.words.push({ number: 90, by: "repository", point: "merged", reached: true, resultId: resultOf(onPage!), at: "2026-12-21T09:00:00Z", readAt: "2026-12-21T09:00:00Z", fresh: true, proof: "" });
  orchard.mock.changed([task.id], [task.projectId]);
  await expect(page.locator("#main")).toContainText("2 of 2 merged");
  merged = await opens();
  await expect(merged).not.toContainText("once each of them is merged");
  await merged.getByText("Say it by hand").click();
  await merged.getByRole("radio", { name: "It is on for everyone", exact: true }).click();
  await merged.getByRole("button", { name: "Say so" }).click();
  // Any of its changes can say it, and it counts for the task.
  await expect.poll(() => orchard.sent().at(-1)?.body).toMatchObject({ resultId: resultOf(data!), flag: "late-saves", point: "flag_everyone", reached: true });
  await expect(await opens()).toContainText("Counts as on for everyone.");

  // Somebody merged the one that is out there all the same. That changes nothing here, and nothing can be said about it.
  accept(watch!);
  Object.assign(watch!, { state: "merged", says: "Merged." });
  orchard.mock.changed([task.id], [task.projectId]);
  await orchard.open("tasks/t-late?change=t-late-1");
  await expect(await opens()).toContainText("Counts as on for everyone.");
  await orchard.open("tasks/t-late?change=t-late-3");
  await expect(page.locator("#main")).toContainText(`Not in the design any more: ${watch!.title}`);
  await expect(page.locator("#main")).toContainText("2 of 2 merged");
  await page.getByRole("button", { name: "More about this task" }).click();
  await expect(page.getByRole("menuitem", { name: "Drop this task…" })).toBeVisible();
  await expect(page.getByRole("menuitem", { name: "Say whether it is merged…" })).toHaveCount(0);
});

test("a change that is out offers nothing that the Host refuses, and one that is left alone is merged for itself", async ({ page, orchard }) => {
  const task = several(orchard.mock);
  const [data, onPage, watch] = task.changes!;
  const design = { ...structuredClone(task.phaseDetails[0]!), id: "t-late-design", name: "Design", designs: true, status: "done" as const };
  const gone = new Set([...onPage!.phaseIds, ...watch!.phaseIds]);
  task.phaseDetails = [design, ...task.phaseDetails.filter(({ id }) => !gone.has(id))];
  const sent = { ...data!.pullRequest!, shown: { id: "sent-page", tries: 1 }, number: 8, state: "half" as const, stands: undefined, beforeYes: true, holdsAccepted: false, draft: true, problem: "GitHub did not answer." };
  Object.assign(onPage!, { state: "out", out: true, says: "Not in the design any more.", phaseIds: [], pullRequest: sent });
  Object.assign(watch!, { state: "out", out: true, says: "Not in the design any more.", phaseIds: [] });
  Object.assign(task.plan, { words: [], flag: "late-saves" });
  delete data!.pullRequest;
  orchard.mock.changed([task.id], [task.projectId]);

  await orchard.open("tasks/t-late?change=t-late-2");
  await expect(page.locator("#main").getByText("GitHub did not answer.")).toHaveCount(1);
  await expect(page.locator("#main")).toContainText("Not in the design any more: Refuse them on the page");
  await expect(page.locator("#main").getByRole("button", { name: "Dismiss" })).toBeVisible();
  await expect(page.locator("#main").getByRole("button", { name: "Finish" })).toHaveCount(0);
  await page.getByRole("button", { name: "More about this task" }).click();
  await expect(page.getByRole("menuitem", { name: "Drop this task…" })).toBeVisible();
  await expect(page.getByRole("menuitem", { name: "Say whether it is merged…" })).toHaveCount(0);

  // A yes to the flag says of none that it is merged, so that comes first also for the only one that is left.
  await orchard.open("tasks/t-late?change=t-late-1");
  const opens = async () => (await more(page, "Say whether it is merged…")).getByRole("region", { name: "Is it merged and on?" });
  let merged = await opens();
  await merged.getByText("Say it by hand").click();
  await expect(merged.getByRole("radio")).toHaveCount(2);
  await merged.getByRole("radio", { name: "It is merged", exact: true }).click();
  await merged.getByRole("button", { name: "Say so" }).click();
  await expect.poll(() => orchard.sent().at(-1)?.body).toMatchObject({ point: "merged", reached: true });
  merged = await opens();
  await merged.getByText("Say it by hand").click();
  await expect(merged.getByRole("radio", { name: "It is on for everyone", exact: true })).toBeVisible();
});

test("a relinked flag needs another look before the design is approved", async ({ page, orchard }) => {
  const task = takesOut(orchard);
  const says = ["“Mail” · Flag “Preview” in “The shop”"];
  task.behind = { says, shown: "first link" };
  await orchard.open("tasks/t-late?show=design");
  await expect(page.getByRole("region", { name: "Approve r2" })).toContainText(says[0]!);
  const button = await startLater(page);
  task.behind = { says, shown: "second link" };
  orchard.mock.changed([task.id], []);
  await expect(button).toBeDisabled();
  await expect(page.locator("#main")).toContainText(/the flag for this change/i);
  await dock(page).getByRole("button", { name: "I read what changed" }).click();
  await button.click();
  await expect.poll(() => orchard.sent().at(-1)?.body).toMatchObject({ behind: "second link" });
});

test("a design whose list of changes nobody can read is not approved", async ({ page, orchard }) => {
  const task = takesOut(orchard);
  task.namesChanges = { changes: [], out: [], wrong: "There are two changes “data”." };
  await orchard.open("tasks/t-late?show=design");
  await expect(page.getByRole("region", { name: "Approve r2" })).toContainText("There are two changes “data”.");
  await expect(dock(page)).toContainText("Off until the list of its changes can be read.");
  await expect(dock(page).getByRole("button", { name: /^Approve/ }).first()).toBeDisabled();
});

test("a task with one change looks as before", async ({ page, orchard }) => {
  await orchard.open("tasks/t-late");
  await expect(page.locator("#main h1")).toBeVisible();
  await expect(lines(page)).toHaveCount(0);
  await expect(page.locator("#main")).not.toContainText("merged");
});

test("one yes keeps each commit, its choice of merge and the reason another change stayed out", async ({ page, orchard }) => {
  const task = several(orchard.mock);
  task.plan.words = [];
  const [first, second, third] = task.changes!;
  const sent = first!.pullRequest!;
  for (const [index, line] of [first!, second!].entries()) {
    const number = index + 7;
    const head = String(number).repeat(40);
    const artifactId = `pull-${number}`;
    line.pullRequest = { ...sent, number, artifactId, title: line.title, stands: "open", commit: head, address: `https://github.com/tide/timer/pull/${number}` };
    orchard.mock.artifacts.mergeReviews.set(artifactId, {
      taskId: task.id, number, resultId: line.id, design: 2, summary: line.title,
      repository: sent.repository, account: "kim", method: "squash", head, base: sent.base, tip: "2".repeat(40),
      changes: { from: "3".repeat(40), to: head, of: head, files: [], more: [] }, evidence: [], gaps: [],
      accepted: index === 0, withoutChecks: index === 1, acceptance: "This permits this merge.",
      checks: index === 1 ? "There are no checks." : "The checks passed.", reviews: "The review cleared this work.",
      conditions: "Wait for holds to end.", shown: `review-${number}`,
    });
  }
  orchard.mock.changed([task.id], [task.projectId]);
  const bodies: import("../../src/api/types.ts").DecideChanges[] = [];
  await page.route("**/api/tasks/t-late/decide-changes", async (route) => {
    const body = route.request().postDataJSON() as typeof bodies[number];
    bodies.push(body);
    const preview = body.shown === "preview";
    const rows = body.picks.map(({ line, head }) => ({
      line, head, effects: line === second!.id ? ["This finishes the task."] : [],
      ...(!preview && (line === first!.id ? { refused: "The commit moved." } : { confirmation: 3 })),
    }));
    await route.fulfill({ json: { rows, ...(preview && { shown: "both" }) } });
  });
  await orchard.open("tasks/t-late");
  await page.getByRole("button", { name: "Review changes together" }).click();
  const list = page.getByRole("region", { name: "Review changes together" });
  await expect(list.getByRole("region", { name: third!.title })).toContainText("Left out.");
  const accept = list.getByRole("checkbox", { name: /Accept Refuse/ });
  await expect(accept).toBeChecked();
  const unchecked = list.getByRole("checkbox", { name: "Merge #8 without checks" });
  await expect(list.getByRole("checkbox", { name: "Merge #7" })).not.toBeChecked();
  await list.getByRole("checkbox", { name: /Merge all/ }).check();
  await expect(unchecked).not.toBeChecked();
  await accept.uncheck();
  await expect(unchecked).toBeDisabled();
  await accept.check();
  await unchecked.check();
  await list.getByRole("button", { name: "Review choices" }).click();
  await expect(list).toContainText("This finishes the task.");
  await audit(page);
  await list.getByRole("button", { name: "Yes to all (2)" }).click();
  await expect(list).toContainText("The commit moved.");
  await expect(list).toContainText("Merge confirmed.");
  expect(bodies.map(({ shown }) => shown)).toEqual(["preview", "both"]);
  expect(bodies[1]!.picks).toEqual(bodies[0]!.picks);
  expect(bodies[1]!.picks).toEqual([first!,second!].map(({ id, pullRequest }, i) => ({
    line: id, artifact: pullRequest!.artifactId, review: `review-${i + 7}`, head: pullRequest!.commit, merge: true, withoutChecks: i === 1,
  })));
});

test("a new change needs the task agent for Build even when only Review remains on the old one", async ({ page, orchard }) => {
  const { mock } = orchard;
  const task = mock.task("t-logs");
  const [build, review] = task.phaseDetails;
  build!.status = "done";
  mock.addRevision(task, task.design.latest.text + "\nAlso build the page.", "Sam");
  task.namesChanges = { changes: [
    { name: "data", title: "Keep the time", says: "Goes on with the work so far", id: task.id + "-1" },
    { name: "page", title: "Show the time", says: "New", anew: true },
  ], out: [] };
  mock.project(task.projectId).agent = { accountId: "acc-codex", asks: { model: "gpt-small" } };
  task.suggestedModels = [{ step: "Review", accountId: "acc-claude", model: "claude-opus-5" }];
  mock.offers.set("acc-claude", [{ name: "claude-opus-5" }]);
  mock.world.accounts.find((a) => a.id === "acc-claude")!.budget = "no_limit";
  mock.world.accounts.find((a) => a.id === "acc-codex")!.budget = "not_set";
  await orchard.open("tasks/t-logs?show=design");
  const card = page.getByRole("region", { name: "Approve r2" });
  await expect(card.getByRole("button", { name: /^Agent for Review:/ })).toContainText(/Opus/i);
  await expect(card).toContainText(/Build · from the (task|project)/);
  await expect(card).toContainText(/what Codex may spend/i);
  await expect(card).toContainText("up to 9 runs");
  await dock(page).getByRole("button", { name: "Approve and start", exact: true }).click();
  await expect.poll(() => orchard.sent().filter((one) => one.path.endsWith("/approve")).at(-1)?.body).toMatchObject({
    startsItself: {
      accountId: "acc-codex", asks: { model: "gpt-small" },
      phases: [{ phaseId: build!.id }, { phaseId: review!.id }],
      agents: [{ phaseId: review!.id, accountId: "acc-claude", asks: { model: "claude-opus-5" } }],
    },
  });
});

test("a merged change only lends its steps to the new change", async ({ page, orchard }) => {
  const { mock } = orchard;
  const task = mock.task("t-logs");
  const [build, review] = task.phaseDetails;
  build!.status = "done";
  review!.status = "left_out";
  const id = task.id + "-1";
  mock.addRevision(task, task.design.latest.text + "\nAlso build the page.", "Sam");
  task.namesChanges = { changes: [
    { name: "data", title: "Keep the time", says: "Merged already", id, merged: true },
    { name: "page", title: "Show the time", says: "New", anew: true },
  ], out: [] };
  mock.project(task.projectId).agent = { accountId: "acc-codex", asks: { model: "gpt-small" } };
  await orchard.open("tasks/t-logs?show=design");
  const card = page.getByRole("region", { name: "Approve r2" });
  await expect(card).toContainText("up to 5 runs");
  await expect(dock(page)).toContainText("Then Build of “Show the time”");
  await dock(page).getByRole("button", { name: /^Approve and start/ }).first().click();
  await expect.poll(() => orchard.sent().find((one) => one.path.endsWith("/approve"))?.body).toMatchObject({
    startsItself: { phases: [{ phaseId: build!.id }, { phaseId: review!.id }] },
  });
});

test("approval leaves a merged change alone even when the design names no changes", async ({ page, orchard }) => {
  const { mock } = orchard;
  const task = mock.task("t-logs");
  const [build, review] = task.phaseDetails;
  build!.status = "done";
  review!.status = "left_out";
  task.plan.merged = ["accepted"];
  mock.addRevision(task, task.design.latest.text + "\nKeep the same work.", "Sam");
  mock.project(task.projectId).agent = { accountId: "acc-codex", asks: { model: "gpt-small" } };
  await orchard.open("tasks/t-logs?show=design");
  const card = page.getByRole("region", { name: "Approve r2" });
  const approve = dock(page).getByRole("button", { name: "Approve r2", exact: true }).first();
  await expect(approve).toBeEnabled();
  await expect(card).not.toContainText("up to");
  await expect(dock(page)).not.toContainText("Then Review");
  await approve.click();
  await expect.poll(() => orchard.sent().find((one) => one.path.endsWith("/approve"))?.body).toBeDefined();
  expect(orchard.sent().find((one) => one.path.endsWith("/approve"))?.body).not.toHaveProperty("startsItself");
});

test("bringing back a finished change shows its audience and what will open without a step on the page", async ({ page, orchard }) => {
  const task = takesOut(orchard);
  const names = task.namesChanges!;
  const change = task.changes![1]!;
  const watch = task.changes![2]!;
  for (const line of [change, watch]) {
    task.phaseDetails = task.phaseDetails.filter((s) => !line.phaseIds.includes(s.id));
    task.phases = task.phases.filter((s) => !line.phaseIds.includes(s.id));
    line.phaseIds = [];
    line.out = true;
    line.state = "out";
  }
  const accept = [
    { fact: { kind: "exposure" as const, target: "audience", later: false, then: [] }, says: "People in Europe." },
    { fact: { kind: "open" as const, target: "request", later: false, then: [] }, says: "Can open a pull request for the page." },
  ];
  change.afterApproval = { endsWith: "returned", accept, onlyAccept: [], send: [], sendDraft: [], hasWork: false, nothing: "" };
  const finish = { fact: { kind: "finish" as const, target: "watch", later: false, then: [] }, says: "Finishes this change." };
  watch.afterApproval = { ...change.afterApproval, endsWith: "watch", accept: [finish] };
  const back = { says: "Comes back", anew: true, acceptedSteps: task.phaseDetails.map((s) => s.name) };
  names.changes[1] = { name: "watch", title: watch.title, id: watch.id, ...back };
  names.changes[2] = { name: "page", title: change.title, id: change.id, ...back };
  names.out = [];
  await orchard.open("tasks/t-late?show=design");
  await expect(dock(page)).toContainText("People in Europe.");
  await expect(dock(page)).toContainText("Can open a pull request for the page.");
  await expect(dock(page)).toContainText("Finishes this change.");
  await dock(page).getByRole("button", { name: /^Approve/ }).first().click();
  await expect.poll(() => orchard.sent().at(-1)?.path).toBe("/api/tasks/t-late/approve");
  expect(orchard.sent().at(-1)!.body).toMatchObject({ effects: [finish.fact, ...accept.map(({ fact }) => fact)] });
});

for (const [name, row] of Object.entries(cases.returning)) {
  test(`returning change shows and sends exactly what the Host checks (${name})`, async ({ page, orchard }) => {
    const task = takesOut(orchard);
    const change = task.changes![1]!;
    task.phaseDetails = task.phaseDetails.filter((s) => !change.phaseIds.includes(s.id));
    task.phases = task.phases.filter((s) => !change.phaseIds.includes(s.id));
    change.phaseIds = [];
    change.out = true;
    change.state = "merged" in row ? "merged" : "out";
    const fact = {
      kind: row.kind as AcceptanceKind, target: "returned", later: "later" in row && row.later,
      then: "then" in row ? [{ action: row.then, shown: "merge rule", conditions: [] }] : [],
    };
    const accept = [{ fact, says: row.says }];
    change.afterApproval = {
      endsWith: "returned", accept, onlyAccept: ["exposure", "merge"].includes(row.kind) ? accept : [],
      send: [], sendDraft: [], hasWork: false, nothing: "",
    };
    const names = task.namesChanges!;
    const state = "merged" in row ? { merged: true, says: "Merged already" }
      : { anew: true, says: "Comes back", acceptedSteps: task.phaseDetails.map((s) => s.name) };
    names.changes[2] = { name: "page", title: change.title, id: change.id, ...state };
    names.out = [];
    await orchard.open("tasks/t-late?show=design");
    const card = dock(page);
    await expect(card.getByText(row.says, { exact: true })).toBeVisible();
    if ("then" in row) await expect(card.getByRole("list", { name: /After you approve/ })).toContainText(row.says);
    if (name === "previousYes") await expect(card.getByRole("list", { name: "Happens anyway" })).toContainText(row.says);
    await dock(page).getByRole("button", { name: /^Approve/ }).first().click();
    await expect.poll(() => orchard.sent().at(-1)?.path).toBe("/api/tasks/t-late/approve");
    expect(orchard.sent().at(-1)!.body).toMatchObject({ effects: [fact] });
  });
}

test("approval shows and sends the complete plan even without a returning result", async ({ page, orchard }) => {
  const task = takesOut(orchard);
  const lines = [
    ["action", "switch", "Orchard may turn on quiet hours."],
    ["action", "comment", "Orchard may comment on the pull request."],
    ["open", "", "Orchard may resume sending to tide/timer and open a pull request."],
    ["add", "", "Orchard may resume sending to tide/timer and add the work to #7."],
    ["merge", "merge", "Orchard will merge the change automatically."],
    ["start", "", "“Next” may start Implement."],
  ] as const;
  const effects = lines.map(([kind, action, says], index) => ({
    says, fact: { kind, target: String(index), later: false, then: action ? [{ action, shown: "read", conditions: [] }] : [] },
  }));
  orchard.mock.approvalEffects.set(task.id, effects);
  await orchard.open("tasks/t-late?show=design");
  const card = dock(page);
  await expect(card.getByRole("list", { name: "After you approve" }).getByRole("listitem")).toHaveText(effects.map((one) => one.says));
  await card.getByRole("button", { name: /^Approve/ }).first().click();
  await expect.poll(() => orchard.sent().at(-1)?.path).toBe("/api/tasks/t-late/approve");
  expect(orchard.sent().at(-1)!.body).toMatchObject({ effects: effects.map(({ fact }) => fact) });
});

test("a busy approval preview keeps the task readable and tries again before offering the tap", async ({ page, orchard }) => {
  const task = takesOut(orchard);
  const fact = { kind: "open", target: "menu", later: true, then: [] } as const;
  const says = "When the project goes on, Orchard may resume sending to tide/timer and open a pull request.";
  orchard.mock.approvalEffects.set(task.id, [{ fact: { ...fact, then: [] }, says }]);
  let busy = true;
  await page.route("**/api/tasks/t-late/approval-plan?*", async (route) => {
    if (!busy) return route.fallback();
    await route.fulfill({ json: { busy: true, available: [], open: [], copies: [], runs: [0, 0, 0, 0], reviewRuns: [0, 0, 0, 0], reviewers: 0, changes: 1 } });
  });
  await orchard.open("tasks/t-late?show=design");
  const card = dock(page);
  await expect(card.getByText(/can’t tell what approving will do.*Trying again/)).toBeVisible();
  await expect(page.getByRole("region", { name: /Approve / }).first()).toBeVisible();
  const button = card.getByRole("button", { name: /^Approve/ }).first();
  await expect(button).toBeDisabled();
  busy = false;
  await expect(card.getByText(says, { exact: true })).toBeVisible({ timeout: 10000 });
  await expect(button).toBeEnabled();
  await button.click();
  await expect.poll(() => orchard.sent().at(-1)?.body).toMatchObject({ effects: [fact] });
});

test("an approval that needs different choices does not promise another try", async ({ page, orchard }) => {
  takesOut(orchard);
  await page.route("**/api/tasks/t-late/approval-plan?*", async (route) => {
    await route.fulfill({ json: { available: [], open: [], copies: [], runs: [0, 0, 0, 0], reviewRuns: [0, 0, 0, 0], reviewers: 0, changes: 1 } });
  });
  await orchard.open("tasks/t-late?show=design");
  const card = dock(page);
  await expect(card.getByText(/can’t tell what approving will do/)).toBeVisible();
  await expect(card.getByText(/Trying again/)).toHaveCount(0);
  await expect(card.getByRole("button", { name: /^Approve/ }).first()).toBeDisabled();
});
