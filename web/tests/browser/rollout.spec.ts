// Guards tap, rights: a yes to a flag counts for the flag that was on screen
import { json } from "node:stream/consumers";
import type { Locator, Page } from "@playwright/test";
import { audit, dock, expect, type Orchard, part, startLater, step, test } from "./orchard.ts";

const flag = (page: Page): Locator => part(page, "Rollout").getByRole("region", { name: "who-pays" });

test("a design says what Orchard would do with its flag, and the yes to it is a part of the approval", async ({ page, orchard }) => {
  const previews: unknown[] = [];
  page.on("request", (request) => {
    const url = new URL(request.url());
    if (url.pathname.endsWith("/approval-plan")) previews.push(JSON.parse(url.searchParams.get("choices") ?? "{}").rollouts);
  });
  orchard.mock.plans(orchard.mock.task("t-guide"));
  await orchard.open("tasks/t-guide");
  const asks = page.getByRole("region", { name: "Approve r1" });
  const plan = asks.getByRole("group", { name: "Rollout of who-pays" });
  await expect(plan.getByRole("heading", { name: "Rollout of who-pays" })).toBeVisible();
  await expect(plan).toContainText("Orchard moves “who-pays” by itself: 10% for 1 day, 50% for 2 days, 100% for 1 day.");
  await expect(plan.getByRole("list", { name: "Steps of who-pays" }).getByRole("listitem")).toHaveText(["10%1 day", "50%2 days", "100%1 day"]);
  const move = asks.getByRole("checkbox", { name: "Let Orchard move this flag by this schedule", exact: true });
  await expect(move).toBeChecked();
  // It is a part of what the button does, so it stands beside it.
  await expect(dock(page).getByText("Brief r1, and Orchard moves who-pays", { exact: true })).toBeVisible();
  await expect.poll(() => previews.at(-1)).toEqual([null]);
  await move.click();
  await expect.poll(() => previews.at(-1)).toBeUndefined();
  await expect(dock(page).getByText("Brief r1", { exact: true })).toBeVisible();
  await move.click();
  await audit(page);
  await (await startLater(page)).click();
  await expect(flag(page)).toContainText("It waits until this change is merged.");
  await expect(flag(page).getByRole("list", { name: "Numbers" })).not.toContainText("Not known");
  await expect.poll(() => orchard.sent().at(-1)?.body).toMatchObject({ rollouts: [{ says: "Orchard moves “who-pays” by itself: 10% for 1 day, 50% for 2 days, 100% for 1 day.", shown: "k1 k2" }] });
});

test("a design whose flag is not there yet can be approved, and the flag gets its yes later", async ({ page, orchard }) => {
  const { mock } = orchard;
  const task = mock.task("t-guide");
  mock.plans(task, ["Link the flag to this task. The schedule calls it flags.json#who-pays."]);
  await orchard.open("tasks/t-guide");
  await expect(page.getByRole("region", { name: "Approve r1" })).toContainText("Link the flag to this task.");
  await expect(page.getByRole("checkbox", { name: /^Let Orchard move/ })).toHaveCount(0);
  await (await startLater(page)).click();
  const rollout = part(page, "Rollout");
  const yes = rollout.getByRole("button", { name: "Let Orchard move it" });
  await expect(yes).toBeDisabled();
  expect(orchard.sent().at(-1)?.body).not.toHaveProperty("rollouts");
  mock.plans(task);
  await expect(yes).toBeEnabled();
  await audit(page);
  // Its artifact type does something else now, with the same sentence.
  task.rolloutPlans!.plans[0]!.shown = "k1 k3";
  mock.changed([task.id], [task.projectId]);
  await expect(yes).toBeDisabled();
  await expect(rollout).toContainText("what Orchard would do with the flag");
  await rollout.getByRole("button", { name: "I read what changed" }).click();
  await expect(yes).toBeEnabled();
  await yes.click();
  await expect.poll(() => orchard.sent().at(-1)?.body).toMatchObject({ rollouts: [{ shown: "k1 k3" }] });
  await expect(flag(page)).toContainText("It waits until this change is merged.");
});

