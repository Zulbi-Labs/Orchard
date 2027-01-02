// Guards tap, data: a tap at the place of Send never lands on Stop, and what was sent is never asked for again
import type { Locator, Page } from "@playwright/test";
import { amid } from "./typing.ts";
import { CANNOT_GO_ON } from "../../mock/fates.ts";
import { asksFor, audit, expect, more, NOTHING_SENT, type Orchard, presses, rested, SEND, sendAs, sidebar, slowly, takes, test, tray, useRepository, usually } from "./orchard.ts";

// What the owner can do with their words while an agent works: one button in two halves, wherever they write to one.

const PLACES = {
  "a thread": { at: "threads/h3", field: "Write back" },
  "the Lead": { at: "projects/prj-orchard/lead", field: "Write to the Lead" },
  "the agent of a task": { at: "tasks/t-pays?show=log&phase=t-pays-review", field: "Tell the worker something" },
};
const send = (page: Page) => page.getByRole("button", { name: SEND });
const mine = (page: Page, text: string) => page.getByRole("group", { name: "You", exact: true }).filter({ hasText: text });
/** The field closes once the Host has the new words. Until then they stand in it, and whoever looks for them finds them there. */
const isChanged = (page: Page) => expect(page.getByRole("textbox", { name: "Your message" })).toHaveCount(0);
const others = (page: Page) => page.getByRole("button", { name: "Other ways to send" });
const mod = process.platform === "darwin" ? "Meta" : "Control";
const begun = ({ mock }: Orchard) => mock.threads.start({ text: "Think long about this", accountId: "acc-codex" });

for (const [who, { at, field }] of Object.entries(PLACES)) {
  test(`${who}: the button names what it does, the menu says why another way is off, and what waits stands in the tray`, async ({ page, orchard }) => {
    const isPhone = test.info().project.name === "phone";
    if (isPhone) await page.setViewportSize({ width: 390, height: 844 });
    begun(orchard);
    await orchard.open(at);
    const box = page.getByRole("textbox", { name: field });
    // Steer is the usual way. This tool cannot do that, so the words wait, and nobody is interrupted in its place.
    await expect(send(page)).toHaveText("Queue");
    await expect(send(page)).toHaveAccessibleDescription(/Write your message first\./);
    await expect(page.getByRole("button", { name: "Stop", exact: true }).last()).toBeVisible();
    await others(page).click();
    const menu = page.getByRole("menu");
    await expect(menu).toContainText("Write your message first.");
    for (const one of await menu.getByRole("menuitem", { name: /^(Queue|Steer|Interrupt)/ }).all()) await expect(one).toHaveAttribute("aria-disabled", "true");
    await page.keyboard.press("Escape");
    await expect(menu).toHaveCount(0);

    await box.fill("Look at the flag first");
    await others(page).click();
    await expect(menu.getByRole("menuitem", { name: /^Queue/ })).toContainText(/^QueueInstead of Steer/);
    const [steer, interrupt] = [/^Steer/, /^Interrupt/].map((name) => menu.getByRole("menuitem", { name }));
    await expect(steer!).toContainText("SteerUsual");
    await expect(steer!).toHaveAttribute("aria-disabled", "true");
    await expect(steer!).toContainText("Not possible now. The way Orchard runs this tool today, it takes no words while it works.");
    await expect(interrupt!).toHaveAccessibleName(/^Interrupt/);
    await expect(menu).not.toContainText(/It gets this|It reads this|It stops and goes on/);
    await expect(interrupt!).not.toHaveAttribute("aria-disabled", "true");
    await expect(menu.locator("kbd").first()).toBeVisible({ visible: !isPhone });
    await audit(page);
    // This tool can end and go on. Another one says why not.
    for (const one of orchard.mock.world.accounts) one.cannot = CANNOT_GO_ON;
    orchard.mock.changed();
    await expect(interrupt!).toHaveAttribute("aria-disabled", "true");
    await expect(interrupt!).toContainText("Not possible now. Orchard cannot let this tool go on in the same thread yet");
    await interrupt!.click({ force: true });
    await page.keyboard.press("Escape");
    await expect(menu).toHaveCount(0);
    expect(orchard.sent().filter(({ path }) => /messages|notes/.test(path))).toEqual([]);
    if (!isPhone) {
      // The key for it sends nothing either, and never something else.
      await box.press(`${mod}+Enter`);
      await expect(page.getByRole("status").filter({ hasText: "Interrupt is not possible now, so nothing was sent. Orchard cannot let this tool go on" })).toBeVisible();
      await expect(box).toHaveValue("Look at the flag first");
      expect(orchard.sent().filter(({ path }) => /messages|notes/.test(path))).toEqual([]);
    }
    await send(page).click();
    const words = tray(page).getByRole("group", { name: "You" }).filter({ hasText: "Look at the flag first" });
    await expect(words).toContainText("Waits in line");
    await expect(page.getByRole("log").getByText("Look at the flag first")).toHaveCount(0);
    await expect(words.getByRole("button", { name: "Interrupt now" })).toHaveAttribute("aria-disabled", "true");
    await expect(words.getByRole("button", { name: "Interrupt now" })).toHaveAccessibleDescription(/^Orchard cannot let this tool go on/);
    await words.getByRole("button", { name: "Change", exact: true }).click();
    const other = words.getByRole("textbox", { name: "Your message" });
    await expect(other).toBeFocused();
    await expect(words.getByRole("button", { name: "Interrupt now" }), "it would send the old words").toHaveCount(0);
    await expect(words.getByRole("button", { name: "Change it" })).toHaveAccessibleDescription("These are the same words.");
    await other.fill("Look at the test first");
    await audit(page);
    await tray(page).getByRole("button", { name: "Change it" }).click();
    await isChanged(page);
    await expect(mine(page, "Look at the test first")).toContainText("Waits in line");
    expect(orchard.sent().at(-1)).toMatchObject({ path: expect.stringMatching(/\/change$/), body: { was: "Look at the flag first", text: "Look at the test first" } });
    await mine(page, "Look at the test first").getByRole("button", { name: "Take back" }).click();
    await expect(page.getByText("Look at the test first")).toHaveCount(0);
    await expect(tray(page)).toHaveCount(0);
    expect(orchard.sent().at(-1)!.body).not.toHaveProperty("text");
  });

  test(`${who}: another way counts for one message, by the menu, the key and a click with the key`, async ({ page, orchard }) => {
    const isPhone = test.info().project.name === "phone";
    if (isPhone) await page.setViewportSize({ width: 390, height: 844 });
    begun(orchard);
    await usually(page, "interrupt");
    await orchard.open(at);
    const box = page.getByRole("textbox", { name: field });
    // What stops work never looks like what does not.
    const color = () => send(page).evaluate((one) => getComputedStyle(one).color);
    await box.fill("Use tabs");
    await expect(send(page)).toHaveText("Interrupt");
    const red = await color();
    await sendAs(page, "Queue");
    await expect(mine(page, "Use tabs")).toContainText("Waits in line");
    await expect(box).toHaveValue("");
    await box.fill("Use spaces");
    await expect(send(page)).toHaveText("Interrupt");
    expect(taps(orchard).map(({ body }) => "interrupt" in body)).toEqual([false]);

    // The owner takes another usual way, in this window or another one.
    await page.evaluate(() => {
      localStorage.setItem("orchard.settings", '{"sends":"steer"}');
      dispatchEvent(new StorageEvent("storage", { key: "orchard.settings" }));
    });
    await expect(send(page)).toHaveText("Queue");
    expect(await color()).not.toBe(red);
    if (isPhone) await sendAs(page, "Interrupt");
    else if (who === "the Lead") await send(page).click({ modifiers: [mod] });
    else {
      // Held down, or pressed twice, it is one tap. Before the owner could read the button's new name no key sends at all.
      await rested(send(page));
      await box.focus();
      await page.keyboard.down(mod);
      for (let i = 0; i < 3; i++) await page.keyboard.down("Enter");
      await page.keyboard.up("Enter");
      await page.keyboard.press("Enter");
      await page.keyboard.up(mod);
    }
    await expect(page.getByRole("log").getByText(SOON)).toBeVisible();
    expect(taps(orchard).map(({ body }) => (body as { text: string; interrupt?: boolean })).map(({ text, interrupt }) => [text, interrupt])).toEqual([["Use tabs", undefined], ["Use spaces", true]]);
    orchard.mock.goesOnIn(IDS[who as keyof typeof IDS]);
    await expect(send(page)).toHaveText("Queue");
  });

  test(`${who}: words that wait can interrupt after all, once, and stay the same message`, async ({ page, orchard }) => {
    if (test.info().project.name === "phone") await page.setViewportSize({ width: 390, height: 844 });
    begun(orchard);
    await orchard.open(at);
    await page.getByRole("textbox", { name: field }).fill("Look at the flag first");
    await send(page).click();
    const now = mine(page, "Look at the flag first").getByRole("button", { name: "Interrupt now" });
    await audit(page);
    await now.dblclick();
    await expect(page.getByRole("log").getByText(SOON)).toBeVisible();
    await expect(tray(page)).toContainText("Look at the flag first");
    await expect(tray(page)).toContainText("Waits in line");
    await expect(now).toHaveCount(0);
    const sent = orchard.sent().filter(({ path }) => path.endsWith("/interrupt"));
    expect(sent.map(({ body }) => body)).toEqual([expect.objectContaining({ was: "Look at the flag first", generation: expect.any(Number) })]);
    orchard.mock.goesOnIn(IDS[who as keyof typeof IDS]);
    // The agent has it. So the tray goes, and the words stand where the agent got them.
    if (who === "a thread") orchard.mock.threads.reads(orchard.mock.thread("h3"));
    else if (who === "the Lead") orchard.mock.leadReads("prj-orchard");
    else {
      const [phase, task] = orchard.mock.phase(IDS[who as keyof typeof IDS]);
      Object.assign(phase.waiting.find(({ text }) => text === "Look at the flag first")!, { hasIt: true, fate: { state: "got", at: new Date().toISOString(), mayChange: false, mayTakeBack: false } });
      orchard.mock.changed([task.id]);
    }
    orchard.mock.changed([], [], ["h3"]);
    await expect(page.getByRole("log").getByRole("group", { name: "You" }).filter({ hasText: "Look at the flag first" })).toContainText(/The agent got it at/);
    await expect(tray(page)).toHaveCount(0);
    await expect(mine(page, "Look at the flag first")).toHaveCount(1);
  });

  test(`${who}: another run that began under the words is stopped only once the owner says it again`, async ({ page, orchard }) => {
    if (test.info().project.name === "phone") await page.setViewportSize({ width: 390, height: 844 });
    begun(orchard);
    await usually(page, "interrupt");
    await orchard.open(at);
    const box = page.getByRole("textbox", { name: field });
    await box.fill("Look at the flag first");
    orchard.mock.nextIn(IDS[who as keyof typeof IDS]);
    const read = page.getByRole("button", { name: "I read what changed" });
    const says = page.getByText(/^This is another run than the one that was at work when you wrote this, so nothing was stopped\./);
    await expect(async () => {
      while (await read.count()) await read.first().click({ timeout: 500 });
      if (!await says.count()) await send(page).click({ timeout: 500 });
      await expect(says).toBeVisible({ timeout: 500 });
    }).toPass();
    expect(taps(orchard)).toEqual([]);
    await audit(page);
    // Nor does a tap that came before they could read that.
    await page.waitForTimeout(500);
    await send(page).click();
    await expect(page.getByRole("log").getByText(SOON)).toBeVisible();
    expect(taps(orchard).map(({ body }) => body)).toEqual([expect.objectContaining({ text: "Look at the flag first", interrupt: true })]);
  });

  test(`${who}: whoever comes back to their words is asked before they stop a run that began meanwhile`, async ({ page, orchard }) => {
    if (test.info().project.name === "phone") await page.setViewportSize({ width: 390, height: 844 });
    begun(orchard);
    await orchard.open(at);
    const box = page.getByRole("textbox", { name: field });
    await box.fill("Look at the flag first");
    if (who === "the agent of a task") {
      // Between two runs the field of a task stays, with another button.
      const [phase, task] = orchard.mock.phase(IDS[who]);
      Object.assign(phase.run!, { endedAt: new Date().toISOString(), ending: "stopped" });
      phase.status = "stopped";
      orchard.mock.changed([task.id]);
      await expect(page.getByRole("button", { name: "Leave a note" })).toBeVisible();
    } else {
      await page.goto(`${orchard.url}#/`);
      await expect(box).toHaveCount(0);
    }
    orchard.mock.nextIn(IDS[who as keyof typeof IDS]);
    if (who !== "the agent of a task") await page.goto(`${orchard.url}#/${at}`);
    await expect(box).toHaveValue("Look at the flag first");
    // The menu does not say that it is another run. So whoever opens it knows no more than before.
    await sendAs(page, "Interrupt");
    await expect(page.getByText(/^This is another run than the one that was at work when you wrote this, so nothing was stopped\./)).toBeVisible();
    expect(taps(orchard)).toEqual([]);
    await page.waitForTimeout(500);
    await sendAs(page, "Interrupt");
    await expect(page.getByRole("log").getByText(SOON)).toBeVisible();
    expect(taps(orchard).map(({ body }) => body)).toEqual([expect.objectContaining({ text: "Look at the flag first", interrupt: true })]);
  });

  test(`${who}: Interrupt now is for the words and the run that were on screen`, async ({ page, orchard }) => {
    if (test.info().project.name === "phone") await page.setViewportSize({ width: 390, height: 844 });
    begun(orchard);
    await orchard.open(at);
    await page.getByRole("textbox", { name: field }).fill("Look at the flag first");
    await send(page).click();
    const now = mine(page, "Look at the").getByRole("button", { name: "Interrupt now" });
    await expect(now).not.toHaveAttribute("aria-disabled", "true");
    // Another window gives it other words, and then the agent of the next run is at work.
    const [phase, task] = orchard.mock.phase(IDS["the agent of a task"]);
    const all = who === "a thread" ? orchard.mock.thread("h3").talk : who === "the Lead" ? orchard.mock.world.leadTalk.get("prj-orchard")! : phase.waiting;
    all.find(({ text }) => text === "Look at the flag first")!.text = "Look at the bell first";
    orchard.mock.changed([task.id], ["prj-orchard"], ["h3"]);
    const changed = tray(page).getByRole("group", { name: "What changed" });
    await expect(changed).toContainText("your message");
    await expect(now).toHaveAttribute("aria-disabled", "true");
    await changed.getByRole("button", { name: "I read what changed" }).click();
    await expect(now).not.toHaveAttribute("aria-disabled", "true");
    orchard.mock.nextIn(IDS[who as keyof typeof IDS]);
    await expect(changed).toContainText("which agent is at work");
    await expect(now).toHaveAttribute("aria-disabled", "true");
    await audit(page);
    expect(orchard.sent().filter(({ path }) => path.endsWith("/interrupt"))).toEqual([]);
  });
}

