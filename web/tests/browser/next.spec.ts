// Guards tap: what an approval starts
import type { Page } from "@playwright/test";
import { audit, dock, expect, holdRequest, standing, startLater, step, tapRow, test, type Orchard, takes } from "./orchard.ts";

// After a decision the page itself shows what comes next, and says what happened.

const passing = (o: Orchard) => o.mock.phase("t-late-build")[0].checks.forEach((c) => (c.state = "pass"));
const accept = (page: Page) => dock(page).getByRole("button", { name: /^Accept/ }).first();
const said = (page: Page) => page.locator("p.unseen[role=status]");
const title = (page: Page) => page.locator("#main h1").filter({ visible: true });
/** The page is at this step, and the keyboard at its beginning. */
async function isAt(page: Page, name: string): Promise<void> {
  await expect(step(page, name)).toHaveAttribute("aria-current", "step");
  await expect(title(page)).toBeFocused();
  await expect(title(page)).toBeInViewport();
}

for (const where of ["show", "beside"]) {
  test(`an approved design leads to the start of its first phase, from ${where}=design`, async ({ page, orchard }) => {
    await orchard.open(`tasks/t-guide?${where}=design`);
    await (await startLater(page)).click();
    await isAt(page, "Build");
    await expect(said(page)).toHaveText("Approved r1. Nothing has started.");
    await expect(page.getByRole("heading", { name: "Build can start" })).toBeInViewport();
    await expect(dock(page).getByRole("button", { name: /^Approve/ })).toHaveCount(0);
    await audit(page);
    expect(orchard.sent().map((sent) => sent.path)).toEqual(["/api/tasks/t-guide/approve"]);
  });
}

test("an approved design whose phases start by themselves says that instead", async ({ page, orchard }) => {
  const { mock } = orchard;
  const task = mock.task("t-guide");
  await orchard.open("tasks/t-guide?show=design");
  await takes(page.getByRole("region", { name: /^Approve r/ }), /Codex/);
  await dock(page).getByRole("button", { name: "Approve and start" }).click();
  await isAt(page, "Build");
  const itself = page.getByRole("region", { name: "Starts by itself" });
  await expect(itself).toContainText("Build starts by itself with Codex.");
  mock.world.accounts[0]!.limit = { until: new Date(Date.now() + 3_600_000).toISOString(), guessed: false };
  mock.startApproved(task);
  await expect(itself).toContainText("It could not start yet: Codex has reached its limit for now.");
  await audit(page);

  delete mock.world.accounts[0]!.limit;
  mock.startApproved(task);
  await expect(standing(page)).toContainText("Working");
  await expect(itself).toHaveCount(0);
});

test("an approved design and its next step fit on a small phone with text twice as large", async ({ page, orchard }) => {
  await page.setViewportSize({ width: 360, height: 740 });
  await (await page.context().newCDPSession(page)).send("Page.setFontSizes", { fontSizes: { standard: 32, fixed: 26 } });
  orchard.mock.task("t-guide").phaseDetails[0]!.name = "Untersuchungsausschuss";
  await orchard.open("tasks/t-guide?show=design");
  await (await startLater(page)).click();
  await isAt(page, "Untersuchungsausschuss");
  expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(0);
});

test("a task that waits for another one says what it waits for", async ({ page, orchard }) => {
  const { mock } = orchard;
  const [first] = mock.task("t-logs").phaseDetails;
  Object.assign(first!, { status: "blocked", blockedBy: "Build waits until “Another task” is accepted." });
  await orchard.open("tasks/t-logs");
  await expect(page.getByRole("main")).toContainText("Build waits until “Another task” is accepted.");
  await expect(dock(page).getByRole("button")).toHaveCount(0);
});

test("an accepted result leads to the next phase", async ({ page, orchard }) => {
  passing(orchard);
  // The owner came by the address of the phase, and does not stay at what is done.
  await orchard.open("tasks/t-late?phase=t-late-build");
  await accept(page).click();
  await isAt(page, "Review");
  await expect(said(page)).toHaveText("Accepted commit a41f09c");
  await expect(page.getByRole("heading", { name: "Review can start" })).toBeVisible();
  await expect(page.getByRole("region", { name: "Result of Build" })).toHaveCount(0);
  await audit(page);
  expect(orchard.sent()).toHaveLength(1);
});