test("an approval says what stays with the flag, and counts only for the flag that was on screen", async ({ page, orchard }) => {
  const { mock } = orchard;
  const task = mock.task("t-guide");
  mock.plans(task);
  const plan = task.rolloutPlans!.plans[0]!;
  Object.assign(plan, { before: "m1" });
  await orchard.open("tasks/t-guide");
  const asks = page.getByRole("region", { name: "Approve r1" });
  const yes = await startLater(page);
  await expect(yes).toBeEnabled();
  // The owner pauses it in another tab.
  Object.assign(plan, { before: "m2", says: `${plan.says} This flag stays paused. You let it go on yourself.` });
  mock.changed([task.id], [task.projectId]);
  await expect(yes).toBeDisabled();
  await expect(asks).toContainText("This flag stays paused. You let it go on yourself.");
  await dock(page).getByRole("button", { name: "I read what changed" }).click();
  await expect(yes).toBeEnabled();
  // A second pause reads the same and is another one.
  Object.assign(plan, { before: "m3" });
  mock.changed([task.id], [task.projectId]);
  await expect(yes).toBeDisabled();
  await dock(page).getByRole("button", { name: "I read what changed" }).click();
  await yes.click();
  await expect.poll(() => orchard.sent().at(-1)?.body).toMatchObject({ rollouts: [{ shown: "k1 k2", before: "m3" }] });
  await expect(flag(page)).toContainText("It waits until this change is merged.");
});

test("a yes after the approval counts only for the flag that was on screen as well", async ({ page, orchard }) => {
  const { mock } = orchard;
  const task = mock.task("t-guide");
  mock.plans(task, ["Link the flag to this task. The schedule calls it flags.json#who-pays."]);
  await orchard.open("tasks/t-guide");
  await (await startLater(page)).click();
  mock.plans(task);
  const plan = task.rolloutPlans!.plans[0]!;
  Object.assign(plan, { before: "m1" });
  mock.changed([task.id], [task.projectId]);
  const rollout = part(page, "Rollout");
  const yes = rollout.getByRole("button", { name: "Let Orchard move it" });
  await expect(yes).toBeEnabled();
  Object.assign(plan, { before: "m2" });
  mock.changed([task.id], [task.projectId]);
  await expect(yes).toBeDisabled();
  await expect(rollout).toContainText("what Orchard would do with the flag");
  await rollout.getByRole("button", { name: "I read what changed" }).click();
  await yes.click();
  await expect.poll(() => orchard.sent().at(-1)?.body).toMatchObject({ rollouts: [{ shown: "k1 k2", before: "m2" }] });
  await expect(flag(page)).toContainText("It waits until this change is merged.");
});

test("an open flag holds an approval that says nothing about it, until it is off or the owner's", async ({ page, orchard }) => {
  const { mock } = orchard;
  const task = mock.task("t-guide");
  mock.plans(task, ["Nobody can read the flag now."]);
  const { rolloutPlans } = task;
  mock.rolls(task, { state: "stands", now: "Nobody can say who gets the flag now, so it stands still." });
  Object.assign(task, { rolloutPlans });
  await orchard.open("tasks/t-guide");
  const asks = page.getByRole("region", { name: "Approve r1" });
  const yes = await startLater(page);
  await expect(asks).toContainText("Orchard still watches who-pays, and somebody can have it.");
  await expect(asks).not.toContainText("say yes to this later");
  await expect(yes).toBeDisabled();
  await audit(page);
  const way = page.getByRole("list", { name: "The way of this task" });
  await way.getByRole("link", { name: "Rollout" }).click();
  await flag(page).getByText("Moves and what you agreed to").click();
  await flag(page).getByRole("button", { name: "Move it myself" }).click();
  await expect(flag(page)).toContainText("You move this flag yourself now.");
  await way.getByRole("link", { name: "Brief" }).click();
  await expect(await startLater(page)).toBeEnabled();
  await expect(asks).toContainText("say yes to this later");
  await expect(asks).not.toContainText("still watches");
});

test("a flag that somebody has is not left alone by taking the tick away", async ({ page, orchard }) => {
  const { mock } = orchard;
  const task = mock.task("t-guide");
  mock.plans(task);
  const { rolloutPlans } = task;
  mock.rolls(task);
  Object.assign(task, { rolloutPlans });
  await orchard.open("tasks/t-guide");
  const yes = await startLater(page);
  await expect(yes).toBeEnabled();
  await page.getByRole("checkbox", { name: "Let Orchard move this flag by this schedule" }).click();
  await expect(yes).toBeDisabled();
  await page.getByRole("checkbox", { name: "Let Orchard move this flag by this schedule" }).click();
  await expect(yes).toBeEnabled();
});