test("a click with the key does nothing if another window changes under the finger what it means", async ({ page, orchard }) => {
  test.skip(test.info().project.name === "phone", "There are no such keys.");
  await usually(page, "queue");
  begun(orchard);
  await orchard.open("threads/h3");
  await page.getByRole("textbox", { name: "Write back" }).fill("Look at the flag first");
  const title = (other: string) => expect(send(page)).toHaveAttribute("title", new RegExp(` ${other}: `));
  await title("Steer");
  await rested(send(page));
  await send(page).hover();
  await page.keyboard.down(mod);
  await page.mouse.down();
  await page.evaluate(() => {
    localStorage.setItem("orchard.settings", "{}");
    dispatchEvent(new StorageEvent("storage", { key: "orchard.settings" }));
  });
  // It looks the same, because nobody can steer this one, and the key would interrupt now.
  await title("Interrupt");
  await expect(send(page)).toHaveText("Queue");
  await page.mouse.up();
  await page.keyboard.up(mod);
  await expect(page.getByText(NOTHING_SENT)).toBeVisible();
  expect(taps(orchard)).toEqual([]);
});

for (const [when, begins, ends] of [["let go", true, false], ["pressed", false, true]] as const) {
  test(`a click during which the key is ${when} sends nothing`, async ({ page, orchard }) => {
    test.skip(test.info().project.name === "phone", "There are no such keys.");
    begun(orchard);
    await usually(page, "interrupt");
    await orchard.open("threads/h3");
    await page.getByRole("textbox", { name: "Write back" }).fill("Look at the flag first");
    await expect(send(page)).toHaveText("Interrupt");
    await rested(send(page));
    await send(page).hover();
    if (begins) await page.keyboard.down(mod);
    await page.mouse.down();
    await page.keyboard[ends ? "down" : "up"](mod);
    await page.mouse.up();
    if (ends) await page.keyboard.up(mod);
    await expect(page.getByText("The key went down or up during the click, so nothing was sent.")).toBeVisible();
    expect(taps(orchard)).toEqual([]);
    // The next one is a new tap.
    await send(page).click();
    await expect.poll(() => taps(orchard).map(({ body }) => body)).toEqual([expect.objectContaining({ interrupt: true })]);
  });
}

test("a key that is held or pressed twice confirms nothing that the owner has not read", async ({ page, orchard }) => {
  test.skip(test.info().project.name === "phone", "There are no such keys.");
  begun(orchard);
  await usually(page, "interrupt");
  await orchard.open("threads/h3");
  const box = page.getByRole("textbox", { name: "Write back" });
  const says = page.getByText(/^This is another run than the one that was at work when you wrote this/);
  for (const text of ["Hold the key", "Press it twice"]) {
    await box.fill("");
    await box.fill(text);
    const { run } = orchard.mock.thread("h3");
    run.startedAt = new Date(Date.now() - 600_000).toISOString();
    orchard.mock.changed([], [], ["h3"]);
    await expect(page.getByText(/^Working for 10 min/)).toBeVisible();
    orchard.mock.nextIn("h3");
    await expect(page.getByText(/^Working for \d+ sec/)).toBeVisible();
    // Before that no key sends at all, whichever run it is.
    await rested(send(page));
    await box.focus();
    if (text === "Hold the key") {
      await page.keyboard.down("Enter");
      await page.waitForTimeout(600);
      for (let i = 0; i < 3; i++) await page.keyboard.down("Enter");
      await page.keyboard.up("Enter");
    } else for (let i = 0; i < 2; i++) await page.keyboard.press("Enter");
    await expect(says).toBeVisible();
    expect(orchard.mock.thread("h3").run.generation).toBe(run.generation + 1);
    expect(taps(orchard)).toEqual([]);
  }
});

for (const key of ["Enter", `${mod}+Enter`]) test(`${key === "Enter" ? "the key" : "the longer key"} sends nothing while Send is off, says so, and sends nothing later by itself`, async ({ page, orchard }) => {
  test.skip(test.info().project.name === "phone", "There are no such keys.");
  begun(orchard);
  await usually(page, key === "Enter" ? "interrupt" : "steer");
  await orchard.open("threads/h3");
  const box = page.getByRole("textbox", { name: "Write back" });
  await box.fill("Look at the flag first");
  orchard.mock.stop();
  await expect(send(page)).toHaveAttribute("aria-disabled", "true");
  await box.press(key);
  const lost = page.getByText("Send was off when you pressed Enter, so nothing was sent.");
  await expect(lost).toBeVisible();
  orchard.mock.up = true;
  await expect(send(page)).toHaveAttribute("aria-disabled", "false", { timeout: 15_000 });
  await expect(lost).toBeVisible();
  await expect(box).toHaveValue("Look at the flag first");
  expect(taps(orchard)).toEqual([]);
  // The next one is a tap like any other, and it is still the run that they saw.
  await box.press(key);
  await expect(page.getByRole("log").getByText(SOON)).toBeVisible();
  expect(taps(orchard).map(({ body }) => body)).toEqual([expect.objectContaining({ text: "Look at the flag first", interrupt: true })]);
});

test("a key that is refused for another reason does not tell of another run", async ({ page, orchard }) => {
  test.skip(test.info().project.name === "phone", "There are no such keys.");
  begun(orchard);
  await usually(page, "interrupt");
  await orchard.open("threads/h3");
  const box = page.getByRole("textbox", { name: "Write back" });
  await box.fill("Look at the flag first");
  orchard.mock.thread("h3").run.startedAt = new Date(Date.now() - 600_000).toISOString();
  orchard.mock.changed([], [], ["h3"]);
  await expect(page.getByText(/^Working for 10 min/)).toBeVisible();
  orchard.mock.nextIn("h3");
  await expect(page.getByText(/^Working for \d+ sec/)).toBeVisible();
  await box.press(`${mod}+Enter`);
  await expect(page.getByText("Steer is not possible now, so nothing was sent.")).toBeVisible();
  await box.press("Enter");
  await expect(page.getByText(/^This is another run than the one that was at work when you wrote this/)).toBeVisible();
  expect(taps(orchard)).toEqual([]);
});

test("whoever usually interrupts is asked before their words start an agent, once the one at work has ended", async ({ page, orchard }) => {
  const one = begun(orchard);
  await usually(page, "interrupt");
  await orchard.open("threads/h3");
  const box = page.getByRole("textbox", { name: "Write back" });
  await box.fill("Leave that and look at the test");
  await expect(send(page)).toHaveText("Interrupt");
  orchard.mock.threads.ends(one, "finished");
  orchard.mock.changed([], [], [one.id]);
  await expect(send(page)).toHaveText("Send");
  await send(page).click();
  await expect(page.getByText("No agent is at work here now, so nothing was sent.")).toBeVisible();
  expect(taps(orchard)).toEqual([]);
  await page.waitForTimeout(500);
  await send(page).click();
  await expect(box).toHaveValue("");
  expect(taps(orchard).map(({ body }) => body)).toEqual([expect.objectContaining({ text: "Leave that and look at the test", working: false })]);
});

test("whoever usually interrupts is not asked where the tool cannot be interrupted, because their words were to stop nobody", async ({ page, orchard }) => {
  const one = begun(orchard);
  for (const account of orchard.mock.world.accounts) account.cannot = CANNOT_GO_ON;
  await usually(page, "interrupt");
  await orchard.open("threads/h3");
  await page.getByRole("textbox", { name: "Write back" }).fill("Look at the test too");
  await expect(send(page)).toHaveText("Queue");
  orchard.mock.threads.ends(one, "finished");
  orchard.mock.changed([], [], [one.id]);
  await expect(send(page)).toHaveText("Send");
  await send(page).click();
  await expect.poll(() => taps(orchard).map(({ body }) => body)).toEqual([expect.objectContaining({ text: "Look at the test too", working: false })]);
});