test("a result that is sent back shows that its phase goes on", async ({ page, orchard }) => {
  await orchard.open("tasks/t-late");
  await dock(page).getByRole("button", { name: "Ask for changes" }).click();
  await dock(page).getByLabel("What should change?").fill("Use the new wording.");
  await dock(page).getByRole("button", { name: "Ask for changes" }).click();
  await isAt(page, "Build");
  await expect(said(page)).toHaveText("Sent back. Build goes on.");
  await expect(page.getByRole("region", { name: "Continue Build" })).toBeInViewport();
});

function lastResult(orchard: Orchard) {
  passing(orchard);
  const { mock } = orchard;
  mock.project("prj-orchard").upstream = { host: "github.com", repository: "tide/timer", branch: "next", readAt: "2026-12-21T09:00:00Z" };
  mock.task("t-late").phaseDetails.splice(1);
}

test("the last accepted result leads to its pull request", async ({ page, orchard }) => {
  lastResult(orchard);
  await orchard.open("tasks/t-late?phase=t-late-build");
  await dock(page).getByRole("button", { name: "Other ways" }).click();
  await tapRow(page.getByRole("menuitemradio", { name: "Only accept" }));
  await dock(page).getByRole("button", { name: "Accept", exact: true }).click();
  await isAt(page, "Pull request");
  const choice = orchard.sent().find(({ path }) => path.endsWith("/result"))!.body;
  expect(choice).toMatchObject({ decision: "only_accept" });
  expect(choice).not.toHaveProperty("sends");
  await expect(dock(page).getByRole("button", { name: "Open pull request" })).toBeVisible();
});

test("Only accept stays under the pointer when the draft option arrives", async ({ page, orchard }) => {
  lastResult(orchard);
  const proposal = holdRequest(orchard.mock, "GET", "/api/tasks/t-late/pull-request?result=res-late");
  await orchard.open("tasks/t-late?phase=t-late-build");
  await proposal.asked;
  const ways = dock(page).getByRole("button", { name: "Other ways" });
  await ways.click();
  const only = page.getByRole("menuitemradio", { name: "Only accept" });
  const draft = page.getByRole("menuitemradio", { name: "As a draft" });
  await expect(only).toBeVisible();
  const at = await only.evaluate(async (row) => {
    await Promise.all(row.closest("[role=menu]")!.getAnimations().map((one) => one.finished));
    const { x, y, width } = row.getBoundingClientRect();
    return { x: x + width / 2, y: y + 5 };
  });
  await page.mouse.move(at.x, at.y);
  proposal.release();
  await expect(dock(page).getByRole("button", { name: "Accept and open the pull request" })).toBeEnabled();
  await expect(draft).toHaveCount(0);
  await page.mouse.click(at.x, at.y);
  await expect(dock(page).getByRole("button", { name: "Accept", exact: true })).toBeEnabled();
  await ways.click();
  await expect(only).toBeChecked();
  await expect(draft).toBeVisible();
});

function earlierRequest(task: ReturnType<Orchard["mock"]["task"]>) {
  task.pullRequest = {
    shown: { id: "s-1", tries: 1 }, letBe: false, state: "opened", stands: "open", resultId: "res-older", host: "github.com", repository: "tide/timer", base: "next", branch: "orchard/t-late", commit: "8fb29250",
    title: task.title, sentAt: "2026-12-23T10:00:00Z", left: [], changed: false, onto: false, draft: false, notLinked: false, beforeYes: false, holdsAccepted: false, work: "8fb29250", number: 7, address: "https://github.com/tide/timer/pull/7",
  };
}

test("Only accept leaves a repair for the owner to add to an earlier draft", async ({ page, orchard }) => {
  lastResult(orchard);
  const task = orchard.mock.task("t-late");
  earlierRequest(task);
  Object.assign(task.pullRequest!, { draft: true, beforeYes: true, allowedBy: "Approved design" });
  await orchard.open("tasks/t-late");
  await dock(page).getByRole("button", { name: "Other ways" }).click();
  await tapRow(page.getByRole("menuitemradio", { name: "Only accept" }));
  await dock(page).getByRole("button", { name: "Accept", exact: true }).click();
  await isAt(page, "Pull request");
  await expect(page.getByRole("main")).toContainText("What you accepted last is not in its pull request yet.");
  const add = page.getByRole("button", { name: "Add latest commit" });
  await expect(add).toBeVisible();
  await add.click();
  await expect(page.getByLabel("Commit title")).toBeVisible();
  expect(orchard.sent().map(({ path }) => path)).toEqual(["/api/phases/t-late-build/result"]);
});