test("a schedule that Orchard cannot read holds the approval", async ({ page, orchard }) => {
  const task = orchard.mock.task("t-guide");
  task.rolloutPlans = { plans: [], wrong: "The schedule of “who-pays” does not say “steps”." };
  await orchard.open("tasks/t-guide");
  await expect(page.getByRole("region", { name: "Approve r1" })).toContainText("The schedule of “who-pays” does not say “steps”.");
  await expect(await startLater(page)).toBeDisabled();
});

test("an open flag shows its step, and pausing and turning it off are one tap away", async ({ page, orchard }) => {
  orchard.mock.rolls(orchard.mock.task("t-index"));
  await orchard.open("tasks/t-index");
  await expect(flag(page)).toContainText("10% have it");
  await expect(flag(page).getByRole("list", { name: "Steps of who-pays" }).locator("[aria-current=step]")).toContainText("10%");
  await expect(step(page, "10%")).toHaveAttribute("aria-current", "step");
  const card = page.getByRole("list", { name: "The way of this task" }).getByRole("listitem").filter({ has: page.getByRole("link", { name: "Rollout", exact: true }) });
  await expect(card).toContainText("Working");
  await expect(flag(page)).toContainText("errors.jsonl good up to 0.1, off from 0.2, with 500 measured at least");
  await audit(page);
  await flag(page).getByRole("button", { name: "Pause" }).click();
  await expect(flag(page)).toContainText("It is paused. A crossed limit still turns it off.");
  await expect(card).not.toContainText("Working");
  await flag(page).getByRole("button", { name: "Go on" }).click();
  await expect(flag(page).getByRole("button", { name: "Pause" })).toBeVisible();

  await flag(page).getByRole("button", { name: "Turn off for everyone" }).click();
  // What it asks then stands where the task asks everything.
  const asks = dock(page).getByRole("group", { name: "Flag who-pays" }).or(page.getByRole("main").getByRole("group", { name: "Flag who-pays" })).first();
  await expect(asks).toContainText("Shall it begin again with 10%?");
  await expect(flag(page)).toContainText("0% have it, was 10%");
  await audit(page);
  await asks.getByRole("button", { name: "Begin again with 10%" }).click();
  await expect.poll(() => orchard.sent().at(-1)).toMatchObject({ path: "/api/rollouts/o-t-index", body: { does: "yes", asks: "again 10%", shown: "m4" } });
  await expect(asks).toHaveCount(0);

  await flag(page).getByText("Moves and what you agreed to").click();
  // It opened further since the owner read this. Turning it off needs no second look.
  const leave = flag(page).getByRole("button", { name: "Move it myself" });
  await expect(leave).toBeEnabled();
  Object.assign(orchard.mock.task("t-index").rollouts[0]!, { share: "50%", shown: "m9" });
  orchard.mock.changed(["t-index"]);
  await expect(leave).toBeDisabled();
  await expect(flag(page)).toContainText("how far the flag is, or whether it is paused");
  await expect(flag(page).getByRole("button", { name: "Turn off for everyone" })).toBeEnabled();
  await flag(page).getByRole("button", { name: "I read what changed" }).click();
  await leave.click();
  await expect(flag(page)).toContainText("You move this flag yourself now.");
  await expect(flag(page).getByRole("button", { name: /Pause|Turn off/ })).toHaveCount(0);
  await expect(flag(page).first()).not.toContainText("have it");
});

test("a flag that nobody can read says so, and what asks for the owner always has a way to answer", async ({ page, orchard }) => {
  const { mock } = orchard;
  const { share: _, ...one } = mock.rolls(mock.task("t-index"), { state: "asks", now: "Nobody can say who gets the flag now, so it stands still.", can: ["pause", "off", "leave"] });
  mock.task("t-index").rollouts = [one];
  mock.changed(["t-index"]);
  await orchard.open("tasks/t-index");
  await expect(flag(page)).toContainText("Not known who has it");
  await expect(flag(page)).not.toContainText("10% have it");
  const asks = page.getByRole("group", { name: "Flag who-pays" });
  await expect(asks).toContainText("It goes on by itself once that is over.");
  await expect(asks.getByRole("button", { name: "Turn off for everyone" })).toBeVisible();
  await audit(page);
  await asks.getByRole("button", { name: "Move it myself" }).click();
  await expect.poll(() => orchard.sent().at(-1)).toMatchObject({ path: "/api/rollouts/o-t-index", body: { does: "leave", shown: "m1" } });
  await expect(asks).toHaveCount(0);
});