test("whoever usually interrupts is asked too if the page was loaded again since and does not know whom they wrote to", async ({ page, orchard }) => {
  const lead = orchard.mock.project("prj-orchard").lead!;
  await usually(page, "interrupt");
  await orchard.open("projects/prj-orchard/new-initiative");
  const box = page.getByLabel("What do you want to reach?");
  await box.fill("Calm nights");
  await expect(send(page)).toHaveText("Interrupt");
  lead.status = "idle";
  await page.reload();
  await expect(box).toHaveValue("Calm nights");
  await expect(send(page)).toHaveText("Send");
  await send(page).click();
  await expect(page.getByText("No agent is at work here now, so nothing was sent.")).toBeVisible();
  expect(orchard.sent()).toEqual([]);
  await page.waitForTimeout(500);
  await send(page).click();
  await expect.poll(() => orchard.sent().map(({ body }) => body)).toEqual([expect.objectContaining({ text: "Calm nights", working: false })]);
});

test("nobody knows for which run words were written in the window beside the conversation, so Interrupt asks first", async ({ page, orchard }) => {
  await orchard.open("tasks/t-pays");
  const window = await more(page, "Leave a note for the worker…");
  await window.getByLabel("Note", { exact: true }).fill("Look at the test first");
  await page.goto(`${orchard.url}#/${PLACES["the agent of a task"].at}`);
  await expect(page.getByRole("textbox", { name: PLACES["the agent of a task"].field })).toHaveValue("Look at the test first");
  await sendAs(page, "Interrupt");
  await expect(page.getByText(/^Orchard does not know which run you wrote this for, so nothing was stopped\./)).toBeVisible();
  expect(taps(orchard)).toEqual([]);
});

test("words that nobody read say so in the tray and stay, and nothing sends them", async ({ page, orchard }) => {
  const one = begun(orchard);
  await orchard.open("threads/h3");
  await page.getByRole("textbox", { name: "Write back" }).fill("Look at the flag first");
  await send(page).click();
  await expect(tray(page)).toContainText("Waits in line");
  orchard.mock.threads.ends(one, "failed");
  orchard.mock.changed([], [], [one.id]);
  await expect(tray(page)).toContainText("Not read. The agent ");
  await expect(mine(page, "Look at the flag first").getByRole("button")).toHaveText(["Change", "Take back"]);
  await audit(page);
  expect(orchard.sent()).toHaveLength(1);
});

test("the output of an agent never pushes what waits out of sight, however much waits", async ({ page, orchard }) => {
  const one = begun(orchard);
  const [first] = one.talk;
  one.talk.push(...Array.from({ length: 12 }, (_, i) => ({ ...first!, n: first!.n + i + 1, text: `Number ${i}. `.repeat(40), state: "waits" as const, fate: { state: "waits" as const, mayChange: true, mayTakeBack: true } })));
  await orchard.open("threads/h3");
  await expect(tray(page)).toBeInViewport({ ratio: 1 });
  await expect(page.getByRole("textbox", { name: "Write back" })).toBeInViewport({ ratio: 1 });
  const [box, room] = [(await tray(page).boundingBox())!, page.viewportSize()!];
  expect(box.height).toBeLessThan(room.height * 0.4);
  await audit(page);
});

test("words that come too late stay with the owner, and the message stays as the agent got it", async ({ page, orchard }) => {
  const one = begun(orchard);
  await orchard.open("threads/h3");
  await mine(page, "Think long").getByRole("button", { name: "Change", exact: true }).click();
  await page.getByRole("textbox", { name: "Your message" }).fill("Think short about this");
  orchard.mock.threads.reads(one);
  orchard.mock.changed([], [], [one.id]);
  await expect(mine(page, "Think long")).toContainText(/The agent got it at/);
  await expect(page.getByRole("textbox", { name: "Your message" })).toHaveValue("Think short about this");
  await expect(page.getByRole("button", { name: "Change it" })).toHaveAccessibleDescription("An agent has the earlier words already. Copy these into a new message.");
  await page.getByRole("button", { name: "Throw these away" }).click();
  await expect(page.getByRole("textbox", { name: "Your message" })).toHaveCount(0);
  await expect(mine(page, "Think long").getByRole("button")).toHaveCount(0);
  expect(orchard.sent()).toEqual([]);
});

for (const elsewhere of [false, true]) test(`a message that another tab changed ${elsewhere ? "while the owner was elsewhere " : ""}is read again before it gets other words`, async ({ page, orchard }) => {
  const one = begun(orchard);
  await orchard.open("threads/h3");
  await mine(page, "Think long").getByRole("button", { name: "Change", exact: true }).click();
  await page.getByRole("textbox", { name: "Your message" }).fill("Think short about this");
  if (elsewhere) {
    await page.goto(`${orchard.url}#/threads/h1`);
    await expect(page.locator("h1")).toHaveText(/^Should a finished task/);
  }
  one.talk[0]!.text = "Think twice about this";
  orchard.mock.changed([], [], [one.id]);
  if (elsewhere) await page.goto(`${orchard.url}#/threads/h3`);
  await expect(page.getByRole("group", { name: "What changed" })).toContainText("your message");
  await expect(page.getByRole("button", { name: "Change it" })).toHaveAttribute("aria-disabled", "true");
  await page.getByRole("button", { name: "I read what changed" }).click();
  await page.getByRole("button", { name: "Change it" }).click();
  await isChanged(page);
  await expect(mine(page, "Think short about this")).toBeVisible();
  expect(orchard.sent().at(-1)!.body).toMatchObject({ was: "Think twice about this", text: "Think short about this" });
});

/** On a busy computer a tap comes after the half second in which Stop takes none. So from now on that does not end. */
const staysGuarded = (page: Page) => page.evaluate(() => {
  const real = window.setTimeout.bind(window);
  window.setTimeout = ((then: () => void, ms?: number) => real(then, ms === 500 ? 60_000 : ms)) as typeof window.setTimeout;
});

test("a second tap at the place of Send never lands on the Stop that came beside it", async ({ page, orchard }) => {
  const one = begun(orchard);
  orchard.mock.threads.ends(one, "stopped");
  await orchard.open("threads/h3");
  const start = page.getByRole("button", { name: "Send it now" });
  const stop = page.getByRole("button", { name: "Stop", exact: true });
  await expect(start).toBeEnabled();
  await expect(stop).toHaveCount(0);
  await expect(page.locator("[data-moved]")).toHaveCount(0);
  await staysGuarded(page);
  await page.evaluate(() => {
    // Stop can move as the row is filled, and then another guard is there as well. This is about the one for a Stop that came.
    const still = new CSSStyleSheet();
    still.replaceSync("[data-slot=words] button:has(svg.fill-current) { position: fixed; left: 0; top: 50%; z-index: 99 }");
    document.adoptedStyleSheets.push(still);
  });
  const { x, y, height } = (await start.boundingBox())!;
  await page.mouse.click(x + 12, y + height / 2);
  await expect(stop).toBeEnabled();
  const at = (await stop.boundingBox())!;
  expect(at.x).toBe(0);
  await page.mouse.click(at.x + at.width / 2, at.y + at.height / 2);
  await expect(page.getByText(NOTHING_SENT)).toBeVisible();
  expect(orchard.sent().map(({ path }) => path)).toEqual(["/api/threads/h3/messages"]);
});

test("a tap at the place where the page has just moved Stop does not stop the agent", async ({ page, orchard }) => {
  const lead = orchard.mock.project("prj-orchard").lead!;
  await orchard.open("projects/prj-orchard/lead");
  await page.getByRole("textbox", { name: "Write to the Lead" }).fill("Look at the flag first");
  const stop = page.getByRole("button", { name: "Stop", exact: true });
  await expect(stop).toBeEnabled();
  await expect(page.locator("[data-moved]")).toHaveCount(0);
  await staysGuarded(page);
  await stop.evaluate((el) => Object.assign(el, { stood: true }));
  const was = (await stop.boundingBox())!;

  // Somebody else gives the Lead another account. The page says so at Send, and that pushes Stop up.
  lead.accountId = orchard.mock.world.accounts.find(({ id, available }) => available && id !== lead.accountId)!.id;
  orchard.mock.changed([], ["prj-orchard"]);
  await expect(page.getByRole("button", { name: "I read what changed" })).toBeVisible();
  const at = (await stop.boundingBox())!;
  expect(was.y - at.y).toBeGreaterThan(at.height);
  // A new one would have the other guard, for a Stop that just came.
  expect(await stop.evaluate((el) => "stood" in el)).toBe(true);

  await page.mouse.click(at.x + at.width / 2, at.y + at.height / 2);
  await expect(page.getByText(NOTHING_SENT)).toBeVisible();
  expect(orchard.sent()).toEqual([]);
});

test("a tap at the place where Interrupt now has just come stops no agent", async ({ page, orchard }) => {
  const one = begun(orchard);
  await orchard.open("threads/h3");
  await page.getByRole("textbox", { name: "Write back" }).fill("Look at the flag first");
  await send(page).click();
  orchard.mock.threads.ends(one, "failed");
  orchard.mock.changed([], [], [one.id]);
  const words = mine(page, "Look at the flag first");
  const back = words.getByRole("button", { name: "Take back" });
  await expect(words.getByRole("button")).toHaveText(["Change", "Take back"]);
  await staysGuarded(page);
  const was = (await back.boundingBox())!;
  // Stop went when the agent ended, and for half a second after that every new button rests. This is about later.
  await page.waitForFunction((from) => performance.now() - from > 500, await page.evaluate(() => performance.now()));

  // Somebody lets the agent go on in another window. Take back makes room for the button that stops it.
  orchard.mock.threads.goesOn(one);
  orchard.mock.changed([], [], [one.id]);
  const now = words.getByRole("button", { name: "Interrupt now" });
  await expect(now).toBeEnabled();
  const at = (await now.boundingBox())!;
  // On a phone it takes a line of its own.
  const { x, y, width, height } = test.info().project.name === "phone" ? at : was;
  const [left, top] = [x + width / 2, y + height / 2];
  expect(at.x < left && left < at.x + at.width && at.y < top && top < at.y + at.height, "it stands where Take back stood").toBe(true);
  await page.mouse.click(left, top);
  await expect(page.getByText(NOTHING_SENT)).toBeVisible();
  expect(orchard.sent().map(({ path }) => path)).toEqual(["/api/threads/h3/messages"]);
});

test("a message from another device brings no Interrupt now under a tap that was meant for the owner's new wording", async ({ page, orchard }) => {
  const one = begun(orchard);
  await orchard.open("threads/h3");
  await page.getByRole("textbox", { name: "Write back" }).fill("Look at the flag first");
  await send(page).click();
  const words = mine(page, "Look at the flag first");
  await words.getByRole("button", { name: "Change", exact: true }).click();
  await tray(page).getByRole("textbox", { name: "Your message" }).fill("Look at the test first");
  const change = tray(page).getByRole("button", { name: "Change it" });
  await expect(change).toBeEnabled();
  await staysGuarded(page);
  const was = (await change.boundingBox())!;

  const { run, talk } = one;
  expect(orchard.mock.threads.write(one, { generation: run.generation, working: true, newest: talk.at(-1)!.n, accountId: run.accountId, text: "And then the docs" })).toBeUndefined();
  orchard.mock.changed([], [], [one.id]);
  const now = mine(page, "And then the docs").getByRole("button", { name: "Interrupt now" });
  await expect(now).toBeEnabled();
  const isPhone = test.info().project.name === "phone";
  // There the tray has no room for both.
  if (isPhone) await now.scrollIntoViewIfNeeded();
  const at = (await now.boundingBox())!;
  const [x, y] = isPhone ? [at.x + at.width / 2, at.y + at.height / 2] : [was.x + was.width / 2, was.y + was.height / 2];
  expect(at.x < x && x < at.x + at.width && at.y < y && y < at.y + at.height, "it stands where Change it stood").toBe(true);
  await page.mouse.click(x, y);
  await expect(page.getByText(NOTHING_SENT)).toBeVisible();
  expect(orchard.sent().map(({ path }) => path)).toEqual(["/api/threads/h3/messages"]);
  await expect(tray(page).getByRole("textbox", { name: "Your message" })).toHaveValue("Look at the test first");
});

