// Guards rights, tap: what the owner reads before they allow a draft or end one, and that nothing else acts there
import type { Page } from "@playwright/test";
import { about, audit, dock, expect, reads, startLater, tapRow, test, type Orchard } from "./orchard.ts";

const TICK = "Open the work as a draft pull request by itself";
const places = ({ mock }: Orchard) => { mock.project("prj-orchard").upstream = { host: "github.com", repository: "tide/timer", branch: "next", readAt: "2026-12-21T09:00:00Z" }; };
const tick = (page: Page) => page.getByRole("checkbox", { name: TICK });
const said = "As soon as the work of this task is handed in, Orchard opens it as a draft pull request, before anybody accepted it. It goes to github.com/tide/timer for next. It is private.";
/** Without a start, so that nothing else is about an agent. */
const approves = async (page: Page) => (await startLater(page)).click();
const body = (orchard: Orchard) => orchard.sent().at(-1)!.body;

test("the owner lets the work open as a draft with the same tap, and takes that back", async ({ page, orchard }) => {
  places(orchard);
  const { mock } = orchard;
  await orchard.open("tasks/t-guide?show=design");
  await expect(tick(page)).toBeChecked();
  await expect(page.getByRole("main")).toContainText(said);
  await audit(page);
  await approves(page);
  await expect.poll(() => mock.task("t-guide").drafts?.says).toContain(said);
  expect(body(orchard)).toMatchObject({ drafts: { says: mock.task("t-guide").drafts!.says } });

  const panel = await about(page);
  await panel.getByText("Opens a draft by itself").click();
  await expect(panel).toContainText(said);
  await expect(panel).toContainText("A new version of the brief or a pause ends it.");
  await audit(page);
  await panel.getByRole("button", { name: "Stop this" }).click();
  await expect(page.getByText("Nothing of it goes to GitHub before you accept it")).toBeVisible();
  await expect(panel.getByText("Opens a draft by itself")).toHaveCount(0);
  expect(orchard.sent().at(-1)).toMatchObject({ path: "/api/tasks/t-guide/end-drafts", body: { number: 1 } });
});

test("without the tick the approval gives nothing", async ({ page, orchard }) => {
  places(orchard);
  await orchard.open("tasks/t-guide?show=design");
  await tick(page).click();
  await expect(page.getByRole("main")).not.toContainText(said);
  await approves(page);
  await expect.poll(() => orchard.mock.task("t-guide").design.publication?.number).toBe(1);
  expect(body(orchard)).not.toHaveProperty("drafts");
  expect(orchard.mock.task("t-guide").drafts).toBeUndefined();
});

test("a project without a repository asks nothing, and one that nobody can ask says why", async ({ page, orchard }) => {
  let asked = 0;
  page.on("request", (one) => { if (one.url().endsWith("/may-draft")) asked++; });
  await orchard.open("tasks/t-guide?show=design");
  await expect(dock(page).getByRole("button", { name: /^Approve/ })).toBeVisible();
  await expect(tick(page)).toHaveCount(0);
  expect(asked).toBe(0);
  places(orchard);
  orchard.mock.noDraft = "GitHub did not answer.";
  await page.reload();
  await expect(page.getByRole("main")).toContainText("No draft opens by itself. GitHub did not answer.");
  await approves(page);
  await expect.poll(() => orchard.mock.task("t-guide").design.publication?.number).toBe(1);
  expect(body(orchard)).not.toHaveProperty("drafts");
});

test("another place than on screen is refused, and the owner reads the new one", async ({ page, orchard }) => {
  places(orchard);
  const { mock } = orchard;
  await orchard.open("tasks/t-guide?show=design");
  await expect(tick(page)).toBeChecked();
  mock.project("prj-orchard").upstream!.branch = "main";
  await approves(page);
  await expect(page.getByRole("main")).toContainText("for main");
  expect(mock.task("t-guide").design.publication).toBeUndefined();
  await dock(page).getByRole("button", { name: "I read what changed" }).click();
  await dock(page).getByRole("button", { name: "Approve, start later" }).click();
  await expect.poll(() => mock.task("t-guide").drafts?.says).toContain("for main");
});

