// Guards tap, data: what goes on after the tap stands there before, and an unknown answer says so
import type { Locator, Page } from "@playwright/test";
import { audit, dock, expect, needsYou, pick, sidebar, standing, test, type Orchard, takes, withoutAccounts, SEND } from "./orchard.ts";

// In a paused project only the owner's own taps start anything, and nothing in it asks them.

/** The card of the pause, on the page of the project or of a task. */
const card = (page: Page) => page.getByRole("region", { name: /paused$/i });
const more = (page: Page) => page.getByRole("button", { name: "More", exact: true });
const changed = (where: Page | Locator) => where.getByRole("status").filter({ hasText: "Changed while you were here:" });

/** The project arrives well after the answer to a tap, as with a slow Host. The focus still ends where the owner goes on. */
const slowly = (page: Page) => page.route("**/api/projects", async (route) => { await new Promise((done) => setTimeout(done, 300)); await route.continue(); });

/** The owner approved that a phase which is ready starts by itself. */
function approved({ mock }: Orchard, id: string): void {
  const task = mock.task(id);
  const [first, ...later] = task.phaseDetails;
  Object.assign(first!, { status: "ready", baseCommit: "a4576e12c3d4" });
  delete first!.run;
  delete first!.blockedBy;
  for (const phase of later) phase.status = "blocked";
  task.requests = [];
  task.startsItself = { number: 1, accountId: "acc-codex", phaseIds: [first!.id], by: "Drew", at: "2026-12-21T09:00:00Z", holds: true, tries: 0, triesUsed: 0, says: "" };
  task.startsBefore = { number: 1, holds: true };
}

/** The news came that the agent of its first phase waited for. */
function heard({ mock }: Orchard, id: string, accountId = "acc-codex"): void {
  const task = mock.task(id);
  const [first] = task.phaseDetails;
  const at = "2026-12-21T09:00:00Z";
  Object.assign(first!, {
    status: "continue", run: { generation: 1, accountId, ownLogins: false, startedAt: at, endedAt: at, ending: "finished", publication: 1, revision: 1 },
    waitsFor: { on: [{ artifactId: "art-41", title: "#41", events: ["merged"] }], since: at, until: at, ended: "What it waited for has happened: “It was merged” at “#41”." },
  });
  task.requests = [];
}

test("the owner pauses a project and lets the workers finish, and nothing in it asks them", async ({ page, orchard }) => {
  const { mock } = orchard;
  mock.initiatives[0]!.state = "asks";
  await orchard.open("projects/prj-orchard");
  await pick(page, "Pause");
  const ask = page.getByRole("region", { name: "Pause Orchard?" });
  await expect(ask.getByRole("heading")).toBeFocused();
  await expect(ask).toContainText("2 are at work now.");
  await expect(ask).toContainText("Review of Show who pays before every start");
  await expect(ask).toContainText("The Lead");
  await expect(ask.getByRole("radio", { name: /Let them finish/ })).toBeChecked();
  await expect(ask).toContainText("A worker that asks something then waits quietly for your answer.");
  await audit(page);
  await slowly(page);
  await ask.getByRole("button", { name: "Pause", exact: true }).click();

  await expect(card(page).getByRole("heading")).toBeFocused();
  expect(orchard.sent()).toHaveLength(1);
  const [{ path, body }] = orchard.sent() as [{ path: string; body: Record<string, unknown> }];
  expect(path).toBe("/api/projects/prj-orchard/pause");
  expect(body).toEqual({ requestId: expect.any(String), newest: 0 });
  await expect(card(page)).toContainText(/by you,/i);
  await expect(card(page)).toContainText("Still at work: Review of Show who pays before every start and the Lead.");
  await expect(card(page)).toContainText("2 workers wait for your answer, and 6 other things wait.");
  await expect(card(page)).toContainText("Nothing starts then.");
  await expect(card(page).getByRole("heading", { name: "May go on after Resume" })).toHaveCount(0);
  await expect(page.getByRole("region", { name: /^Needs you/ })).toHaveCount(0);
  await expect(page.getByRole("region", { name: "Working 2" }).getByRole("listitem")).toHaveCount(2);
  await audit(page);
  const nav = await sidebar(page);
  await expect(nav.getByRole("link", { name: "Orchard , Paused" })).toBeVisible();
  await expect(nav.getByText("ready to complete")).toHaveCount(0);
  await expect(nav.getByRole("link", { name: "Home 1" })).toBeVisible();

  // Only the other project still asks. What waits here is one quiet line, and it leads to the project.
  await page.goto(`${orchard.url}#/needs-you`);
  await needsYou(page, 1);
  const quiet = page.getByRole("list", { name: "Paused projects" });
  await expect(quiet).toHaveText("Orchard is paused. 2 workers wait for your answer, and 6 other things wait there.");
  await audit(page);
  await quiet.getByRole("link", { name: "Orchard" }).click();
  await expect(card(page)).toBeVisible();

  // Nothing would start, so going on is one tap.
  await expect(card(page)).not.toContainText("as soon as you tap");
  await card(page).getByRole("button", { name: "Resume", exact: true }).click();
  await expect(more(page)).toBeFocused();
  expect(orchard.sent().at(-1)).toMatchObject({ path: "/api/projects/prj-orchard/go-on", body: { pause: 1, starts: [] } });
  await page.goto(`${orchard.url}#/needs-you`);
  await needsYou(page, 9);
  await expect(quiet).toHaveCount(0);
});