test("the key for Interrupt becomes a start only if the owner says so, once the agent has ended", async ({ page, orchard }) => {
  test.skip(test.info().project.name === "phone", "There are no such keys.");
  const one = begun(orchard);
  await orchard.open("threads/h3");
  const box = page.getByRole("textbox", { name: "Write back" });
  await box.fill("Leave that and look at the test");
  orchard.mock.threads.ends(one, "finished");
  orchard.mock.changed([], [], [one.id]);
  await expect(send(page)).toHaveText("Send");
  await expect(others(page)).toHaveCount(0);
  // However quick the owner is, what they send after a message that went out is no second try of the tap before it.
  await page.evaluate(() => { const from = performance.now(); performance.now = () => from; });
  await box.press(`${mod}+Enter`);
  await expect(page.getByText("No agent is at work here now, so nothing was sent. Send it as a new message if you want to.")).toBeVisible();
  await audit(page);
  const messages = () => orchard.sent().filter(({ path }) => path.endsWith("/messages"));
  expect(messages()).toEqual([]);
  await box.press("Enter");
  await expect(box).toHaveValue("");
  expect(messages().map(({ body }) => body)).toEqual([expect.objectContaining({ text: "Leave that and look at the test", working: false })]);
  // Whoever writes where nobody works sends with either key.
  await expect(send(page)).toHaveText("Queue");
  orchard.mock.threads.ends(one, "finished");
  orchard.mock.changed([], [], [one.id]);
  await expect(page.getByRole("button", { name: "Send it now" })).toBeVisible();
  await box.fill("And this");
  await box.press(`${mod}+Enter`);
  await expect.poll(() => messages().length).toBe(2);
});

test("a new wording stays with the owner when its message is taken back elsewhere, or a worker has dealt with it", async ({ page, orchard }) => {
  const one = begun(orchard);
  await orchard.open("threads/h3");
  await page.getByRole("textbox", { name: "Write back" }).fill("Never mind the tests");
  await send(page).click();
  await mine(page, "Never mind the tests").getByRole("button", { name: "Change", exact: true }).click();
  const wording = page.getByRole("textbox", { name: "Your message" });
  await wording.fill("Never mind the slow tests");
  Object.assign(one.talk.at(-1)!, { text: "", state: "answered", fate: { state: "taken_back", mayChange: false, mayTakeBack: false } });
  orchard.mock.changed([], [], [one.id]);
  await expect(page.getByText(/^You took a message back/)).toBeVisible();
  await expect(wording).toHaveValue("Never mind the slow tests");
  await expect(page.getByRole("button", { name: "Change it" })).toHaveAccessibleDescription("The message that you were changing does not wait any more. Look whether an agent got these words before you copy them into a new one.");
  await page.getByRole("button", { name: "Throw these away" }).click();
  await expect(wording).toHaveCount(0);

  // On the page of the task, without its thread.
  const [phase] = orchard.mock.phase("t-pays-review");
  phase.waiting = [{ id: "m7", kind: "note", text: "Louder", at: new Date().toISOString(), fate: { state: "waits", mayChange: true, mayTakeBack: true } }];
  await page.goto(`${orchard.url}#/tasks/t-pays`);
  await page.getByRole("button", { name: "Change", exact: true }).click();
  await wording.fill("Softer");
  phase.waiting = [];
  orchard.mock.changed(["t-pays"]);
  await expect(page.getByText("On its way to the worker")).toHaveCount(0);
  await expect(wording).toHaveValue("Softer");
});

test("an older message that is not among the newest is never said to be read", async ({ page, orchard }) => {
  const one = begun(orchard);
  const [first] = one.talk;
  one.talk.push(...Array.from({ length: 100 }, (_, i) => ({ ...first!, n: first!.n + i + 1, text: "", state: "answered" as const, fate: { state: "taken_back" as const, mayChange: false, mayTakeBack: false } })));
  await orchard.open("threads/h3");
  await expect(page.getByText(/^You took a message back/).last()).toBeVisible();
  await expect(async () => {
    await page.mouse.move(600, 300);
    await page.mouse.wheel(0, -20_000);
    await expect(mine(page, "Think long")).toBeVisible({ timeout: 500 });
  }).toPass();
  await expect(mine(page, "Think long")).not.toContainText("Read");
});

test("a new wording whose answer was lost is not asked for again", async ({ page, orchard }) => {
  const [phase] = orchard.mock.phase("t-pays-review");
  phase.waiting = [{ id: "m7", kind: "note", text: "Louder", at: new Date().toISOString(), fate: { state: "waits", mayChange: true, mayTakeBack: true } }];
  await orchard.open("tasks/t-pays");
  await page.getByRole("button", { name: "Change", exact: true }).click();
  const wording = page.getByRole("textbox", { name: "Your message" });
  await wording.fill("Softer");
  // It arrived, and only the answer did not.
  Object.assign(phase.waiting[0]!, { id: "m9", first: "m7", text: "Softer" });
  orchard.mock.changed(["t-pays"]);
  await expect(page.getByRole("button", { name: "Change it" })).toBeVisible();
  await expect(page.getByText(/ into a new /)).toHaveCount(0);
  await page.getByRole("button", { name: "I read what changed" }).click();
  await expect(page.getByRole("button", { name: "Change it" })).toHaveAccessibleDescription("These are the same words.");
  await expect(wording).toHaveCount(1);
  // Nor when an agent got the new words, or dealt with them, before the page heard of it.
  const [note] = phase.waiting;
  for (const [state, waiting, takenUp] of [["got", [note!], []], ["read", [], [note!]]] as const) {
    Object.assign(note!, { hasIt: state === "got", fate: { state, at: new Date().toISOString(), mayChange: false, mayTakeBack: false } });
    Object.assign(phase, { waiting, takenUp });
    orchard.mock.changed(["t-pays"]);
    if (state === "read") await expect(page.getByText(/The agent got it/)).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Change it" })).toHaveAccessibleDescription("Your message has these words already.");
    await expect(page.getByText(/ into a new /)).toHaveCount(0);
  }
  // Earlier work was opened again since. The Host says that beside the owner's words and not in them.
  note!.outdated = true;
  await page.goto(`${orchard.url}#/tasks/t-pays?show=log&phase=t-pays-review`);
  orchard.mock.changed(["t-pays"]);
  await expect(mine(page, "Softer")).toContainText("Said before your newest yes");
  await expect(mine(page, "Softer").getByRole("button", { name: "Change it" })).toHaveAccessibleDescription("Your message has these words already.");
  await page.goto(`${orchard.url}#/tasks/t-pays`);
  await wording.fill("Softer still");
  await expect(page.getByRole("button", { name: "Change it" })).toHaveAccessibleDescription(/^The message that you were changing does not wait any more\. Look whether/);
});

test("what an agent got without a word is promised to nobody once the step is done", async ({ page, orchard }) => {
  const [phase, task] = orchard.mock.phase("t-pays-review");
  const unsure = { state: "unsure", at: new Date().toISOString(), mayChange: false, mayTakeBack: false } as const;
  phase.waiting = [{ id: "m7", kind: "note", text: "Louder", at: new Date().toISOString(), fate: unsure }];
  await orchard.open("tasks/t-pays?show=log&phase=t-pays-review");
  await expect(mine(page, "Louder")).toContainText("Your words wait for whoever works next");
  phase.status = "done";
  orchard.mock.changed([task.id]);
  await expect(mine(page, "Louder")).toContainText("Nobody knows whether it read it. This step is done");
  await expect(mine(page, "Louder").getByRole("button")).toHaveCount(0);
});

test("nobody says that an agent ended which may still work, or that one got what nobody knows of", async ({ page, orchard }) => {
  const [phase, task] = orchard.mock.phase("t-pays-review");
  const fate = { mayChange: false, mayTakeBack: false } as const;
  phase.waiting = [{ id: "m7", kind: "note", text: "Louder", at: new Date().toISOString(), fate: { ...fate, state: "may_work", at: new Date().toISOString() } }];
  await orchard.open("tasks/t-pays?show=log&phase=t-pays-review");
  await expect(mine(page, "Louder")).toContainText(/An agent got it at \d\d:\d\d\. Nobody knows whether it read it, and it is not certain yet that it has ended\. Your words wait for whoever works next/);
  phase.waiting[0]!.fate = { ...fate, state: "unknown" };
  orchard.mock.changed([task.id]);
  await expect(mine(page, "Louder")).toContainText("Nobody knows whether an agent got it. Your words wait for whoever works next");
  await expect(mine(page, "Louder")).not.toContainText("An agent got it");
  await expect(mine(page, "Louder").getByRole("button")).toHaveCount(0);
});

test("a note to a task can be as long after a change as it could before", async ({ page, orchard }) => {
  const [phase] = orchard.mock.phase("t-pays-review");
  const long = "Louder. ".repeat(600).trim();
  phase.waiting = [{ id: "m7", kind: "note", text: long, at: new Date().toISOString(), fate: { state: "waits", mayChange: true, mayTakeBack: true } }];
  await orchard.open("tasks/t-pays");
  await page.getByRole("button", { name: "Change", exact: true }).click();
  await page.getByRole("textbox", { name: "Your message" }).fill(`${long} Softer.`);
  await page.getByRole("button", { name: "Change it" }).click();
  await expect(page.getByRole("textbox", { name: "Your message" })).toHaveCount(0);
  expect(orchard.sent().at(-1)!.body).toMatchObject({ was: long, text: `${long} Softer.` });
  // A message in a thread has a limit, and says so before the Host has to.
  begun(orchard);
  await page.goto(`${orchard.url}#/threads/h3`);
  await mine(page, "Think long").getByRole("button", { name: "Change", exact: true }).click();
  await page.getByRole("textbox", { name: "Your message" }).fill(long);
  await expect(page.getByRole("button", { name: "Change it" })).toHaveAccessibleDescription(/At most 4000 are possible/);
});

for (const elsewhere of [false, true]) test(`other words for a note count under the approval that the owner saw${elsewhere ? ", also if it is from while they were elsewhere" : ""}`, async ({ page, orchard }) => {
  const [phase, task] = orchard.mock.phase("t-pays-review");
  phase.waiting = [{ id: "m7", kind: "note", text: "Louder", at: new Date().toISOString(), fate: { state: "waits", mayChange: true, mayTakeBack: true } }];
  await orchard.open("tasks/t-pays");
  await page.getByRole("button", { name: "Change", exact: true }).click();
  await page.getByRole("textbox", { name: "Your message" }).fill("Softer");
  if (elsewhere) {
    await page.goto(`${orchard.url}#/threads/h1`);
    await expect(page.locator("h1")).toHaveText(/^Should a finished task/);
  }
  orchard.mock.approvedAgain(task);
  const { number } = task.design.publication!;
  orchard.mock.changed([task.id]);
  if (elsewhere) await page.goto(`${orchard.url}#/tasks/t-pays`);
  await expect(page.getByRole("group", { name: "What changed" })).toContainText("the brief, approved again at");
  await expect(page.getByRole("button", { name: "Change it" })).toHaveAttribute("aria-disabled", "true");
  await page.getByRole("button", { name: "I read what changed" }).click();
  await page.getByRole("button", { name: "Change it" }).click();
  await expect(page.getByRole("textbox", { name: "Your message" })).toHaveCount(0);
  expect(orchard.sent().at(-1)!.body).toMatchObject({ was: "Louder", text: "Softer", publication: number });
});