test("the draft is there while the work is checked, and accepting it sends nothing", async ({ page, orchard }) => {
  places(orchard);
  const { mock } = orchard;
  const task = mock.task("t-late");
  task.phaseDetails.splice(1);
  for (const check of task.phaseDetails[0]!.checks) check.state = "pass";
  task.drafts = { number: 1, says: said, by: "Drew", at: "2026-12-21T09:00:00Z" };
  mock.draft(task);
  await orchard.open("tasks/t-late?phase=t-late-build");
  const card = page.getByRole("region", { name: "Pull request", exact: true });
  const there = page.getByRole("region", { name: /#\d+$/ });
  await expect(card).toContainText("Opening on tide/timer…");
  mock.sent(task);
  await expect(there).toContainText("Opened by itself. You have not accepted this work yet.");
  await expect(dock(page)).toContainText("The draft on GitHub has this work already. Accepting sends nothing.");
  await expect(dock(page).getByRole("button", { name: "Other ways" })).toHaveCount(0);
  await audit(page);
  await dock(page).getByRole("button", { name: "Accept", exact: true }).click();
  await expect.poll(() => task.pullRequest?.beforeYes).toBe(false);
  expect(body(orchard)).not.toHaveProperty("sends");
  await expect(page.getByRole("main")).not.toContainText("You have not accepted this work yet.");
});

const PULL = "orchard/pull-request";
const COMMENTS = "Write a comment can then happen by itself, by your rule, also right away.";
const question = (page: Page) => page.getByRole("dialog");
const rested = (page: Page) => page.getByRole("region", { name: "It was a draft" });
/** The owner lets something happen by itself at each open pull request of the project. */
const lets = ({ mock: { artifacts } }: Orchard, action: string, input: object[] = [], who = "by_itself") =>
  artifacts.change(["projects", "prj-orchard", "rules"], { kindId: PULL, action, who, conditions: [{ field: "state", is: "open" }], input, number: artifacts.rules("prj-orchard").rules.find((one) => one.kindId === PULL && one.action === action)?.number ?? 0, shown: artifacts.kind(PULL).shown } as never, "prj-orchard");
const thanks = [{ name: "text", is: "Thank you." }];

/** Its draft is there, and the owner looks at it. */
async function drafted(page: Page, orchard: Orchard): Promise<{ id: string; acted: () => string[] }> {
  if (test.info().project.name === "phone") await page.setViewportSize({ width: 390, height: 844 });
  places(orchard);
  const { mock } = orchard;
  const task = mock.task("t-late");
  task.phaseDetails.splice(1);
  task.drafts = { number: 1, says: said, by: "Drew", at: "2026-12-21T09:00:00Z" };
  mock.draft(task);
  mock.sent(task);
  const id = task.pullRequest!.artifactId!;
  await orchard.open(`tasks/t-late?artifact=${id}`);
  await expect(page.getByRole("region", { name: "Artifact overview" })).toBeVisible();
  return { id, acted: () => mock.artifacts.get(id).actions.filter(({ by }) => by === "rule").map(({ action, version }) => `${action} ${version}`).sort() };
}

test("no rule acts at a draft, and the tap that ends it names what acts from then on", async ({ page, orchard }) => {
  lets(orchard, "comment", thanks);
  const { id, acted } = await drafted(page, orchard);
  const rests = page.getByText("It rests: It is a draft, and nothing happens at a draft by itself.").first();
  await expect(rests).toBeVisible();
  await expect(rested(page)).toHaveCount(0);
  await audit(page);

  await page.getByRole("button", { name: "Make ready for review…" }).first().click();
  const ask = question(page);
  await expect(ask).toContainText(COMMENTS);
  await audit(page);
  lets(orchard, "close");
  await expect(ask).toContainText("Changed while you were here: what your rules do by themselves.");
  await expect(ask).toContainText("Close without a merge can then happen by itself, by your rule, also right away. Write a comment can then happen by itself, by your rule, also right away.");
  const go = ask.getByRole("button", { name: "Make ready for review", exact: true });
  await expect(go).toBeDisabled();
  expect(acted()).toEqual([]);
  await ask.getByRole("button", { name: "I read what changed" }).click();
  await go.click();
  await expect(ask).toBeHidden();
  expect(orchard.sent().at(-1)).toMatchObject({ path: `/api/artifacts/${encodeURIComponent(id)}/act`, body: { action: "make_ready", byItself: [{ action: "close" }, { action: "comment" }] } });
  const { version } = orchard.mock.artifacts.get(id);
  expect(acted()).toEqual([`close ${version}`, `comment ${version}`]);
  await expect(rests).toHaveCount(0);
  await expect(rested(page)).toHaveCount(0);
});

test("if somebody else ends the draft, the owner's yes counts for one commit alone", async ({ page, orchard }) => {
  lets(orchard, "comment", thanks);
  const { id, acted } = await drafted(page, orchard);
  const { artifacts } = orchard.mock;
  const [first, second, third] = ["1", "2", "3"].map((one) => one.repeat(40));
  artifacts.happens(id, "pushed", { draft: false }, { version: first! });
  await expect(rested(page)).toContainText("It was a draft, or can have been one, so your rules rest here.");
  await expect(rested(page)).toContainText(COMMENTS);
  await expect(page.getByText("It acts here only after your yes to exactly what is there now.").first()).toBeVisible();
  await audit(page);

  // Another commit comes while the owner reads.
  const yes = rested(page).getByRole("button", { name: "Let my rules act" });
  await expect(yes).toBeEnabled();
  artifacts.happens(id, "pushed", {}, { version: second! });
  await expect(rested(page)).toContainText("Changed while you were here: what stands there.");
  await expect(yes).toBeDisabled();
  expect(acted()).toEqual([]);
  await rested(page).getByRole("button", { name: "I read what changed" }).click();
  await yes.click();
  await expect(rested(page)).toHaveCount(0);
  expect(orchard.sent().at(-1)).toMatchObject({ path: `/api/artifacts/${encodeURIComponent(id)}/after-draft`, body: { version: second, byItself: [{ action: "comment" }] } });
  expect(acted()).toEqual([`comment ${second}`]);

  // Somebody made it a draft again and ended that, and no look saw it.
  artifacts.happens(id, "pushed", { drafts_again: 1 });
  await expect(rested(page)).toBeVisible();
  await yes.click();
  await expect(rested(page)).toHaveCount(0);
  expect(orchard.sent().at(-1)).toMatchObject({ body: { version: second, again: 1 } });

  artifacts.happens(id, "pushed", {}, { version: third! });
  await expect(rested(page)).toBeVisible();
  expect(acted()).toEqual([`comment ${second}`]);
});

test("the yes after a draft names what the Lead may do from then on", async ({ page, orchard }) => {
  lets(orchard, "close", [], "lead");
  const { id } = await drafted(page, orchard);
  orchard.mock.artifacts.happens(id, "pushed", { draft: false });
  await expect(rested(page)).toContainText("By your rule, the Lead may then do “Close without a merge” without asking you.");
  await audit(page);
  lets(orchard, "close");
  const yes = rested(page).getByRole("button", { name: "Let my rules act" });
  await expect(rested(page)).toContainText("Changed while you were here: what your rules do by themselves.");
  await expect(yes).toBeDisabled();
  await rested(page).getByRole("button", { name: "I read what changed" }).click();
  await yes.click();
  await expect(rested(page)).toHaveCount(0);
  expect(orchard.sent().at(-1)!.body).toMatchObject({ byItself: [{ action: "close" }] });
});

test("nobody is asked after a draft if no rule waits for it", async ({ page, orchard }) => {
  const { id } = await drafted(page, orchard);
  orchard.mock.artifacts.happens(id, "pushed", { draft: false });
  await expect(page.getByRole("button", { name: "Make ready for review…" })).toHaveCount(0);
  await expect(rested(page)).toHaveCount(0);
});

test("only the owner ends a draft, and an older choice for that stays in sight until they stop it", async ({ page, orchard }) => {
  const { artifacts } = orchard.mock;
  // It was made before that was so.
  const ends = artifacts.kind(PULL).actions.find(({ name }) => name === "make_ready")!;
  delete ends.onlyYou;
  lets(orchard, "make_ready");
  ends.onlyYou = true;
  const { id, acted } = await drafted(page, orchard);
  const rests = page.getByText("It rests: Only you can do this now, because your rules act there from then on.");
  await expect(rests.first()).toBeVisible();
  await page.getByText(/^All actions and permissions/).click();
  const step = page.getByRole("listitem").filter({ has: page.getByRole("heading", { name: "Make ready for review", exact: true }) });
  await expect(step.getByRole("button", { name: /^(Change this|Let somebody else)/ })).toHaveCount(0);
  await audit(page);
  expect(acted()).toEqual([]);
  await step.getByRole("button", { name: "Stop it here" }).click();
  await expect(step).toContainText("Always only you.");
  await expect(step.getByRole("button", { name: /^(Change this|Let somebody else)/ })).toHaveCount(0);
  await expect(rests).toHaveCount(0);
  expect(orchard.sent().at(-1)).toMatchObject({ path: "/api/projects/prj-orchard/rules", body: { action: "make_ready", artifactId: id, who: "owner" } });
});

test("Only accept takes back permission for a draft before it leaves", async ({ page, orchard }) => {
  places(orchard);
  const task = orchard.mock.task("t-late");
  task.phaseDetails.splice(1);
  for (const check of task.phaseDetails[0]!.checks) check.state = "pass";
  task.drafts = { number: 1, says: said, by: orchard.mock.world.owner, at: "2026-12-21T09:00:00Z" };
  await orchard.open("tasks/t-late?phase=t-late-build");
  await dock(page).getByRole("button", { name: "Other ways" }).click();
  await tapRow(page.getByRole("menuitemradio", { name: "Only accept" }));
  await dock(page).getByRole("button", { name: "Accept", exact: true }).click();
  await expect.poll(() => task.drafts).toBeUndefined();
  await expect(dock(page).getByRole("button", { name: "Open pull request" })).toBeVisible();
});

test("removing a project rule never ticks the draft choice on an open approval", async ({ page, orchard }) => {
  places(orchard);
  const path = "/api/tasks/t-guide/may-draft";
  await page.route(`**${path}`, async (route) => {
    const response = await route.fetch();
    await route.fulfill({ response, json: { ...await response.json(), afterYes: true } });
  });
  await orchard.open("tasks/t-guide?show=design");
  await expect(tick(page)).toBeVisible();
  await expect(tick(page)).not.toBeChecked();
  await page.unroute(`**${path}`);
  await reads(page, path, () => orchard.mock.dropStreams());
  await expect(tick(page)).not.toBeChecked();
  await approves(page);
  await expect.poll(() => orchard.mock.task("t-guide").design.publication?.number).toBe(1);
  expect(body(orchard)).not.toHaveProperty("drafts");
});

test("lifting a person setting never ticks the draft choice on an open approval", async ({ page, orchard }) => {
  places(orchard);
  const path = "/api/tasks/t-guide/may-draft";
  const kept = { action: "push", level: "space", says: "Pushing a commit always needs a person." };
  await page.route(`**${path}`, (route) => route.fulfill({ json: { kept } }));
  await orchard.open("tasks/t-guide?show=design");
  await expect(page.getByText(kept.says)).toBeVisible();
  await expect(tick(page)).toHaveCount(0);
  await page.unroute(`**${path}`);
  await reads(page, path, () => orchard.mock.dropStreams());
  await expect(tick(page)).toBeVisible();
  await expect(tick(page)).not.toBeChecked();
  await approves(page);
  await expect.poll(() => orchard.mock.task("t-guide").design.publication?.number).toBe(1);
  expect(body(orchard)).not.toHaveProperty("drafts");
});

test("the card explains once when an update ended the earlier yes", async ({ page, orchard }) => {
  lets(orchard, "comment", thanks);
  const { id } = await drafted(page, orchard);
  const { artifacts } = orchard.mock;
  const shown = artifacts.shown.bind(artifacts);
  artifacts.shown = (key) => {
    const one = shown(key);
    if (key === id && one.afterDraft) Object.assign(one.afterDraft, { beforeUpdate: true });
    return one;
  };
  artifacts.happens(id, "pushed", { draft: false }, { version: "1".repeat(40) });
  const message = page.getByText("An update ended your earlier approval. Please look again.");
  await expect(message).toHaveCount(1);
  await expect(message).toBeVisible();
  await rested(page).getByRole("button", { name: "Let my rules act" }).click();
  await expect(message).toHaveCount(0);
});

test("the owner can save an unchanged rule again from the card after agreeing to the files", async ({ page, orchard }) => {
  lets(orchard, "comment", thanks);
  const { artifacts } = orchard.mock;
  const rules = artifacts.rules.bind(artifacts);
  const shown = artifacts.shown.bind(artifacts);
  const rests = "The files of this artifact type changed. Save it again.";
  artifacts.rules = (project) => {
    const current = rules(project);
    const rule = current.rules.find((one) => one.action === "comment");
    if (rule) Object.assign(rule, { rests, saveAgain: true });
    return current;
  };
  artifacts.shown = (key) => {
    const one = shown(key);
    const rule = one.rules.find((rule) => rule.action === "comment");
    if (rule) rule.rests = rests;
    return one;
  };
  await drafted(page, orchard);
  const line = page.getByText(rests, { exact: false }).first();
  await expect(line).toBeVisible();
  await page.getByRole("button", { name: "Change", exact: true }).first().click();
  await question(page).getByRole("button", { name: "Save it again" }).click();
  await expect(question(page)).toBeHidden();
  expect(orchard.sent().at(-1)).toMatchObject({ path: "/api/projects/prj-orchard/rules", body: { action: "comment", who: "by_itself", input: thanks } });
});

test("an unconfirmed link asks before a merge while the draft approval still counts", async ({ page, orchard }) => {
  lets(orchard, "merge");
  const { id } = await drafted(page, orchard);
  const { artifacts } = orchard.mock;
  const shown = artifacts.shown.bind(artifacts);
  artifacts.shown = (key) => {
    const one = shown(key);
    if (key === id && one.afterDraft) one.afterDraft.byItself[0]!.waitsForLink = true;
    return one;
  };
  artifacts.happens(id, "pushed", { draft: false }, { version: "1".repeat(40) });
  await expect(rested(page)).toContainText("Merge asks you first because of an unconfirmed link. Without that link, your rule can merge this by itself.");
  await expect(rested(page).getByRole("button", { name: "Let my rules act" })).toBeEnabled();
});

test("reading a chosen review and posting an answer need separate choices on that draft", async ({ page, orchard }) => {
  places(orchard);
  const { mock } = orchard;
  mock.project("prj-orchard").agent = { accountId: "acc-codex" };
  mock.artifacts.kind(PULL).people = [
    { name: "Aster", id: "github.com/102" },
    { name: "Birch", id: "github.com/103" },
    { name: "Cedar", id: "elsewhere.example/102" },
  ];
  await orchard.open("tasks/t-guide?show=design");
  const writer = page.getByRole("checkbox", { name: "From Aster" });
  const post = page.getByRole("checkbox", { name: /Post the builder/ });
  await expect(writer).toBeVisible();
  await expect(writer).not.toBeChecked();
  await expect(page.getByRole("checkbox", { name: "From Cedar" })).toHaveCount(0);
  await expect(post).toHaveCount(0);
  await writer.check();
  await expect(post).not.toBeChecked();
  const repair = page.getByRole("checkbox", { name: /Fix small requests/ });
  await expect(repair).not.toBeChecked();
  await repair.check();
  await expect(post).not.toBeChecked();
  await post.check();
  await tick(page).uncheck();
  await expect(writer).toHaveCount(0);
  await tick(page).check();
  await expect(writer).not.toBeChecked();
  await writer.check();
  await expect(repair).not.toBeChecked();
  await repair.check();
  await repair.uncheck();
  await expect(post).not.toBeChecked();
  await post.check();
  const limit = async (name: RegExp, value: string) => {
    await page.getByRole("button", { name }).click();
    const menu = page.getByRole("menu", { name });
    await menu.getByRole("menuitemradio", { name: value, exact: true }).click();
    await expect(menu).toHaveCount(0);
  };
  await limit(/starts on this draft/, "2");
  await limit(/answers per conversation/, "1");
  await audit(page);
  await dock(page).getByRole("button", { name: "Approve and start with Codex" }).click();
  await expect.poll(() => body(orchard)).toMatchObject({
    reviews: { accountId: "acc-codex", reviewers: ["github.com/102"], starts: 2, rounds: 1, answer: true },
  });
  expect(body(orchard)).not.toHaveProperty("reviews.repair");
  const panel = await about(page);
  await panel.getByText("Opens a draft by itself").click();
  await expect(panel).toContainText("Reviews from github.com/102");
  await expect(panel).toContainText("Up to 2 starts");
  await expect(panel).toContainText("Up to 1 answer per conversation");
  await panel.getByRole("button", { name: "Stop reading reviews" }).click();
  await expect(page.getByText("Review runs and replies stopped")).toBeVisible();
  expect(mock.task("t-guide").drafts?.says).toContain(said);
  expect(mock.task("t-guide").drafts?.reviews).toBeUndefined();
  expect(orchard.sent().at(-1)).toMatchObject({ path: "/api/tasks/t-guide/end-drafts", body: { number: 1, reviewsOnly: true } });
});

test("a small repair has its own choice and keeps the earlier acceptance visible", async ({ page, orchard }) => {
  places(orchard);
  const { mock } = orchard;
  mock.project("prj-orchard").agent = { accountId: "acc-codex" };
  mock.artifacts.kind(PULL).people = [{ name: "Aster", id: "github.com/102" }];
  await orchard.open("tasks/t-guide?show=design");
  await page.getByRole("checkbox", { name: "From Aster" }).check();
  await page.getByRole("checkbox", { name: /Fix small requests.*Reopens accepted work and uses the task’s tries/ }).check();
  await expect(page.getByRole("checkbox", { name: /Post the builder/ })).not.toBeChecked();
  await dock(page).getByRole("button", { name: "Approve and start with Codex" }).click();
  await expect.poll(() => body(orchard)).toMatchObject({
    reviews: { reviewers: ["github.com/102"], repair: true, rounds: 3, answer: false },
  });
  mock.task("t-guide").reviewRepairs = [{
    acceptedAt: "2026-02-01T12:00:00Z", head: "d550f842a53bf58f", draft: "d550f842a53bf58f",
    writer: "Aster", request: "Keep the alarm on.", attempt: 2, owner: true, state: "Changing the work",
  }];
  await page.reload();
  const repair = page.getByRole("region", { name: "Review repair" });
  await expect(repair).toContainText("Changing the work · Try 2");
  await expect(repair).toContainText("Aster asked for “Keep the alarm on.”");
  await expect(repair).toContainText("You accepted d550f842a53b");
  await expect(repair).toContainText("Draft at d550f842a53b");
  await audit(page);
  const panel = await about(page);
  await panel.getByText("Opens a draft by itself").click();
  await expect(panel).toContainText("Fixes within this design");
  await expect(panel).toContainText("No replies");
  await panel.getByRole("button", { name: "Stop review runs, fixes and replies" }).click();
  await expect(page.getByText("Review runs, fixes and replies stopped")).toBeVisible();
  expect(mock.task("t-guide").drafts?.reviews).toBeUndefined();
  await orchard.open("tasks/t-guide");
  await expect(repair).toContainText("You accepted");
});

test("leaving a stopped repair brings back the work for a fresh decision", async ({ page, orchard }) => {
  places(orchard);
  const { mock } = orchard;
  mock.project("prj-orchard").agent = { accountId: "acc-codex" };
  await orchard.open("tasks/t-guide?show=design");
  await dock(page).getByRole("button", { name: "Approve and start with Codex" }).click();
  const task = mock.task("t-guide");
  await expect.poll(() => task.startsItself?.holds).toBe(true);
  mock.startApproved(task);
  const phase = task.phaseDetails.find((one) => one.run)!;
  phase.status = "stopped";
  Object.assign(phase.run!, { ending: "stopped", endedAt: "2026-02-02T12:00:00Z" });
  const earlier = { resultId: "r1", generation: phase.run!.generation, save: phase.save?.number ?? 0 };
  const head = "d550f842a53bf58f";
  task.reviewRepairs = [{
    acceptedAt: "2026-02-01T12:00:00Z", head, writer: "Aster", request: "Keep the alarm on.",
    attempt: 2, owner: true, state: "Repair stopped", why: "The conversation was resolved.", earlier,
  }];
  await page.reload();
  const repair = page.getByRole("region", { name: "Review repair" });
  await expect(repair).toContainText("The conversation was resolved.");
  const leave = repair.getByRole("button", { name: "Set aside repair and review earlier result" });
  await leave.click();
  await expect(repair).toContainText("Repair set aside");
  await expect(leave).toHaveCount(0);
  expect(orchard.sent().at(-1)).toMatchObject({ path: "/api/tasks/t-guide/leave-repair", body: earlier });
  expect(phase.status).toBe("result");
  expect(phase.result?.commit).toBe(head);
  expect(phase.result?.decision).toBeUndefined();
  await audit(page);
});