test("the tap that stops the workers names those on screen, and one that began since is read first", async ({ page, orchard }) => {
  const { mock } = orchard;
  await orchard.open("projects/prj-orchard");
  await pick(page, "Pause");
  const ask = page.getByRole("region", { name: "Pause Orchard?" });
  await ask.getByRole("radio", { name: /Stop them now/ }).check();
  const [phase] = mock.task("t-logs").phaseDetails;
  Object.assign(phase!, { status: "working", run: { generation: 1, accountId: "acc-codex", startedAt: new Date().toISOString(), publication: 1, revision: 1 } });
  mock.changed(["t-logs"]);
  await expect(ask).toContainText("3 are at work now.");
  await expect(changed(ask)).toContainText("who is at work");
  const tap = ask.getByRole("button", { name: "Pause and stop them" });
  await expect(tap).toHaveAttribute("aria-disabled", "true");
  await audit(page);
  await ask.getByRole("button", { name: "I read what changed" }).click();
  await tap.click();
  await expect(card(page)).toBeVisible();
  await expect(card(page)).not.toContainText("Still at work:");
  expect(orchard.sent()).toHaveLength(1);
  const { stops } = orchard.sent()[0]!.body as { stops: { phaseId: string }[] };
  expect(stops.map(({ phaseId }) => phaseId).sort()).toEqual(["lead-prj-orchard", "t-logs-build", "t-pays-review"]);

  await page.goto(`${orchard.url}#/tasks/t-logs`);
  await expect(page.getByRole("region", { name: "Continue Build" })).toContainText("Stopped because you paused its project.");
});

test("what waits for room on the disk ends with the pause, and the page says so before", async ({ page, orchard }) => {
  const { mock } = orchard;
  const waits = () => {
    mock.noRoom.set("t-logs-build", "The disk has 3.1 GB free, and this needs 10.4 GB, so it starts by itself once there is room.");
    Object.assign(mock.task("t-logs").phaseDetails[0]!, { status: "working", run: { generation: 1, accountId: "acc-codex", ownLogins: false, startedAt: new Date().toISOString(), publication: 1, revision: 1 } });
    mock.changed(["t-logs"]);
  };
  waits();
  await orchard.open("projects/prj-orchard");
  await pick(page, "Pause");
  const ask = page.getByRole("region", { name: "Pause Orchard?" });
  await expect(ask).toContainText("This one waits for room on the disk and did not begin, so the pause ends it: Build of Keep long logs readable.");
  // It is not among those of whom the owner says whether they finish.
  await expect(ask).toContainText("2 are at work now.");
  await audit(page);
  // There was room before the tap, so the page said something that does not hold any more.
  mock.noRoom.delete("t-logs-build");
  mock.changed(["t-logs"]);
  await expect(changed(ask)).toContainText("what the pause ends");
  await expect(ask.getByRole("button", { name: "Pause", exact: true })).toHaveAttribute("aria-disabled", "true");
  waits();
  await expect(ask).toContainText("2 are at work now.");
  await ask.getByRole("button", { name: "I read what changed" }).click();
  await ask.getByRole("button", { name: "Pause", exact: true }).click();
  await expect(card(page)).toContainText("Still at work: Review of Show who pays before every start and the Lead.");

  // The owner starts it in the pause, and it waits again.
  waits();
  mock.project("prj-orchard").paused!.goesOn = ["t-logs"];
  mock.changed(["t-logs"], ["prj-orchard"]);
  await page.goto(`${orchard.url}#/tasks/t-logs`);
  await expect(page.getByRole("region", { name: "This task goes on" })).toContainText("What waits for room on the disk did not begin, so it ends.");
  mock.noRoom.delete("t-logs-build");
  mock.changed(["t-logs"]);
  await expect(changed(page.getByRole("region", { name: "This task goes on" }))).toContainText("what waits for room on the disk");
});