test("words that were taken back are gone, also if many newer messages came since", async ({ page, orchard }) => {
  const one = begun(orchard);
  const [first] = one.talk;
  // The full stop keeps the time away, which stands right behind: "Newer 10" at 0:34 would be a "Newer 100" too.
  const newer = (i: number) => ({ ...first!, n: first!.n + i, text: `Newer ${i}.`, state: "answered" as const, fate: { state: "read" as const, mayChange: false, mayTakeBack: false } });
  one.talk.push(...Array.from({ length: 99 }, (_, i) => newer(i + 1)));
  await orchard.open("threads/h3");
  await expect(mine(page, "Think long")).toHaveCount(1);
  Object.assign(first!, { text: "", state: "answered", fate: { state: "taken_back", mayChange: false, mayTakeBack: false } });
  one.talk.push(newer(100));
  orchard.mock.changed([], [], [one.id]);
  await expect(mine(page, "Newer 100.")).toBeVisible();
  // At the very beginning too, where it stood.
  await expect(async () => {
    await page.mouse.move(600, 300);
    await page.mouse.wheel(0, -20_000);
    await expect(page.getByText(/^You took a message back/)).toBeVisible({ timeout: 500 });
  }).toPass();
  await expect(mine(page, "Think long")).toHaveCount(0);
});

test("newer messages come in one step, also after one was taken back", async ({ page, orchard }) => {
  // The place of rows that are not drawn yet is as high as many of them. One that came for a moment would move everything.
  await page.addInitScript(() => new MutationObserver((all) => {
    const came = all.flatMap(({ addedNodes }) => [...addedNodes]);
    if (came.some((one) => one instanceof Element && one.matches("[role=log] div:empty"))) document.documentElement.dataset.gap = "came";
  }).observe(document, { subtree: true, childList: true }));
  const one = begun(orchard);
  const [first] = one.talk;
  const newer = (i: number) => ({ ...first!, n: first!.n + i, text: `Newer ${i}.`, state: "answered" as const, fate: { state: "read" as const, mayChange: false, mayTakeBack: false } });
  one.talk.push(...Array.from({ length: 99 }, (_, i) => newer(i + 1)));
  await orchard.open("threads/h3");
  await expect(mine(page, "Think long")).toHaveCount(1);
  Object.assign(first!, { text: "", state: "answered", fate: { state: "taken_back", mayChange: false, mayTakeBack: false } });
  one.talk.push(newer(100));
  orchard.mock.changed([], [], [one.id]);
  await expect(mine(page, "Newer 100.")).toBeVisible();
  await expect(page.locator("html")).not.toHaveAttribute("data-gap");
});