test("ten steps fit on a phone without a broken word", async ({ page, orchard }) => {
  const steps = [1, 2, 5, 10, 20, 30, 40, 50, 75, 100].map((share) => ({ share: `${share}%`, lasts: "2 days", is: "next" as const }));
  orchard.mock.rolls(orchard.mock.task("t-index"), { steps });
  await orchard.open("tasks/t-index");
  const all = flag(page).getByRole("list", { name: "Steps of who-pays" }).getByRole("listitem");
  await expect(all).toHaveCount(10);
  for (const height of await all.evaluateAll((items) => items.map((item) => item.getBoundingClientRect().height))) expect(height).toBeLessThan(48);
});

test("a flag that waits for the owner stands in the inbox and leads to its question", async ({ page, orchard }) => {
  const { mock } = orchard;
  mock.rolls(mock.task("t-index"), { state: "asks", now: "Somebody else moved it to 60%. Shall Orchard go on from there?", asks: { id: "moved_by_hand 60%", yes: "Go on from 60%" }, can: ["yes", "off", "leave"] });
  await orchard.open("needs-you");
  const row = page.getByRole("table", { name: "Needs you" }).getByRole("row").filter({ hasText: "Somebody else moved it to 60%." });
  const link = row.getByRole("link", { name: /^Flag: / });
  await expect(link).toHaveAttribute("href", "#/tasks/t-index");
  await link.click();
  const answer = page.getByRole("button", { name: "Go on from 60%" });
  await expect(answer).toBeVisible();
  await expect(answer).toBeInViewport();
  // It moved once more, so the old question is none any more.
  mock.rolls(mock.task("t-index"), { state: "asks", now: "Somebody else moved it to 70%. Shall Orchard go on from there?", asks: { id: "moved_by_hand 70%", yes: "Go on from 70%" }, can: ["yes", "off", "leave"] });
  await expect(page.getByRole("button", { name: "Go on from 70%" })).toBeVisible();
});

/** Two tenths have it, and an older Orchard ended its right. */
function leftBehind(mock: Parameters<Parameters<typeof test>[2]>[0]["orchard"]["mock"], id: string, isInBrief = true): void {
  const task = mock.task(id);
  mock.plans(task);
  const { rolloutPlans } = task;
  mock.rolls(task, { state: "over", share: "20%", now: "Orchard does not watch the flag “who-pays” any more, because an older Orchard ran in between. 20% have it.", can: ["leave"] });
  if (isInBrief) rolloutPlans!.plans[0]!.again = task.rollouts[0]!.id;
  else rolloutPlans!.plans[0]!.flag = "new-prices";
  Object.assign(task, { rolloutPlans });
  mock.changed([id], [task.projectId]);
}

test("a flag that nobody watches asks once, and is allowed again only beside what Orchard would do", async ({ page, orchard }) => {
  leftBehind(orchard.mock, "t-index");
  await orchard.open("needs-you");
  const row = page.getByRole("table", { name: "Needs you" }).getByRole("row").filter({ hasText: "an older Orchard ran in between" });
  await expect(row).toHaveCount(1);
  await row.getByRole("link", { name: /^Flag: / }).click();
  const asks = page.getByRole("group", { name: "Flag who-pays" });
  await expect(asks).toContainText("20% have it.");
  await expect(asks).not.toContainText("It goes on by itself");
  await expect(asks.getByRole("button", { name: /Turn off/ })).toHaveCount(0);
  await audit(page);
  await asks.getByRole("button", { name: "Read it and allow it again" }).click();
  const rollout = part(page, "Rollout");
  await expect(rollout.getByRole("group", { name: "Rollout of who-pays" })).toContainText("Orchard moves “who-pays” by itself: 10% for 1 day, 50% for 2 days, 100% for 1 day.");
  expect(orchard.sent().filter(({ path }) => path.includes("rollouts"))).toEqual([]);
  await rollout.getByRole("button", { name: "Allow it again" }).click();
  await expect.poll(() => orchard.sent().at(-1)).toMatchObject({ path: "/api/tasks/t-index/rollouts", body: { rollouts: [{ shown: "k1 k2" }] } });
  await expect(asks).toHaveCount(0);
});