test("a menu opened before a pull request appeared cannot choose how to open one", async ({ page, orchard }) => {
  lastResult(orchard);
  const task = orchard.mock.task("t-late");
  await orchard.open("tasks/t-late?phase=t-late-build");
  const ways = dock(page).getByRole("button", { name: "Other ways" });
  await expect(accept(page)).toBeEnabled();
  await ways.click();
  const draft = page.getByRole("menuitemradio", { name: "As a draft" });
  await expect(draft).toBeEnabled();
  earlierRequest(task);
  orchard.mock.changed([task.id], [task.projectId]);
  await expect(accept(page)).toHaveText("Accept and send it to #7");
  await expect(draft).toBeDisabled();
  await expect(page.getByRole("menuitemradio", { name: "Accept and open the pull request" })).toBeDisabled();
  await tapRow(page.getByRole("menuitemradio", { name: "Only accept" }));
  await expect(accept(page)).toHaveText("Accept");
  await ways.click();
  await expect(page.getByRole("menuitemradio", { name: "Accept and send it to #7" })).toBeEnabled();
  await expect(draft).toHaveCount(0);
});

test("the last accepted result of a project without GitHub leads to where its repository is named", async ({ page, orchard }) => {
  passing(orchard);
  const { mock } = orchard;
  delete mock.project("prj-orchard").upstream;
  mock.task("t-late").phaseDetails.splice(1);
  await orchard.open("tasks/t-late?phase=t-late-build");
  await accept(page).click();
  await isAt(page, "Merged");
  await expect(page.getByRole("main")).toContainText("Set a GitHub repository in project settings to open a pull request.");
  await expect(page.getByRole("main").getByRole("link", { name: "project settings" })).toHaveAttribute("href", "#/projects/prj-orchard/settings/connections");
});

test("an older pull request does not take the place of the next phase", async ({ page, orchard }) => {
  passing(orchard);
  // The phase was sent to GitHub once and reopened since.
  orchard.mock.task("t-late").pullRequest = {
    shown: { id: "s", tries: 1 }, letBe: false, state: "opened", stands: "closed", resultId: "res-older", host: "github.com", repository: "tide/timer",
    base: "next", branch: "orchard/t-late", commit: "8fb29250", title: "Late saves", sentAt: "2026-12-20T10:00:00Z", left: [], changed: false, onto: false, draft: false, notLinked: false, beforeYes: false, holdsAccepted: false, work: "8fb29250", number: 7,
  };
  await orchard.open("tasks/t-late");
  await accept(page).click();
  await isAt(page, "Review");
});

test("a next step that cannot begin yet says why", async ({ page, orchard }) => {
  const { mock } = orchard;
  const [build] = mock.phase("t-guide-build");
  build.handoffBlocked = "The agent of another phase of this task may still be working.";
  await orchard.open("tasks/t-guide?show=design");
  await (await startLater(page)).click();
  await isAt(page, "Build");
  const start = page.getByRole("region", { name: "Start Build" });
  await expect(start).toContainText("The agent of another phase of this task may still be working.");
  const go = dock(page).getByRole("button", { name: /^Start/ });
  await expect(go).toHaveAccessibleDescription("Not possible yet. The reason is above.");
  await audit(page);

  delete build.handoffBlocked;
  delete build.baseCommit;
  build.baseProblem = "Each has commits that the other has not.";
  mock.changed(["t-guide"], []);
  await expect(start).toContainText("Each has commits that the other has not.");

  // A phase that does have a commit to start from does not wait for the newest one.
  build.baseCommit = "8fb29250";
  mock.changed(["t-guide"], []);
  await expect(start).not.toContainText("Each has commits that the other has not.");
  await expect(go).not.toHaveAccessibleDescription(/Not possible yet/);
});