test("rows that go while the page waits for them to come near leave no error", async ({ page, orchard }) => {
  // The browser may say that something came near when the page has just taken it out. Here it always does, and at once.
  await page.addInitScript(() => {
    const Real = IntersectionObserver;
    const looking = new Map<IntersectionObserver, { at: Element; tell: () => void }>();
    window.IntersectionObserver = class extends Real {
      readonly #tell: IntersectionObserverCallback;
      constructor(tell: IntersectionObserverCallback, options?: IntersectionObserverInit) {
        // Rows that are not drawn yet stay so here, however near they come. Else each step up draws some for good, and in the end all.
        super((seen) => {
          const drawn = seen.filter(({ target }) => target.hasChildNodes());
          if (drawn.length) tell(drawn, this);
        }, options);
        this.#tell = tell;
      }
      override observe(at: Element) {
        super.observe(at);
        looking.set(this, { at, tell: () => this.#tell([{ isIntersecting: true, target: at } as unknown as IntersectionObserverEntry], this) });
      }
      override disconnect() { super.disconnect(); looking.delete(this); }
    };
    const remove = Node.prototype.removeChild;
    Node.prototype.removeChild = function <T extends Node>(child: T): T {
      const gone = remove.call(this, child) as T;
      for (const [look, { at, tell }] of looking) if (gone.contains(at)) { looking.delete(look); tell(); }
      return gone;
    };
  });
  const one = begun(orchard);
  const [first] = one.talk;
  const read = (n: number) => ({ ...first!, n, text: `Number ${n}!`, state: "answered" as const, fate: { state: "read" as const, mayChange: false, mayTakeBack: false } });
  one.talk.splice(0, 1, ...Array.from({ length: 400 }, (_, i) => read(i + 1)));
  await orchard.open("threads/h3");
  await expect(mine(page, "Number 400!")).toBeInViewport();
  const undrawn = page.locator("[role=log] div:empty");
  await expect(async () => {
    await page.mouse.move(600, 300);
    await page.mouse.wheel(0, -20_000);
    expect(await undrawn.count()).toBeGreaterThan(0);
  }).toPass();
  await page.evaluate(() => { location.hash = "#/work"; });
  await expect(page.getByRole("log")).toHaveCount(0);
});

test("only what no worker has stands as on its way, whatever it is", async ({ page, orchard }) => {
  const [phase, task] = orchard.mock.phase("t-pays-review");
  const at = new Date().toISOString();
  phase.waiting = [
    { id: "m7", kind: "note", text: "Louder", at, fate: { state: "waits", mayChange: true, mayTakeBack: true } },
    { id: "m8", kind: "decision", text: "The clock at home counts", at },
  ];
  await orchard.open("tasks/t-pays");
  const main = page.getByRole("main");
  await expect(main.getByRole("heading", { name: "On its way to the worker" })).toBeVisible();
  await expect(main.getByText("The clock at home counts")).toBeVisible();
  Object.assign(phase.waiting[1]!, { hasIt: true });
  orchard.mock.changed([task.id]);
  await expect(main.getByText("The clock at home counts")).toHaveCount(0);
  await expect(main.getByText("Louder")).toBeVisible();
  Object.assign(phase.waiting[0]!, { hasIt: true, fate: { state: "got", at, mayChange: false, mayTakeBack: false } });
  orchard.mock.changed([task.id]);
  await expect(main.getByText("On its way to the worker")).toHaveCount(0);
  await page.goto(`${orchard.url}#/tasks/t-pays?show=log&phase=t-pays-review`);
  await expect(mine(page, "Louder")).toContainText(/The agent got it at/);
});

test("an older page that comes too late never says that nothing stands before it", async ({ page, orchard }) => {
  const one = begun(orchard);
  const [first] = one.talk;
  const read = (n: number) => ({ ...first!, n, text: `Number ${n}!`, state: "answered" as const, fate: { state: "read" as const, mayChange: false, mayTakeBack: false } });
  one.talk.splice(0, 1, read(1), { ...first!, n: 2 }, ...Array.from({ length: 99 }, (_, i) => read(i + 3)));
  let release = () => undefined as void;
  const late = new Promise<void>((done) => { release = done; });
  const asked: string[] = [];
  await page.route(/messages\?before=/, async (route) => {
    asked.push(new URL(route.request().url()).search);
    if (asked.length === 1) await late;
    await route.continue();
  });
  await orchard.open("threads/h3");
  const up = async (sees: () => Promise<void>) => expect(async () => {
    await page.mouse.move(600, 300);
    await page.mouse.wheel(0, -20_000);
    await sees();
  }).toPass();
  await up(async () => expect(asked).toEqual(["?before=2"]));
  // Far from the beginning, so the page does not ask at once for what stands before the new newest ones.
  await page.mouse.wheel(0, 40_000);
  await expect(mine(page, "Number 101!")).toBeInViewport();
  Object.assign(one.talk[1]!, { text: "", state: "answered", fate: { state: "taken_back", mayChange: false, mayTakeBack: false } });
  one.talk.push(read(102));
  orchard.mock.changed([], [], [one.id]);
  await expect(page.getByText("Think long about this")).toHaveCount(0);
  await expect(mine(page, "Number 102!")).toBeVisible();
  expect(asked).toHaveLength(1);
  const came = page.waitForResponse(/before=2$/);
  release();
  await came;
  await up(async () => expect(mine(page, "Number 1!")).toBeVisible({ timeout: 500 }));
  await expect(page.getByText(/^You took a message back/)).toHaveCount(1);
});

/** The Lead is at work while the owner writes, and each `news` pushes Stop up: somebody else gives the Lead another account, and the page says so at Send. */
async function pushed(page: Page, { mock, open }: Orchard) {
  const lead = mock.project("prj-orchard").lead!;
  const others = mock.world.accounts.filter(({ id, available }) => available && id !== lead.accountId).map(({ id }) => id);
  await open("projects/prj-orchard/lead");
  await page.getByRole("textbox", { name: "Write to the Lead" }).fill("Look at the flag first");
  const stop = page.getByRole("button", { name: "Stop", exact: true });
  const read = page.getByRole("button", { name: "I read what changed" });
  await expect(stop).toBeEnabled();
  await rested(stop);
  const middle = async (of: Locator) => { const { x, y, width, height } = (await of.boundingBox())!; return { x: x + width / 2, y: y + height / 2 }; };
  const news = () => {
    others.push(lead.accountId);
    lead.accountId = others.shift()!;
    mock.changed([], ["prj-orchard"]);
  };
  // Once to see where both go, and back.
  const was = await middle(stop);
  news();
  await expect(read).toBeVisible();
  const [at, box] = [await middle(stop), await middle(read)];
  expect(was.y - at.y).toBeGreaterThan(20);
  await read.click();
  await expect(read).toHaveCount(0);
  await rested(stop);
  expect(Math.abs((await middle(stop)).y - was.y)).toBeLessThan(2);
  return { stop, read, news, at, box };
}

test("a finger that was down before Stop came under it does not stop the agent by going up", async ({ page, orchard }) => {
  const { stop, read, news, at } = await pushed(page, orchard);
  const lift = await presses(page, at);
  news();
  await expect(read).toBeVisible();
  // However long the finger rests there.
  await rested(stop);
  await lift();
  // A mouse taps only where it went down as well.
  if (test.info().project.name === "phone") await expect(page.getByText(NOTHING_SENT)).toBeVisible();
  expect(orchard.sent()).toEqual([]);
  // Not with the finger again: so soon that would be a double tap. And Stop stands higher now, above what the page says about the first one.
  await rested(stop);
  await stop.click();
  await expect.poll(() => orchard.sent().map(({ path }) => path)).toEqual(["/api/projects/prj-orchard/lead/stop"]);
});

test("a finger that was down before does not say that the owner read what changed", async ({ page, orchard }) => {
  const { read, news, box } = await pushed(page, orchard);
  const lift = await presses(page, box);
  news();
  await expect(read).toBeVisible();
  await lift();
  // On a desktop no click comes at all, so there is nothing to wait for.
  await page.waitForTimeout(300);
  await expect(read).toBeVisible();
  await read.click();
  await expect(read).toHaveCount(0);
});

test("news that pushes Stop up while the owner types still keeps a tap there from stopping the agent", async ({ page, orchard }) => {
  const { read, news, at } = await pushed(page, orchard);
  await slowly(page);
  await page.getByRole("textbox", { name: "Write to the Lead" }).press("a");
  news();
  await expect(read).toBeVisible();
  await page.mouse.click(at.x, at.y);
  await expect(page.getByText(NOTHING_SENT)).toBeVisible();
  expect(orchard.sent()).toEqual([]);
});

/** What each of these ran as, for a test that lets its agent go on by hand. */
const IDS = { "a thread": "h3", "the Lead": "prj-orchard", "the agent of a task": "t-pays-review" };
const SOON = "It goes on with your words as soon as its end is confirmed.";
const taps = (orchard: Orchard) => orchard.sent().filter(({ path }) => /(messages|notes|stop)$/.test(path));
const interrupts = async (page: Page, orchard: Orchard, who: keyof typeof PLACES) => {
  if (test.info().project.name === "phone") await page.setViewportSize({ width: 390, height: 844 });
  begun(orchard);
  const { at, field } = PLACES[who];
  await orchard.open(at);
  const box = page.getByRole("textbox", { name: field });
  await box.fill("Look at the flag first");
  return box;
};
const interrupt = (page: Page) => sendAs(page, "Interrupt");

for (const who of Object.keys(PLACES) as (keyof typeof PLACES)[]) {
  test(`${who}: an interrupt says what comes, asks for nothing, and the next words are queued again`, async ({ page, orchard }) => {
    const box = await interrupts(page, orchard, who);
    await interrupt(page);
    const log = page.getByRole("log");
    await expect(log.getByText(SOON)).toBeVisible();
    await expect(log).toContainText("You interrupted it.");
    await expect(mine(page, "Look at the flag first")).toContainText("Waits in line");
    expect(taps(orchard).map(({ body }) => body)).toEqual([expect.objectContaining({ text: "Look at the flag first", working: true, interrupt: true })]);
    // Nothing here starts another one meanwhile, and one tap ends it all.
    await expect(page.getByRole("button", { name: "Stop", exact: true }).last()).toBeVisible();
    await expect(page.getByRole("button", { name: /^(Continue|Start(?! fresh$)|Send it now)/ })).toHaveCount(0);
    await audit(page);

    orchard.mock.goesOnIn(IDS[who]);
    await expect(log.getByText(SOON)).toHaveCount(0);
    await expect(send(page)).toHaveText("Queue");
    await expect(box).toHaveValue("");
    await box.fill("And then the test");
    await send(page).click();
    await expect(mine(page, "And then the test")).toContainText("Waits in line");
    expect(taps(orchard).at(-1)!.body).not.toHaveProperty("interrupt");
  });

  test(`${who}: whatever keeps it from going on stands there, with the words`, async ({ page, orchard }) => {
    await interrupts(page, orchard, who);
    await interrupt(page);
    const log = page.getByRole("log");
    await expect(log.getByText(SOON)).toBeVisible();
    await page.getByRole("button", { name: "Stop", exact: true }).last().click();
    await expect(log).toContainText("It did not go on. You stopped it.");
    await expect(mine(page, "Look at the flag first")).toContainText("Not read");
    expect(taps(orchard)).toHaveLength(2);
    orchard.mock.goesOnIn(IDS[who]);
    await expect(log).toContainText("It did not go on. You stopped it.");
    await audit(page);
  });

  test(`${who}: an interrupt whose answer was lost goes out again as it was, and only then`, async ({ page, orchard }) => {
    const box = await interrupts(page, orchard, who);
    // A page that has the news first goes on without a word.
    orchard.mock.loseAnswers = orchard.mock.loseNews = true;
    await interrupt(page);
    await expect(page.getByText(/did not answer|not known whether/).first()).toBeVisible();
    orchard.mock.loseAnswers = orchard.mock.loseNews = false;
    // It did arrive. So nothing is left to send, whatever the agent does by now.
    await expect(mine(page, "Look at the flag first")).toBeVisible();
    orchard.mock.goesOnIn(IDS[who]);
    await expect(box).toHaveValue("");
    await expect(send(page)).toHaveText("Queue");
    // Whoever tapped again meanwhile sent the very same thing.
    expect(new Set(taps(orchard).map(({ body }) => JSON.stringify(body))).size).toBe(1);
    expect(taps(orchard)[0]!.body).toMatchObject({ interrupt: true });
  });
}

test("whoever starts fresh instead of an interrupted Lead reads first that it does not go on", async ({ page, orchard }) => {
  const box = await interrupts(page, orchard, "the Lead");
  await interrupt(page);
  const log = page.getByRole("log");
  await expect(log.getByText(SOON)).toBeVisible();
  await page.getByRole("button", { name: "Start fresh", exact: true }).click();
  const asks = page.getByRole("dialog", { name: "Start fresh with a new Lead?" });
  await expect(asks).toContainText("You interrupted the Lead, and it is about to go on with your words. This keeps it from that.");
  await audit(page);
  // It can go on while they read. Then this would stop an agent at work, which they did not read.
  orchard.mock.goesOnIn(IDS["the Lead"]);
  await expect(asks).toContainText("The Lead is at work, and this stops it now.");
  await expect(asks).not.toContainText("about to go on");
  await expect(asks.getByRole("button", { name: "Start fresh", exact: true })).toHaveAttribute("aria-disabled", "true");
  expect(taps(orchard)).toHaveLength(1);
  await asks.getByRole("button", { name: "Cancel" }).click();

  await box.fill("No, the test first");
  await interrupt(page);
  await expect(log.getByText(SOON)).toBeVisible();
  await page.getByRole("button", { name: "Start fresh", exact: true }).click();
  await asks.getByRole("button", { name: "Start fresh", exact: true }).click();
  await expect(asks).toHaveCount(0);
  await expect(log).toContainText("It did not go on. You refreshed the Lead.");
  await expect(mine(page, "No, the test first")).toBeVisible();
});

test("another model for an interrupted Lead is asked about first, because that Lead then does not go on", async ({ page, orchard }) => {
  await interrupts(page, orchard, "the Lead");
  await interrupt(page);
  const log = page.getByRole("log");
  await expect(log.getByText(SOON)).toBeVisible();
  const had = orchard.sent().length;
  await asksFor(page, "GPT Large");
  const asks = page.getByRole("dialog", { name: "Change the model of the Lead?" });
  await expect(asks).toContainText("You interrupted the Lead, and it is about to go on with your words. This keeps it from that. Questions that it was looking at come to you. Your words go to it with your next tap on Send.");
  await audit(page);
  expect(orchard.sent()).toHaveLength(had);
  // It went on while they read, and then this stops nothing.
  orchard.mock.goesOnIn(IDS["the Lead"]);
  await expect(asks).not.toContainText("about to go on");
  await expect(asks.getByRole("button", { name: "Change the model" })).toHaveAttribute("aria-disabled", "true");
  await asks.getByRole("button", { name: "Cancel" }).click();
  await expect(asks).toHaveCount(0);
  expect(orchard.sent()).toHaveLength(had);
});

test("in the settings too another model for an interrupted Lead says that it then does not go on", async ({ page, orchard }) => {
  await interrupts(page, orchard, "the Lead");
  await interrupt(page);
  await expect(page.getByRole("log").getByText(SOON)).toBeVisible();
  const had = orchard.sent().length;
  await page.goto(`${orchard.url}#/projects/prj-orchard/settings/lead`);
  await page.getByRole("button", { name: "Change the Lead" }).click();
  const form = page.locator(".panel").filter({ hasText: "Who sees questions first?" });
  await expect(form).not.toContainText("You interrupted the Lead");
  await asksFor(form, "GPT Large");
  await expect(form).toContainText("You interrupted the Lead, and it is about to go on with your words. Saving this keeps it from that. Questions that it was looking at come to you. Your words go to it with your next tap on Send.");
  await audit(page);
  // It went on while they read. The same account then lets it work.
  orchard.mock.goesOnIn(IDS["the Lead"]);
  await expect(form).toContainText("whether the Lead goes on");
  await expect(form).toContainText("The Lead at work goes on with what it has.");
  await expect(form).not.toContainText("keeps it from that");
  await takes(form, "Claude Code");
  await expect(form).toContainText("The Lead is at work, and saving this stops it now. Questions that it was looking at come to you.");
  expect(orchard.sent()).toHaveLength(had);
});

test("the page of a task asks for no start while an interrupted agent is about to go on", async ({ page, orchard }) => {
  if (test.info().project.name === "phone") await page.setViewportSize({ width: 390, height: 844 });
  await interrupts(page, orchard, "the agent of a task");
  await interrupt(page);
  await expect(page.getByRole("log").getByText(SOON)).toBeVisible();
  await page.goto(`${orchard.url}#/tasks/t-pays`);
  await expect(page.getByRole("heading", { name: "You interrupted the worker" })).toBeVisible();
  await expect(page.getByText(SOON, { exact: true })).toBeVisible();
  await expect(page.getByRole("button", { name: /^(Continue|Start)/ })).toHaveCount(0);
  await audit(page);
  orchard.mock.goesNotOnIn("t-pays-review", "It is not confirmed that it ended.");
  await expect(page.getByText("You interrupted it. It did not go on. It is not confirmed that it ended.")).toBeVisible();
  await expect(page.getByRole("button", { name: /^Continue/ })).toBeVisible();
  await audit(page);
});

test("while an interrupted agent ends, nobody sends words to it or calls the owner's own tap a change", async ({ page, orchard }) => {
  if (test.info().project.name === "phone") await page.setViewportSize({ width: 390, height: 844 });
  orchard.mock.endsSlowly = true;
  await interrupts(page, orchard, "the agent of a task");
  await interrupt(page);
  await expect(mine(page, "Look at the flag first")).toContainText("Waits in line");
  await expect(send(page)).toHaveAttribute("aria-disabled", "true");
  await expect(page.getByText("Changed while you were here")).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Stop", exact: true }).last()).toBeVisible();
  await page.goto(`${orchard.url}#/tasks/t-pays`);
  await expect(page.getByRole("heading", { name: "You interrupted the worker" })).toBeVisible();
  await expect(page.getByText(/ at work on /)).toHaveCount(0);
  await audit(page);

  orchard.mock.goesOnIn(IDS["the agent of a task"]);
  await expect(page.getByText(/ at work on /)).toBeVisible();
  await expect(page.getByText("Changed while you were here")).toHaveCount(0);
});

test("an interrupt whose answer was lost never ends the next run, also if its words were changed elsewhere", async ({ page, orchard }) => {
  const [phase, task] = orchard.mock.phase(IDS["the agent of a task"]);
  await interrupts(page, orchard, "the agent of a task");
  orchard.mock.loseAnswers = orchard.mock.loseNews = true;
  await interrupt(page);
  await expect(page.getByText(/did not answer|not known whether/).first()).toBeVisible();
  // Chrome sends it again by itself too.
  const before = taps(orchard).length;
  phase.waiting.find(({ text }) => text === "Look at the flag first")!.text = "Look at the bell first";
  orchard.mock.goesOnIn(phase.id);
  orchard.mock.loseAnswers = orchard.mock.loseNews = false;
  orchard.mock.changed([task.id]);
  await expect(mine(page, "Look at the bell first")).toBeVisible();
  // Stop and Send each ask for it.
  const read = page.getByRole("button", { name: "I read what changed" });
  await expect(async () => {
    while (await read.count()) await read.first().click({ timeout: 500 });
    if (taps(orchard).length === before) await send(page).click({ timeout: 500 });
    expect(taps(orchard).length).toBeGreaterThan(before);
  }).toPass();
  // The very same tap, and nothing that names the agent that is at work now.
  expect(new Set(taps(orchard).map(({ body }) => JSON.stringify(body))).size).toBe(1);
  expect(phase.run).toMatchObject({ generation: (taps(orchard)[0]!.body as { generation: number }).generation + 1 });
  expect(phase.run!.interrupted).toBeUndefined();
});

test("words that the owner clears while their interrupt is on its way do not swallow the next one", async ({ page, orchard }) => {
  const id = IDS["the agent of a task"], [phase] = orchard.mock.phase(id);
  const box = await interrupts(page, orchard, "the agent of a task");
  // The Host has it, and the page hears neither an answer nor the news.
  orchard.mock.loseNews = true;
  let lose = () => {};
  const lost = new Promise<void>((resolve) => { lose = resolve; });
  await page.route("**/notes", async (route) => { await route.fetch(); await lost; await route.abort(); }, { times: 1 });
  await interrupt(page);
  await expect.poll(() => taps(orchard).length).toBe(1);
  await page.goto(`${orchard.url}#/tasks/t-pays`);
  await page.goto(`${orchard.url}#/${PLACES["the agent of a task"].at}`);
  await expect(box).toHaveValue("Look at the flag first");
  await box.fill("");
  lose();
  orchard.mock.loseNews = false;
  orchard.mock.goesOnIn(id);
  await expect(mine(page, "Look at the flag first")).toBeVisible();
  await expect.poll(() => phase.run!.generation).toBe((taps(orchard)[0]!.body as { generation: number }).generation + 1);
  await box.fill("Look at the flag first");
  await expect(async () => {
    const read = page.getByRole("button", { name: "I read what changed" });
    while (await read.count()) await read.first().click({ timeout: 500 });
    if (taps(orchard).length === 1) await interrupt(page);
    expect(taps(orchard)).toHaveLength(2);
  }).toPass();
  const [first, second] = taps(orchard);
  expect(second!.body.requestId).not.toBe(first!.body.requestId);
  expect(second!.body).toMatchObject({ interrupt: true, generation: phase.run!.generation });
  await expect(mine(page, "Look at the flag first")).toHaveCount(2);
});

test("words that the owner wrote anew after an interrupt that got lost go out in the usual way, and stop nobody", async ({ page, orchard }) => {
  const box = await interrupts(page, orchard, "the agent of a task");
  let lose = () => {};
  const lost = new Promise<void>((resolve) => { lose = resolve; });
  // The Host never hears of it.
  await page.route("**/notes", async (route) => { await lost; await route.abort(); }, { times: 1 });
  const first = page.waitForRequest("**/notes");
  await interrupt(page);
  expect((await first).postDataJSON()).toMatchObject({ interrupt: true });
  await page.goto(`${orchard.url}#/tasks/t-pays`);
  await page.goto(`${orchard.url}#/${PLACES["the agent of a task"].at}`);
  await expect(box).toHaveValue("Look at the flag first");
  const failed = page.waitForEvent("requestfailed", (request) => request.url().endsWith("/notes"));
  await box.fill("");
  await box.fill("Look at the flag first");
  // Whoever is in a hurry does not bring the first one back either.
  await expect(send(page)).toHaveAccessibleDescription(/What you sent before is still on its way\./);
  await expect(send(page)).toHaveAttribute("aria-disabled", "true");
  await (test.info().project.name === "phone" ? send(page).click({ force: true }) : box.press("Enter"));
  lose();
  await failed;
  await expect(send(page)).toHaveText("Queue");
  await expect(others(page)).toBeVisible();
  await expect(page.getByText(/will not happen twice/)).toHaveCount(0);
  await send(page).click();
  await expect.poll(() => taps(orchard).length).toBe(1);
  const { body } = taps(orchard)[0]!;
  expect(body).toMatchObject({ text: "Look at the flag first" });
  expect(body.interrupt).toBeUndefined();
  expect(body.requestId).not.toBe((await first).postDataJSON().requestId);
  await expect(tray(page)).toContainText("Look at the flag first");
});

test("words that the owner writes anew while the same ones are on their way stay when those arrive", async ({ page, orchard }) => {
  begun(orchard);
  const { at, field } = PLACES["the agent of a task"], box = page.getByRole("textbox", { name: field });
  await orchard.open(at);
  await box.fill("Look at the flag first");
  orchard.mock.loseNews = true;
  let lose = () => {};
  const lost = new Promise<void>((resolve) => { lose = resolve; });
  await page.route("**/notes", async (route) => { await route.fetch(); await lost; await route.abort(); }, { times: 1 });
  await send(page).click();
  await expect.poll(() => taps(orchard).length).toBe(1);
  await page.goto(`${orchard.url}#/tasks/t-pays`);
  await page.goto(`${orchard.url}#/${at}`);
  await box.fill("");
  await box.fill("Look at the flag first");
  lose();
  orchard.mock.loseNews = false;
  orchard.mock.changed(["t-pays"]);
  await expect(mine(page, "Look at the flag first")).toBeVisible();
  await expect(page.getByText(/not known whether/)).toHaveCount(0);
  await expect(box).toHaveValue("Look at the flag first");
  await send(page).click();
  await expect(mine(page, "Look at the flag first")).toHaveCount(2);
  const [first, second, ...more] = taps(orchard);
  expect(more).toEqual([]);
  expect(second!.body.requestId).not.toBe(first!.body.requestId);
  await expect(box).toHaveValue("");
});

/** The tap never comes to the Host, and the page cannot know that. */
const goesNowhere = async (page: Page) => {
  const taps = /\/(messages|notes)$/;
  await page.route(taps, (route) => (route.request().method() === "POST" ? route.abort() : route.fallback()));
  await interrupt(page);
  await expect(page.getByText(/not known whether/).first()).toBeVisible();
  // The same tap once more says what it does.
  await expect(send(page)).toHaveText("Interrupt");
  await page.unroute(taps);
};

for (const who of Object.keys(PLACES) as (keyof typeof PLACES)[]) test(`${who}: whoever signs in again has not chosen to interrupt with words that went nowhere`, async ({ page, orchard }) => {
  const box = await interrupts(page, orchard, who);
  await goesNowhere(page);
  orchard.mock.endSessions();
  await page.getByLabel("One-time code").fill(orchard.mock.code);
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(box).toHaveValue("Look at the flag first");
  await expect(send(page)).toHaveText("Queue");
  expect(taps(orchard)).toEqual([]);
});

test("words that may have interrupted the worker are not left as a note in another window", async ({ page, orchard }) => {
  await interrupts(page, orchard, "the agent of a task");
  await goesNowhere(page);
  await page.goto(`${orchard.url}#/tasks/t-pays`);
  const window = await more(page, "Leave a note for the worker…");
  const leave = window.getByRole("button", { name: "Leave this note" });
  await expect(leave).toHaveAttribute("aria-disabled", "true");
  await expect(leave).toHaveAccessibleDescription("It is not known whether you interrupted the worker with these words. Send them again from its thread, or change them.");
  await audit(page);
  const [phase, task] = orchard.mock.phase(IDS["the agent of a task"]);
  phase.status = "stopped";
  phase.run!.endedAt = new Date().toISOString();
  orchard.mock.changed([task.id]);
  await expect(leave).toHaveAccessibleDescription("It is not known whether you interrupted the worker with these words. Change them to leave them as a note.");
  // Other words are a tap of their own, and that one only waits.
  await window.getByLabel("Note", { exact: true }).fill("Look at the test first");
  await expect(leave).toHaveAttribute("aria-disabled", "true");
  await window.getByRole("button", { name: "I read what changed" }).click();
  await leave.click();
  await expect(page.getByText("Note left for the worker")).toBeVisible();
  expect(taps(orchard)).toHaveLength(1);
  expect(taps(orchard)[0]!.body).toMatchObject({ text: "Look at the test first" });
  expect(taps(orchard)[0]!.body).not.toHaveProperty("interrupt");
});

for (const by of ["key", "click"]) test(`the ${by} for another way does not bring an interrupt back that never arrived`, async ({ page, orchard }) => {
  test.skip(test.info().project.name === "phone", "There are no such keys.");
  await usually(page, "interrupt");
  const box = await interrupts(page, orchard, "the agent of a task");
  await goesNowhere(page);
  // Usually these steer.
  const stays = page.getByText("It is not known whether this arrived, so it only goes out again as it was: Interrupt. Nothing was sent now. To send it in another way, change it first.");
  await expect(stays).toHaveCount(0);
  await expect(send(page)).toHaveAttribute("aria-disabled", "false");
  if (by === "key") await box.press(`${mod}+Enter`);
  else await send(page).click({ modifiers: [mod] });
  await expect(stays).toBeVisible();
  await audit(page);
  expect(taps(orchard)).toEqual([]);
  // A tap that gets lost too was sent, so the page does not go on saying that nothing was.
  await page.route("**/notes", (route) => route.abort());
  const lost = page.waitForRequest("**/notes");
  await send(page).click();
  await lost;
  await expect(send(page)).toHaveAttribute("aria-disabled", "false");
  await expect(send(page)).toHaveText("Interrupt");
  await expect(stays).toHaveCount(0);
  await page.unroute("**/notes");
  await send(page).click();
  await expect.poll(() => taps(orchard).length).toBe(1);
  expect(taps(orchard)[0]!.body).toMatchObject({ text: "Look at the flag first", interrupt: true });
});

test("a note that got lost before the agent began has a button with a name in its thread", async ({ page, orchard }) => {
  if (test.info().project.name === "phone") await page.setViewportSize({ width: 390, height: 844 });
  const [phase, task] = orchard.mock.phase(IDS["the agent of a task"]);
  Object.assign(phase.run!, { endedAt: new Date().toISOString(), ending: "stopped" });
  phase.status = "stopped";
  await orchard.open("tasks/t-pays");
  const window = await more(page, "Leave a note for the worker…");
  await window.getByLabel("Note", { exact: true }).fill("Look at the flag first");
  await page.route("**/notes", (route) => route.abort());
  const first = page.waitForRequest("**/notes");
  await window.getByRole("button", { name: "Leave this note" }).click();
  const lost = (await first).postDataJSON();
  await expect(page.getByText(/not known whether/).first()).toBeVisible();
  await page.unroute("**/notes");
  orchard.mock.nextIn(IDS["the agent of a task"]);
  orchard.mock.changed([task.id]);
  await page.goto(`${orchard.url}#/${PLACES["the agent of a task"].at}`);
  await expect(page.getByRole("textbox", { name: "Tell the worker something" })).toHaveValue("Look at the flag first");
  await expect(send(page)).toHaveText("Queue");
  // It is the same tap, so there is nothing to choose.
  await expect(others(page)).toHaveCount(0);
  await audit(page);
  expect(taps(orchard)).toEqual([]);
  // What the page says of the first try can lie over the button of a phone.
  await page.getByRole("button", { name: "Dismiss" }).click();
  await send(page).click();
  await expect.poll(() => taps(orchard).map(({ body }) => body)).toEqual([lost]);
});

test("a thread whose agent is about to go on is not put away", async ({ page, orchard }) => {
  await interrupts(page, orchard, "a thread");
  await interrupt(page);
  await expect(page.getByRole("log").getByText(SOON)).toBeVisible();
  const settle = page.getByRole("button", { name: "Settle", exact: true });
  await expect(settle).toHaveAccessibleDescription(/^Not while an agent is at work/);
  orchard.mock.goesNotOnIn(IDS["a thread"], "It is not confirmed that it ended.");
  await expect(settle).toBeEnabled();
});

test("the menu of a thread whose agent is about to go on does not put it away either", async ({ page, orchard }) => {
  await interrupts(page, orchard, "a thread");
  await interrupt(page);
  await expect(page.getByRole("log").getByText(SOON)).toBeVisible();
  const menu = page.getByRole("menu");
  const puts = async (disabled: string | null) => {
    const row = (await sidebar(page)).locator(`[data-thread="${IDS["a thread"]}"]`);
    if (test.info().project.name === "phone") await row.locator("xpath=..").getByRole("button", { name: /^More about / }).click();
    else await row.click({ button: "right" });
    await expect(menu).toBeVisible();
    const all = await menu.getByRole("menuitem", { name: /^(Settle|Snooze…)$/ }).evaluateAll((all) => all.map((one) => [one.textContent, one.ariaDisabled]));
    expect(all).toEqual([["Snooze…", disabled], ["Settle", disabled]]);
  };
  await puts("true");
  await expect(menu).toContainText("Not while an agent is at work");
  await page.keyboard.press("Escape");
  await expect(menu).toHaveCount(0);
  orchard.mock.goesNotOnIn(IDS["a thread"], "It is not confirmed that it ended.");
  // A menu keeps to how the thread stood when it opened.
  await expect((await sidebar(page)).getByRole("list", { name: "Your turn" }).locator(`[data-thread="${IDS["a thread"]}"]`)).toBeVisible();
  await puts(null);
});

for (const who of Object.keys(PLACES) as (keyof typeof PLACES)[]) test(`${who}: the same words for whoever works next are a new tap, once the first ones arrived`, async ({ page, orchard }) => {
  const box = await interrupts(page, orchard, who);
  orchard.mock.loseAnswers = orchard.mock.loseNews = true;
  await interrupt(page);
  await expect(page.getByText(/not known whether/).first()).toBeVisible();
  orchard.mock.loseAnswers = orchard.mock.loseNews = false;
  await expect(mine(page, "Look at the flag first")).toBeVisible();
  orchard.mock.goesOnIn(IDS[who]);
  // The field for a task is there only while somebody works.
  await expect(box).toHaveValue("");
  await expect(send(page)).toHaveText("Queue");
  const before = taps(orchard);
  await box.fill("Look at the flag first");
  await interrupt(page);
  await expect(mine(page, "Look at the flag first")).toHaveCount(2);
  const [last] = taps(orchard).slice(before.length);
  expect(last!.body.requestId).not.toBe(before[0]!.body.requestId);
  expect(last!.body).toMatchObject({ interrupt: true, generation: (before[0]!.body as { generation: number }).generation + 1 });
});

for (const who of Object.keys(PLACES) as (keyof typeof PLACES)[]) test(`${who}: words that are seen to have arrived are a tap of the past, also while their answer is on its way`, async ({ page, orchard }) => {
  await interrupts(page, orchard, who);
  // The Host did it and told of it, and its answer gets lost much later.
  let breaks = () => {};
  const broken = new Promise<void>((done) => { breaks = done; });
  const at = /\/(messages|notes)$/;
  let gone: Promise<void> | undefined;
  await page.route(at, async (route) => {
    if (route.request().method() !== "POST" || gone) return route.fallback();
    gone = route.fetch().then(() => broken).then(() => route.abort());
    await gone;
  });
  await interrupt(page);
  await expect(mine(page, "Look at the flag first")).toBeVisible();
  const before = taps(orchard);
  expect(before).toHaveLength(1);
  await page.goto(`${orchard.url}#/`);
  await expect(page.getByRole("log")).toHaveCount(0);
  orchard.mock.goesOnIn(IDS[who]);
  await page.goto(`${orchard.url}#/${PLACES[who].at}`);
  const box = page.getByRole("textbox", { name: PLACES[who].field });
  await expect(box).toHaveValue("");
  const streams = orchard.mock.cursors.length;
  breaks();
  await gone;
  // The page lost Orchard with that answer, and found it again.
  await expect.poll(() => orchard.mock.cursors.length).toBeGreaterThan(streams);
  await expect(page.getByText(/not known whether/)).toHaveCount(0);
  await box.fill("Look at the flag first");
  await interrupt(page);
  await expect(mine(page, "Look at the flag first")).toHaveCount(2);
  const [last, ...more] = taps(orchard).slice(before.length);
  expect(more).toEqual([]);
  expect(last!.body.requestId).not.toBe(before[0]!.body.requestId);
  expect(last!.body).toMatchObject({ interrupt: true, generation: (before[0]!.body as { generation: number }).generation + 1 });
});

for (const who of Object.keys(PLACES) as (keyof typeof PLACES)[]) test(`${who}: an interrupt leaves nothing unsaved behind`, async ({ page, orchard }) => {
  await interrupts(page, orchard, who);
  // The page holds back whoever closes it while something is unsaved, and only then.
  const mayClose = () => page.evaluate(() => dispatchEvent(new Event("beforeunload", { cancelable: true })));
  await expect.poll(mayClose).toBe(false);
  await interrupt(page);
  await expect(page.getByRole("log").getByText(SOON)).toBeVisible();
  await expect.poll(mayClose).toBe(true);
});

/** The next tap learns that the owner is signed out. `ends` says whether that is so. */
const learns = async (page: Page, { mock }: Orchard, ends: boolean, first = false) => {
  const at = /\/(messages|notes)$/;
  await page.route(at, (route) => {
    if (route.request().method() !== "POST") return route.fallback();
    if (ends) mock.endSessions();
    return route.fulfill({ status: 401, json: { error: "signed_out", message: "Sign in again." } });
  });
  const streams = mock.cursors.length;
  if (first) await interrupt(page); else await send(page).click();
  await (ends ? expect(page.getByLabel("One-time code")).toBeVisible() : expect.poll(() => mock.cursors.length).toBeGreaterThan(streams));
  await page.unroute(at);
};

for (const who of Object.keys(PLACES) as (keyof typeof PLACES)[]) for (const first of [true, false]) test(`${who}: a ${first ? "first" : "second"} try that only learns of the end of the session leaves no interrupt behind`, async ({ page, orchard }) => {
  const box = await interrupts(page, orchard, who);
  if (!first) await goesNowhere(page);
  await learns(page, orchard, true, first);
  await page.getByLabel("One-time code").fill(orchard.mock.code);
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(box).toHaveValue("Look at the flag first");
  await expect(send(page)).toHaveText("Queue");
  expect(taps(orchard)).toEqual([]);
});

for (const who of Object.keys(PLACES) as (keyof typeof PLACES)[]) test(`${who}: a second try that is told by mistake that the owner is signed out goes out as the same tap`, async ({ page, orchard }) => {
  await interrupts(page, orchard, who);
  const ids = new Set<string>();
  page.on("request", (one) => { if (one.method() === "POST" && /\/(messages|notes)$/.test(one.url())) ids.add((one.postDataJSON() as { requestId: string }).requestId); });
  await goesNowhere(page);
  await learns(page, orchard, false);
  await expect(send(page)).toHaveAttribute("aria-disabled", "false");
  await send(page).click();
  await expect.poll(() => taps(orchard).length).toBe(1);
  expect(taps(orchard)[0]!.body).toMatchObject({ text: "Look at the flag first", interrupt: true });
  expect(ids.size).toBe(1);
});

for (const [where, { at, field, news }] of Object.entries({
  "one line": { at: "projects/new", field: "Repository folder", news: "/api/projects" },
  "many lines": { at: PLACES["the Lead"].at, field: PLACES["the Lead"].field, news: "/api/projects" },
  "a question above the page": { at: "tasks/t-pays?panel=artifact.t-pays.art-pull", field: "Text", news: "/api/artifacts/art-pull" },
})) {
  test(`letters stay while the page draws news in the middle of them: ${where}`, async ({ page, orchard }) => {
    const { comes, types } = await amid(page);
    if (field === "Text") orchard.mock.artifacts.fill();
    await orchard.open(at);
    if (field === "Repository folder") await useRepository(page);
    if (field === "Text") {
      await page.getByText(/^All actions and permissions/).click();
      await page.getByRole("button", { name: "Write a comment…", exact: true }).click();
    }
    const box = page.getByRole("textbox", { name: field, exact: true });
    await box.fill("/first end");
    await box.evaluate((el: HTMLInputElement) => el.setSelectionRange(6, 6));
    await comes(news, () => orchard.mock.changed(["t-pays"], ["prj-orchard"], [], ["art-pull"]));
    await types(" second");
    await expect(box).toHaveValue("/first second end");
    const heard = await box.evaluateHandle((el) => {
      const all: unknown[] = [];
      el.addEventListener("input", (event) => { all.push([(event as InputEvent).data, (event as InputEvent).inputType]); });
      return all;
    });
    await page.keyboard.insertText(" third");
    await expect(box, "and they went on at the same place").toHaveValue("/first second third end");
    expect(await heard.jsonValue(), "each letter is heard once, and as what it is").toEqual([[" third", "insertText"]]);
  });
}

for (const [before, letters] of [["Ye", "s"], ["", "Yes"]] as const) {
  test(`letters never count for a question that comes in the middle of them: ${before ? "after others" : "all at once"}`, async ({ page, orchard }) => {
    const { comes, types } = await amid(page);
    const [request] = orchard.mock.request("req-keep");
    request.options = [];
    await orchard.open("tasks/t-aside");
    const box = page.getByLabel("Your answer in your own words");
    await box.fill(before);
    await box.focus();
    await comes("/api/tasks/t-aside", () => {
      Object.assign(request, { version: 3, ask: "Delete them all now?" });
      orchard.mock.changed();
    });
    await types(letters);
    await expect(page.getByRole("heading", { name: "Delete them all now?" })).toBeVisible();
    await expect(box).toHaveValue("");
    await expect(page.locator("blockquote", { hasText: /^Yes$/ }), "they wait as words for the old question").toBeVisible();
    await page.getByRole("button", { name: "I read what changed" }).click();
    await expect(page.getByRole("button", { name: "Answer and continue" })).toHaveAttribute("aria-disabled", "true");
    expect(orchard.sent()).toEqual([]);
  });
}

test("an interrupt waits for a place only until the tap expires", async ({ page, orchard }) => {
  await interrupts(page, orchard, "the agent of a task");
  await interrupt(page);
  await expect(page.getByRole("log").getByText(SOON)).toBeVisible();
  const [phase, task] = orchard.mock.phase("t-pays-review");
  const project = orchard.mock.project(task.projectId);
  project.limits = { tasks: 1, running: ["other"], full: "1 task running", used: "0", ended: 1, readings: [] };
  const wait = "1 task running. It goes on when a place is free.";
  const unrelated = "The agent needs to sign in.";
  phase.run!.interrupted!.why = unrelated;
  orchard.mock.changed([task.id], [project.id]);
  await page.goto(`${orchard.url}#/tasks/t-pays`);
  const offer = page.getByRole("button", { name: /^Continue/ });
  const change = page.getByRole("link", { name: "Change limit" });
  await expect(page.getByRole("main")).toContainText(unrelated);
  await expect(change).toHaveCount(0);
  phase.run!.interrupted!.why = wait;
  phase.run!.interrupted!.projectLimit = true;
  orchard.mock.changed([task.id], [project.id]);
  await expect(page.getByRole("main")).toContainText(wait);
  await expect(change).toBeVisible();
  await expect(change).toHaveAttribute("href", `#/projects/${project.id}/settings/work?at=limits`);
  await expect(offer).toHaveCount(0);
  orchard.mock.goesNotOnIn(phase.id, "It waited too long.");
  await expect(page.getByRole("main")).toContainText("It did not go on. It waited too long.");
  await expect(offer).toBeDisabled();
  delete project.limits;
  orchard.mock.changed([task.id], [project.id]);
  await expect(offer).toBeEnabled();
});
