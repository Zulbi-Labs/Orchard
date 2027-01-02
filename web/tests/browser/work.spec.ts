// Guards tap, data: what a tap drops, completes and stops, and no words are lost
import { many } from "../../mock/many.ts";
import { newTasks } from "../../mock/story.ts";
import { related } from "../../mock/related.ts";
import type { Locator, Page } from "@playwright/test";
import { audit, choices, expect, more, needsYou, pick, sidebar, styled, tapRow, test } from "./orchard.ts";

/** Chooses one row of the list of initiatives. */
async function narrow(page: Page, to: string | RegExp): Promise<void> {
  await page.getByRole("button", { name: "Initiative: " }).click();
  await tapRow(page.getByRole("menu", { name: "Initiative: " }).getByRole("menuitemradio", { name: to, exact: true }));
  await expect(page.getByRole("menu")).toHaveCount(0);
}

const phone = () => test.info().project.name === "phone";
const main = (page: Page) => page.getByRole("main");
const rows = (page: Page) => main(page).getByRole("listitem");
const row = (page: Page, title: string) => rows(page).filter({ has: page.locator("a[data-task]").filter({ hasText: title }) });
const group = (page: Page, name: string) => main(page).getByRole("region", { name: new RegExp(`^${name}`) });
const names = (of: Locator) => of.locator("a[data-task]");
/** How many rows need the owner. */
const needing = (page: Page) => group(page, "Needs you").getByRole("listitem").count();

/** The button. Its calendar has the same label, also while it still fades out. */
const wantedBy = (page: Page) => page.getByRole("button", { name: /^Wanted by: / });

/** Turns the calendar of "Wanted by" to a month and takes a day of it. */
async function day(page: Page, month: string, name: string, look = async () => {}): Promise<void> {
  await wantedBy(page).click();
  const calendar = page.getByRole("dialog", { name: "Wanted by" });
  for (let turns = 0; turns < 36 && !(await calendar.getByRole("group", { name: month }).isVisible()); turns++) await calendar.getByRole("button", { name: "The next month" }).click();
  await look();
  await calendar.getByRole("button", { name: new RegExp(`\\b${name}$`) }).click();
  await expect(calendar).toHaveCount(0);
}

test("all work lists every task by what it is at, and says what each one needs or does", async ({ page, orchard }) => {
  await orchard.open();
  await (await sidebar(page)).getByRole("link", { name: "All work" }).click();
  const title = page.getByRole("heading", { level: 1 });
  await expect(title).toHaveText("All work");
  await expect(title).toBeFocused();
  await expect(main(page).getByRole("heading", { level: 2 })).toHaveText(["Needs you 7", "Working 2", "1 done"]);
  // What is over is a line that opens.
  const over = page.getByRole("button", { name: "1 done" });
  await expect(over).toHaveAttribute("aria-expanded", "false");
  await expect(rows(page)).toHaveCount(9);
  await over.press("Enter");
  await expect(over).toHaveAttribute("aria-expanded", "true");
  await expect(rows(page)).toHaveCount(10);
  await expect(row(page, "Keep unfinished edits")).toContainText("Question: How long should set-aside edits be kept?");
  await expect(row(page, "Refuse late saves")).toContainText("Result: Late saves are refused");
  await expect(row(page, "Write the first-run guide")).toContainText("Ready to approve");
  await expect(row(page, "Say when a council is worth it")).toContainText("Engineering pack");
  // The Lead looks at that one, so it needs nothing from the owner.
  await expect(group(page, "Working")).toContainText("The Lead looks at its question");
  await expect(row(page, "Show who pays").getByRole("img", { name: "Build: done, Review: working, Merged: not yet" })).toBeVisible({ visible: !phone() });
  await audit(page);
});

test("what needs the owner stands in the order of Home, and the rest by priority", async ({ page, orchard }) => {
  const { mock } = orchard;
  mock.home.own.set("t-names", "urgent");
  mock.home.own.set("t-council", "urgent");
  await orchard.open();
  await needsYou(page, 8);
  const home = await page.getByRole("table", { name: "Needs you" }).getByRole("link").allTextContents();
  const order = [...new Set(home.map((name) => name.replace(/^[^:]+: /, "")))];
  await page.goto(`${orchard.url}#/work`);
  await expect(names(group(page, "Needs you"))).toHaveText(order);
  await expect(names(group(page, "Working"))).toHaveText(["Name branches the same way everywhere", "Show who pays before every start"]);
  await expect(row(page, "Name branches")).toContainText("Urgent");
});

test("what waits says for what, and with a merge or a flag also until when", async ({ page, orchard }) => {
  related(orchard.mock);
  await orchard.open("projects/prj-orchard");
  await expect(row(page, "Book for a group")).toContainText("After “Hold a place while someone pays”");
  await expect(row(page, "Book a whole course")).toContainText(/After “.+” and 2 more tasks/);
  await expect(row(page, "Remind people")).toContainText("After “Renew monthly passes automatically” is merged");
});