test.describe("while the page still loads after a tap of the owner", () => {
  // A request can go past `page.route` while the service worker takes the page over.
  test.use({ serviceWorkers: "block" });

  test("Resume lists stopped repairs separately and starts no agent for them", async ({ page, orchard }) => {
    const { mock } = orchard;
    mock.pause("prj-orchard");
    const one = { taskId: "t-logs", title: mock.task("t-logs").title, why: "Pausing the project ended the repair permission." };
    await page.route("**/api/projects/prj-orchard/pause", (route) => route.fulfill({ json: { newest: 1, running: [], starts: [], goesOn: [], stoppedRepairs: [one] } }));
    await orchard.open("projects/prj-orchard");
    await expect(card(page).getByRole("heading", { name: "Needs you" })).toBeVisible();
    await expect(card(page)).toContainText(one.why);
    await expect(card(page).getByRole("link", { name: one.title })).toHaveAttribute("href", /#\/tasks\/t-logs$/);
    await expect(card(page)).not.toContainText(/May go on after Resume|Nothing is waiting/);
    await expect(card(page)).toContainText("Nothing starts then.");
    await expect(card(page).getByRole("button", { name: "Resume", exact: true })).toBeEnabled();
    await audit(page);
  });

  test("Resume shows each action even when no agent starts", async ({ page, orchard }) => {
    const { mock } = orchard;
    mock.pause("prj-orchard");
    const one = { taskId: "t-logs", title: mock.task("t-logs").title, id: "logs", about: "first", says: "Orchard can open a pull request from logs in cafe/shop." };
    const actions = [one];
    await page.route("**/api/projects/prj-orchard/pause", (route) => route.fulfill({ json: { newest: 1, running: [], starts: [], goesOn: [], actions } }));
    await orchard.open("projects/prj-orchard");
    await expect(card(page)).toContainText(one.says);
    await expect(card(page).getByRole("heading", { name: "May go on after Resume" })).toBeVisible();
    await expect(card(page)).not.toContainText(/Nothing is waiting|Nothing starts|No agents start/);
    const resume = card(page).getByRole("button", { name: "Resume", exact: true });
    await expect(resume).toBeEnabled();
    actions.push({ ...one, id: "notes", about: "second", says: "Orchard can update pull request #17 from notes in cafe/shop." });
    mock.changed(["t-logs"]);
    await expect(card(page)).toContainText("update pull request #17");
    await expect(card(page)).toContainText(one.says);
    await expect(changed(card(page))).toContainText("what can go ahead without you");
    await expect(resume).toHaveAttribute("aria-disabled", "true");
    await audit(page);
  });

  test("Resume names a sending that will go on without counting it as an agent", async ({ page, orchard }) => {
    const { mock } = orchard;
    mock.pause("prj-orchard");
    const one = { taskId: "t-logs", title: mock.task("t-logs").title, branch: "logs", repository: "cafe/shop", shown: { id: "s1", tries: 1 } };
    const sendings = [one];
    await page.route("**/api/projects/prj-orchard/pause", (route) => route.fulfill({ json: { newest: 1, running: [], starts: [], goesOn: [], sendings } }));
    await orchard.open("projects/prj-orchard");
    await expect(card(page)).toContainText("Orchard may try again to open a pull request for Keep long logs readable from logs in cafe/shop.");
    await expect(card(page).getByRole("heading", { name: "May go on after Resume" })).toBeVisible();
    await expect(card(page)).not.toContainText(/Nothing is waiting|Nothing starts|No agents start/);
    const resume = card(page).getByRole("button", { name: "Resume", exact: true });
    await expect(resume).toBeEnabled();
    sendings.push({ ...one, branch: "notes", shown: { id: "s2", tries: 1 } });
    mock.changed(["t-logs"]);
    await expect(card(page)).toContainText("from notes in cafe/shop");
    await expect(changed(card(page))).toContainText("what Orchard will try to send");
    await expect(resume).toHaveAttribute("aria-disabled", "true");
    await audit(page);
  });

  for (const hold of [false, true]) {
    test(`a waiter begins on the way to ${hold ? "Hold" : "Pause"}`, async ({ page, orchard }) => {
      const { mock } = orchard;
      if (hold) {
        mock.pause("prj-orchard");
        mock.project("prj-orchard").paused!.goesOn = ["t-logs"];
      }
      mock.noRoom.set("t-logs-build", "The disk has too little room.");
      Object.assign(mock.task("t-logs").phaseDetails[0]!, { status: "working", run: { generation: 1, accountId: "acc-codex", ownLogins: false, startedAt: new Date().toISOString(), publication: 1, revision: 1 } });
      await orchard.open(hold ? "tasks/t-logs" : "projects/prj-orchard");
      if (!hold) await pick(page, "Pause");
      const ask = page.getByRole("region", { name: hold ? "This task goes on" : "Pause Orchard?" });
      await expect(ask).toContainText("waits for room on the disk");
      const path = hold ? "/api/tasks/t-logs/hold" : "/api/projects/prj-orchard/pause";
      await page.route("**" + path, async (route) => {
        if (route.request().method() === "POST") mock.noRoom.delete("t-logs-build");
        await route.continue();
      });
      const answer = page.waitForResponse((res) => res.url().endsWith(path) && res.request().method() === "POST");
      await ask.getByRole("button", { name: hold ? "Hold it again" : "Pause", exact: true }).click();
      expect((await answer).status()).toBe(409);
      expect(orchard.sent().at(-1)?.body).toMatchObject({ waits: [{ phaseId: "t-logs-build", generation: 1 }] });
      expect(mock.project("prj-orchard").paused?.goesOn).toEqual(hold ? ["t-logs"] : undefined);
    });
  }

  test("words that go away are not gone without a word", async ({ page, orchard }) => {
    const { mock } = orchard;
    await orchard.open("projects/prj-orchard");
    let free = () => {};
    const late = new Promise<void>((done) => (free = done));
    await pick(page, "Pause");
    const pause = page.getByRole("region", { name: "Pause Orchard?" }).getByRole("button", { name: "Pause", exact: true });
    await expect(pause).toBeEnabled();
    // It stays on screen on the next page too, so until it comes the page is not done with the owner's own tap.
    await page.route("**/api/inbox", async (route) => { await late; await route.continue(); });
    await pause.click();
    await expect(card(page)).toBeVisible();
    mock.noRoom.set("t-logs-build", "The disk has 3.1 GB free, and this needs 10.4 GB, so it starts by itself once there is room.");
    Object.assign(mock.task("t-logs").phaseDetails[0]!, { status: "working", run: { generation: 1, accountId: "acc-codex", ownLogins: false, startedAt: new Date().toISOString(), publication: 1, revision: 1 } });
    mock.project("prj-orchard").paused!.goesOn = ["t-logs"];
    mock.changed(["t-logs"], ["prj-orchard"]);

    await page.goto(`${orchard.url}#/tasks/t-logs`);
    const pace = page.getByRole("region", { name: "This task goes on" });
    const again = pace.getByRole("button", { name: "Hold it again" });
    await expect(pace).toContainText("What waits for room on the disk did not begin, so it ends.");
    await expect(pace).toContainText("Off until everything has loaded.");
    mock.noRoom.delete("t-logs-build");
    mock.changed(["t-logs"]);
    await expect(pace).not.toContainText("What waits for room on the disk did not begin");
    free();
    await expect(changed(pace)).toContainText("what waits for room on the disk");
    await expect(again).toHaveAttribute("aria-disabled", "true");
    await pace.getByRole("button", { name: "I read what changed" }).click();
    await expect(again).toBeEnabled();
  });
});

test("going on lists what starts, and a list that changed shows at the same place", async ({ page, orchard }) => {
  const { mock } = orchard;
  approved(orchard, "t-logs");
  mock.pause("prj-orchard");
  await orchard.open("projects/prj-orchard");
  await expect(card(page)).toContainText("One agent starts as soon as you tap, because you approved that before:");
  await expect(card(page)).toContainText("Build of Keep long logs readable, on Codex, approved ");
  const tap = card(page).getByRole("button", { name: "Resume and start 1 agent" });
  await expect(tap).toBeEnabled();
  approved(orchard, "t-names");
  mock.changed(["t-names"]);
  await expect(card(page)).toContainText("2 agents start as soon as you tap,");
  await expect(changed(card(page))).toContainText("what starts then");
  mock.world.accounts.find(({ id }) => id === "acc-claude")!.budget = "no_limit";
  mock.task("t-names").startsItself!.accountId = "acc-claude";
  mock.changed(["t-names"]);
  await expect(card(page)).toContainText(/, on Claude Code \(Claude plan\), approved /);
  await audit(page);
  const all = card(page).getByRole("button", { name: "Resume and start 2 agents" });
  await expect(all).toHaveAttribute("aria-disabled", "true");
  // Nothing starts before that, however often the Host looks.
  mock.startApproved(mock.task("t-logs"));
  expect(mock.task("t-logs").phaseDetails[0]!.status).toBe("ready");
  await card(page).getByRole("button", { name: "I read what changed" }).click();
  await all.click();
  await expect(more(page)).toBeFocused();
  expect(orchard.sent()).toHaveLength(1);
  expect(orchard.sent()[0]!.body).toMatchObject({ pause: 1, starts: [{ phaseId: "t-logs-build", approval: 1 }, { phaseId: "t-names-build", approval: 1 }] });
});

test("of a long list the first five stand there, and the button counts and sends them all", async ({ page, orchard }) => {
  const ids = ["t-aside", "t-late", "t-drafts", "t-replay", "t-logs", "t-names", "t-pays", "t-guide"];
  for (const id of ids) approved(orchard, id);
  orchard.mock.pause("prj-orchard");
  await orchard.open("projects/prj-orchard");
  const lines = card(page).getByRole("listitem");
  await expect(card(page)).toContainText("8 agents start as soon as you tap,");
  await expect(lines).toHaveCount(5);
  await card(page).getByText("and 3 more agents").click();
  await expect(lines).toHaveCount(8);
  await audit(page);
  await card(page).getByRole("button", { name: "Resume and start 8 agents" }).click();
  await expect(more(page)).toBeFocused();
  expect((orchard.sent()[0]!.body as { starts: unknown[] }).starts).toHaveLength(8);
});

test("the button counts only what can start, and the rest stands there with its reason", async ({ page, orchard }) => {
  const { mock } = orchard;
  approved(orchard, "t-logs");
  approved(orchard, "t-names");
  mock.task("t-names").startsItself!.accountId = "acc-demo";
  const demo = mock.world.accounts.find(({ id }) => id === "acc-demo")!;
  demo.limit = { until: new Date(Date.now() + 3_600_000).toISOString(), guessed: false };
  mock.pause("prj-orchard");
  await orchard.open("projects/prj-orchard");
  await expect(card(page)).toContainText("One agent starts as soon as you tap,");
  await expect(card(page)).toContainText(/Also approved, but not ready to start:\s*Build of Name branches the same way everywhere, on Stand-in, approved .*\. Stand-in has reached its limit for now\./);
  const one = card(page).getByRole("button", { name: "Resume and start 1 agent" });
  await expect(one).toBeEnabled();
  await audit(page);
  // Less than the owner read needs no second tap. More does.
  delete demo.limit;
  mock.changed(["t-names"]);
  await expect(changed(card(page))).toContainText("what starts then");
  await card(page).getByRole("button", { name: "I read what changed" }).click();
  const both = card(page).getByRole("button", { name: "Resume and start 2 agents" });
  await expect(both).toBeEnabled();
  for (const id of ["acc-demo", "acc-codex"]) mock.world.accounts.find((one) => one.id === id)!.limit = { until: new Date(Date.now() + 3_600_000).toISOString(), guessed: false };
  mock.changed(["t-names"]);
  await expect(card(page)).toContainText("No agents start right then. Approved work can start when it’s ready.");
  await expect(changed(card(page))).toHaveCount(0);
  await card(page).getByRole("button", { name: "Resume", exact: true }).click();
  await expect(more(page)).toBeFocused();
  expect((orchard.sent()[0]!.body as { starts: unknown[] }).starts).toHaveLength(2);
});

test("a pause from another device lists what starts once the Host said so, and calls nothing changed", async ({ page, orchard }) => {
  const { mock } = orchard;
  await orchard.open("projects/prj-orchard");
  await pick(page, "Pause");
  await expect(page.getByText("2 are at work now.")).toBeVisible();
  let answer = () => {};
  const late = new Promise<void>((resolve) => { answer = resolve; });
  await page.route("**/api/projects/prj-orchard/pause", async (route) => { await late; await route.continue(); });
  approved(orchard, "t-logs");
  mock.pause("prj-orchard");
  await expect(card(page)).toContainText(/by you,/i);
  await expect(card(page).getByRole("button", { name: /^Resume/ })).toHaveCount(0);
  answer();
  await expect(card(page).getByRole("button", { name: "Resume and start 1 agent" })).toBeEnabled();
  await expect(changed(page)).toHaveCount(0);
});

test("a start in a paused project lets that task go on, until the owner holds it again", async ({ page, orchard }) => {
  const { mock } = orchard;
  mock.pause("prj-orchard");
  await orchard.open("tasks/t-logs");
  const start = page.getByRole("region", { name: "Start Build" });
  await expect(start).toContainText("Orchard is paused. With this tap this task goes on, and the others stay paused.");
  await expect(card(page)).toContainText("Nothing of this task starts by itself.");
  await expect(standing(page)).toContainText("Waiting");
  await audit(page);
  await takes(start, /Codex/);
  await dock(page).getByRole("button", { name: "Start with Codex" }).click();
  await expect(page.getByRole("region", { name: /at work on/ })).toBeVisible();
  expect(orchard.sent()[0]).toMatchObject({ path: "/api/phases/t-logs-build/start", body: { pause: 1, pace: 0 } });

  const goes = page.getByRole("region", { name: "This task goes on" });
  await audit(page);
  await slowly(page);
  await goes.getByRole("button", { name: "Hold it again" }).click();
  await expect(card(page).getByRole("heading")).toBeFocused();
  expect(orchard.sent()[1]).toMatchObject({ path: "/api/tasks/t-logs/hold", body: { pause: 1, pace: 1 } });
  await expect(page.getByRole("region", { name: /at work on/ })).toBeVisible();
  await card(page).getByRole("button", { name: "Resume this task" }).click();
  await expect(goes.getByRole("heading")).toBeFocused();
  expect(orchard.sent()[2]).toMatchObject({ path: "/api/tasks/t-logs/go-on", body: { pause: 1, pace: 2 } });

  await page.goto(`${orchard.url}#/projects/prj-orchard`);
  await expect(card(page)).toContainText("Goes on all the same: Keep long logs readable.");
  // Only a task that goes on may ask.
  const needs = page.getByRole("region", { name: /^Needs you/ });
  await expect(needs).toHaveCount(0);
  Object.assign(mock.task("t-logs").phaseDetails[0]!, { status: "ready" });
  mock.changed(["t-logs"]);
  await expect(needs.getByRole("listitem")).toHaveText(/Keep long logs readable/);
});

test("the tap that lets a task go on names every agent that then goes on", async ({ page, orchard }) => {
  const { mock } = orchard;
  approved(orchard, "t-logs");
  mock.pause("prj-orchard");
  await orchard.open("tasks/t-logs");
  await expect(card(page)).toContainText("What you approved to start by itself then starts with Codex once it is ready.");
  await expect(card(page)).not.toContainText("starts nothing");

  await page.goto(`${orchard.url}#/tasks/t-aside`);
  const go = card(page).getByRole("button", { name: "Resume this task" });
  await expect(card(page)).toContainText("That tap starts nothing.");
  // Answered on another device while this page is open, so the tap means something else now.
  const [phase] = mock.phase("t-aside-build");
  Object.assign(phase, { status: "continue", goesOn: { number: 1001, accountId: "acc-claude", holds: true, says: "It goes on once the project does." } });
  mock.changed(["t-aside"]);
  await expect(card(page)).toContainText("Build then goes on with Claude Code (Claude plan).");
  await expect(card(page)).not.toContainText("starts nothing");
  await expect(changed(card(page))).toContainText("what goes on after your answer");
  await expect(go).toHaveAttribute("aria-disabled", "true");
  await audit(page);
  phase.goesOn!.stuck = "Claude Code has reached its limit for now.";
  mock.changed(["t-aside"]);
  await expect(card(page)).toContainText("Build then goes on with Claude Code (Claude plan), once it can.");
  await card(page).getByRole("button", { name: "I read what changed" }).click();
  await go.click();
  await expect.poll(() => orchard.sent().at(-1)).toMatchObject({ path: "/api/tasks/t-aside/go-on", body: { pause: 1 } });
  expect(orchard.sent().at(-1)!.body).not.toHaveProperty("goes");
});

test("a task that goes on by itself says on whose plan, for its first phase and for another try", async ({ page, orchard }) => {
  const { mock } = orchard;
  approved(orchard, "t-logs");
  const task = mock.task("t-logs");
  task.startsItself!.accountId = "acc-claude";
  mock.world.accounts.find(({ id }) => id === "acc-claude")!.budget = "no_limit";
  mock.pause("prj-orchard");
  let arrive = () => {};
  const late = new Promise<void>((done) => { arrive = done; });
  const go = card(page).getByRole("button", { name: "Resume this task" });
  const all = card(page).getByRole("button", { name: "Resume and start 1 agent" });
  await withoutAccounts(page, orchard, "tasks/t-logs", go, late);
  // Nobody can say yet whose plan it is.
  await expect(go).toHaveAccessibleDescription(/Off until everything has loaded\./);
  await page.goto(`${orchard.url}#/projects/prj-orchard`);
  await expect(all).toHaveAccessibleDescription(/Off until everything has loaded\./);
  arrive();
  await expect(card(page)).toContainText(/on Claude Code \(Claude plan\), approved /);
  await expect(all).toBeEnabled();
  await page.goto(`${orchard.url}#/tasks/t-logs`);
  await expect(card(page)).toContainText("then starts with Claude Code (Claude plan) once it is ready.");
  await expect(go).toBeEnabled();
  // It had a worker, so the approval names no phase that is still to start.
  task.startsItself!.phaseIds = [];
  const at = "2026-12-21T09:00:00Z";
  Object.assign(task.phaseDetails[0]!, { status: "stopped", run: { generation: 1, accountId: "acc-claude", ownLogins: false, startedAt: at, endedAt: at, ending: "failed", publication: 1, revision: 1 }, tries: { all: [], next: { is: "again", says: "It goes back by itself once the project does." } } });
  mock.changed(["t-logs"]);
  await expect(card(page)).toContainText("Build then goes back by itself for another try with Claude Code (Claude plan).");
});

test("an agent whose news came meanwhile stands beside the tap that lets it go on", async ({ page, orchard }) => {
  const { mock } = orchard;
  mock.pause("prj-orchard");
  await orchard.open("projects/prj-orchard");
  await expect(card(page)).toContainText("Nothing starts then.");
  heard(orchard, "t-logs");
  mock.changed(["t-logs"]);
  await expect(card(page)).toContainText("What this agent waited for has happened, so it goes on then:");
  await expect(card(page).getByRole("listitem")).toHaveText(["Build of Keep long logs readable, on Codex"]);
  await expect(card(page)).not.toContainText(/Nothing is waiting|Nothing starts|No agents start/);
  await expect(changed(card(page))).toContainText("what goes on then");
  await expect(card(page).getByRole("button", { name: "Resume and start 1 agent" })).toHaveAttribute("aria-disabled", "true");
  await audit(page);

  // The same on the page of the task, and there the tap says it in the same words.
  await page.goto(`${orchard.url}#/tasks/t-logs`);
  await expect(card(page)).toContainText("What Build waited for has happened, so it then goes on with Codex.");
  await expect(card(page)).not.toContainText("starts nothing");
  await audit(page);
  await card(page).getByRole("button", { name: "Resume this task" }).click();
  await expect(page.getByRole("region", { name: "This task goes on" })).toBeVisible();
  mock.startApproved(mock.task("t-logs"));
  mock.changed(["t-logs"]);
  await expect(page.getByRole("region", { name: /at work on/ })).toBeVisible();
  expect(mock.task("t-logs").phaseDetails[0]!.run!.generation).toBe(2);
});

test("an agent that was approved and whose news came is counted once", async ({ page, orchard }) => {
  const { mock } = orchard;
  approved(orchard, "t-logs");
  heard(orchard, "t-logs");
  mock.pause("prj-orchard");
  await orchard.open("projects/prj-orchard");
  await expect(card(page).getByRole("listitem")).toHaveCount(2);
  await expect(card(page).getByRole("button", { name: "Resume and start 1 agent", exact: true })).toBeVisible();
});

test("a tap is not said to start nothing before the Host answered whether an agent goes on", async ({ page, orchard }) => {
  const { mock } = orchard;
  heard(orchard, "t-logs");
  mock.pause("prj-orchard");
  await page.route("**/api/projects/prj-orchard/pause", () => undefined);
  await orchard.open("tasks/t-logs");
  await expect(card(page).getByRole("button", { name: "Resume this task" })).toBeVisible();
  await expect(card(page)).not.toContainText("starts nothing");
});

test("a page from before a pause starts nothing until its owner read about the pause", async ({ page, orchard }) => {
  const { mock } = orchard;
  await orchard.open("tasks/t-logs");
  const start = page.getByRole("region", { name: "Start Build" });
  await takes(start, /Codex/);
  const tap = dock(page).getByRole("button", { name: "Start with Codex" });
  await expect(tap).toBeEnabled();
  mock.pause("prj-orchard");
  await expect(changed(dock(page))).toContainText("that the project is paused now");
  await expect(tap).toHaveAttribute("aria-disabled", "true");
  await dock(page).getByRole("button", { name: "I read what changed" }).click();
  // Held or let go on another device, it is another decision again.
  mock.task("t-logs").pace = 5;
  mock.changed(["t-logs"]);
  await expect(changed(dock(page))).toContainText("what you said about this task while its project is paused");
  await dock(page).getByRole("button", { name: "I read what changed" }).click();
  await tap.click();
  await expect(page.getByRole("region", { name: /at work on/ })).toBeVisible();
  expect(orchard.sent()).toHaveLength(1);
  expect(orchard.sent()[0]!.body).toMatchObject({ pause: 1, pace: 5 });
});

test("the owner still writes to the Lead of a paused project, and the tap says that it knew of the pause", async ({ page, orchard }) => {
  const { mock } = orchard;
  await orchard.open("projects/prj-pack?panel=lead.prj-pack");
  await page.getByRole("textbox", { name: "Write to the Lead" }).fill("Is the review skill too long?");
  mock.pause("prj-pack");
  await expect(page.getByRole("region", { name: "Write to the Lead" }).getByText(/project is paused/i)).toBeVisible();
  await expect(page.getByRole("button", { name: SEND })).toHaveAccessibleDescription("Claude plan The project is paused.");
  await audit(page);
  await page.getByRole("button", { name: SEND }).click();
  await expect.poll(() => orchard.sent().at(-1)).toMatchObject({ path: "/api/projects/prj-pack/lead/messages", body: { pause: 1, working: false } });
  expect(mock.project("prj-pack").lead!.status).toBe("working");
});

test("with nobody at work one tap in the menu pauses a project, and nobody is asked", async ({ page, orchard }) => {
  await orchard.open("projects/prj-pack");
  await pick(page, "Pause");
  await expect(card(page).getByRole("heading", { name: "Paused" })).toBeFocused();
  expect(orchard.sent()).toMatchObject([{ path: "/api/projects/prj-pack/pause", body: { newest: 0 } }]);
  expect(orchard.sent()[0]!.body).not.toHaveProperty("stops");
  await more(page).click();
  await expect(page.getByRole("menuitem", { name: "New initiative" })).toBeVisible();
  await expect(page.getByRole("menuitem", { name: "Pause" })).toHaveCount(0);
});

test("a start that depends on looking at the files is listed with the plan and stays conditional", async ({ page, orchard }) => {
  approved(orchard, "t-logs");
  orchard.mock.pause("prj-orchard");
  const condition = "Starts if the files need no decision from you.";
  await page.route("**/api/projects/prj-orchard/pause", async (route) => {
    const response = await route.fetch();
    const reply = await response.json();
    reply.starts[0].detail = condition;
    await route.fulfill({ response, json: reply });
  });
  await orchard.open("projects/prj-orchard");
  await expect(card(page)).toContainText("Build of Keep long logs readable, on Codex, approved ");
  await expect(card(page)).toContainText(condition);
  await expect(card(page)).not.toContainText("as soon as you tap");
  await expect(card(page).getByRole("button", { name: "Resume", exact: true })).toBeEnabled();
});
