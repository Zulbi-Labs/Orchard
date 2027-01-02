// Guards tap, data: what a tap at the Lead sends, stops and starts, and that no words are lost
import type { Page } from "@playwright/test";
import { asksFor, audit, chosen, expect, holdRequest, picker, rested, sidebar, takeRow, takes, tapRow, test, type Orchard, SEND, tray } from "./orchard.ts";

// The Lead answers in the panel that every page shares: what a message is about, and how one starts fresh with a new one.

const phone = () => test.info().project.name === "phone";
const TALK = "/api/projects/prj-orchard/lead/messages";
const LEAD = "/api/projects/prj-orchard/lead";
const LATE = "Task: Refuse late saves from a stopped worker";
const field = (page: Page) => page.getByRole("textbox", { name: "Write to the Lead" });
const send = (page: Page) => page.getByRole("button", { name: SEND });
const panel = (page: Page) => page.getByRole("complementary", { name: "The Lead" });
const talk = (page: Page) => page.getByRole("log", { name: "What you and the Lead wrote" });
const fresh = (page: Page) => page.getByRole("button", { name: "Start fresh", exact: true }).and(page.locator("[aria-haspopup=dialog]"));
/** What it asks first. */
const asksFirst = (page: Page) => page.getByRole("dialog", { name: "Start fresh with a new Lead?" });
const begin = (page: Page) => asksFirst(page).getByRole("button", { name: "Start fresh", exact: true });
/** What stands above the field of what the message is about. */
const chip = (page: Page) => page.locator("#to-lead-about");
const drop = (page: Page) => page.getByRole("button", { name: "Do not send what it is about" });
const line = (page: Page, name = "A new Lead began") => talk(page).getByRole("group", { name });
/** What the page asks before it saves another Lead. */
const asks = (page: Page) => page.getByRole("dialog", { name: /^(Make .* the Lead|Change the (model|effort) of the Lead|Go on without a Lead)\?$/ });
// A click can scroll the question away from its sticky button between press and release.
// Wait for the guard and the question to settle, then tap once without scrolling.
async function confirmLead(page: Page, name: string) {
  const button = asks(page).getByRole("button", { name });
  await rested(button);
  await tapRow(button);
}
const last = (orchard: Orchard) => orchard.sent().at(-1)!;
/** The Lead rests, and its last run is over. */
const rests = ({ mock }: Orchard) => {
  const lead = mock.project("prj-orchard").lead!;
  lead.status = "idle";
  Object.assign(lead.run!, { ending: "finished", endedAt: new Date().toISOString() });
};
/** Opens the Lead from the task, as one does there. */
async function fromTask(page: Page): Promise<void> {
  if (!phone()) return page.locator("#bar-end").getByRole("link", { name: /^Lead\b/ }).click();
  await page.getByRole("button", { name: "More about this task" }).click();
  await tapRow(page.getByRole("menuitem", { name: "Ask the Lead" }));
  await expect(page.getByRole("menu")).toHaveCount(0);
}