test("a tap on the dots of a task opens it like the rest of its row, which also says what they mean", async ({ page, orchard }) => {
  await orchard.open("work");
  const one = row(page, "Refuse late saves");
  await expect(one).toHaveAttribute("title", /^Build: .+, Merged: not yet$/);
  test.skip(test.info().project.name === "phone", "A phone has no room for the dots.");
  const { x, y, width, height } = (await one.getByRole("img", { name: /^Build: / }).boundingBox())!;
  await page.mouse.click(x + width / 2, y + height / 2);
  await expect(page).toHaveURL(/#\/tasks\/t-late/);
});

test("a list of new tasks stands with what needs the owner, on the page of its project too", async ({ page, orchard }) => {
  const { world } = orchard.mock;
  world.proposals.push({ ...newTasks(world.projects[0]!, world.packs[0]!), projectId: "prj-pack" });
  await orchard.open("projects/prj-pack");
  await expect(group(page, "Needs you").getByRole("listitem")).toHaveCount(2);
  await group(page, "Needs you").getByRole("link", { name: "3 new tasks" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(/new tasks/i);
});

test("what needs the owner and is no task stands above every view, and a filter that hides some says how many", async ({ page, orchard }) => {
  const { world } = orchard.mock;
  world.proposals.push({ ...newTasks(world.projects[0]!, world.packs[0]!), projectId: "prj-orchard" });
  await orchard.open("projects/prj-orchard");
  await expect(group(page, "Needs you").getByRole("link", { name: "3 new tasks" })).toBeVisible();
  const hidden = page.getByRole("link", { name: /more needs? you$/ });
  for (const view of ["Board", "Dependencies"]) {
    await page.getByRole("radio", { name: view }).check();
    await expect(group(page, "Also needs you").getByRole("listitem")).toHaveCount(1);
    await expect(hidden).toHaveCount(0);
  }
  await audit(page);
  await page.getByRole("radio", { name: "List" }).check();
  await expect(group(page, "Working")).toBeVisible();
  const all = await needing(page);
  await page.getByRole("radio", { name: "Board" }).check();
  await narrow(page, /^Nothing is lost when a worker stops/);
  await expect(group(page, "Also needs you")).toHaveCount(0);
  await page.getByRole("radio", { name: "List" }).check();
  await expect(group(page, "Needs you").getByRole("link", { name: "3 new tasks" })).toHaveCount(0);
  await expect(hidden).toHaveText(`${all - (await needing(page))} more need you`);
  await hidden.click();
  await expect(group(page, "Needs you").getByRole("listitem")).toHaveCount(all);
  // They belong to no initiative.
  await narrow(page, "Without an initiative");
  await expect(group(page, "Needs you").getByRole("link", { name: "3 new tasks" })).toBeVisible();
});

test("each place keeps the view that the owner chose there", async ({ page, orchard }) => {
  related(orchard.mock);
  await orchard.open("work");
  const view = (name: string) => page.getByRole("radiogroup", { name: "View" }).getByRole("radio", { name });
  await expect(view("List")).toBeChecked();
  await view("Board").check();
  await page.goto(`${orchard.url}#/projects/prj-orchard`);
  await expect(view("List")).toBeChecked();
  await view("Dependencies").check();
  await page.goto(`${orchard.url}#/initiatives/i-renew`);
  await expect(view("List")).toBeChecked();
  await page.reload();
  await page.goto(`${orchard.url}#/work`);
  await expect(view("Board")).toBeChecked();
  await page.goto(`${orchard.url}#/projects/prj-orchard`);
  await expect(view("Dependencies")).toBeChecked();
});

test("the dependencies stand in an area for each initiative, from left to right", async ({ page, orchard }) => {
  related(orchard.mock);
  await orchard.open("projects/prj-orchard");
  await page.getByRole("radio", { name: "Dependencies" }).check();
  await expect(main(page).getByRole("heading", { level: 2 })).toHaveText(["Book in under a minute", "Passes renew by themselves", "Nobody waits at the front desk", "Without an initiative"]);
  const book = main(page).getByRole("region", { name: "Book in under a minute" });
  const left = async (name: string) => (await book.getByRole("listitem").filter({ has: page.getByRole("link", { name, exact: true }) }).boundingBox())!.x;
  const [home, hold, all, course] = [await left("Remember the home gym"), await left("Hold a place while someone pays"), await left("Book for a group of friends"), await left("Book a whole course at once")];
  expect(home).toBeLessThan(hold);
  expect(hold).toBeLessThan(all);
  expect(all).toBeLessThan(course);
  // What is missing in another area stands here too, and what waits for more than its end looks different.
  await expect(book.getByRole("listitem").filter({ has: page.getByRole("link", { name: /^Right time zone/ }) })).toContainText("Without an initiative");
  await expect(book.locator("path[data-tie=flag]")).toHaveCount(1);
  await expect(main(page).getByRole("region", { name: "Passes renew" }).locator("path[data-tie=merge]")).toHaveCount(1);
  await expect(book.locator("path[data-tie=over]")).toHaveCount(1);
  // “Hold a place” to the course says nothing that its way over the group does not say.
  await expect(book.locator("path[data-tie]")).toHaveCount(6);
  await audit(page);
  // To a screen reader it is a list, which says in words what the lines say.
  await expect(book.getByRole("listitem").filter({ has: page.getByRole("link", { name: "Book for a group of friends", exact: true }) })).toContainText("Waiting. Waiting for “Hold a place while someone pays”.");
  const link = book.getByRole("link", { name: "Book for a group of friends", exact: true });
  await link.focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Book for a group of friends");
});

test("what was dropped is not called done, and an initiative with nothing to come is one line", async ({ page, orchard }) => {
  const { mock } = orchard;
  related(mock);
  const end = (id: string, stage: "done" | "dropped") => {
    Object.assign(mock.task(id), { stage, waits: [] });
    for (const phase of mock.task(id).phaseDetails) phase.status = "done";
  };
  end("k-qr", "done");
  end("k-door", "dropped");
  // Nothing open waits for this one, only another one that is done.
  end("k-group", "done");
  const course = mock.task("k-course");
  course.waits = course.waits.filter(({ on }) => on !== "k-group");
  await orchard.open("projects/prj-orchard");
  await page.getByRole("button", { name: /^\d+ done, 1 dropped$/ }).click();
  await expect(row(page, "Open the door with the same code")).toContainText("Dropped");
  await page.getByRole("radio", { name: "Dependencies" }).check();
  const desk = main(page).getByRole("region", { name: "Nobody waits at the front desk" });
  await expect(desk).toHaveText(/^Nobody waits at the front desk 1 done, 1 dropped/);
  await expect(desk.getByRole("link").first()).toBeHidden();
  expect((await desk.boundingBox())!.height).toBeLessThan(phone() ? 90 : 50);
  await audit(page);
  await desk.getByText("1 done, 1 dropped").click();
  await expect(desk.getByRole("link", { name: "Check in with a QR code" })).toBeVisible();
  await desk.getByRole("link", { name: "Its page" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Nobody waits at the front desk");
  await page.goBack();
  const book = main(page).getByRole("region", { name: "Book in under a minute" });
  // One that something open waited for stays where it stood.
  await expect(book.getByRole("listitem").filter({ has: page.getByRole("link", { name: "Remember the home gym", exact: true }) })).toBeVisible();
  await expect(book.getByRole("link", { name: "Book for a group of friends" })).toBeHidden();
  await book.getByText("1 done", { exact: true }).click();
  await expect(book.getByRole("link", { name: "Book for a group of friends" })).toBeVisible();
});

test("what is done and holds up nothing is only a number among the dependencies", async ({ page, orchard }) => {
  const { mock } = orchard;
  related(mock);
  for (const id of ["k-group", "k-course", "k-search", "k-zone", "k-qr"]) {
    Object.assign(mock.task(id), { stage: "done", waits: [], initiativeId: undefined });
    for (const phase of mock.task(id).phaseDetails) phase.status = "done";
  }
  await orchard.open("projects/prj-orchard");
  await page.getByRole("radio", { name: "Dependencies" }).check();
  const none = main(page).getByRole("region", { name: "Without an initiative" });
  await expect(none.getByRole("link").first()).toBeHidden();
  await none.getByText("5 done").click();
  await none.getByRole("link", { name: "Check in with a QR code" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Check in with a QR code");
});

test("a dropped task that another one still waits for is only a number among the dependencies", async ({ page, orchard }) => {
  const { mock } = orchard;
  related(mock);
  mock.task("k-renew").stage = "dropped";
  await orchard.open("projects/prj-orchard");
  await page.getByRole("radio", { name: "Dependencies" }).check();
  const passes = main(page).getByRole("region", { name: "Passes renew by themselves" });
  await expect(passes.getByRole("listitem").filter({ has: page.getByRole("link", { name: "Remind people before a pass ends" }) })).toBeVisible();
  await expect(passes.locator("[data-tie=merge]")).toHaveCount(0);
  // Its only link stands in the folded list.
  await expect(passes.locator("[data-task=k-renew]")).toHaveCount(1);
  await expect(passes.locator("[data-task=k-renew]")).toBeHidden();
  await passes.getByText(/1 dropped$/).click();
  await expect(passes.locator("[data-task=k-renew]")).toBeVisible();
});

test("the board has a column for each group, and nothing on it can be dragged", async ({ page, orchard }) => {
  await orchard.open("work");
  await page.getByRole("radio", { name: "Board" }).check();
  await expect(main(page).getByRole("heading", { level: 2 })).toHaveText(["Needs you 7", "Working 2", "Waiting 0", "Done 1"]);
  await expect(rows(page)).toHaveCount(10);
  await expect(main(page).locator("[draggable]")).toHaveCount(0);
  await audit(page);
  await rows(page).getByRole("link", { name: "Write the first-run guide" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Write the first-run guide");
});

test("the work can be narrowed to one initiative or to none, and Back finds it again", async ({ page, orchard }) => {
  await orchard.open("work");
  const choice = page.getByRole("button", { name: "Initiative: " });
  await narrow(page, /^Nothing is lost when a worker stops ?Orchard$/);
  await expect(main(page).getByRole("status").first()).toHaveText("3 tasks");
  await expect(choice).toBeFocused();
  await page.getByRole("button", { name: "1 done" }).click();
  await expect(rows(page)).toHaveCount(3);
  // Every view shows the same tasks.
  await page.getByRole("radio", { name: "Board" }).check();
  await expect(rows(page)).toHaveCount(3);
  await names(main(page)).first().click();
  await page.goBack();
  await expect(choice).toHaveText("Nothing is lost when a worker stops");
  await expect(rows(page)).toHaveCount(3);
  await narrow(page, "Without an initiative");
  await expect(rows(page)).toHaveCount(7);
  await page.goto(`${orchard.url}#/work?initiative=gone`);
  await expect(rows(page)).toHaveCount(10);
  // It could once be narrowed to a project, which has its own page.
  await page.goto(`${orchard.url}#/work?project=prj-orchard&initiative=i-handoff&state=needs`);
  await expect(page).toHaveURL(/#\/projects\/prj-orchard\?initiative=i-handoff$/);
  await page.getByRole("button", { name: "1 done" }).click();
  await expect(rows(page)).toHaveCount(3);
  await page.getByRole("link", { name: "Its page" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Nothing is lost when a worker stops");
});

test("two initiatives of the same name can be told apart", async ({ page, orchard }) => {
  const { mock } = orchard;
  const [one] = mock.initiatives;
  const name = one!.name;
  mock.initiatives.push({ ...one!, id: "i-pack", projectId: "prj-pack", tasks: ["t-council"] }, { ...one!, id: "i-old", tasks: [], state: "completed", confirmedAt: "2026-07-01T09:00:00.000Z" });
  mock.task("t-council").initiativeId = "i-pack";
  await orchard.open("work");
  await page.getByRole("button", { name: "Initiative: " }).click();
  const all = page.getByRole("menuitemradio");
  await expect(all).toHaveText(["Every initiative", `${name} Orchard`, `${name} Orchard Complete`, `${name} Engineering pack`, "Without an initiative"]);
  await tapRow(all.nth(3));
  await expect(page.getByRole("menu")).toHaveCount(0);
  await expect(rows(page)).toHaveText(/Say when a council is worth it/);
  await expect(page.getByRole("button", { name: "Initiative: " })).toHaveAccessibleName(`Initiative: ${name}, Engineering pack`);
  await audit(page);
  // Inside one project its name says nothing.
  await page.goto(`${orchard.url}#/projects/prj-orchard`);
  await page.getByRole("button", { name: "Initiative: " }).click();
  await expect(all).toHaveText(["Every initiative", name, `${name} Complete`, "Without an initiative"]);
  await all.nth(2).click();
  await main(page).getByRole("link", { name: "Show every initiative" }).click();
  await page.getByRole("button", { name: "1 done" }).click();
  await expect(rows(page)).toHaveCount(9);
});

test("without a task there is nothing to narrow to an initiative", async ({ page, orchard }) => {
  orchard.mock.world.tasks.length = 0;
  await orchard.open("work");
  await expect(main(page).getByText("No tasks yet.")).toBeVisible();
  await expect(page.getByRole("button", { name: "Initiative: " })).toHaveCount(0);
});

test("no task is listed before it is known where, and without the initiatives the rest is still there", async ({ page, orchard }) => {
  let go = () => {};
  const free = new Promise<void>((done) => (go = done));
  const others = Promise.all(["tasks", "inbox", "projects"].map((what) => page.waitForResponse(`**/api/${what}`)));
  await page.route("**/api/initiatives", async (route) => {
    await free;
    await route.fulfill({ status: 500, contentType: "application/json", body: JSON.stringify({ error: "internal", message: "Something failed." }) });
  });
  await orchard.open("work");
  // Everything else is here, as the sidebar shows, and only the initiatives are missing.
  await others;
  if (!phone()) await expect(page.getByRole("navigation", { name: "Orchard" }).getByRole("link", { name: /^Home/ })).toContainText("8");
  await expect(page.getByText("Loading the work…")).toBeVisible();
  await expect(rows(page)).toHaveCount(0);
  go();
  await page.getByRole("button", { name: "1 done" }).click();
  await expect(rows(page)).toHaveCount(10);
});

test("only what needs the owner is amber", async ({ page, orchard }) => {
  await orchard.open("work");
  await page.getByRole("radio", { name: "Board" }).check();
  const dots = (title: string) => row(page, title).getByRole("img").locator("span").evaluateAll((all) => all.map((one) => /border-(\w+)/.exec(one.className)![1]));
  await expect(row(page, "Show who pays")).toBeVisible();
  expect(await dots("Refuse late saves")).toEqual(["needs", "input", "input"]);
  expect(await dots("Show who pays")).toEqual(["done", "working", "input"]);
  // Its phase asks something, but the Lead looks at that.
  expect(await dots("Name branches the same way")).toEqual(["input", "input", "input"]);
});

test("a task moves when its state changes, and nothing says that the owner has to act", async ({ page, orchard }) => {
  await orchard.open("work");
  await expect(group(page, "Working")).toContainText("Show who pays");
  const link = row(page, "Show who pays").getByRole("link");
  await link.focus();
  const [phase] = orchard.mock.phase("t-pays-review");
  phase.status = "blocked";
  orchard.mock.changed();
  await expect(group(page, "Waiting")).toContainText("Show who pays");
  await expect(link).toBeFocused();
  await expect(group(page, "Working")).not.toContainText("Show who pays");
});

test("1200 tasks can be read and used", async ({ page, orchard }) => {
  many(orchard.mock, 30, 40, 2);
  await orchard.open("work");
  await expect(main(page).getByRole("status").first()).toHaveText("1200 tasks");
  // What is long over is one tap away, and stays there after Back.
  const done = main(page).getByRole("button", { name: /^\d+ done$/ });
  await expect(done).toBeVisible();
  await audit(page);
  await done.click();
  const last = rows(page).last();
  await last.scrollIntoViewIfNeeded();
  const there = await page.evaluate(() => scrollY);
  await last.getByRole("link").click();
  await expect(page.getByRole("heading", { level: 1 })).not.toHaveText("All work");
  await page.goBack();
  await expect(last).toBeInViewport();
  expect(Math.abs(await page.evaluate(() => scrollY) - there)).toBeLessThan(200);
  for (const view of ["Board", "Dependencies"]) {
    await page.getByRole("radio", { name: view }).check();
    await expect(names(main(page)).first()).toBeVisible();
  }
  await page.goto(`${orchard.url}#/needs-you`);
  await needsYou(page, 60);
  await audit(page);
});

test("the names in a filter keep the marks of hidden characters and their direction", async ({ page, orchard }) => {
  const [one] = orchard.mock.initiatives;
  orchard.mock.initiatives.push({ ...one!, id: "i-ar", name: "تطبيق المواعيد", tasks: [] });
  one!.name = "Orch\u202Eard";
  await orchard.open("work");
  await page.getByRole("button", { name: "Initiative: " }).click();
  const all = page.getByRole("menuitemradio");
  await expect(all.nth(1).locator(".mark")).toHaveCount(1);
  await expect(all.nth(2).locator(".inert").first()).toHaveCSS("direction", "rtl");
  await tapRow(all.nth(1));
  const filter = page.getByRole("button", { name: "Initiative: " });
  await expect(filter.locator(".mark")).toHaveCount(1);
  expect(await filter.getAttribute("aria-label")).not.toContain("\u202E");
});

test("with nothing to do the page says where the rest is", async ({ page, orchard }) => {
  orchard.mock.world.tasks = orchard.mock.world.tasks.filter((task) => task.id === "t-pays");
  await orchard.open();
  await needsYou(page, 0);
  await expect(page.getByRole("table", { name: "Needs you" })).toHaveCount(0);
  await expect(main(page).getByRole("textbox")).toHaveCount(0);
  await expect(page.getByRole("table", { name: "Working" }).getByRole("link")).toHaveText("Show who pays before every start");
});

test("an initiative shows its goal and its tasks, and is found from its project, its tasks and the search", async ({ page, orchard }) => {
  await orchard.open("projects/prj-orchard");
  await page.getByRole("radio", { name: "Dependencies" }).check();
  await main(page).getByRole("link", { name: "Nothing is lost when a worker stops" }).click();
  const title = page.getByRole("heading", { level: 1 });
  await expect(title).toHaveText("Nothing is lost when a worker stops");
  await expect(title).toBeFocused();
  await expect(main(page)).toContainText("Whatever stops a worker, the next one goes on from what it saved.");
  await expect(main(page)).toContainText("Every recovery journey passes, and no edit was lost for two weeks.");
  await expect(main(page)).toContainText(/Under way, 1 of 3 tasks done.*Wanted by.*2027/);
  await expect(page.getByText("Is this initiative complete?")).toHaveCount(0);
  await audit(page);
  await main(page).getByRole("link", { name: /Refuse late saves/ }).click();
  await expect(title).toHaveText("Refuse late saves from a stopped worker");
  if (phone()) await page.getByRole("link", { name: "About this task" }).click();
  await (phone() ? page : page.getByRole("navigation", { name: "Where you are" })).getByRole("link", { name: "Nothing is lost when a worker stops" }).click();
  await expect(title).toHaveText("Nothing is lost when a worker stops");
  await page.keyboard.press("ControlOrMeta+k");
  await page.getByRole("combobox").fill("nothing is lost");
  await expect(page.getByRole("group", { name: "Initiatives" }).getByRole("option")).toHaveText([/Nothing is lost when a worker stops/]);
});

test("an initiative that asks whether it is complete needs the owner, who completes it and opens it again", async ({ page, orchard }) => {
  const { mock } = orchard;
  const [initiative] = mock.initiatives;
  for (const id of ["t-aside", "t-late"]) mock.task(id).stage = "dropped";
  await orchard.open();
  await needsYou(page, 6);
  initiative!.state = "asks";
  mock.changed();
  await needsYou(page, 7);
  await expect((await sidebar(page)).getByRole("link", { name: /^Home/ })).toContainText("7");
  if (phone()) await page.keyboard.press("Escape");
  // It holds up nothing, so it comes last.
  await page.getByRole("table", { name: "Needs you" }).getByRole("row").last().getByRole("link", { name: /^Initiative: / }).click();
  const card = page.getByRole("region", { name: "Is this initiative complete?" });
  await expect(card).toContainText("DoneList every journey in one index");
  await expect(card).toContainText(/Dropped.*Refuse late saves/);
  await audit(page);
  await card.getByRole("button", { name: "Complete it", exact: true }).click();
  const over = page.getByRole("region", { name: "This initiative is complete" });
  await expect(over).toContainText("Completed by you");
  await expect(over.getByRole("heading")).toBeFocused();
  // One for each task, that of its last phase.
  const result = mock.task("t-index").phaseDetails.at(-1)!.result!.id;
  expect(orchard.sent().at(-1)).toMatchObject({ path: "/api/initiatives/i-handoff/complete", body: { version: 1, results: [result], open: [], unchecked: [], waitedForBy: [] } });
  await over.getByRole("button", { name: "Open it again" }).click();
  await expect(over).toHaveCount(0);
  await expect(card).toHaveCount(0);
  expect(orchard.sent().at(-1)).toMatchObject({ path: "/api/initiatives/i-handoff/reopen", body: { version: 2 } });
  // Orchard asks again only after something changed. The owner can say it before.
  await pick(page, "Complete it");
  const again = page.getByRole("region", { name: "Complete this initiative?" });
  await expect(again.getByRole("heading")).toBeFocused();
  await expect(again).toContainText("DoneList every journey in one index");
  await again.getByRole("button", { name: "Not now" }).click();
  await expect(again).toHaveCount(0);
  await expect(page.getByRole("button", { name: "More", exact: true })).toBeFocused();
});

test("a message that waits for the Lead needs the owner, who starts it beside the list", async ({ page, orchard }) => {
  const { mock } = orchard;
  await orchard.open();
  await needsYou(page, 8);
  mock.leftForLead("prj-pack", "Is the review skill still too long?");
  await needsYou(page, 9);
  await expect((await sidebar(page)).getByRole("link", { name: /^Home/ })).toContainText("9");
  if (phone()) await page.keyboard.press("Escape");
  await page.getByRole("table", { name: "Needs you" }).getByRole("link", { name: "Lead: Your message to the Lead waits" }).click();
  await expect(page.getByText("Is the review skill still too long?")).toBeVisible();
  await page.getByRole("button", { name: "Send it now" }).click();
  await expect.poll(() => orchard.sent().at(-1)).toMatchObject({ path: "/api/projects/prj-pack/lead/messages", body: { accountId: "acc-claude", newest: 1 } });
  if (phone()) await page.goBack();
  await needsYou(page, 8);
});

test("completing an initiative with open work names each task, stops their workers and needs a yes for exactly that", async ({ page, orchard }) => {
  const { mock } = orchard;
  const working = mock.world.tasks.find((t) => t.projectId === "prj-orchard" && t.phaseDetails.some((p) => p.status === "working"))!;
  mock.initiatives[0]!.tasks.push(working.id);
  working.initiativeId = "i-handoff";
  mock.task("t-late").waitedForBy = ["t-logs"];
  await orchard.open("initiatives/i-handoff");
  await pick(page, "Complete it");
  const main = page.getByRole("main");
  await expect(main).toContainText("3 tasks are still open:");
  await expect(main).toContainText("“Refuse late saves from a stopped worker” is dropped. Its work so far is kept.");
  await expect(main).toContainText(`This stops the work at:${working.title}`);
  await expect(main).toContainText("Elsewhere, these would wait in vain:Keep long logs readable");
  const button = page.getByRole("button", { name: "Complete it and drop 3 tasks" });
  await expect(button).toHaveAccessibleDescription("First confirm that the open work is dropped.");
  const yes = page.getByRole("checkbox", { name: "Drop these 3 tasks" });
  await yes.check();
  await expect(button).toHaveAttribute("aria-disabled", "false");
  await audit(page);

  // A yes counts only for what was on screen.
  mock.phase("t-late-build")[0].status = "stopped";
  mock.changed(["t-late"], ["prj-orchard"]);
  await expect(main.getByText("Changed while you were here: the work that is still open")).toBeVisible();
  await expect(yes).not.toBeChecked();
  await expect(button).toHaveAttribute("aria-disabled", "true");
  await page.getByRole("button", { name: "I read what changed" }).click();
  await yes.check();
  await button.click();
  // It is complete only once the worker that this stopped has ended.
  const being = page.getByRole("region", { name: "This initiative is being completed" });
  await expect(being.getByRole("heading")).toBeFocused();
  await expect(page.getByText("This worker is still being stopped:").locator("..")).toContainText(working.title);
  mock.workersStopped("i-handoff");
  await expect(page.getByRole("region", { name: "This initiative is complete" })).toBeVisible();
  await expect(page.getByText("This worker is still being stopped:")).toHaveCount(0);
  const { body } = orchard.sent().at(-1)!;
  expect(body).toMatchObject({ version: 1, waitedForBy: ["t-logs"] });
  expect((body.open as { taskId: string }[]).map((t) => t.taskId)).toEqual(["t-aside", "t-late", working.id]);
  expect(working.stage).toBe("dropped");
});

test("one that is still being completed says so, and an unknown one says that it is not there", async ({ page, orchard }) => {
  const [initiative] = orchard.mock.initiatives;
  Object.assign(initiative!, { state: "completing", confirmedAt: "2026-12-22T21:00:00Z", confirmedBy: "Drew", running: [{ phaseId: "t-late-build", generation: 1 }] });
  await orchard.open("initiatives/i-handoff");
  await expect(page.getByRole("region", { name: "This initiative is being completed" })).toBeVisible();
  await expect(page.getByText("This worker is still being stopped:").locator("..")).toContainText("Build of Refuse late saves from a stopped worker");
  await page.goto(`${orchard.url}#/initiatives/i-nowhere`);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("This initiative does not exist");
});

test("the calendar of an initiative chooses no day by itself, and the arrow keys lead through its days", async ({ page, orchard }) => {
  await orchard.open("projects/prj-pack/new-initiative");
  await page.getByText("More, if you like").click();
  const wanted = wantedBy(page);
  await wanted.click();
  const calendar = page.getByRole("dialog", { name: "Wanted by" });
  // Today is not chosen only because the calendar begins there.
  await expect(calendar.locator("[aria-pressed=true]")).toHaveCount(0);
  const today = calendar.locator("[data-day]:enabled").first();
  await expect(today).toBeFocused();
  const next = new Date(/\d+ \w+ \d+$/.exec((await today.getAttribute("aria-label"))!)![0]);
  next.setDate(next.getDate() + 1);
  // At once, also from the first one. On the last day of a month it leads to the next month.
  await page.keyboard.press("ArrowRight");
  const reached = new RegExp(`\\b${next.toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric" })}$`);
  await expect(calendar.locator("[data-day]:focus")).toHaveAccessibleName(reached);
  // Whoever taps again while it still fades out gets it again.
  await styled(page, "[data-slot=popover-content][data-ending-style] { transition: opacity 1s !important }");
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-slot=popover-content][data-closed]")).toHaveCount(1);
  await wanted.click();
  await expect(calendar).toHaveAttribute("data-open", "");
  await expect(calendar.locator("[data-day]:focus")).toHaveAccessibleName(reached);
  await page.keyboard.press("Escape");
  await expect(calendar).toHaveCount(0);
  await expect(wanted).toBeFocused();
  await expect(wanted).toHaveAccessibleName("Wanted by: No day");
});

test("the owner changes the goal of an initiative, and what they write is never lost", async ({ page, orchard }) => {
  const { mock } = orchard;
  mock.initiatives.push({
    ...structuredClone(mock.initiatives[0]!), id: "i-packs", projectId: "prj-pack", name: "Packs anyone can write", state: "empty", tasks: [], running: [],
    goal: "A new author gets a pack accepted.", reachedWhen: "Two people from outside did it.", wantedBy: "2027-03-01",
  });
  await orchard.open("initiatives/i-packs");
  const title = page.getByRole("heading", { level: 1 });
  await pick(page, "Change it");
  await expect(title).toHaveText("Change Packs anyone can write");
  const save = page.getByRole("button", { name: "Save", exact: true });
  await expect(save).toHaveAccessibleDescription("Nothing is changed.");
  await page.getByLabel("What is it about?").fill("A new author gets a pack accepted in a day.");
  // Somebody changes it on another device.
  const one = mock.initiatives.at(-1)!;
  Object.assign(one, { reachedWhen: "Three people did it.", version: 2 });
  mock.changed([], ["prj-pack"]);
  const newer = page.getByRole("group", { name: "Changed since you began" });
  await expect(newer).toContainText("Three people did it.");
  await expect(save).toHaveAttribute("aria-disabled", "true");
  await audit(page);
  await newer.getByRole("button", { name: "Go on with what I wrote" }).click();
  await expect(newer).toHaveCount(0);
  await expect(page.getByLabel("What is it about?")).toHaveValue("A new author gets a pack accepted in a day.");
  await page.getByRole("button", { name: "Take the day away" }).click();
  await expect(wantedBy(page)).toBeFocused();
  await save.click();
  await expect(title).toHaveText("Packs anyone can write");
  await expect(page.getByRole("main")).toContainText("A new author gets a pack accepted in a day.");
  await expect(page.getByRole("main")).not.toContainText("Wanted by");
  expect(orchard.sent().at(-1)).toMatchObject({ path: `/api/initiatives/${one.id}`, body: { version: 2, reachedWhen: "Two people from outside did it." } });
  expect(orchard.sent().at(-1)!.body).not.toHaveProperty("wantedBy");
});

test("an initiative that is complete cannot be changed, and an old address for it says why", async ({ page, orchard }) => {
  const { mock } = orchard;
  const one = mock.initiatives.find(({ id }) => id === "i-handoff")!;
  await orchard.open(`initiatives/${one.id}`);
  await page.getByRole("button", { name: "More", exact: true }).click();
  await expect(page.getByRole("menuitem", { name: "Change it" })).toBeVisible();
  await page.keyboard.press("Escape");
  Object.assign(one, { state: "completed", confirmedAt: new Date().toISOString(), confirmedBy: "Drew", version: 4 });
  mock.changed([], [one.projectId]);
  await expect(page.getByRole("main")).toContainText("complete");
  await page.getByRole("button", { name: "More", exact: true }).click();
  await expect(page.getByRole("menuitemradio", { name: "Urgent" })).toBeVisible();
  await expect(page.getByRole("menuitem")).toHaveCount(0);
  await page.keyboard.press("Escape");
  await page.goto(`${orchard.url}#/initiatives/${one.id}/change`);
  await expect(page.getByText("This initiative is complete. To change it,")).toBeVisible();
  await expect(page.getByLabel("What is it about?")).toHaveCount(0);
});

test("the owner moves a task between initiatives with one tap, but never out of a completed one", async ({ page, orchard }) => {
  const { mock } = orchard;
  const first = mock.initiatives.find((one) => one.id === "i-handoff")!;
  const made = (id: string, name: string) => ({ ...structuredClone(first), id, name, goal: `The goal of ${name}`, tasks: [], running: [], state: "empty" as const });
  mock.initiatives.push(made("i-packs", "Packs anyone can write"), { ...made("i-old", "An old one"), state: "completed", confirmedAt: "2026-12-01T10:00:00Z", confirmedBy: "Drew" });
  const id = first.tasks[0]!;
  const task = mock.task(id);
  const where = page.getByRole("navigation", { name: "Where you are" });
  await orchard.open(`tasks/${id}`);
  let menu = await choices(page, "Move it to another initiative…");
  // One that is complete takes nothing, so it is no choice.
  await expect(menu.getByRole("option")).toHaveText([first.name, "Packs anyone can write", "No initiative", "New initiative…"]);
  await expect(menu.locator("[aria-current]")).toHaveText(first.name);
  await audit(page);

  // Its new name is something to read before the tap.
  const packs = mock.initiatives.find((one) => one.id === "i-packs")!;
  packs.name = "Packs for our team";
  mock.changed([], ["prj-orchard"]);
  await expect(menu.getByText("Changed while you were here: the name of an initiative")).toBeVisible();
  await expect(menu.getByRole("option", { name: "Packs" })).toHaveAttribute("aria-disabled", "true");
  await menu.getByRole("button", { name: "I read what changed" }).click();
  const pendingChange = mock.holdChange();
  await menu.getByRole("option", { name: "Packs for our team" }).click();
  await pendingChange.asked;
  // Another choice meanwhile would be about a list that is still sending.
  await expect(menu.getByRole("option", { name: "No initiative" })).toHaveAttribute("aria-disabled", "true");
  pendingChange.release();
  await expect(menu).toHaveCount(0);
  await expect(page.getByRole("button", { name: "More about this task" })).toBeFocused();
  if (!phone()) await expect(where.getByRole("link", { name: "Packs for our team" })).toBeVisible();
  expect(orchard.sent().at(-1)).toMatchObject({ path: `/api/tasks/${id}/initiative`, body: { was: "i-handoff", initiativeId: "i-packs" } });
  expect(first.tasks).not.toContain(id);

  menu = await choices(page, "Move it to another initiative…");
  await expect(menu.locator("[aria-current]")).toHaveText("Packs for our team");
  await menu.getByRole("option", { name: "No initiative" }).click();
  await expect(menu).toHaveCount(0);
  await expect(where.getByRole("link", { name: "Packs for our team" })).toHaveCount(0);
  const { body } = orchard.sent().at(-1)!;
  expect(body).toMatchObject({ was: "i-packs" });
  expect(body).not.toHaveProperty("initiativeId");

  menu = await choices(page, "Put it into an initiative…");
  await expect(menu.locator("[aria-current]")).toHaveText("No initiative");
  // One that is completed while the list is open takes nothing any more. It stays there, so no other row comes under the finger.
  Object.assign(packs, { state: "completed", confirmedAt: "2026-12-22T10:00:00Z", confirmedBy: "Drew" });
  mock.changed([], ["prj-orchard"]);
  const gone = menu.getByRole("option", { name: "Packs for our team" });
  await expect(gone).toContainText("It is complete now.");
  const many = orchard.sent().length;
  await gone.click({ force: true });
  await expect(menu).toBeVisible();
  expect(orchard.sent()).toHaveLength(many);

  task.initiativeId = "i-old";
  mock.initiatives.find((one) => one.id === "i-old")!.tasks.push(id);
  mock.changed([id], ["prj-orchard"]);
  await expect(menu.getByText("is complete. Open that again first, then this task can be moved.")).toBeVisible();
  await expect(menu.getByRole("option")).toHaveCount(0);
  await page.keyboard.press("Escape");

  // The Host moves no dropped task, so the page does not offer it.
  mock.task("t-late").stage = "dropped";
  mock.task("t-late").plan.dropped = { at: new Date().toISOString(), by: "Drew" };
  mock.changed(["t-late"], ["prj-orchard"]);
  await page.goto(`${orchard.url}#/tasks/t-late`);
  await expect(page.getByRole("main").getByRole("heading", { name: "This task is dropped" })).toBeVisible();
  await page.getByRole("button", { name: "More about this task" }).click();
  await expect(page.getByRole("menuitem", { name: /initiative/ })).toHaveCount(0);
});

test("what is accepted but not merged is on its way, and never called done or open", async ({ page, orchard }) => {
  const { mock } = orchard;
  await orchard.open("tasks/t-late");
  await expect(page.locator("#main header [data-slot=standing]")).toContainText("Result ready");
  Object.assign(mock.task("t-late"), { stage: "on_its_way" });
  const { phaseDetails } = mock.task("t-late");
  for (const phase of phaseDetails) phase.status = "done";
  phaseDetails.at(-1)!.result = { ...phaseDetails[0]!.result!, id: "res-late-r" };
  // Its pull request is open, so somebody is at it.
  mock.task("t-late").pullRequest = {
    shown: { id: "s1", tries: 1 }, state: "opened", stands: "open", holdsAccepted: true, number: 7, resultId: "res-late-r", host: "github.com", repository: "drew/orchard", base: "main", branch: "orchard/late",
    commit: "0123456789ab", title: "Refuse late saves from a stopped worker", sentAt: "2026-12-21T09:00:00Z", letBe: false, left: [], changed: false, onto: false, draft: false, notLinked: false,
  } as never;
  mock.changed(["t-late"], ["prj-orchard"]);
  await expect(page.locator("#main header [data-slot=standing]")).toContainText("Accepted, not finished yet");
  await page.goto(`${orchard.url}#/initiatives/i-handoff`);
  const main = page.getByRole("main");
  const row = main.getByRole("listitem").filter({ has: page.getByRole("link", { name: "Refuse late saves from a stopped worker" }) });
  await expect(row).toContainText("Accepted");
  await expect(main.getByRole("region", { name: /^Working/ })).toContainText("Refuse late saves");
  await expect(main).toContainText("Under way, 1 of 3 tasks done");
  await pick(page, "Complete it");
  await expect(main).toContainText("One task is still open, and one task is accepted and not finished yet:");
  await expect(main).toContainText("“Refuse late saves from a stopped worker” is accepted and not merged. Its result is kept.");
  await audit(page);
  await page.goto(`${orchard.url}#/work?state=working`);
  await expect(main.getByRole("region", { name: "Working 3" })).toContainText("Refuse late saves");
  await expect(main.getByRole("region", { name: "1 done" })).toBeVisible();
  // Home has the same group, and the row says what happens.
  await page.goto(`${orchard.url}#/needs-you`);
  await expect(main.getByRole("table", { name: "Working" }).getByRole("row").filter({ hasText: "Refuse late saves" })).toContainText("Accepted");
  await page.goto(`${orchard.url}#/work?state=working`);
  mock.merged("t-late");
  await main.getByRole("button", { name: "2 done" }).click();
  await expect(main.getByRole("region", { name: "2 done" })).toContainText("Refuse late saves");
});

test("without the inbox an initiative says why it cannot be shown, and one with only dropped tasks says that", async ({ page, orchard }) => {
  const { mock } = orchard;
  await page.route("**/api/inbox", (route) => route.fulfill({ status: 403, json: { error: "forbidden", message: "The inbox cannot be read now." } }));
  await orchard.open("initiatives/i-handoff");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("This initiative cannot be shown");
  await expect(page.getByText("The inbox cannot be read now.")).toBeVisible();
  await page.unroute("**/api/inbox");
  mock.initiatives[0]!.state = "empty";
  for (const id of mock.initiatives[0]!.tasks) mock.task(id).stage = "dropped";
  await page.reload();
  await expect(page.getByRole("main")).toContainText("Everything in it was dropped");
  await page.getByRole("button", { name: "3 dropped" }).click();
  await expect(page.getByRole("main").getByRole("listitem")).toHaveCount(3);
});

test("reopening a phase in a completed initiative says that this opens the initiative again", async ({ page, orchard }) => {
  const { mock } = orchard;
  const one = mock.initiatives[0]!;
  Object.assign(one, { state: "completed", version: 3, confirmedAt: new Date().toISOString(), confirmedBy: "Drew" });
  await orchard.open("tasks/t-index?phase=t-index-review");
  const main = await more(page, "Reopen Review…");
  await expect(main.getByText(`Its initiative ${one.name} is complete. Reopening this phase opens it again.`)).toBeVisible();
  await main.getByLabel("What should change?").fill("Look at the last row again.");
  // Somebody opened it and completed it again.
  one.version = 5;
  mock.changed([], ["prj-orchard"]);
  await expect(main.getByText("Changed while you were here: the initiative that this opens again")).toBeVisible();
  await main.getByRole("button", { name: "I read what changed" }).click();
  await main.getByRole("button", { name: "Reopen Review" }).click();
  await expect(main).toHaveCount(0);
  expect(orchard.sent().at(-1)).toMatchObject({ path: "/api/phases/t-index-review/reopen", body: { opens: { id: "i-handoff", version: 5 } } });
  expect([one.state, one.version, mock.task("t-index").stage]).toEqual(["under_way", 6, "open"]);
});

test("the day of an initiative comes from Orchard's own calendar", async ({ page, orchard }) => {
  await orchard.open("initiatives/i-handoff/change");
  const wanted = wantedBy(page);
  await expect(wanted).toHaveAccessibleName("Wanted by: 30 January 2027");
  await expect(page.locator("input[type=date]")).toHaveCount(0);
  await day(page, "February 2027", "15 February 2027", async () => { await audit(page); });
  await expect(wanted).toHaveAccessibleName("Wanted by: 15 February 2027");
  await expect(wanted).toBeFocused();
  await page.getByRole("button", { name: "Save", exact: true }).click();
  // The day stands on the page before it is saved too.
  await expect.poll(() => orchard.sent().at(-1)?.body).toMatchObject({ wantedBy: "2027-02-15" });
});

test("a lost answer to a change of an initiative says once that it was saved", async ({ page, orchard }) => {
  const { mock } = orchard;
  mock.initiatives.push({ ...structuredClone(mock.initiatives[0]!), id: "i-only", name: "Only one of me", goal: "A goal", state: "empty", tasks: [], running: [] });
  await orchard.open("initiatives/i-only");
  const goal = page.getByLabel("What is it about?");
  await pick(page, "Change it");
  await goal.evaluate((el: HTMLTextAreaElement) => { el.focus(); el.setSelectionRange(el.value.length, el.value.length); });
  // Also a space at the end stays while one types.
  await page.keyboard.type(" for all");
  await expect(goal).toHaveValue("A goal for all");
  mock.loseAnswers = true;
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByText("What you wrote is saved.")).toBeVisible();
  mock.loseAnswers = false;
  await expect(goal).toHaveValue("A goal for all");
  await expect(page.getByText("it is not known whether this happened")).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Save", exact: true })).toHaveAccessibleDescription("Nothing is changed.");
  await audit(page);
  await goal.fill("A goal for most");
  await expect(page.getByText("What you wrote is saved.")).toHaveCount(0);

  // Somebody completes it meanwhile. The words stay in sight, and are there again once it is open.
  const one = mock.initiatives.at(-1)!;
  Object.assign(one, { state: "completed", confirmedAt: new Date().toISOString(), confirmedBy: "Drew", version: 3 });
  mock.changed([], ["prj-orchard"]);
  const yours = page.getByRole("region", { name: "What you wrote is not saved" });
  await expect(yours).toContainText("A goal for most");
  await audit(page);
  Object.assign(one, { state: "empty", version: 4 });
  delete one.confirmedAt;
  mock.changed([], ["prj-orchard"]);
  await expect(goal).toHaveValue("A goal for most");
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect(page.getByRole("main")).toContainText("A goal for most");
});

/** Counts from now on how often anything takes the focus. */
async function focuses(page: Page): Promise<() => Promise<number>> {
  await page.evaluate(() => {
    const seen = window as unknown as { __focuses?: number };
    if (seen.__focuses === undefined) document.addEventListener("focusin", () => { seen.__focuses!++; }, true);
    seen.__focuses = 0;
  });
  return () => page.evaluate(() => (window as unknown as { __focuses: number }).__focuses);
}

test("a focused row keeps the focus when its task moves to another group or area", async ({ page, orchard }) => {
  const { mock } = orchard;
  const [first] = mock.initiatives;
  mock.initiatives.push({ ...structuredClone(first!), id: "i-packs", name: "Packs anyone can write", tasks: [], state: "under_way" });
  await orchard.open("work");
  await row(page, "Show who pays").getByRole("link").focus();
  let many = await focuses(page);
  mock.phase("t-pays-review")[0].status = "blocked";
  mock.changed(["t-pays"], ["prj-orchard"]);
  await expect(group(page, "Waiting").getByRole("link", { name: "Show who pays before every start" })).toBeFocused();
  expect(await many()).toBe(1);
  await expect(page.locator("p.unseen[role=status]")).toHaveText("");

  await page.getByRole("radio", { name: "Dependencies" }).check();
  const late = (area: string) => main(page).getByRole("region", { name: area }).getByRole("link", { name: "Refuse late saves from a stopped worker" });
  await late(first!.name).focus();
  many = await focuses(page);
  mock.task("t-late").initiativeId = "i-packs";
  mock.changed(["t-late"], ["prj-orchard"]);
  await expect(late("Packs anyone can write")).toBeFocused();
  expect(await many()).toBe(1);
});

test("a focused row whose task leaves the initiative hands the focus to the next one, and the last one to the heading", async ({ page, orchard }) => {
  const { mock } = orchard;
  await orchard.open("work?initiative=i-handoff");
  const links = names(main(page));
  await page.getByRole("button", { name: "1 done" }).click();
  await expect(links).toHaveCount(3);
  const ids = await links.evaluateAll((all) => all.map((one) => one.getAttribute("data-task")!));
  const leave = (id: string) => {
    delete mock.task(id).initiativeId;
    mock.changed([id], ["prj-orchard"]);
  };
  await links.nth(1).focus();
  leave(ids[1]!);
  await expect(links).toHaveCount(2);
  await expect(links.nth(1)).toHaveAttribute("data-task", ids[2]!);
  await expect(links.nth(1)).toBeFocused();
  leave(ids[2]!);
  await expect(links.nth(0)).toBeFocused();
  leave(ids[0]!);
  await expect(page.getByRole("heading", { level: 1 })).toBeFocused();
});

test("keeping the focus does not scroll the page and says nothing twice", async ({ page, orchard }) => {
  many(orchard.mock);
  await orchard.open("work");
  const links = names(group(page, "Working"));
  await links.nth(20).scrollIntoViewIfNeeded();
  await links.nth(20).focus();
  const next = await links.nth(21).getAttribute("data-task");
  const before = await page.evaluate(() => scrollY);
  expect(before).toBeGreaterThan(0);
  const taken = await focuses(page);
  // It is gone, not only elsewhere.
  const { world } = orchard.mock;
  const id = await links.nth(20).getAttribute("data-task");
  world.tasks = world.tasks.filter((task) => task.id !== id);
  orchard.mock.changed([id!], ["p15"]);
  await expect(main(page).locator(`a[data-task="${next}"]`)).toBeFocused();
  expect(await page.evaluate(() => scrollY)).toBe(before);
  expect(await taken()).toBe(1);
  await expect(page.locator("p.unseen[role=status]")).toHaveText("");
});

test("a task that moves does not take the focus from elsewhere", async ({ page, orchard }) => {
  await orchard.open("work");
  const radio = page.getByRole("radio", { name: "List" });
  const pays = row(page, "Show who pays").getByRole("link");
  await pays.focus();
  await radio.focus();
  orchard.mock.phase("t-pays-review")[0].status = "blocked";
  orchard.mock.changed(["t-pays"], ["prj-orchard"]);
  await expect(group(page, "Waiting")).toContainText("Show who pays");
  await page.waitForTimeout(150);
  await expect(radio).toBeFocused();
});

test("a row that only changes its text keeps the focus without taking it again", async ({ page, orchard }) => {
  await orchard.open("work");
  const link = main(page).locator("a[href='#/tasks/t-pays']");
  await link.focus();
  const taken = await focuses(page);
  orchard.mock.task("t-pays").title = "Show who pays first";
  orchard.mock.changed(["t-pays"], ["prj-orchard"]);
  await expect(link).toHaveText("Show who pays first");
  await expect(link).toBeFocused();
  await page.waitForTimeout(150);
  expect(await taken()).toBe(0);
});

test("a worker that waits for room on the disk says so with numbers, and asks nobody", async ({ page, orchard }) => {
  const { mock } = orchard;
  const phase = mock.task("t-pays").phaseDetails.find(({ name }) => name === "Review")!;
  const waiting = mock.inbox().filter(({ section }) => section === "needs_you").length;
  const why = "Waits for room on the disk: 3.1 GB are free, and this needs 5.4 GB. It begins by itself once there is room.";
  mock.noRoom.set(phase.id, why);
  await orchard.open("work");
  const row = page.getByRole("main").getByRole("listitem").filter({ hasText: "Show who pays" });
  await expect(row).toContainText(why);
  expect(mock.inbox().filter(({ section }) => section === "needs_you")).toHaveLength(waiting);

  await page.goto(`${orchard.url}#/tasks/${phase.taskId}?phase=${phase.id}`);
  const worker = page.getByRole("region", { name: /^Claude Code at work on Review since/ });
  await expect(worker).toContainText(why);
  await expect(worker.getByRole("button", { name: "Stop" })).toBeEnabled();
  await audit(page);

  mock.noRoom.delete(phase.id);
  mock.changed();
  await expect(worker).toBeVisible();
  await expect(worker).not.toContainText("room on the disk");
});
