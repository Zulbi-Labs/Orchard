// Guards rights, tap: an approval sends exactly what the boxes show, and nothing that is off starts
import type { Locator, Page } from "@playwright/test";
import type { Task } from "../../src/api/types.ts";
import { optional, PARTS, step } from "../../mock/optional.ts";
import { audit, dock, expect, part, reads, test, startLater, tapRow, type Orchard } from "./orchard.ts";

const approve = (page: Page) => page.getByRole("region", { name: /^Approve r/ });
const box = (of: Page | Locator, name: string) => of.getByRole("checkbox", { name: new RegExp(`^Include ${name} optional`) });
const way = (page: Page) => page.getByRole("list", { name: "The way of this task" });
const left = (page: Page) => part(page, "Brief").getByRole("region", { name: "Optional parts of this task" });
const taps = ({ sent }: Orchard) => sent().filter(({ path }) => /\/(approve|accept)$/.test(path)).map(({ body }) => body);
const usual = ({ mock }: Orchard) => { mock.project("prj-orchard").agent = { accountId: "acc-codex" }; };

for (const colorScheme of ["light", "dark"] as const) {
  test(`the owner sees what a task can leave out, and approves exactly that, ${colorScheme}`, async ({ page, orchard }) => {
    await page.emulateMedia({ colorScheme });
    usual(orchard);
    optional(orchard.mock);
    await orchard.open("tasks/t-guide?show=design");
    const area = approve(page);
    // The brief only recommends. What each may do is Orchard's own sentence.
    await expect(box(area, "Rollout")).toBeChecked();
    await expect(box(area, "Rollout")).toHaveAccessibleDescription(/An agent may change files, on a branch of its own\. The brief recommends yes: “The time zone changes for every member at once.*Off by default\. “When members get the change behind a feature flag\.”/);
    // A tick means that it is there, and a step says to which phase it belongs, also to somebody who sees no indent.
    await expect(area.getByRole("group", { name: "Optional parts of this task" }).getByRole("checkbox", { name: "Include Rollout optional phase", exact: true })).toBeVisible();
    await expect(area.getByRole("checkbox", { name: "Include Log check optional step in Rollout", exact: true })).not.toBeChecked();
    await expect(box(area, "Log check")).toHaveAccessibleDescription(/only reads here and changes no files\. The brief recommends no: “A wrong time shows on the page itself\.”/);
    await expect(way(page)).not.toContainText("Rollout");
    await audit(page);

    // A step cannot be on in a phase that is off.
    await box(area, "Rollout").click();
    await expect(box(area, "Log check")).toBeDisabled();
    await expect(area).toContainText("It needs Rollout.");
    await box(area, "Rollout").focus();
    await page.keyboard.press("Space");
    await expect(box(area, "Rollout")).toBeChecked();
    // The owner's own switch is no news to them.
    await expect(page.getByRole("group", { name: "What changed" })).toHaveCount(0);
    await dock(page).getByRole("button", { name: "Approve and start with Codex" }).click();
    await expect(way(page)).toContainText("Switch it on");
    await expect(way(page)).not.toContainText("Log check");
    expect(taps(orchard)).toMatchObject([{
      optional: [{ part: "phase", name: "Rollout", on: true }, { part: "step", name: "Log check", on: false }],
      startsItself: { phases: ["t-guide-0", "t-guide-1", "t-guide-2"].map((phaseId) => ({ phaseId, generation: 0 })) },
    }]);

    // What was left out and why stands with the brief.
    await page.goto(page.url().replace(/#.*/, "#/tasks/t-guide?show=design"));
    await expect(left(page)).toContainText("Rollout: you switched it on.");
    await expect(left(page)).toContainText("Log check in Rollout: left out. The brief recommends no: “A wrong time shows on the page itself.”");
    await audit(page);
  });
}

test("a phase that the owner leaves out never starts, and is on no way of the task", async ({ page, orchard }) => {
  usual(orchard);
  optional(orchard.mock);
  await orchard.open("tasks/t-guide?show=design");
  await box(approve(page), "Rollout").click();
  await dock(page).getByRole("button", { name: "Approve and start with Codex" }).click();
  await expect(way(page)).toContainText("Your OK");
  await expect(way(page)).not.toContainText("Rollout");
  expect(taps(orchard)).toMatchObject([{ optional: [{ on: false }, { on: false }], startsItself: { phases: [{ phaseId: "t-guide-0" }, { phaseId: "t-guide-1" }] } }]);
});

test("beside the model stands what its agent does, also with a step that this tap switches on", async ({ page, orchard }) => {
  usual(orchard);
  const steps = [step("Implement", "Build", false), step("Polish", "Build", false, { optional: true }), step("Review", "Build", true, { review: true })];
  const task = optional(orchard.mock, steps, [{ part: "step", name: "Polish", on: false, worth: "When people look at it.", may: "An agent may change files, on a branch of its own." }]);
  task.design.publication = { number: 1, revision: 1, by: "Drew", at: new Date().toISOString() };
  task.phaseDetails[0]!.status = "done";
  await orchard.open("tasks/t-guide?show=design");
  await left(page).getByRole("button", { name: "Change this" }).click();
  await expect(approve(page)).toContainText("Reviews it:");
  await box(approve(page), "Polish").click();
  await expect(approve(page)).toContainText("Builds it:");
  await expect(approve(page)).not.toContainText("Reviews it:");
});

const WITH_POLISH = [step("Polish", "Build", false, { optional: true }), step("Implement", "Build", false), step("Review", "Build", true, { review: true })];
const POLISH: Task["optional"] = [{ part: "step", name: "Polish", on: false, worth: "When people look at it.", may: "An agent may change files, on a branch of its own." }];

test("the bar names the step that begins with this yes, also one that it switches on", async ({ page, orchard }) => {
  usual(orchard);
  optional(orchard.mock, WITH_POLISH, POLISH);
  await orchard.open("tasks/t-guide?show=design");
  await expect(dock(page)).toContainText("Then Implement");
  await box(approve(page), "Polish").click();
  await expect(dock(page)).toContainText("Then Polish");
  // Saving an edit starts nothing, so the yes comes first.
  await dock(page).getByRole("button", { name: "Edit the brief" }).click();
  await expect(dock(page)).toContainText("Then you approve a brief");
});

test("the bar names the step that begins again if a newer text is approved while work runs", async ({ page, orchard }) => {
  usual(orchard);
  const { mock } = orchard;
  const task = optional(mock, WITH_POLISH, POLISH);
  task.design.publication = { number: 1, revision: 1, by: "Drew", at: new Date().toISOString() };
  Object.assign(task.phaseDetails[0]!, { status: "working", blockedBy: undefined, run: structuredClone(mock.phase("t-drafts-build")[0].run) });
  mock.addRevision(task, "Show the time zone of each reader.", "Sam");
  mock.changed([task.id]);
  await orchard.open("tasks/t-guide?show=design");
  await expect(approve(page)).toContainText("Approving stops work that is running now");
  await expect(dock(page)).toContainText("Then Implement");
  await dock(page).getByRole("button", { name: "Edit the brief" }).click();
  await expect(dock(page)).toContainText("Then you approve a brief");
});

test("a later change needs another approval, and what cannot change says why", async ({ page, orchard }) => {
  const task = optional(orchard.mock);
  task.design.publication = { number: 1, revision: 1, by: "Drew", at: new Date().toISOString() };
  task.optional![1]!.fixed = "Later work has begun without it. To switch it on, open the result before it again first.";
  await orchard.open("tasks/t-guide?show=design");
  await expect(left(page)).toContainText("Rollout: left out. The brief recommends yes:");
  await left(page).getByRole("button", { name: "Change this" }).click();
  // It stands at what was approved, not at the advice.
  await expect(box(approve(page), "Rollout")).not.toBeChecked();
  await expect(box(approve(page), "Log check")).toBeDisabled();
  await expect(approve(page)).toContainText("Later work has begun without it.");
  const button = dock(page).getByRole("button", { name: "Approve, start later" }).or(dock(page).getByRole("button", { name: /^Approve and start/ }));
  await expect(button).toBeDisabled();
  await expect(dock(page)).toContainText("Nothing is switched yet.");
  const asked = page.getByRole("region", { name: "What is asked of you" });
  await expect(asked).toContainText("You are changing the optional parts of this task");
  await expect(asked).not.toContainText("waits for your yes");
  await dock(page).getByRole("button", { name: "Leave it as it is" }).click();
  await expect(left(page)).toBeVisible();
  await left(page).getByRole("button", { name: "Change this" }).click();
  await box(approve(page), "Rollout").click();
  await (await startLater(page)).click();
  await expect(way(page)).toContainText("Switch it on");
  expect(taps(orchard)).toMatchObject([{ publication: 1, revision: 1, optional: [{ name: "Rollout", on: true }, { name: "Log check", on: false }] }]);
});

test("a step switched on in a phase that is off again is nothing to approve, and nobody is kept where nothing can be switched", async ({ page, orchard }) => {
  const task = optional(orchard.mock);
  task.design.publication = { number: 1, revision: 1, by: "Drew", at: new Date().toISOString() };
  await orchard.open("tasks/t-guide?show=design");
  await left(page).getByRole("button", { name: "Change this" }).click();
  // The switches stand below a brief of any length, so the page goes there and not to its top.
  await expect(approve(page)).toBeFocused();
  // After an approval the next step is not what comes after this.
  await expect(dock(page)).not.toContainText("Then ");
  const button = dock(page).getByRole("button", { name: /^Approve/ }).first();
  await box(approve(page), "Rollout").click();
  await box(approve(page), "Log check").click();
  await expect(button).toBeEnabled();
  await box(approve(page), "Rollout").click();
  await expect(box(approve(page), "Log check")).not.toBeChecked();
  await expect(button).toBeDisabled();
  await expect(dock(page)).toContainText("Nothing is switched yet.");

  // Meanwhile the work went on without them.
  const asked = page.getByRole("region", { name: "What is asked of you" });
  await expect(asked).toContainText("You are changing the optional parts of this task");
  for (const one of task.optional!) one.fixed = "Later work has begun without it. To switch it on, open the result before it again first.";
  orchard.mock.changed([task.id]);
  await expect(approve(page)).toHaveCount(0);
  await expect(page.getByText("You are changing the optional parts of this task")).toHaveCount(0);
  await expect(left(page)).toContainText("Rollout: left out.");
});

test("another choice for the same brief says which open questions it closes", async ({ page, orchard }) => {
  const task = optional(orchard.mock);
  task.design.publication = { number: 1, revision: 1, by: "Drew", at: new Date().toISOString() };
  const [like] = structuredClone(orchard.mock.request("req-point"));
  task.requests = [["q-zone", "Which time zone?", 2], ["q-form", "Which form of the date?", 1]].map(([id, ask, version]) =>
    ({ ...like, id: `${id}`, ask: `${ask}`, version: Number(version), taskId: task.id, phaseId: task.phaseDetails[0]!.id, publication: 1, state: "open" as const }));
  await orchard.open("tasks/t-guide?show=design");
  await left(page).getByRole("button", { name: "Change this" }).click();
  await box(approve(page), "Rollout").click();
  await expect(approve(page)).toContainText("Approving closes 2 open questions about r1, without an answer:");
  await expect(approve(page).getByRole("listitem").filter({ hasText: /^Which / })).toHaveText(["Which time zone?", "Which form of the date?"]);
  await audit(page);
  await (await startLater(page)).click();
  await expect(way(page)).toContainText("Switch it on");
  expect(taps(orchard)).toMatchObject([{ closes: [{ id: "q-zone", version: 2 }, { id: "q-form", version: 1 }] }]);
});

test("a step that the owner went on without comes back with another choice, but not if that switches it off", async ({ page, orchard }) => {
  const task = optional(orchard.mock);
  task.design.publication = { number: 1, revision: 1, by: "Drew", at: new Date().toISOString() };
  orchard.mock.parts.choose(task, [{ part: "phase", name: "Rollout", on: true }, { part: "step", name: "Log check", on: true }]);
  task.phaseDetails.forEach((phase, i) => (phase.status = i < 3 ? "done" : "left_out"));
  task.leftOut = { id: "left-logs", phaseIds: [task.phaseDetails[3]!.id], by: "Drew", at: new Date().toISOString(), sent: false };
  await orchard.open("tasks/t-guide?show=design");
  await left(page).getByRole("button", { name: "Change this" }).click();
  const back = approve(page).getByText("You went on without Log check. That was for your last approval, so approving brings it back.");
  await expect(back).toBeVisible();
  await box(approve(page), "Log check").click();
  await expect(box(approve(page), "Log check")).not.toBeChecked();
  await expect(back).toHaveCount(0);
  await expect(approve(page)).not.toContainText("You went on without");
  // The owner's own switch is no news to them.
  await expect(page.getByRole("group", { name: "What changed" })).toHaveCount(0);
  await dock(page).getByRole("button", { name: /^Approve/ }).first().click();
  await expect(way(page)).not.toContainText("Log check");
  expect(taps(orchard)).toMatchObject([{ leftOut: "left-logs", optional: [{ on: true }, { on: false }] }]);
});

/** Another tab of the same owner approves r1 as it stands. */
async function approvesElsewhere(page: Page, orchard: Orchard): Promise<void> {
  const other = await page.context().newPage();
  await other.goto(`${orchard.url}#/tasks/t-guide?show=design`);
  await (await startLater(other)).click();
  await expect(way(other)).toContainText("Switch it on");
  await other.close();
}

/** An agent of the first phase begins. */
function begins(task: Task): void {
  const phase = task.phaseDetails[0]!;
  phase.status = "working";
  phase.run = { generation: 1, accountId: "acc-codex", startedAt: new Date().toISOString(), ownLogins: false, publication: 1, revision: 1 };
}

const SINCE = "r1 was approved since you switched something here.";
const news = (page: Page) => dock(page).getByRole("group", { name: "What changed" });

for (const how of ["with nothing running", "with a start as news of its own", "with a start in the same news", "while the owner is on another page"] as const) {
  test(`what was switched before an approval elsewhere is no wish to approve again, ${how}`, async ({ page, orchard }) => {
    usual(orchard);
    const task = optional(orchard.mock);
    await orchard.open("tasks/t-guide?show=design");
    await box(approve(page), "Log check").click();
    const away = how === "while the owner is on another page";
    if (away) {
      await page.goto(`${orchard.url}#/settings/appearance`);
      await expect(page.getByRole("radio", { name: "Dark" })).toBeVisible();
    }
    if (how === "with nothing running") await approvesElsewhere(page, orchard);
    else {
      orchard.mock.loseNews = how === "with a start in the same news";
      await approvesElsewhere(page, orchard);
      if (how === "with a start as news of its own") await expect(page.getByText(SINCE)).toBeVisible();
      begins(task);
      orchard.mock.loseNews = false;
      orchard.mock.changed([task.id]);
    }
    if (away) await page.goto(`${orchard.url}#/tasks/t-guide?show=design`);
    // Nothing here offers to approve it again, and it says what changed.
    await expect(part(page, "Brief")).toContainText("Approved r1");
    const runs = how !== "with nothing running";
    await expect(approve(page)).toHaveCount(0);
    await expect(dock(page).getByRole("button", { name: /^Approve/ })).toHaveCount(0);
    await expect(page.getByText(SINCE)).toBeVisible();
    await expect(left(page)).toContainText("Log check in Rollout: left out.");
    await audit(page);
    expect(taps(orchard)).toHaveLength(1);

    // The owner still can, and begins from what counts.
    await left(page).getByRole("button", { name: "Change this" }).click();
    await expect(page.getByText(SINCE)).toHaveCount(0);
    await expect(box(approve(page), "Log check")).not.toBeChecked();
    await expect(dock(page)).toContainText("Nothing is switched yet.");
    await box(approve(page), "Log check").click();
    const stops = dock(page).getByText("This stops Build, which is running now.");
    if (runs) await expect(stops).toBeInViewport({ ratio: 1 });
    else await expect(stops).toHaveCount(0);
    await audit(page);
    await (await startLater(page)).click();
    await expect.poll(() => taps(orchard).length).toBe(2);
    expect(taps(orchard)[1]).toMatchObject({ publication: 1, revision: 1, stops: runs ? [{ phaseId: "t-guide-0", generation: 1 }] : [], optional: [{ on: true }, { on: true }] });
  });
}

test("the sentence about switching follows the revision on screen after another window approves r2", async ({ page, orchard }) => {
  usual(orchard);
  const task = optional(orchard.mock);
  task.design.publication = { number: 1, revision: 1, by: "Drew", at: new Date().toISOString() };
  const address = "tasks/t-guide?show=design";
  await orchard.open(address);
  const changing = page.getByText("You are changing the optional parts of this task");
  await left(page).getByRole("button", { name: "Change this" }).click();
  await box(approve(page), "Rollout").click();
  await expect(changing).toBeVisible();

  const other = await page.context().newPage();
  await other.goto(`${orchard.url}#/${address}`);
  await other.getByRole("button", { name: "Edit the brief" }).click();
  await other.getByRole("textbox", { name: "Brief" }).fill("Show the time zone of each reader.");
  await dock(other).getByRole("button", { name: "Save as a new revision" }).click();
  await expect(approve(other)).toHaveAccessibleName("Approve r2");
  await (await startLater(other)).click();

  const read = page.getByRole("button", { name: "Read r2" });
  await expect(page.getByText("r1, an older revision")).toBeVisible();
  await other.close();
  await expect(approve(page)).toHaveCount(0);
  await expect(changing).toHaveCount(0);
  await read.click();
  await expect(left(page)).toContainText("Rollout: left out.");
  await left(page).getByRole("button", { name: "Change this" }).click();
  await expect(box(approve(page), "Rollout")).not.toBeChecked();
  await expect(changing).toBeVisible();

  // The address need not name the revision that is still on screen.
  await page.getByRole("button", { name: /^Revision: r2/ }).click();
  await tapRow(page.getByRole("menuitemradio", { name: "r1" }));
  await expect(read).toBeVisible();
  await page.goto(`${orchard.url}#/${address}&read=exact`);
  await expect(page.getByText(/This is its exact text/)).toBeVisible();
  await expect(read).toBeVisible();
  await expect(approve(page)).toHaveCount(0);
  await expect(changing).toHaveCount(0);
  await read.click();
  await expect(box(approve(page), "Rollout")).toBeVisible();
  await expect(changing).toBeVisible();
  expect(taps(orchard)).toMatchObject([{ revision: 2 }]);
});

test("another choice that is begun ends with an approval elsewhere", async ({ page, orchard }) => {
  const task = optional(orchard.mock);
  const at = () => new Date().toISOString();
  task.design.publication = { number: 1, revision: 1, by: "Drew", at: at() };
  await orchard.open("tasks/t-guide?show=design");
  await left(page).getByRole("button", { name: "Change this" }).click();
  await box(approve(page), "Rollout").click();
  await box(approve(page), "Log check").click();
  task.design.publication = { number: 2, revision: 1, by: "Drew", at: at() };
  orchard.mock.changed([task.id]);
  await expect(approve(page)).toHaveCount(0);
  await expect(page.getByText(SINCE)).toBeVisible();
  await page.getByRole("button", { name: "Dismiss" }).click();
  await expect(page.getByText(SINCE)).toHaveCount(0);
  await expect(left(page).getByRole("button", { name: "Change this" })).toBeVisible();
  expect(taps(orchard)).toEqual([]);
});

for (const isApproved of [false, true]) {
  test(`switches from before are news at a revision that this page never showed, ${isApproved ? "after an approval" : "without one"}`, async ({ page, orchard }) => {
    usual(orchard);
    const task = optional(orchard.mock);
    await orchard.open("tasks/t-guide?show=design");
    await box(approve(page), "Rollout").click();
    await page.goto(`${orchard.url}#/settings/appearance`);
    await expect(page.getByRole("radio", { name: "Dark" })).toBeVisible();
    if (isApproved) await approvesElsewhere(page, orchard);
    orchard.mock.addRevision(task, `${task.design.latest.text}\n\nAnd in the export.`, "Drew");
    // Else the page can still show r1 for a moment, and then it offers r2 to read as it does for everybody.
    await reads(page, "/api/tasks", () => orchard.mock.changed([task.id]));
    await page.goto(`${orchard.url}#/tasks/t-guide?show=design`);
    await expect(news(page)).toContainText("the revision, which was r1 when you switched something here");
    const ends = "the approval of the brief, so what you had switched here does not count any more";
    if (isApproved) await expect(news(page)).toContainText(ends);
    else await expect(news(page)).not.toContainText("approval");
    // An approval ends what was switched. Without one it stays, and either way the boxes show what the next tap says.
    const stands = isApproved;
    await expect(box(approve(page), "Rollout")).toBeChecked({ checked: stands });
    await expect(box(approve(page), "Rollout")).toBeDisabled();
    const button = dock(page).getByRole("button", { name: /^Approve/ }).first();
    await expect(button).toBeDisabled();
    await audit(page);

    // To leave and come back is not to read it.
    await page.goto(`${orchard.url}#/settings/appearance`);
    await expect(page.getByRole("radio", { name: "Dark" })).toBeVisible();
    await page.goto(`${orchard.url}#/tasks/t-guide?show=design`);
    await expect(news(page)).toBeVisible();
    await news(page).getByRole("button", { name: "I read what changed" }).click();
    await expect(news(page)).toHaveCount(0);
    await expect(box(approve(page), "Rollout")).toBeEnabled();
    await expect(box(approve(page), "Rollout")).toBeChecked({ checked: stands });
    await page.goto(`${orchard.url}#/settings/appearance`);
    await expect(page.getByRole("radio", { name: "Dark" })).toBeVisible();
    await page.goto(`${orchard.url}#/tasks/t-guide?show=design`);
    await expect(button).toBeEnabled();
    await expect(news(page)).toHaveCount(0);
    const before = taps(orchard).length;
    await (await startLater(page)).click();
    await expect.poll(() => taps(orchard).length).toBe(before + 1);
    expect(taps(orchard).at(-1)).toMatchObject({ revision: 2, optional: [{ name: "Rollout", on: stands }, { on: false }] });
  });
}

test("the owner's own save keeps what they switched, and their own approval is no news", async ({ page, orchard }) => {
  usual(orchard);
  optional(orchard.mock);
  await orchard.open("tasks/t-guide?show=design");
  await box(approve(page), "Rollout").click();
  await dock(page).getByRole("button", { name: "Edit the brief" }).click();
  await page.getByRole("textbox", { name: "Brief" }).fill("Show the time zone of each reader.");
  await dock(page).getByRole("button", { name: "Save as a new revision" }).click();
  await expect(box(approve(page), "Rollout")).not.toBeChecked();
  await expect(box(approve(page), "Rollout")).toBeEnabled();
  await expect(news(page)).toHaveCount(0);

  // The page hears of the approval before the answer to its own tap is here.
  let answer = () => {};
  const late = new Promise<void>((done) => { answer = done; });
  await page.route("**/api/tasks/t-guide/approve", async (route) => { const response = await route.fetch(); await late; await route.fulfill({ response }); });
  await dock(page).getByRole("button", { name: "Approve and start with Codex" }).click();
  await expect(part(page, "Brief")).toContainText("Approved r2");
  await expect(page.getByText("was approved since you switched something here")).toHaveCount(0);
  await expect(news(page)).toHaveCount(0);
  answer();
  await expect(way(page)).toContainText("Your OK");
  await page.goto(`${orchard.url}#/tasks/t-guide?show=design`);
  await expect(left(page)).toContainText("Rollout: left out.");
  await expect(page.getByText("was approved since you switched something here")).toHaveCount(0);
  expect(taps(orchard)).toMatchObject([{ revision: 2, optional: [{ on: false }, { on: false }] }]);
});

const MINE = "Show the time zone of each reader.";
/** The owner switches Rollout off and saves an edit, and the answer to that gets lost. */
async function losesTheirSave(page: Page, orchard: Orchard): Promise<Task> {
  usual(orchard);
  const task = optional(orchard.mock);
  await orchard.open("tasks/t-guide?show=design");
  await box(approve(page), "Rollout").click();
  await dock(page).getByRole("button", { name: "Edit the brief" }).click();
  await page.getByRole("textbox", { name: "Brief" }).fill(MINE);
  orchard.mock.loseAnswers = true;
  await dock(page).getByRole("button", { name: "Save as a new revision" }).click();
  await expect(page.getByRole("alert")).toContainText("will not happen twice");
  orchard.mock.loseAnswers = false;
  return task;
}

test("an own save that is sent again keeps what they switched, and a newer revision of somebody else is still news", async ({ page, orchard }) => {
  const task = await losesTheirSave(page, orchard);
  orchard.mock.addRevision(task, "Show it in the export.", "Sam");
  orchard.mock.changed([task.id]);
  await expect(part(page, "Brief")).toContainText("r3, not approved yet");
  await dock(page).getByRole("button", { name: "Save as a new revision" }).click();
  await expect(page.getByText("r2, not the newest")).toBeVisible();
  await page.goto(`${orchard.url}#/settings/appearance`);
  await expect(page.getByRole("radio", { name: "Dark" })).toBeVisible();
  await page.goto(`${orchard.url}#/tasks/t-guide?show=design`);
  await expect(news(page)).toContainText("the revision, which was r2 when you switched something here");
  await expect(box(approve(page), "Rollout")).not.toBeChecked();
  await expect(box(approve(page), "Rollout")).toBeDisabled();
  await expect(dock(page).getByRole("button", { name: /^Approve/ }).first()).toBeDisabled();
  expect(taps(orchard)).toEqual([]);
});

test("an own save whose answer never came keeps what they switched, once the page shows it", async ({ page, orchard }) => {
  const task = await losesTheirSave(page, orchard);
  orchard.mock.changed([task.id]);
  await expect(part(page, "Brief")).toContainText("r2, not approved yet");
  await page.getByRole("textbox", { name: "Brief" }).fill(`${MINE} And more.`);
  await expect(page.getByRole("heading", { name: "Editing r2" })).toBeVisible();
  await dock(page).getByRole("button", { name: "Discard my edit" }).click();
  await dock(page).getByRole("button", { name: "Yes, throw my edit away" }).click();
  await page.getByRole("button", { name: "Read r2" }).click();
  await expect(box(approve(page), "Rollout")).not.toBeChecked();
  await expect(box(approve(page), "Rollout")).toBeEnabled();
  await expect(news(page)).toHaveCount(0);
});

test("an own save after one of somebody else does not carry past that one what they switched before it", async ({ page, orchard }) => {
  usual(orchard);
  const task = optional(orchard.mock);
  await orchard.open("tasks/t-guide?show=design");
  await box(approve(page), "Rollout").click();
  await dock(page).getByRole("button", { name: "Edit the brief" }).click();
  await page.getByRole("textbox", { name: "Brief" }).fill(MINE);
  orchard.mock.addRevision(task, "Show it in the export.", "Sam");
  orchard.mock.changed([task.id]);
  await page.getByRole("button", { name: "I included what I need. Save mine after r2" }).click();
  await news(page).getByRole("button", { name: "I read what changed" }).click();
  await dock(page).getByRole("button", { name: "Save as a new revision" }).click();
  await expect(news(page)).toContainText("the revision, which was r1 when you switched something here");
  await expect(box(approve(page), "Rollout")).not.toBeChecked();
  await expect(box(approve(page), "Rollout")).toBeDisabled();
  await expect(dock(page).getByRole("button", { name: /^Approve/ }).first()).toBeDisabled();
  expect(taps(orchard)).toEqual([]);
});

test("news about what can be left out stops the tap", async ({ page, orchard }) => {
  usual(orchard);
  const task = optional(orchard.mock);
  await orchard.open("tasks/t-guide?show=design");
  await expect(box(approve(page), "Rollout")).toBeChecked();
  task.optional![0]!.advice = { on: false, why: "The change is small." };
  orchard.mock.changed([task.id]);
  await expect(page.getByRole("group", { name: "What changed" })).toContainText("the optional parts of this task, or what is recommended for them");
  expect(taps(orchard)).toEqual([]);
});

test("one Rollout holds the workflow steps and then the flag's steps", async ({ page, orchard }) => {
  const task = optional(orchard.mock);
  task.plan.flag = "timer";
  await orchard.open("tasks/t-guide?show=design");
  await box(approve(page), "Log check").click();
  await (await startLater(page)).click();
  await expect(way(page)).toContainText("Switch it on");
  const rollout = way(page).getByRole("link", { name: "Rollout" });
  await expect(rollout).toHaveCount(1);
  const steps = way(page).getByRole("list", { name: "Steps of Rollout" }).getByRole("listitem");
  await expect(steps).toHaveText([/^Switch it on,/, /^Log check,/, /^Your OK,/, /^Merged,/, /^On for some people,/, /^On for everyone,/]);
  await rollout.click();
  await expect(part(page, "Rollout").getByRole("listitem")).toHaveText([/^On for some people:/, /^On for everyone:/]);
  await expect(part(page, "Rollout").getByRole("heading", { name: "Rollout" })).toBeFocused();

  orchard.mock.rolls(task, { state: "asks", now: "Nobody can say who gets the flag now, so it stands still.", can: ["pause", "off", "leave"] });
  await expect(steps).toHaveText([/^Switch it on,/, /^Log check,/, /^Your OK,/, /^Merged,/, /^10%,/, /^50%,/, /^100%,/]);
  await expect(way(page).getByRole("listitem").filter({ has: page.getByRole("link", { name: "Rollout" }) })).toContainText("Needs you");
});

test("another choice leaves the flag as the owner had it, and asks nothing about it", async ({ page, orchard }) => {
  usual(orchard);
  const task = optional(orchard.mock);
  orchard.mock.plans(task);
  await orchard.open("tasks/t-guide?show=design");
  await expect(approve(page).getByRole("checkbox", { name: "Let Orchard move this flag by this schedule" })).toBeChecked();
  await dock(page).getByRole("button", { name: "Approve and start with Codex" }).click();
  await expect(way(page)).toContainText("Switch it on");
  await page.goto(page.url().replace(/#.*/, "#/tasks/t-guide?show=design"));
  await left(page).getByRole("button", { name: "Change this" }).click();
  await expect(approve(page)).toContainText("What you agreed to for the flag stays as it is. You can change that under Rollout.");
  // Somebody left it alone in another window, so there is something to say yes to. That is not asked for here.
  orchard.mock.plans(task);
  orchard.mock.changed([task.id]);
  await expect(part(page, "Rollout").getByRole("button", { name: "Let Orchard move it" })).toBeVisible();
  await expect(approve(page)).not.toContainText("stays as it is");
  await expect(approve(page).getByRole("checkbox", { name: /Let Orchard move/ })).toHaveCount(0);
  await box(approve(page), "Log check").click();
  await audit(page);
  await dock(page).getByRole("button", { name: /^Approve/ }).first().click();
  await expect.poll(() => taps(orchard).length).toBe(2);
  const [first, second] = taps(orchard);
  expect(first).toMatchObject({ rollouts: [{ shown: "k1 k2" }] });
  expect(second).toMatchObject({ optional: [{ on: true }, { on: true }] });
  expect(second).not.toHaveProperty("rollouts");
});

test("news beside another choice leaves the words in the bar readable", async ({ page, orchard }) => {
  usual(orchard);
  const task = optional(orchard.mock);
  await orchard.open("tasks/t-guide?show=design");
  await dock(page).getByRole("button", { name: "Approve and start with Codex" }).click();
  await expect(way(page)).toContainText("Switch it on");
  await page.goto(page.url().replace(/#.*/, "#/tasks/t-guide?show=design"));
  await left(page).getByRole("button", { name: "Change this" }).click();
  await box(approve(page), "Log check").click();
  task.optional![0]!.advice = { on: false, why: "The change is small." };
  orchard.mock.changed([task.id]);
  await expect(dock(page)).toContainText("Changed while you were here:");
  const words = dock(page).locator("[data-slot=decide] p:visible").filter({ hasText: /^(Brief r|Then )/ });
  await expect(words.first()).toBeVisible();
  for (const one of await words.all()) expect((await one.boundingBox())!.width).toBeGreaterThan(100);
  await audit(page);
});

test("in a list of the Lead each task has its own switches, and nothing that is off starts", async ({ page, orchard }) => {
  usual(orchard);
  optional(orchard.mock);
  orchard.mock.proposes();
  await orchard.open("projects/prj-orchard/proposal");
  const line = (name: string) => page.getByRole("region", { name, exact: true });
  const [format, kept, draft] = [line("Write a month as CSV"), line("Name the kept edits in the export"), line("Export button")];
  await expect(box(kept, "Rollout")).toBeChecked();
  await expect(kept).toContainText(/Starts with.*Codex/);
  // Accepting the list does not approve this one's brief.
  await expect(draft.getByRole("checkbox")).toHaveCount(0);
  // The Lead named the phases that start here, and another one that the owner switches on is not among them.
  await expect(format).toContainText(/Only Build and Review start by themselves, with.*Codex/);
  await kept.getByText(/^[^:]+: Build \(/).click();
  await expect(kept).toContainText("Switch it on may change files");
  await box(kept, "Rollout").click();
  await expect(kept).not.toContainText("Switch it on");
  await expect(box(format, "Rollout")).toBeChecked();
  await expect(page.getByRole("group", { name: "What changed" })).toHaveCount(0);
  await audit(page);
  await page.getByRole("button", { name: "Accept and start when ready" }).click();
  await expect(page.getByText("Accepted", { exact: true })).toBeVisible();
  expect(taps(orchard)).toMatchObject([{ optional: [{ key: "format", chosen: [{ on: true }, { on: false }] }, { key: "kept", chosen: [{ on: false }, { on: false }] }] }]);
  await expect(page.getByText("You let Build and Review start by themselves with Codex.")).toHaveCount(2);
  const made = (title: string) => orchard.mock.world.tasks.find((task) => task.title === title)!.phaseDetails.map(({ name }) => name);
  expect(made("Write a month as CSV")).toEqual(["Build", "Review", "Switch it on"]);
  expect(made("Name the kept edits in the export")).toEqual(["Build", "Review"]);
});

test("a task that is left out of the Lead's list says nothing about its phases, and has its switches again when it comes back", async ({ page, orchard }) => {
  usual(orchard);
  optional(orchard.mock);
  orchard.mock.proposes();
  await orchard.open("projects/prj-orchard/proposal");
  const kept = page.getByRole("region", { name: "Name the kept edits in the export", exact: true });
  await box(kept, "Rollout").click();
  await kept.getByRole("button", { name: "Leave it out" }).click();
  await expect(kept.getByRole("checkbox")).toHaveCount(0);
  await kept.getByRole("button", { name: "Take it back" }).click();
  await expect(box(kept, "Rollout")).not.toBeChecked();
  await kept.getByRole("button", { name: "Leave it out" }).click();
  await page.getByRole("button", { name: /^Accept/ }).click();
  await expect(page.getByText("Accepted", { exact: true })).toBeVisible();
  const [tap] = taps(orchard) as { leaves: string[]; optional: { key: string }[] }[];
  expect(tap!.leaves).toEqual(["kept"]);
  expect(tap!.optional.map(({ key }) => key)).toEqual(["format"]);
});

test("a list sends a step as off where the page shows it so, because its phase is off", async ({ page, orchard }) => {
  usual(orchard);
  optional(orchard.mock);
  orchard.mock.parts.of.set(orchard.mock.world.packs[0]!.workflows[0]!.id, PARTS.map((one) => ({ ...one, advice: { on: true, why: "It is worth it." } })));
  orchard.mock.proposes();
  await orchard.open("projects/prj-orchard/proposal");
  const kept = page.getByRole("region", { name: "Name the kept edits in the export", exact: true });
  await expect(box(kept, "Log check")).toBeChecked();
  await box(kept, "Rollout").click();
  await expect(box(kept, "Log check")).not.toBeChecked();
  await page.getByRole("button", { name: "Accept and start when ready" }).click();
  await expect(page.getByText("Accepted", { exact: true })).toBeVisible();
  expect(taps(orchard)).toMatchObject([{ optional: [{ key: "format", chosen: [{ on: true }, { on: true }] }, { key: "kept", chosen: [{ on: false }, { on: false }] }] }]);
});

test("the page of a workflow says what is off, and when it is worth having", async ({ page, orchard }) => {
  optional(orchard.mock);
  await orchard.open("packs");
  const row = page.getByRole("link", { name: /^Build and review/ });
  await expect(row).toContainText("Rollout, optional, 2 steps");
  await row.click();
  const phases = page.getByRole("list", { name: "Phases of Build and review" });
  await expect(phases.getByRole("link", { name: /^Rollout/ })).toHaveText("RolloutOptional");
  await expect(phases.getByRole("link", { name: /^Build$/ })).toHaveCount(1);
  await expect(phases.getByRole("link", { name: /^Log check/ })).toHaveText("Log checkOptional · New agent · Reads only");
  await phases.getByRole("link", { name: /^Rollout/ }).click();
  if (test.info().project.name !== "phone") {
    // Beside the open panel there is still room for its lanes on a usual wide screen.
    await page.setViewportSize({ width: 1440, height: 900 });
    await expect(page.getByRole("complementary", { name: "A part of a workflow" })).toBeVisible();
    await expect.poll(() => phases.locator(":scope > li").evaluateAll((all) => new Set(all.map((one) => one.getBoundingClientRect().top)).size)).toBe(1);
  }
  const off = "Off until you switch it on for a task.";
  await expect(page.getByText(`${off} “When members get the change behind a feature flag.”`)).toBeVisible();
  await phases.getByRole("link", { name: /^Log check/ }).click();
  await expect(page.getByText(`${off} “When a mistake would only show in the logs.”`)).toBeVisible();
  await expect(page.getByText("Its phase Rollout is off until you switch it on for a task. This step needs both.")).toBeVisible();
  // The step before it may be the last one that changes files, and that depends on what the owner switches on.
  await phases.getByRole("link", { name: /^Build(?=.*agent)/ }).click();
  await expect(page.getByText("unless you switch on a later step that changes files")).toBeVisible();
  await audit(page);
});

for (const when of ["before launch", "while reading"] as const) test(`a missing reviewer leads back to the one approval without changing it, ${when}`, async ({ page, orchard }) => {
  const names = ["Code", "Tests"];
  const steps = names.map((name) => step(name, "Review", true, { optional: true, parallel: true, review: true }));
  const task = optional(orchard.mock, [step("Build", "Build", false), ...steps],
    names.map((name) => ({ part: "step", name, on: true, reviewGroup: "Review", worth: "Check " + name, may: "Read only." })));
  const at = new Date().toISOString();
  task.design.publication = { number: 1, revision: 1, by: "Drew", at };
  for (const phase of task.phaseDetails) {
    phase.status = phase.name === "Build" ? "done" : "ready";
    delete phase.blockedBy;
  }
  const code = task.phaseDetails[1]!;
  if (when === "before launch") {
    task.startsItself = { number: 1, accountId: "acc-codex", holds: true, says: "Code starts by itself.", by: "Sam", triesUsed: 0, at,
      phaseIds: [code.id], tries: 0, stuck: "Codex has reached its limit for now." };
  } else {
    code.status = "continue";
    code.run = { ...orchard.mock.phase("t-drafts-build")[0].run!, ending: "failed", endedAt: at, atLimit: true };
  }
  orchard.mock.changed([task.id]);
  await orchard.open("tasks/t-guide");
  await expect(page.getByRole("list", { name: "Reviewers", exact: true })).toContainText("Code · Missing");
  await page.getByRole("button", { name: "Change reviewers" }).click();
  await expect(approve(page).getByRole("checkbox", { name: "Include Code reviewer" })).toBeChecked();
  await approve(page).getByRole("checkbox", { name: "Include Code reviewer" }).click();
  await expect(approve(page).getByRole("checkbox", { name: "Include Tests reviewer" })).toBeDisabled();
  expect(taps(orchard)).toHaveLength(0);
  await (await startLater(page)).click();
  await expect(way(page)).not.toContainText("Code");
  expect(taps(orchard)).toMatchObject([{ optional: [{ name: "Code", on: false }, { name: "Tests", on: true }] }]);
});

for (const elsewhere of [false, true]) test(elsewhere ? "a new effect after switching off the remaining steps must be read first" : "switching off the remaining steps shows what the earlier result will do", async ({ page, orchard }) => {
  const task = optional(orchard.mock);
  task.design.publication = { number: 1, revision: 1, by: "Drew", at: new Date().toISOString() };
  orchard.mock.parts.choose(task, [{ part: "phase", name: "Rollout", on: true }, { part: "step", name: "Log check", on: true }]);
  task.phaseDetails.forEach((phase, i) => (phase.status = i < 3 ? "done" : "ready"));
  const last = task.phaseDetails[2]!;
  last.result = structuredClone(orchard.mock.task("t-index").phaseDetails[0]!.result!);
  const effect = { fact: { kind: "open" as const, target: "tide/timer", later: false, then: [] }, says: "Can open a pull request in tide/timer." };
  task.afterEnding = { endsWith: last.result.id, accept: [effect], onlyAccept: [], send: [], sendDraft: [], hasWork: false, nothing: "" };
  await orchard.open("tasks/t-guide?show=design");
  await left(page).getByRole("button", { name: "Change this" }).click();
  await expect(dock(page)).not.toContainText(effect.says);
  await box(approve(page), "Log check").click();
  await expect(dock(page).getByRole("list", { name: "After you approve" })).toContainText(effect.says);
  await expect(news(page)).toHaveCount(0);
  const changed = { ...effect, fact: { ...effect.fact, kind: "draft" as const }, says: "Can open a draft in tide/timer." };
  if (elsewhere) {
    task.afterEnding.accept = [changed];
    orchard.mock.changed([task.id]);
    await expect(news(page)).toContainText("what approving does");
    const yes = dock(page).getByRole("button", { name: /^Approve/ }).first();
    await expect(yes).toBeDisabled();
    expect(taps(orchard)).toEqual([]);
    await news(page).getByRole("button", { name: "I read what changed" }).click();
    await expect(dock(page).getByRole("list", { name: "After you approve" })).toContainText(changed.says);
  }
  await dock(page).getByRole("button", { name: /^Approve/ }).first().click();
  await expect.poll(() => taps(orchard)).toMatchObject([{ effects: [elsewhere ? changed.fact : effect.fact], optional: [{ on: true }, { on: false }] }]);
});

test("switching off the report uses the review accepted last even if listed first", async ({ page, orchard }) => {
  const names = ["Code", "Tests"];
  const reviewers = names.map((name) => step(name, "Review", true, { optional: true, parallel: true, review: true }));
  const task = optional(orchard.mock, [step("Build", "Build", false), ...reviewers, step("Report", "Later", true, { optional: true })],
    [...names.map((name) => ({ part: "step" as const, name, on: true, reviewGroup: "Review", worth: "Check " + name, may: "Read only." })),
      { part: "step", name: "Report", on: true, worth: "Sum up.", may: "Read only." }]);
  task.design.publication = { number: 1, revision: 1, by: "Sam", at: new Date().toISOString() };
  for (const phase of task.phaseDetails) {
    phase.status = phase.name === "Report" ? "ready" : "done";
    if (phase.status === "done") phase.result = { ...structuredClone(orchard.mock.task("t-index").phaseDetails[0]!.result!), id: phase.id + "-result" };
  }
  const effect = { fact: { kind: "open" as const, target: "tide/timer", later: false, then: [] }, says: "Can open a pull request in tide/timer." };
  task.afterEnding = { endsWith: task.phaseDetails[1]!.result!.id, accept: [effect], onlyAccept: [], send: [], sendDraft: [], hasWork: false, nothing: "" };
  await orchard.open("tasks/t-guide?show=design");
  await left(page).getByRole("button", { name: "Change this" }).click();
  await expect(dock(page)).not.toContainText(effect.says);
  await box(approve(page), "Report").click();
  await expect(dock(page).getByRole("list", { name: "After you approve" })).toContainText(effect.says);
  await dock(page).getByRole("button", { name: /^Approve/ }).first().click();
  await expect.poll(() => taps(orchard)).toMatchObject([{ effects: [effect.fact] }]);
});

test("approving the new design shows its flag even while the earlier work has another one", async ({ page, orchard }) => {
  const task = optional(orchard.mock);
  task.design.publication = { number: 1, revision: 1, by: "Drew", at: new Date().toISOString() };
  orchard.mock.parts.choose(task, [{ part: "phase", name: "Rollout", on: true }, { part: "step", name: "Log check", on: true }]);
  task.phaseDetails.forEach((phase, i) => (phase.status = i < 3 ? "done" : "ready"));
  const last = task.phaseDetails[2]!;
  last.result = structuredClone(orchard.mock.task("t-index").phaseDetails[0]!.result!);
  orchard.mock.addRevision(task, task.design.latest.text + "\nAnother flag.", "Sam");
  const after = (target: string, says: string) => {
    const effects = [{ fact: { kind: "exposure" as const, target, later: false, then: [] }, says }];
    return { endsWith: last.result!.id, accept: effects, onlyAccept: effects, send: [], sendDraft: [], hasWork: false, nothing: "" };
  };
  task.afterEnding = after("old", "Off for everyone.");
  task.afterApproval = after("new", "“People in Europe”");
  await orchard.open("tasks/t-guide?show=design");
  await box(approve(page), "Log check").click();
  await expect(dock(page)).toContainText("People in Europe");
  await expect(dock(page)).not.toContainText("Off for everyone.");
  await dock(page).getByRole("button", { name: /^Approve/ }).first().click();
  await expect.poll(() => taps(orchard)).toMatchObject([{ effects: [{ target: "new" }] }]);
});