test("the Lead opens from a task with what it is about, and gets the very same words", async ({ page, orchard }) => {
  await orchard.open("tasks/t-late");
  await fromTask(page);
  await expect(page).toHaveURL(/#\/tasks\/t-late\?panel=lead\.prj-orchard\.task\.t-late$/);
  // On a phone the keys would hide what was said.
  await expect(phone() ? page.locator("h1").filter({ visible: true }) : field(page)).toBeFocused();
  await expect(chip(page)).toHaveText(`About ${LATE}`);
  await audit(page);
  await field(page).fill("Is this still needed?");
  await expect(send(page)).toHaveAccessibleDescription(new RegExp(`About ${LATE}`));
  // Its address says it too. The browser asks before it forgets words.
  await page.reload();
  await expect(chip(page)).toContainText(LATE);
  await field(page).fill("Is this still needed?");
  expect(orchard.sent()).toEqual([]);
  await send(page).click();
  const about = tray(page).getByRole("group", { name: "You" }).getByRole("link", { name: /^Task .*: Refuse late saves from a stopped worker$/ });
  await expect(about).toBeVisible();
  await expect(tray(page).getByRole("group", { name: "You" })).toContainText(/About\s+[A-Z]+-\d+/);
  expect(last(orchard)).toMatchObject({ path: TALK, body: { text: "Is this still needed?", about: { kind: "task", taskId: "t-late", says: LATE } } });
  // The next message is about nothing, unless one opens it from there once more.
  await expect(chip(page)).toHaveCount(0);
  await expect(page).toHaveURL(/#\/tasks\/t-late\?panel=lead\.prj-orchard$/);
  await expect(field(page)).toBeFocused();
  await about.click();
  await expect(page).toHaveURL(/#\/tasks\/t-late$/);
});

test("the owner takes away what a message is about, and keeps their words and the panel", async ({ page, orchard }) => {
  await orchard.open("tasks/t-late");
  await fromTask(page);
  await field(page).fill("How are you?");
  await drop(page).click();
  await expect(chip(page)).toHaveCount(0);
  await expect(field(page)).toHaveValue("How are you?");
  await expect(field(page)).toBeFocused();
  await send(page).click();
  await expect(field(page)).toHaveValue("");
  expect(last(orchard).body).not.toHaveProperty("about");
  // Closing it leads to the task, and to nothing in between.
  await page.getByRole("button", { name: "Close the panel" }).click();
  await expect(page).toHaveURL(/#\/tasks\/t-late$/);
  await expect(page.locator("h1")).toHaveText("Refuse late saves from a stopped worker");
  await expect(field(page)).toHaveCount(0);
});

test("a question and a result lead to the Lead with their own words, and that decides nothing", async ({ page, orchard }) => {
  const { mock } = orchard;
  const [question] = mock.task("t-aside").requests.filter(({ id }) => id === "req-keep");
  await orchard.open("tasks/t-aside?question=req-keep");
  await page.getByRole("link", { name: "Talk to the Lead about it" }).first().click();
  await expect(chip(page)).toHaveText(`About Question: ${question!.ask}`);
  await field(page).fill("What do you think?");
  await send(page).click();
  await expect(field(page)).toHaveValue("");
  expect(last(orchard).body).toMatchObject({ about: { kind: "question", taskId: "t-aside", id: "req-keep", says: `Question: ${question!.ask}` } });
  expect(mock.task("t-aside").requests.find(({ id }) => id === "req-keep")!.state).toBe(question!.state);
  await page.goto(`${orchard.url}#/tasks/t-late`);
  await page.getByRole("link", { name: "Talk to the Lead about it" }).filter({ visible: true }).first().click();
  await expect(page).toHaveURL(/panel=lead\.prj-orchard\.result\.t-late\.res-late$/);
  await expect(chip(page)).toHaveText("About Result of Build: Refuse late saves from a stopped worker");
  // Beside Home the same decision leads there too, to its task.
  await page.goto(`${orchard.url}#/home?panel=phase.t-late.t-late-build`);
  await page.getByRole("link", { name: "Talk to the Lead about it" }).filter({ visible: true }).first().click();
  await expect(page).toHaveURL(/#\/tasks\/t-late\?panel=lead\.prj-orchard\.result\.t-late\.res-late$/);
  expect(orchard.sent()).toHaveLength(1);
});

test("what a message is about can change or go while one writes, and nobody sends the old words", async ({ page, orchard }) => {
  const { mock } = orchard;
  rests(orchard);
  await orchard.open("tasks/t-late");
  await fromTask(page);
  await field(page).fill("Is this still needed?");
  const renamed = () => { mock.task("t-late").title = "Refuse every late save"; };
  renamed();
  mock.changed(["t-late"]);
  await expect(chip(page)).toHaveText("About Task: Refuse every late save");
  await page.getByRole("button", { name: "I read what changed" }).click();
  // It was opened from a question that is gone.
  await page.goto(`${orchard.url}#/tasks/t-late?panel=lead.prj-orchard.question.t-late.req-gone`);
  await expect(page.getByText("What you opened this from is not there any more, so the Lead gets only your words.")).toBeVisible();
  await expect(chip(page)).toHaveCount(0);
  await expect(field(page)).toHaveValue("Is this still needed?");
  expect(orchard.sent()).toEqual([]);
});

test("what a message is about goes while one writes, and only the owner's own tap sends the rest", async ({ page, orchard }) => {
  const { mock } = orchard;
  await orchard.open("tasks/t-late?panel=lead.prj-orchard.result.t-late.res-late");
  await expect(chip(page)).toContainText("Result of Build");
  await field(page).fill("Is this good enough?");
  mock.task("t-late").phaseDetails.find(({ result }) => result?.id === "res-late")!.result!.id = "res-later";
  mock.changed(["t-late"]);
  await expect(page.getByText("What you opened this from is not there any more, so the Lead gets only your words.")).toBeVisible();
  if (!phone()) await field(page).press("Enter");
  await expect(send(page)).toHaveAttribute("aria-disabled", "true");
  expect(orchard.sent()).toEqual([]);
  // The task beside it asks about its own result.
  await page.getByRole("region", { name: "Write to the Lead" }).getByRole("button", { name: "I read what changed" }).click();
  await send(page).click();
  await expect(field(page)).toHaveValue("");
  expect(last(orchard).body).toMatchObject({ text: "Is this good enough?" });
  expect(last(orchard).body).not.toHaveProperty("about");
  // The next one is about nothing, so there is nothing more to say of it.
  await expect(page.getByText("What you opened this from is not there any more")).toHaveCount(0);
});

test("a message on its way takes nothing from what was opened since", async ({ page, orchard }) => {
  const { mock } = orchard;
  await orchard.open("projects/prj-orchard");
  await page.getByRole("textbox", { name: "Ask the Lead of Orchard" }).fill("How are you?");
  const pendingChange = mock.holdChange();
  await send(page).click();
  await pendingChange.asked;
  await expect.poll(() => orchard.sent().length).toBe(1);
  await page.goto(`${orchard.url}#/tasks/t-late?panel=lead.prj-orchard.task.t-late`);
  pendingChange.release();
  await expect(tray(page)).toContainText("How are you?");
  await expect(field(page)).toHaveValue("");
  await expect(field(page)).toBeEnabled();
  await expect(chip(page)).toHaveText(`About ${LATE}`);
  await expect(page).toHaveURL(/#\/tasks\/t-late\?panel=lead\.prj-orchard\.task\.t-late$/);
});

test("words that did not arrive keep what they were about, wherever one takes them back", async ({ page, orchard }) => {
  const { mock } = orchard;
  await orchard.open("tasks/t-late?panel=lead.prj-orchard.task.t-late");
  const lost = async () => {
    await field(page).fill("Is this still needed?");
    mock.leavesAtTap = true;
    await send(page).click();
    await expect(page.getByRole("alert")).toContainText("not known whether this happened");
    mock.up = true;
    await expect(page.getByText("It is not known whether this arrived.")).toBeVisible();
  };
  await lost();
  await page.goto(`${orchard.url}#/projects/prj-orchard?panel=lead.prj-orchard`);
  await page.getByRole("button", { name: "Change it" }).click();
  await expect(drop(page)).toBeVisible();
  await expect(chip(page)).toHaveText(`About ${LATE}`);
  await expect(field(page)).toHaveValue("Is this still needed?");
  // From the field below the page they lead to the panel, which shows it.
  await lost();
  await page.goto(`${orchard.url}#/projects/prj-orchard`);
  // The page says once more that no answer came, and that covers no field.
  await expect(page.getByRole("alert")).toContainText("not known whether this happened");
  await page.getByRole("button", { name: "Change it" }).click();
  await expect(page).toHaveURL(/#\/projects\/prj-orchard\?panel=lead\.prj-orchard\.task\.t-late$/);
  await expect(chip(page)).toHaveText(`About ${LATE}`);
  await expect(field(page)).toHaveValue("Is this still needed?");
  // Also from there while nobody can read what the Lead and the owner wrote.
  await lost();
  await page.route(`**${TALK}`, (route) => (route.request().method() === "GET" ? route.fulfill({ status: 403, json: { error: "forbidden", message: "Not for this session." } }) : route.fallback()));
  await page.goto(`${orchard.url}#/projects/prj-orchard`);
  mock.changed([], ["prj-orchard"]);
  await expect(page.getByText("Not for this session.")).toBeVisible();
  await page.getByRole("button", { name: "Change it" }).click();
  await expect(page).toHaveURL(/#\/projects\/prj-orchard\?panel=lead\.prj-orchard\.task\.t-late$/);
  await page.unroute(`**${TALK}`);
  mock.changed([], ["prj-orchard"]);
  await expect(chip(page)).toHaveText(`About ${LATE}`);
  await expect(field(page)).toHaveValue("Is this still needed?");
});

test("a message that may have arrived goes out again with what it was about, whatever was opened since", async ({ page, orchard }) => {
  const { mock } = orchard;
  await orchard.open("tasks/t-late");
  await fromTask(page);
  await field(page).fill("Is this still needed?");
  mock.leavesAtTap = true;
  await send(page).click();
  await expect(page.getByRole("alert")).toContainText("not known whether this happened");
  mock.up = true;
  await expect(page.getByText("It is not known whether this arrived.")).toBeVisible();
  await expect(drop(page)).toHaveCount(0);
  await page.goto(`${orchard.url}#/tasks/t-aside?panel=lead.prj-orchard.task.t-aside`);
  await expect(chip(page)).toHaveText(`About ${LATE}`);
  await send(page).click();
  await expect(field(page)).toHaveValue("");
  expect(last(orchard).body).toMatchObject({ text: "Is this still needed?", about: { taskId: "t-late", says: LATE } });
  // What was opened since was not sent, so it is there for the next one.
  await expect(chip(page)).toHaveText("About " + `Task: ${mock.task("t-aside").title}`);
});

test("nobody asks the Lead about what a review of somebody else's work says", async ({ page, orchard }) => {
  const { mock } = orchard;
  const task = mock.task("t-aside");
  task.review = {
    host: "github.com", id: { scope: "sam/timer", name: "7" }, version: "a41f09c2be70", base: "77d0e1b4c9aa", link: "https://github.com/sam/timer/pull/7", readAt: new Date().toISOString(), whose: "others_copy", checks: [],
  };
  await orchard.open("tasks/t-aside?question=req-keep");
  await expect(page.locator("h1")).toHaveText(task.title);
  await expect(page.getByRole("link", { name: "Talk to the Lead about it" })).toHaveCount(0);
  await page.goto(`${orchard.url}#/tasks/t-aside?panel=lead.prj-orchard.question.t-aside.req-keep`);
  await expect(field(page)).toBeVisible();
  await expect(chip(page)).toHaveCount(0);
});

test("starting fresh asks first and says what the new Lead forgets, then a line says so, and nothing starts", async ({ page, orchard }) => {
  const { mock } = orchard;
  rests(orchard);
  await orchard.open("projects/prj-orchard?panel=lead.prj-orchard");
  await field(page).fill("Begin with the logs.");
  await fresh(page).click();
  await expect(asksFirst(page)).toContainText("It reads the project again. What was said here stays for you to read, but the new Lead does not remember it.");
  await expect(asksFirst(page)).not.toContainText("at work");
  await audit(page);
  await asksFirst(page).getByRole("button", { name: "Cancel" }).click();
  await expect(asksFirst(page)).toHaveCount(0);
  await expect(fresh(page)).toBeFocused();
  expect(orchard.sent()).toEqual([]);
  const refresh = holdRequest(mock, "POST", `${LEAD}/refresh`);
  await fresh(page).click();
  await begin(page).click();
  await refresh.asked;
  await expect(asksFirst(page).getByText("Sending…")).toBeVisible();
  await expect(line(page)).toHaveCount(0);
  refresh.release();
  await expect(asksFirst(page)).toHaveCount(0);
  await expect(line(page)).toHaveText(/^You started fresh at .*\. The new Lead does not remember what stands above\.$/);
  await expect(talk(page)).toContainText("The question about kept edits.");
  await expect(field(page)).toBeFocused();
  await expect(field(page)).toHaveValue("Begin with the logs.");
  await audit(page);
  expect(orchard.sent()).toEqual([expect.objectContaining({ path: "/api/projects/prj-orchard/lead/refresh", body: expect.objectContaining({ generation: 4, working: false, newest: 2 }) })]);
  expect(mock.project("prj-orchard").lead!.status).toBe("idle");
  // Once more says nothing new.
  await expect(fresh(page)).toHaveAttribute("aria-disabled", "true");
  await expect(fresh(page)).toHaveAccessibleDescription("Nothing was said since the last time.");
  await expect(send(page)).toHaveAttribute("aria-disabled", "false");
  const message = holdRequest(mock, "POST", TALK);
  await send(page).click();
  await message.asked;
  await expect(field(page)).toBeDisabled();
  message.release();
  // News can put the message in the tray before the answer clears the draft.
  await expect(field(page)).toHaveValue("");
  await expect(field(page)).toBeEnabled();
  await expect(tray(page)).toContainText("Begin with the logs.");
  await expect(page.getByRole("region", { name: "Write to the Lead" }).getByRole("button", { name: "Stop", exact: true })).toBeEnabled();
  expect(last(orchard).body).toMatchObject({ working: false, newest: 2, mark: 1 });
  await page.reload();
  await expect(line(page)).toHaveCount(1);
});

test("the menu says that a Lead at work is stopped, and every way out of it keeps the Lead", async ({ page, orchard }) => {
  const { mock } = orchard;
  const lead = () => mock.project("prj-orchard").lead!;
  await orchard.open("projects/prj-orchard?panel=lead.prj-orchard");
  await fresh(page).click();
  const ask = asksFirst(page);
  await expect(ask).toContainText("The Lead is at work, and this stops it now.");
  await audit(page);
  // It hangs on its button, and nothing in the middle of the page takes the rest away.
  const [button, menu] = [await fresh(page).boundingBox(), await ask.boundingBox()];
  expect(menu!.y - (button!.y + button!.height)).toBeLessThan(10);
  const ways = [
    () => ask.getByRole("button", { name: "Cancel" }).click(),
    () => page.keyboard.press("Escape"),
    () => page.mouse.click(menu!.x + 20, menu!.y + menu!.height + 20),
  ];
  for (const [n, keep] of ways.entries()) {
    if (n) await fresh(page).click();
    await expect(ask).toBeVisible();
    await keep();
    await expect(ask).toHaveCount(0);
    await expect(fresh(page)).toBeFocused();
    await expect(talk(page)).toBeVisible();
  }
  // Whoever goes on writing beside it stays in their field.
  await fresh(page).click();
  await expect(ask).toBeVisible();
  await field(page).click();
  await expect(ask).toHaveCount(0);
  await expect(field(page)).toBeFocused();
  expect(orchard.sent()).toEqual([]);
  expect(lead().status).toBe("working");
  await fresh(page).click();
  await begin(page).click();
  await expect(ask).toHaveCount(0);
  await expect(line(page)).toBeVisible();
  await expect(field(page)).toBeFocused();
  expect(orchard.sent()).toEqual([expect.objectContaining({ body: expect.objectContaining({ generation: 4, working: true, newest: 2 }) })]);
  expect(lead().status).toBe("stopped");
});

test("the Lead that ends while the owner reads the question is no Lead to stop any more", async ({ page, orchard }) => {
  const { mock } = orchard;
  await orchard.open("projects/prj-orchard?panel=lead.prj-orchard");
  await fresh(page).click();
  const stop = begin(page);
  await expect(stop).toBeEnabled();
  rests(orchard);
  mock.changed([], ["prj-orchard"]);
  await expect(page.getByRole("dialog").getByText(/whether the Lead is at work/)).toBeVisible();
  await expect(stop).toHaveAttribute("aria-disabled", "true");
  expect(orchard.sent()).toEqual([]);
});

test("another run of the Lead is not stopped by a yes that was meant for the last one", async ({ page, orchard }) => {
  const { mock } = orchard;
  await orchard.open("projects/prj-orchard?panel=lead.prj-orchard");
  await fresh(page).click();
  const stop = begin(page);
  await expect(stop).toBeEnabled();
  mock.project("prj-orchard").lead!.run!.generation += 1;
  mock.changed([], ["prj-orchard"]);
  await expect(page.getByRole("dialog").getByText(/which run of the Lead this is/)).toBeVisible();
  await expect(stop).toHaveAttribute("aria-disabled", "true");
  expect(orchard.sent()).toEqual([]);
});

test("a Lead to whom nobody wrote has nothing to forget", async ({ page, orchard }) => {
  await orchard.open("projects/prj-pack?panel=lead.prj-pack");
  await expect(fresh(page)).toHaveAttribute("aria-disabled", "true");
  await expect(fresh(page)).toHaveAccessibleDescription("Nothing was said yet.");
});

test("the owner chooses another Lead where they write to it, and a line says from whom to whom", async ({ page, orchard }) => {
  const { mock } = orchard;
  rests(orchard);
  await orchard.open("projects/prj-orchard?panel=lead.prj-orchard");
  await field(page).fill("Begin with the logs.");
  const who = page.getByRole("button", { name: /^Who answers: Codex/ });
  const list = page.getByRole("dialog", { name: "Who answers" });
  // Escape or a click beside it closes it, and the button has the focus again.
  // On a phone the list and the bar at the top can cover the whole beginning of the conversation, so the tap goes right above the list.
  const above = async () => {
    // It opens small, and grows to its place.
    const box = () => list.boundingBox().then((it) => JSON.stringify(it));
    await expect(list.getByRole("button", { name: /^All models \(/ })).toBeVisible();
    await expect.poll(async () => { const was = await box(); await page.waitForTimeout(150); return was === await box(); }).toBe(true);
    const { x, y } = (await list.boundingBox())!;
    expect(y, "the list is above its button").toBeLessThan((await who.boundingBox())!.y);
    // Whatever can have the focus there, such as a tab or a line that unfolds, takes it itself.
    const free = await page.evaluate(([from, to, y]) => {
      for (let at = from!; at < to!; at += 4) if (document.elementFromPoint(at, y!)?.closest("a, button, summary, input, textarea, [tabindex='0']") === null) return at;
      return undefined;
    }, [x + 2, x + (await list.boundingBox())!.width, y - 6]);
    expect(free, "there is room for a tap beside it").toBeDefined();
    await page.mouse.click(free!, y - 6);
  };
  for (const close of [() => page.keyboard.press("Escape"), above]) {
    await who.click();
    await expect(list).toBeVisible();
    await close();
    await expect(list).toHaveCount(0);
    await expect(who).toBeFocused();
  }
  // Another plan pays, so that is asked first. Until then nothing is saved, and the button says who it is now.
  await takes(page, "Claude Code");
  await expect(asks(page)).toContainText("Make Claude Code the Lead?");
  await expect(asks(page)).toContainText("Claude plan");
  await expect(who).toBeVisible();
  await audit(page);
  expect(orchard.sent()).toEqual([]);
  await asks(page).getByRole("button", { name: "Cancel" }).click();
  await expect(asks(page)).toHaveCount(0);
  await expect(who).toBeFocused();
  expect(orchard.sent()).toEqual([]);
  await takes(page, "Claude Code");
  await confirmLead(page, "Change the Lead");
  await expect(asks(page)).toHaveCount(0);
  await expect(page.getByRole("button", { name: /^Who answers: Claude Code/ })).toBeFocused();
  // Both take what their tool chooses, so in sight only their names tell them apart.
  for (const name of ["Codex", "Claude Code"]) await expect(line(page, "The Lead was changed").getByText(name, { exact: true })).not.toHaveClass(/sr-only/);
  await expect(line(page, "The Lead was changed")).toHaveText(/^You changed the Lead at .*, from .*Codex.* to .*Claude Code.*\.$/);
  await expect(field(page)).toHaveValue("Begin with the logs.");
  expect(orchard.sent().map(({ path }) => path)).toEqual(["/api/projects/prj-orchard/lead"]);
  expect(mock.project("prj-orchard").lead!.status).toBe("idle");
});

test("another model of the same plan is taken with one tap, and what may start by itself stays as it was", async ({ page, orchard }) => {
  const { mock } = orchard;
  rests(orchard);
  for (const startsItself of [false, true]) {
    const lead = mock.project("prj-orchard").lead!;
    Object.assign(lead, { startsItself });
    delete lead.asks;
    mock.changed([], ["prj-orchard"]);
    await orchard.open("projects/prj-orchard?panel=lead.prj-orchard");
    const had = orchard.sent().length;
    await field(page).fill("Begin with the logs.");
    await asksFor(page, "GPT Large");
    await expect(chosen(page)).toHaveAccessibleName("Who answers: Codex, GPT Large");
    await expect(chosen(page)).toBeFocused();
    await expect(asks(page)).toHaveCount(0);
    // An effort of it too.
    await tapRow((await picker(page)).getByRole("radio", { name: "low" }));
    await expect(page.getByRole("dialog", { name: "Who answers" })).toHaveCount(0);
    await expect(chosen(page)).toHaveAccessibleName("Who answers: Codex, GPT Large · low");
    // What it is already sends nothing.
    await asksFor(page, "GPT Large");
    await expect(field(page)).toHaveValue("Begin with the logs.");
    expect(orchard.sent().slice(had).map(({ path, body: { requestId: _, ...body } }) => ({ path, body }))).toEqual([
      { path: LEAD, body: { accountId: "acc-codex", startsItself, asks: { model: "gpt-large" }, was: { accountId: "acc-codex", startsItself } } },
      { path: LEAD, body: { accountId: "acc-codex", startsItself, asks: { model: "gpt-large", effort: "low" }, was: { accountId: "acc-codex", startsItself, asks: { model: "gpt-large" } } } },
    ]);
  }
});

for (const [what, asked] of [["model", { model: "gpt-old" }], ["effort", { model: "gpt-large", effort: "gone" }]] as const) {
  test(`a Lead whose ${what} is not listed any more is asked about first, because a listed one lets questions start it again`, async ({ page, orchard }) => {
    const { mock } = orchard;
    rests(orchard);
    Object.assign(mock.project("prj-orchard").lead!, { startsItself: true, asks: asked });
    await orchard.open("projects/prj-orchard?panel=lead.prj-orchard");
    await asksFor(page, "GPT Small");
    await expect(asks(page)).toContainText("A worker’s question can then start the Lead again without asking you.");
    expect(orchard.sent()).toEqual([]);
    // It is no place for that setting, which stays as it was.
    await expect(asks(page).getByRole("checkbox")).toHaveCount(0);
    await confirmLead(page, "Change the model");
    await expect(asks(page)).toHaveCount(0);
    expect(last(orchard)).toMatchObject({ path: LEAD, body: { accountId: "acc-codex", startsItself: true, asks: { model: "gpt-small" }, was: { startsItself: true } } });
    // Questions can start this one already, so nothing is asked.
    await asksFor(page, "GPT Large");
    await expect(chosen(page)).toHaveAccessibleName("Who answers: Codex, GPT Large");
    await expect(asks(page)).toHaveCount(0);
  });
}

test("no question says that the Lead can start again while something else keeps it from that, and an open one hears of it", async ({ page, orchard }) => {
  const { mock } = orchard;
  rests(orchard);
  const lead = mock.project("prj-orchard").lead!;
  Object.assign(lead, { startsItself: true, asks: { model: "gpt-old" } });
  await orchard.open("projects/prj-orchard?panel=lead.prj-orchard");
  await asksFor(page, "GPT Small");
  const act = asks(page).getByRole("button", { name: "Change the model" });
  await expect(act).toBeEnabled();
  // Its limit passes by itself, and then a question starts it. So that still has to be said.
  lead.detail = "The Lead’s account is at its usage limit, so the Lead did not start by itself.";
  mock.changed([], ["prj-orchard"]);
  await expect(asks(page)).toContainText("can then start the Lead again");
  await expect(act).toBeEnabled();
  lead.status = "stopped";
  mock.changed([], ["prj-orchard"]);
  await expect(act).toHaveAttribute("aria-disabled", "true");
  await expect(asks(page)).toContainText("what starts the Lead");
  await expect(asks(page)).not.toContainText("can then start the Lead again");
  await page.keyboard.press("Escape");
  await expect(asks(page)).toHaveCount(0);
  await asksFor(page, "GPT Small");
  await expect(chosen(page)).toHaveAccessibleName("Who answers: Codex, GPT Small");
  await expect(asks(page)).toHaveCount(0);
  expect(orchard.sent()).toHaveLength(1);
  // The same where the owner chose no budget for its account yet.
  Object.assign(mock.project("prj-orchard").lead!, { status: "idle", asks: { model: "gpt-old" } });
  mock.world.accounts.find(({ id }) => id === "acc-codex")!.budget = "not_set";
  mock.changed([], ["prj-orchard"]);
  await expect(chosen(page)).toHaveAccessibleName(/gpt-old/);
  await asksFor(page, "GPT Large");
  await expect(chosen(page)).toHaveAccessibleName("Who answers: Codex, GPT Large");
  await expect(asks(page)).toHaveCount(0);
  expect(orchard.sent()).toHaveLength(2);
});

test("questions that wait for a Lead that rests come to the owner with another one, and the question says so", async ({ page, orchard }) => {
  const { mock } = orchard;
  rests(orchard);
  const lead = mock.project("prj-orchard").lead!;
  await orchard.open("projects/prj-orchard?panel=lead.prj-orchard");
  await takes(page, "Claude Code");
  const act = asks(page).getByRole("button", { name: "Change the Lead" });
  await expect(act).toBeEnabled();
  await expect(asks(page)).not.toContainText("Questions that");
  lead.waiting = [{ id: "m-1", kind: "question", text: "Which one?", at: new Date().toISOString() }];
  mock.changed([], ["prj-orchard"]);
  await expect(asks(page)).toContainText("Questions that wait for the Lead come to you.");
  await expect(act).toHaveAttribute("aria-disabled", "true");
  await page.keyboard.press("Escape");
  await expect(asks(page)).toHaveCount(0);
  // A Lead that starts fresh gets them, so that question names none.
  await fresh(page).click();
  await expect(begin(page)).toBeEnabled();
  await expect(asksFirst(page)).toContainText("the new Lead does not remember it");
  await expect(asksFirst(page)).not.toContainText("Questions that");
  await asksFirst(page).getByRole("button", { name: "Cancel" }).click();
  await expect(asksFirst(page)).toHaveCount(0);
  // Another model keeps them.
  await asksFor(page, "GPT Large");
  await expect(chosen(page)).toHaveAccessibleName("Who answers: Codex, GPT Large");
  await expect(asks(page)).toHaveCount(0);
});

test("the question says for whom the other account runs, and nothing else while it goes away after the tap", async ({ page, orchard }) => {
  const { mock } = orchard;
  rests(orchard);
  Object.assign(mock.project("prj-orchard").lead!, { accountId: "acc-claude", startsItself: false });
  await orchard.open("projects/prj-orchard?panel=lead.prj-orchard");
  await takes(page, "Codex");
  await expect(asks(page)).toContainText("Orchard cannot tell who is signed in to Codex, so it runs as whoever that is then.");
  await page.evaluate(() => {
    const said = new Set<string>();
    Object.assign(window, { said });
    new MutationObserver(() => { for (const one of document.querySelectorAll("[role=dialog] h2, [role=dialog] [role=status]")) if (one.textContent) said.add(one.textContent); }).observe(document.body, { subtree: true, childList: true, characterData: true });
  });
  await confirmLead(page, "Change the Lead");
  await expect(chosen(page)).toHaveAccessibleName(/^Who answers: Codex/);
  await expect(asks(page)).toHaveCount(0);
  const said = await page.evaluate(() => [...(window as unknown as { said: Set<string> }).said]);
  expect(said.filter((one) => /Changed while|Change the effort/.test(one))).toEqual([]);
});

test.describe("while an answer is held back", () => {
  // While the service worker takes the page over, a request can go past `page.route`, and then nothing holds it back.
  test.use({ serviceWorkers: "block" });
  test("while a model is saved the page says so and takes no other one", async ({ page, orchard }) => {
    rests(orchard);
    await orchard.open("projects/prj-orchard?panel=lead.prj-orchard");
    let go = () => {};
    const may = new Promise<void>((done) => (go = done));
    await page.route(`**${LEAD}`, async (route) => { await may; await route.continue(); });
    await asksFor(page, "GPT Large");
    await expect(page.getByText("Saving…").filter({ visible: true })).toBeVisible();
    await expect(chosen(page)).toHaveAttribute("aria-disabled", "true");
    // Until the answer is here, the button says who it is.
    await expect(chosen(page)).toHaveAccessibleName("Who answers: Codex chooses the model");
    go();
    await expect(chosen(page)).toHaveAccessibleName("Who answers: Codex, GPT Large");
    await expect(page.getByText("Saving…")).toHaveCount(0);
    await takes(page, "Codex");
    await expect(chosen(page)).toHaveAccessibleName("Who answers: Codex chooses the model");
    expect(orchard.sent()).toHaveLength(2);
  });
});

test("with the arrow keys the owner goes through the efforts, and only the one that they take is saved", async ({ page, orchard }) => {
  rests(orchard);
  orchard.mock.project("prj-orchard").lead!.asks = { model: "gpt-large" };
  await orchard.open("projects/prj-orchard?panel=lead.prj-orchard");
  const open = await picker(page);
  await open.getByRole("radio", { name: "Auto" }).focus();
  for (const _ of ["low", "medium", "high"]) await page.keyboard.press("ArrowRight");
  await expect(open.getByRole("radio", { name: "high", exact: true })).toBeChecked();
  await expect(open.getByRole("status").filter({ hasText: "Press Enter to take it." })).toBeVisible();
  expect(orchard.sent()).toEqual([]);
  // Who leaves without that has changed nothing.
  await page.keyboard.press("Escape");
  await expect(chosen(page)).toHaveAccessibleName("Who answers: Codex, GPT Large");
  await picker(page);
  await open.getByRole("radio", { name: "Auto" }).focus();
  for (const _ of ["low", "medium"]) await page.keyboard.press("ArrowRight");
  await page.keyboard.press("Enter");
  await expect(chosen(page)).toHaveAccessibleName("Who answers: Codex, GPT Large · medium");
  expect(orchard.sent().map(({ body }) => body.asks)).toEqual([{ model: "gpt-large", effort: "medium" }]);
});

for (const itself of [false, true]) test(`a model that would lose the chosen effort is asked about first, and the one that is there loses nothing${itself ? ", also if questions start the Lead" : ""}`, async ({ page, orchard }) => {
  const { mock } = orchard;
  rests(orchard);
  Object.assign(mock.project("prj-orchard").lead!, { startsItself: itself, asks: { model: "gpt-large", effort: "low" } });
  // As with an account that is paid by use: nobody says which efforts these have.
  mock.offers.set("acc-codex", [{ name: "gpt-large", title: "GPT Large" }, { name: "gpt-small", title: "GPT Small" }]);
  await orchard.open("projects/prj-orchard?panel=lead.prj-orchard");
  await asksFor(page, "GPT Large");
  await expect(asks(page)).toHaveCount(0);
  // Another account loses it too.
  await takes(page, "Claude Code");
  await expect(asks(page)).toContainText("The effort low does not go along. Claude Code then chooses how much, and that can cost more.");
  await asks(page).getByRole("button", { name: "Cancel" }).click();
  await asksFor(page, "GPT Small");
  await expect(asks(page)).toContainText("The effort low does not go along. Codex then chooses how much, and that can cost more.");
  await audit(page);
  expect(orchard.sent()).toEqual([]);
  await confirmLead(page, "Change the model");
  await expect(chosen(page)).toHaveAccessibleName("Who answers: Codex, GPT Small");
  expect(orchard.sent().map(({ body: { asks, startsItself } }) => ({ asks, startsItself }))).toEqual([{ asks: { model: "gpt-small" }, startsItself: itself }]);
});

test("an effort that the owner only went to is not shown as chosen while they tap on a model, and a tap on it takes it", async ({ page, orchard }) => {
  rests(orchard);
  orchard.mock.project("prj-orchard").lead!.asks = { model: "gpt-large", effort: "high" };
  orchard.mock.offers.set("acc-codex", ["Large", "Small"].map((size) => ({ name: `gpt-${size.toLowerCase()}`, title: `GPT ${size}`, efforts: ["low", "medium", "high"] })));
  await orchard.open("projects/prj-orchard?panel=lead.prj-orchard");
  const open = await picker(page);
  const effort = (name: string) => open.getByRole("radio", { name, exact: true });
  await expect(open.getByRole("searchbox")).toHaveAccessibleDescription("A tap saves it for the project");
  await open.getByRole("searchbox").fill("large");
  await expect(open.getByRole("region", { name: "Models to save for the project" })).toBeVisible();
  await open.getByRole("searchbox").fill("");
  await effort("high").focus();
  await page.keyboard.press("ArrowLeft");
  await expect(effort("medium")).toBeChecked();
  await open.getByRole("searchbox").focus();
  await expect(effort("high")).toBeChecked();
  await expect(open.getByText("Press Enter to take it.")).toHaveCount(0);
  await open.getByRole("searchbox").fill("small");
  await page.keyboard.press("Enter");
  await expect(chosen(page)).toHaveAccessibleName("Who answers: Codex, GPT Small · high");
  // Whoever opens it while it still fades out finds what they had searched for.
  await expect(open).toHaveCount(0);
  await picker(page);
  await effort("high").focus();
  await page.keyboard.press("ArrowLeft");
  await expect(effort("medium")).toBeChecked();
  await tapRow(effort("medium"));
  await expect(chosen(page)).toHaveAccessibleName("Who answers: Codex, GPT Small · medium");
  expect(orchard.sent().map(({ body }) => body.asks)).toEqual([{ model: "gpt-small", effort: "high" }, { model: "gpt-small", effort: "medium" }]);
});

test("a tap in the list while Orchard does not answer is not lost, and waits for the owner", async ({ page, orchard }) => {
  rests(orchard);
  await orchard.open("projects/prj-orchard?panel=lead.prj-orchard");
  const open = await picker(page);
  orchard.mock.up = false;
  orchard.mock.dropStreams();
  await expect(chosen(page)).toHaveAttribute("aria-disabled", "true", { timeout: 15_000 });
  await takeRow(open.locator("[data-row]").filter({ hasText: "GPT Large" }).last());
  await expect(asks(page)).toContainText("Codex, GPT Large");
  await expect(asks(page)).toContainText("Off until Orchard answers again.");
  expect(orchard.sent()).toEqual([]);
});

test("nobody can choose a model while Orchard does not answer", async ({ page, orchard }) => {
  rests(orchard);
  await orchard.open("projects/prj-orchard?panel=lead.prj-orchard");
  await expect(chosen(page)).not.toHaveAttribute("aria-disabled", "true");
  orchard.mock.up = false;
  orchard.mock.dropStreams();
  await expect(chosen(page)).toHaveAttribute("aria-disabled", "true", { timeout: 15_000 });
});

test("an effort for a tool that is signed out is not saved, and the page says why", async ({ page, orchard }) => {
  const { mock } = orchard;
  rests(orchard);
  Object.assign(mock.world.accounts.find((one) => one.id === "acc-codex")!, { available: false, why: "Signed out. Open Codex and sign in." });
  await orchard.open("projects/prj-orchard?panel=lead.prj-orchard");
  await tapRow((await picker(page)).getByRole("radio", { name: "low" }));
  await expect(asks(page).getByRole("button", { name: "Change the effort" })).toHaveAttribute("aria-disabled", "true");
  await expect(asks(page)).toContainText("Signed out. Open Codex and sign in.");
  expect(orchard.sent()).toEqual([]);
});

test("the right to start by itself never goes along to another account, and none is asked about too", async ({ page, orchard }) => {
  const { mock } = orchard;
  rests(orchard);
  Object.assign(mock.world.accounts.find((one) => one.id === "acc-claude")!, { starts: "ask" });
  mock.project("prj-orchard").lead!.startsItself = true;
  await orchard.open("projects/prj-orchard?panel=lead.prj-orchard");
  await takes(page, "Claude Code");
  await expect(asks(page)).toContainText("Only you can start this Lead.");
  await asks(page).getByRole("button", { name: "Cancel" }).click();
  await takes(page, "Stand-in");
  await expect(asks(page)).toContainText("Only you can start this Lead until you allow automatic starts in the settings.");
  await expect(asks(page).getByRole("link", { name: "the settings" })).toHaveAttribute("href", "#/projects/prj-orchard/settings/lead");
  await expect(asks(page).getByRole("checkbox")).toHaveCount(0);
  await confirmLead(page, "Change the Lead");
  await expect(asks(page)).toHaveCount(0);
  expect(last(orchard)).toMatchObject({ path: LEAD, body: { accountId: "acc-demo", startsItself: false, was: { accountId: "acc-codex", startsItself: true } } });
  // Nothing of that is there for a Lead that never started by itself.
  const had = orchard.sent().length;
  await takes(page, "Codex");
  await expect(asks(page)).toContainText("Make Codex the Lead?");
  await expect(asks(page)).not.toContainText("A worker’s question");
  await asks(page).getByRole("button", { name: "Cancel" }).click();
  await takes(page, "Nobody");
  await expect(asks(page)).toContainText("Every question then comes straight to you.");
  expect(orchard.sent()).toHaveLength(had);
  await confirmLead(page, "Remove the Lead");
  await expect(page.getByText("Orchard has no Lead yet.")).toBeVisible();
  await expect(page.getByRole("button", { name: "Model for the Lead: Lead model" })).toBeVisible();
  expect(last(orchard).body).not.toHaveProperty("accountId");
});

test("one question hangs on the button before another Lead, says all that it ends, and every way out keeps the Lead and the words", async ({ page, orchard }) => {
  const { mock } = orchard;
  const lead = mock.project("prj-orchard").lead!;
  mock.accepts.set("prj-orchard", [{ number: 3, workflow: "flow-build", phases: [{ phase: "Build", who: "lead_when_sure", needs: [] }], at: new Date().toISOString(), since: "same", changes: [], leadAccountId: "acc-codex" }]);
  await orchard.open("projects/prj-orchard?panel=lead.prj-orchard");
  await field(page).fill("Begin with the logs.");
  const ways = [
    () => asks(page).getByRole("button", { name: "Cancel" }).click(),
    () => page.keyboard.press("Escape"),
    // A tap beside it, on the page, whose box takes the focus right after the button had it back.
    async () => {
      const [x, y] = await page.evaluate(() => {
        for (let y = 60; y < innerHeight; y += 8) for (let x = 4; x < innerWidth; x += 8) if (document.elementFromPoint(x, y)?.closest("[tabindex], a, button, input, textarea, label, summary")?.id === "main") return [x, y] as const;
        throw new Error("Everything here takes the focus itself");
      });
      await page.mouse.click(x, y);
    },
  ];
  for (const leave of ways) {
    await takes(page, "Claude Code");
    await expect(asks(page)).toContainText("The Lead is at work, and this stops it now. Questions that it was looking at come to you.");
    await expect(asks(page)).toContainText("This ends what the Lead may accept.");
    // It hangs on its button, above or below.
    const [button, box] = [(await chosen(page).boundingBox())!, (await asks(page).boundingBox())!];
    expect(Math.min(Math.abs(box.y + box.height - button.y), Math.abs(box.y - button.y - button.height))).toBeLessThan(10);
    await leave();
    await expect(asks(page)).toHaveCount(0);
    await expect(chosen(page)).toBeFocused();
    await expect(field(page)).toHaveValue("Begin with the logs.");
  }
  expect(orchard.sent()).toEqual([]);
  expect(lead.status).toBe("working");
  await takes(page, "Claude Code");
  await confirmLead(page, "Change the Lead");
  await expect(asks(page)).toHaveCount(0);
  await expect(chosen(page)).toHaveAccessibleName(/^Who answers: Claude Code/);
  await expect(field(page)).toHaveValue("Begin with the logs.");
  expect(last(orchard)).toMatchObject({ path: LEAD, body: { accountId: "acc-claude", working: 4 } });
  // It starts nobody. The words are still the owner's.
  expect(mock.project("prj-orchard").lead!.status).toBe("stopped");
});

test("what the Lead may do without a tap ends with it, and the question and the settings say so before", async ({ page, orchard }) => {
  const { mock } = orchard;
  rests(orchard);
  mock.project("prj-orchard").upstream = { host: "github.com", repository: "tide/timer", branch: "next", readAt: "2026-12-21T09:00:00Z" };
  const ENDS = "ends what else you allowed this Lead to do without asking you.";
  await orchard.open("projects/prj-orchard?panel=lead.prj-orchard");
  await takes(page, "Claude Code");
  await expect(asks(page).getByRole("button", { name: "Change the Lead" })).toBeEnabled();
  await expect(asks(page)).not.toContainText("ends what");
  await page.keyboard.press("Escape");

  await page.goto(`${orchard.url}#/projects/prj-orchard/settings/connections`);
  const unfold = page.getByRole("button", { name: "Change where it is on GitHub" });
  await unfold.click();
  const may = page.getByRole("group", { name: "Who may open one without your tap" }).first();
  await may.getByRole("radio", { name: /^The Lead, if it asks/ }).check();
  await may.getByRole("button", { name: "Allow this" }).click();
  await expect(may).toContainText("You said so");

  await page.goto(`${orchard.url}#/projects/prj-orchard/settings/lead`);
  await page.getByRole("button", { name: "Change the Lead" }).click();
  const form = page.locator(".panel").filter({ hasText: "Who sees questions first?" });
  await expect(form).not.toContainText("Saving this ends");
  await takes(form, "Claude Code");
  await expect(form).toContainText(`Saving this ${ENDS}`);
  await expect(form).not.toContainText("may accept");
  await form.getByRole("button", { name: "Cancel" }).click();

  await page.goto(`${orchard.url}#/projects/prj-orchard?panel=lead.prj-orchard`);
  await takes(page, "Nobody");
  await expect(asks(page)).toContainText(`This ${ENDS}`);
  await audit(page);
  await confirmLead(page, "Remove the Lead");
  await expect(page.getByText("Orchard has no Lead yet.")).toBeVisible();
  await page.goto(`${orchard.url}#/projects/prj-orchard/settings/connections`);
  await unfold.click();
  await expect(may.getByRole("radio", { name: "Only you" })).toBeChecked();
});

test("a right that somebody gives the Lead while the question is open has to be read first", async ({ page, orchard }) => {
  const { mock } = orchard;
  await orchard.open("projects/prj-orchard?panel=lead.prj-orchard");
  await takes(page, "Claude Code");
  const act = asks(page).getByRole("button", { name: "Change the Lead" });
  await expect(act).toBeEnabled();
  mock.accepts.set("prj-orchard", [{ number: 3, workflow: "flow-build", phases: [{ phase: "Build", who: "lead_when_sure", needs: [] }], at: new Date().toISOString(), since: "same", changes: [], leadAccountId: "acc-codex" }]);
  mock.changed([], ["prj-orchard"]);
  await expect(asks(page)).toContainText("what the Lead may do without you");
  await expect(act).toHaveAttribute("aria-disabled", "true");
  expect(orchard.sent()).toEqual([]);
});

test("before an account that is paid by use answers as the Lead, the question says whose bill that is and who directs its traffic", async ({ page, orchard }) => {
  const claude = orchard.mock.world.accounts.find(({ id }) => id === "acc-claude")!;
  await orchard.open("projects/prj-orchard?panel=lead.prj-orchard");
  await takes(page, "Claude Code");
  await expect(asks(page)).toContainText("Claude plan");
  await expect(asks(page)).not.toContainText(/Who pays|Can reach/);
  await page.keyboard.press("Escape");
  Object.assign(claude, { billed: "by_use", byUse: { mark: "m", number: 1 }, pays: "By use, whoever gets the bill of gateway.example.", reach: "Its own copy, through your proxy.", extraAccess: "Your proxy decides where the gateway leads." });
  orchard.mock.changed();
  await takes(page, "Claude Code");
  await expect(asks(page)).toContainText("Paid by use");
  await expect(asks(page)).toContainText("By use, whoever gets the bill of gateway.example.");
  await expect(asks(page).getByText("Your proxy decides where the gateway leads.")).toBeVisible();
  await expect(asks(page)).not.toContainText(claude.reach);
  await audit(page);
});

test("a yes to another Lead counts for the run, the right and the account that stood there, and for no later one", async ({ page, orchard }) => {
  const { mock } = orchard;
  const act = () => asks(page).getByRole("button", { name: "Change the Lead" });
  await orchard.open("projects/prj-orchard?panel=lead.prj-orchard");
  await takes(page, "Claude Code");
  await expect(act()).toBeEnabled();
  mock.project("prj-orchard").lead!.run!.generation += 1;
  mock.changed([], ["prj-orchard"]);
  await expect(asks(page).getByText(/whether the Lead is at work/)).toBeVisible();
  await expect(act()).toHaveAttribute("aria-disabled", "true");
  await page.keyboard.press("Escape");
  await takes(page, "Claude Code");
  await expect(act()).toBeEnabled();
  Object.assign(mock.world.accounts.find((one) => one.id === "acc-claude")!, { available: false, why: "Signed out. Open Claude Code and sign in." });
  mock.changed();
  await expect(act()).toHaveAttribute("aria-disabled", "true");
  await asks(page).getByRole("button", { name: "I read what changed" }).click();
  await expect(asks(page)).toContainText("Signed out. Open Claude Code and sign in.");
  await expect(act()).toHaveAttribute("aria-disabled", "true");
  expect(orchard.sent()).toEqual([]);
});

test("a change of the Lead whose answer was lost says so where it was tapped, and asks no more once it is there", async ({ page, orchard }) => {
  const { mock } = orchard;
  rests(orchard);
  await orchard.open("projects/prj-orchard?panel=lead.prj-orchard");
  await field(page).fill("Begin with the logs.");
  await takes(page, "Claude Code");
  mock.loseAnswers = mock.loseNews = true;
  await confirmLead(page, "Change the Lead");
  await expect(asks(page).getByText(/it is not known whether this happened/)).toBeVisible();
  mock.loseAnswers = mock.loseNews = false;
  mock.changed([], ["prj-orchard"]);
  await expect(asks(page)).toHaveCount(0);
  await expect(chosen(page)).toHaveAccessibleName(/^Who answers: Claude Code/);
  await expect(line(page, "The Lead was changed")).toHaveCount(1);
  await expect(field(page)).toHaveValue("Begin with the logs.");
  // Whoever tapped again meanwhile sent the very same thing.
  expect(new Set(orchard.sent().map(({ path, body }) => JSON.stringify([path, body]))).size).toBe(1);
});

test.describe("while the network fails", () => {
  // While the service worker takes the page over, a request can go past `page.route`.
  test.use({ serviceWorkers: "block" });
  test("a change of the Lead that never arrived is still asked about, and the next tap makes it", async ({ page, orchard }) => {
    rests(orchard);
    await orchard.open("projects/prj-orchard?panel=lead.prj-orchard");
    await takes(page, "Claude Code");
    await page.route(`**${LEAD}`, (route) => route.abort());
    await confirmLead(page, "Change the Lead");
    await expect(asks(page).getByText(/it is not known whether this happened/)).toBeVisible();
    expect(orchard.sent()).toEqual([]);
    await page.unroute(`**${LEAD}`);
    await expect(chosen(page)).toHaveAccessibleName(/^Who answers: Codex/);
    await confirmLead(page, "Change the Lead");
    await expect(asks(page)).toHaveCount(0);
    await expect(chosen(page)).toHaveAccessibleName(/^Who answers: Claude Code/);
    expect(new Set(orchard.sent().map(({ path, body }) => JSON.stringify([path, body]))).size).toBe(1);
  });
});

test("a tap on a model is refused beside its button if the Lead was changed elsewhere", async ({ page, orchard }) => {
  const { mock } = orchard;
  rests(orchard);
  await orchard.open("projects/prj-orchard?panel=lead.prj-orchard");
  const open = await picker(page);
  // The page did not hear of it yet.
  mock.project("prj-orchard").lead!.asks = { model: "gpt-small" };
  await takeRow(open.locator("[data-row]").filter({ hasText: "GPT Large" }).last());
  await expect.poll(() => orchard.sent().length, "the tap was sent").toBe(1);
  await expect(page.getByRole("alert").filter({ visible: true })).toContainText("The Lead was changed after this was shown.");
  expect(mock.project("prj-orchard").lead!.asks).toEqual({ model: "gpt-small" });
});

test("only one field to the Lead is on a project's page, and both hold the same words", async ({ page, orchard }) => {
  await orchard.open("projects/prj-orchard");
  const below = page.getByRole("textbox", { name: "Ask the Lead of Orchard" });
  await below.fill("Only by day");
  await page.locator("#bar-end").getByRole("link", { name: /^Lead\b/ }).click();
  await expect(field(page)).toHaveValue("Only by day");
  await expect(page.getByRole("textbox").filter({ visible: true })).toHaveCount(1);
  await field(page).fill("Only by day, please");
  await page.getByRole("button", { name: "Close the panel" }).click();
  await expect(below).toHaveValue("Only by day, please");
  await expect(field(page)).toHaveCount(0);
  // Whoever sends it below reads the answer beside it.
  await below.press("End");
  await page.locator("#main").getByRole("button", { name: SEND }).click();
  await expect(page).toHaveURL(/panel=lead\.prj-orchard$/);
  await expect(tray(page)).toContainText("Only by day, please");
  await expect(below.filter({ visible: true })).toHaveCount(0);
});

test("the first words in an empty project go to the Lead from the page or from its panel, and are the same", async ({ page, orchard }) => {
  const { mock } = orchard;
  mock.world.tasks = mock.world.tasks.filter((one) => one.projectId !== "prj-pack");
  await orchard.open("projects/prj-pack");
  const first = page.getByRole("textbox", { name: "Describe it" });
  await first.fill("Fold the list");
  await page.goto(`${orchard.url}#/projects/prj-pack?panel=lead.prj-pack`);
  await expect(field(page)).toHaveValue("Fold the list");
  await expect(first).toHaveCount(0);
  await page.getByRole("button", { name: "Close the panel" }).click();
  await expect(first).toHaveValue("Fold the list");
  expect(orchard.sent()).toEqual([]);
});

test("on a phone the Lead takes the place of the task, and Back leads there again", async ({ page, orchard }) => {
  test.skip(!phone(), "Elsewhere it stands beside the task.");
  await orchard.open("tasks/t-late");
  await fromTask(page);
  await expect(page.locator("h1").filter({ visible: true })).toHaveText("The Lead of Orchard");
  await expect(panel(page)).toHaveCount(0);
  await field(page).fill("Later");
  await page.goBack();
  await expect(page.locator("h1")).toHaveText("Refuse late saves from a stopped worker");
  await page.goForward();
  await expect(field(page)).toHaveValue("Later");
  await expect(chip(page)).toContainText(LATE);
});

test("opened from the sidebar it is beside the project, and closing gives the focus back", async ({ page, orchard }) => {
  test.skip(phone(), "The drawer is closed there.");
  await orchard.open("tasks/t-late");
  const link = page.locator("#bar-end").getByRole("link", { name: /^Lead\b/ });
  await link.click();
  await expect(field(page)).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(panel(page)).toHaveCount(0);
  await expect(link).toBeFocused();
  const aside = (await sidebar(page)).getByRole("link", { name: /^Ask the Lead\b/ }).first();
  await aside.click();
  await expect(field(page)).toBeFocused();
  await expect(chip(page)).toHaveCount(0);
  // It is the same Lead, whatever it is asked about, and both ways to it say that it is open.
  for (const way of [link, aside]) await expect(way).toHaveAttribute("aria-current", "true");
  await link.click();
  await expect(chip(page)).toContainText(LATE);
  for (const way of [link, aside]) await expect(way).toHaveAttribute("aria-current", "true");
});

test("what the Lead does now stays in sight above the field, however much one writes", async ({ page, orchard }) => {
  await orchard.open("tasks/t-late?panel=lead.prj-orchard.task.t-late");
  const free = async () => {
    const [does, foot] = [await talk(page).getByText(/^Working for/).boundingBox(), await page.locator(".sticky", { has: field(page) }).last().boundingBox()];
    return foot!.y - does!.y - does!.height;
  };
  await expect(chip(page)).toContainText(LATE);
  await expect.poll(free).toBeGreaterThanOrEqual(0);
  await field(page).fill("One\nmore\nline\nand\nanother\none");
  await expect.poll(free).toBeGreaterThanOrEqual(0);
});

test("the first question cannot replace an unsent paragraph", async ({ page, orchard }) => {
  orchard.mock.world.tasks = orchard.mock.world.tasks.filter((one) => one.projectId !== "prj-pack");
  await orchard.open("projects/prj-pack");
  const first = page.getByRole("textbox", { name: "Describe it" });
  const suggestion = page.getByRole("button", { name: "ask the Lead what it would do first" });
  await expect(suggestion).toBeVisible();
  await first.fill("Keep the current menu while we test the new one.");
  if (await suggestion.isVisible() && await suggestion.isEnabled()) await suggestion.click();
  await expect(first).toHaveValue("Keep the current menu while we test the new one.");
  expect(orchard.sent()).toEqual([]);
});

test("the first question cannot change the words of a pending send", async ({ page, orchard }) => {
  orchard.mock.world.tasks = orchard.mock.world.tasks.filter((one) => one.projectId !== "prj-pack");
  await orchard.open("projects/prj-pack");
  const first = page.getByRole("textbox", { name: "Describe it" });
  const suggestion = page.getByRole("button", { name: "ask the Lead what it would do first" });
  await suggestion.click();
  await expect(first).toHaveValue("What would you do first in this project?");
  await first.fill("Start with the tests.");
  await page.route("**/lead/messages", (route) => route.request().method() === "POST" ? route.abort() : route.continue());
  await send(page).click();
  await expect(page.getByText("It is not known whether this arrived.")).toBeVisible();
  if (await suggestion.isVisible() && await suggestion.isEnabled()) await suggestion.click();
  const visible = await first.inputValue();
  await page.unroute("**/lead/messages");
  await send(page).click();
  await expect(page).toHaveURL(/panel=lead\.prj-pack/);
  expect(last(orchard).body["text"]).toBe(visible);
  expect(visible).toBe("Start with the tests.");
});

test("a new task sent before receipts goes to the Lead after an update if the words arrived", async ({ page, orchard }) => {
  const { mock } = orchard;
  await orchard.open("projects/prj-orchard/new");
  const words = "Ring the bell after dark";
  await page.getByLabel("What should be done?").fill(words);
  mock.loseAnswers = mock.loseNews = true;
  await send(page).click();
  await expect(page.getByText("It is not known whether this arrived.")).toBeVisible();
  const sent = mock.world.leadTalk.get("prj-orchard")!.at(-1)!;
  expect(sent.text).toBe(words);
  expect(sent.receipt).toBeDefined();
  delete sent.receipt;
  // Neither the page nor the Host used to keep a receipt.
  await page.evaluate(() => {
    const key = "orchard.words.2 new task";
    const old = JSON.parse(localStorage.getItem(key)!);
    delete old.beside.sent.value.told.receipt;
    localStorage.setItem(key, JSON.stringify(old));
  });
  mock.loseAnswers = mock.loseNews = false;
  await page.reload();
  await expect(page.getByRole("region", { name: "Not read yet" }).getByText(words)).toHaveCount(1);
  await expect(field(page)).toHaveValue("");
  expect(await page.evaluate(() => localStorage.getItem("orchard.words.2 new task"))).toBeNull();
});