test("a flag that nobody watches does not offer the yes to another one as its own", async ({ page, orchard }) => {
  leftBehind(orchard.mock, "t-index", false);
  await orchard.open("tasks/t-index");
  const asks = page.getByRole("group", { name: "Flag who-pays" });
  await expect(asks.getByRole("button", { name: "Move it myself" })).toBeVisible();
  await expect(asks.getByRole("button", { name: "See its numbers and steps" })).toBeVisible();
  const rollout = part(page, "Rollout");
  await expect(rollout.getByRole("group", { name: "Rollout of new-prices" })).toBeVisible();
  await expect(rollout.getByRole("button", { name: "Let Orchard move it" })).toBeVisible();
  await expect(page.getByRole("button", { name: /allow it again/i })).toHaveCount(0);
});

test("the owner takes a flag that nobody watches, also one of a dropped task", async ({ page, orchard }) => {
  const { mock } = orchard;
  leftBehind(mock, "t-index");
  const task = mock.task("t-index");
  task.stage = "dropped";
  task.plan.dropped = { at: new Date().toISOString(), by: "Sam" };
  await orchard.open("tasks/t-index");
  const asks = page.getByRole("group", { name: "Flag who-pays" });
  await expect(asks).toContainText("Nobody watches the flag who-pays");
  await expect(asks).toContainText("Take the task up again if Orchard shall move it.");
  await expect(page.getByRole("button", { name: /allow it again/i })).toHaveCount(0);
  await expect(flag(page).getByRole("button", { name: "Move it myself" })).toBeVisible();
  await audit(page);
  await asks.getByRole("button", { name: "Move it myself" }).click();
  await expect.poll(() => orchard.sent().at(-1)).toMatchObject({ path: "/api/rollouts/o-t-index", body: { does: "leave", shown: "m1" } });
  await expect(asks).toHaveCount(0);
  await expect(flag(page)).toContainText("You move this flag yourself now.");
});

test("a completed step has a visible check even without color", async ({ page, orchard }) => {
  const one = orchard.mock.rolls(orchard.mock.task("t-index"), { share: "50%" });
  one.steps[0]!.is = "over";
  one.steps[1]!.is = "now";
  await orchard.open("tasks/t-index");
  const steps = flag(page).getByRole("list", { name: "Steps of who-pays" }).getByRole("listitem");
  await expect(steps.first()).toContainText("over");
  await expect(steps.first().locator("svg")).toBeVisible();
  await expect(steps.nth(1)).toHaveAttribute("aria-current", "step");
  await expect(steps.last().locator("svg")).toHaveCount(0);
});

// A request can go past page.route while the service worker takes over. Give it one answer at the mock.
function answerMove({ mock }: Orchard, status: number, answer: () => Promise<unknown>) {
  const handle = mock.handle.bind(mock);
  const moves: unknown[] = [];
  mock.handle = async (req, res) => {
    if (req.method !== "POST" || req.url !== "/api/rollouts/o-t-index") return handle(req, res);
    moves.push(await json(req));
    const body = await answer();
    res.writeHead(status, { "content-type": "application/json" }).end(JSON.stringify(body));
  };
  return moves;
}

test("taking over reports one pending answer and one refusal", async ({ page, orchard }) => {
  orchard.mock.rolls(orchard.mock.task("t-index"));
  await orchard.open("tasks/t-index");
  const card = flag(page);
  await card.getByText("Moves and what you agreed to").click();
  const sent = Promise.withResolvers<void>();
  const says = "The flag has just moved. Read it again.";
  const moves = answerMove(orchard, 409, async () => {
    await sent.promise;
    return { error: "blocked", message: says };
  });
  await card.getByRole("button", { name: "Move it myself" }).click();
  try {
    await expect.soft(card.getByText("Sending…", { exact: true })).toHaveCount(1);
    await expect(card.getByRole("button", { name: "Pause" })).toBeDisabled();
  } finally {
    sent.resolve();
  }
  await expect(card.getByText(says, { exact: true })).toHaveCount(1);
  expect(moves).toMatchObject([{ does: "leave", shown: "m1" }]);
});

test("the approval explains once why turning off is not enough", async ({ page, orchard }) => {
  const task = orchard.mock.task("t-guide");
  orchard.mock.plans(task);
  const plan = task.rolloutPlans!.plans[0]!;
  const end = "Keep the old tables for a day.";
  plan.notEnough = "The new rows still need to be copied. ".repeat(7) + end;
  expect(plan.notEnough.indexOf(end)).toBeGreaterThan(200);
  plan.says += ` Turning it off is not enough. The schedule says: “${plan.notEnough}”.`;
  await orchard.open("tasks/t-guide");
  const shown = page.getByRole("group", { name: "Rollout of who-pays" });
  await expect(shown).toContainText(plan.says);
  await expect(shown.getByText(end, { exact: false })).toBeVisible();
  expect((await shown.innerText()).split(plan.notEnough)).toHaveLength(2);
});

test("turning off announces the answer for this flag", async ({ page, orchard }) => {
  orchard.mock.rolls(orchard.mock.task("t-index"));
  await orchard.open("tasks/t-index");
  await flag(page).getByRole("button", { name: "Turn off for everyone" }).click();
  await expect(page.locator("span.unseen[aria-live=polite][aria-atomic=true]")).toHaveText(/things need you/);
  await expect(page.locator("p.unseen[role=status]")).toHaveText("It is off for everyone. Shall it begin again with 10%?");
});

test("turning off from the question announces when this flag is still on", async ({ page, orchard }) => {
  const task = orchard.mock.task("t-index");
  const one = orchard.mock.rolls(task, { state: "asks", now: "Nobody can read the numbers.", can: ["off", "leave"] });
  task.rollouts.unshift({ ...one, id: "other", flag: "new-menu", state: "opens", now: "Everyone has the new menu.", can: [] });
  await orchard.open("tasks/t-index");
  const answer = "The source still shows 10%. It could not turn the flag off.";
  const moves = answerMove(orchard, 200, async () => {
    one.now = answer;
    return task;
  });
  await page.getByRole("group", { name: "Flag who-pays" }).getByRole("button", { name: "Turn off for everyone" }).click();
  await expect(page.locator("p.unseen[role=status]")).toHaveText(answer);
  await expect(flag(page)).toContainText("10% have it");
  await expect(flag(page)).toContainText(answer);
  expect(moves).toMatchObject([{ does: "off" }]);
});

test("the approval names the changes of this flag and the card says which ones still wait", async ({ page, orchard }) => {
  const draft = orchard.mock.task("t-guide");
  orchard.mock.plans(draft);
  const plan = draft.rolloutPlans!.plans[0]!;
  plan.says += " It needs these changes: alarms-in-the-data, alarms-on-the-page.";
  const task = orchard.mock.task("t-index");
  orchard.mock.rolls(task);
  const waiting = "It waits because alarms-in-the-data is not running there, nobody can tell whether alarms-on-the-page runs there.";
  task.rollouts[0]!.now = waiting;
  await orchard.open("tasks/t-guide");
  await expect(page.getByRole("group", { name: "Rollout of who-pays" })).toContainText(plan.says);
  await (await startLater(page)).click();
  await expect.poll(() => orchard.sent().at(-1)?.body).toMatchObject({ rollouts: [{ says: plan.says }] });
  await orchard.open("tasks/t-index");
  await expect(flag(page).getByText(waiting, { exact: true })).toBeVisible();
  await audit(page);
});

test("an unreadable deployment keeps its last reading on the finished flag", async ({ page, orchard }) => {
  const task = orchard.mock.task("t-index");
  const placeReadAt = "2026-10-04T18:30:00.000Z";
  const placeWarning = "Orchard could not read “Production”.";
  const one = orchard.mock.rolls(task, { state: "done", share: "100%", now: "All of its steps are over.", placeWarning, placeReadAt });
  await orchard.open("tasks/t-index");
  const note = flag(page).getByRole("status").filter({ hasText: placeWarning });
  await expect(note).toBeVisible();
  await expect(note.locator("time")).toHaveAttribute("datetime", placeReadAt);
  await audit(page);
  delete one.placeWarning;
  delete one.placeReadAt;
  orchard.mock.changed([task.id], [task.projectId]);
  await expect(note).toHaveCount(0);
});
