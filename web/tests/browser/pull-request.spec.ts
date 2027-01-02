// Guards tap, leaves, data: what is sent stands there before the tap, and there is no second one
import type { Locator, Page } from "@playwright/test";
import cases from "../merge-cases.json" with { type: "json" };
import { amid } from "./typing.ts";
import type { ActsThen, PullRequest } from "../../src/api/types.ts";
import { asItFades, audit, dock, doing, expect, more, NOTHING_SENT, type Orchard, presses, reads, rested, sidebar, standing, step, tapRow, test } from "./orchard.ts";

const PATH = "/api/tasks/t-index/pull-request";

const wide = () => test.info().project.name === "desktop";

/** A finished task that is not merged, in a project whose work goes to GitHub. */
function accepted({ mock }: Orchard) {
  mock.project("prj-orchard").upstream = { host: "github.com", repository: "tide/timer", branch: "next", readAt: "2026-12-21T09:00:00Z" };
  const task = mock.task("t-index");
  task.stage = "on_its_way";
  task.plan.words = [];
  return task;
}

/** Where the page of the task says how it stands with the pull request, and the bar that decides about it. */
const card = (page: Page): Locator => page.getByRole("main").filter({ has: page.getByRole("list", { name: "The way of this task" }) });

async function look(page: Page, orchard: Orchard): Promise<Locator> {
  await orchard.open("tasks/t-index");
  await expect(step(page, "Pull request")).toHaveAttribute("aria-current", "step");
  await expect(card(page).getByLabel("Title")).toBeVisible();
  return card(page);
}

test("the form is pre-filled with quiet destination, shows warnings only when needed, and opens a pull request", async ({ page, orchard }) => {
  const task = accepted(orchard);
  const { mock } = orchard;
  const would = {
    changes: { of: "sent" as const, from: "c0", to: "c1", files: mock.world.changes.get("b7c4410e9d2f")!, more: [{ path: "docs/one.md", added: 3, removed: 1 }, { path: "tools/run\u202E", added: 1, removed: 0, becomes: "program" as const }] },
    sends: { ...sends(), public: true, programs: [".github/workflows/check.yml"], notPassed: [{ name: "Recovery journey", state: "fail" as const }] },
    programsUnsure: true,
  };
  mock.wouldSend = would;
  let asked = 0;
  page.on("request", (request) => { if (request.method() === "GET" && request.url().endsWith(PATH)) asked++; });
  const part = await look(page, orchard);
  await expect(part).toContainText("tide/timer · Public · Drew <drew@example.com>");
  await expect(part.getByLabel("Base")).toHaveValue("next");
  await expect(part).toContainText("Everybody can read this, with your name and address.");
  await expect(part).toContainText("Goes out as you on GitHub, where it can start programs with the repository’s secrets. Mails about it cannot be taken back.");
  await expect(part).toContainText("GitHub can run this workflow file immediately:.github/workflows/check.yml");
  await expect(part).toContainText("GitHub may refuse workflow file changes for this sign-in.");
  await expect(part).toContainText("1 check had not passed at acceptance: Recovery journey (failed).");

  await part.getByText("Details · 4 files").click();
  await expect(part).toContainText("list-journeys.mjs 2 added, 0 removed, can be run now");
  const names = part.getByRole("group").filter({ hasText: "2 more files changed" }).last();
  await expect(names).toContainText("2 more files changed names only");
  await expect(names.getByRole("listitem")).toHaveCount(0);
  await names.getByText("2 more files changed").click();
  await expect(names.getByRole("listitem")).toHaveText(["docs/one.md 3 added, 1 removed", "tools/run[U+202E] 1 added, 0 removed, can be run now"]);
  await audit(page);

  // What happens in Orchard asks GitHub nothing.
  const before = asked;
  mock.changed(["t-index"], ["prj-orchard"]);
  mock.changed([], []);
  await part.getByLabel("Title").fill(" One index for all journeys ");
  await expect(part.getByLabel("Text", { exact: true })).toHaveValue(/^You can find and run any recovery journey from one page\.\n\nNo problem found/);
  expect(asked).toBe(before);
  expect(orchard.sent()).toEqual([]);

  await part.getByLabel("Text", { exact: true }).fill("My own words");
  // Whoever comes back finds what they wrote, and nothing was sent.
  await page.goto(`${orchard.url}#/projects`);
  await expect(part).toHaveCount(0);
  await page.goBack();
  await expect(part.getByLabel("Text", { exact: true })).toHaveValue("My own words");
  expect(orchard.sent()).toEqual([]);
  await part.getByRole("button", { name: "Open pull request" }).click();
  await expect(part).toContainText("Opening on tide/timer…");
  await expect(part.getByRole("heading", { name: "Pull request" })).toBeFocused();
  const { sends: sent, ...words } = orchard.sent().at(-1)!.body;
  expect(sent).toEqual(would.sends);
  expect(words).toMatchObject({ title: "One index for all journeys", text: "My own words" });

  mock.sent(task);
  await expect(standing(page)).toContainText("Accepted, not finished yet");
  await expect(step(page, "Pull request")).toHaveAttribute("aria-current", "step");
  const link = part.getByRole("link", { name: "GitHub" });
  await expect(link).toHaveAttribute("href", "https://github.com/tide/timer/pull/7");
  await expect(part).toContainText("Open");
  await audit(page);
  mock.merged("t-index");
  // The work can be there in some other way, so that says nothing about the pull request.
  await expect(step(page, "Merged")).toHaveText(/, done$/);
  await expect(part.getByRole("heading", { name: /#7$/ })).toBeVisible();
  // Somebody took the merge back.
  const merged = task.plan.words.at(-1)!;
  task.plan.words.push({ ...merged, number: merged.number + 1, reached: false });
  task.stage = "on_its_way";
  mock.changed([task.id], [task.projectId]);
  await expect(step(page, "Merged"), "nobody got there yet").toHaveText(/, later$/);
});

test("news in the middle of typing the pull request title leaves both edits on screen and in the request", async ({ page, orchard }) => {
  const { comes, types } = await amid(page);
  const task = accepted(orchard);
  const part = await look(page, orchard);
  const title = part.getByLabel("Title");
  const text = part.getByLabel("Text", { exact: true });
  const mine = { title: "One index for all journeys", text: "My own words" };
  await expect(title).toHaveValue(task.title);
  await title.selectText();
  await comes("/api/tasks/t-index", () => orchard.mock.changed([task.id], [task.projectId]));
  await types(mine.title);
  expect.soft(await title.inputValue()).toBe(mine.title);
  await text.fill(mine.text);

  await page.goto(`${orchard.url}#/projects`);
  await expect(part).toHaveCount(0);
  await page.goBack();
  await expect(text).toHaveValue(mine.text);
  expect.soft(await title.inputValue()).toBe(mine.title);
  expect(orchard.sent()).toEqual([]);
  await part.getByRole("button", { name: "Open pull request" }).click();
  await expect.poll(() => orchard.sent().length).toBe(1);
  expect(orchard.sent()[0]).toMatchObject({ path: PATH, body: mine });
});

function sends() {
  return {
    resultId: "res-index-r", host: "github.com", repository: "tide/timer", public: false, internal: false, base: "next", branch: "orchard/t-index", parent: "66714c6e02ab",
    author: "Drew <drew@example.com>", credit: "Made with Orchard by Codex and Claude Code", programs: [], notPassed: [],
    becomes: { kindId: "orchard/pull-request", title: "Pull request", opens: true, shown: "files-of-pull-request", byItself: [] as ActsThen[] },
  };
}

/** The owner lets this happen by itself at every pull request of the project. */
function byItself(mock: Orchard["mock"], action: string) {
  const { shown } = mock.artifacts.kind("orchard/pull-request");
  const rule = { kindId: "orchard/pull-request", action, who: "by_itself", conditions: [{ field: "state", is: "open" }], input: [], number: 0, shown };
  mock.artifacts.change(["projects", "prj-orchard", "rules"], rule as never, "prj-orchard");
}

test("what a pull request can set off is said only where something is not usual", async ({ page, orchard }) => {
  accepted(orchard);
  const { mock } = orchard;
  const says = "Goes out as you on GitHub, where it can start programs with the repository’s secrets. Mails about it cannot be taken back.";
  const cases: [Partial<ReturnType<typeof sends>>, boolean][] = [
    [{}, false], [{ public: true }, true], [{ internal: true }, true], [{ base: "release" }, true], [{ repository: "tide/clock" }, true], [{ programs: [".github/workflows/check.yml"] as never[] }, true],
    [{ becomes: { ...sends().becomes, kindId: "acme/pull-request" } }, true],
  ];
  for (const [differs, stands] of cases) {
    mock.wouldSend = { sends: { ...sends(), ...differs } };
    const part = await look(page, orchard);
    await expect(part).toContainText(`${differs.repository ?? "tide/timer"} · ${differs.public ? "Public" : differs.internal ? "Internal" : "Private"} · Drew <drew@example.com>`);
    await expect(part.getByText(says), JSON.stringify(differs)).toHaveCount(stands ? 1 : 0);
    await page.goto(`${orchard.url}#/projects`);
    await expect(part).toHaveCount(0);
  }
});

test("conflict warnings appear only when conflicts exist or cannot be checked", async ({ page, orchard }) => {
  const { mock } = orchard;
  accepted(orchard);
  const part = await look(page, orchard);
  await expect(part).not.toContainText("Conflicts");
  await expect(part).not.toContainText("No file conflicts");

  const shows = async (would: Partial<PullRequest>) => {
    mock.wouldSend = would;
    await page.reload();
    await expect(card(page).getByLabel("Title")).toBeVisible();
  };
  mock.gitIsSlow = true;
  await shows({});
  await expect(part).toContainText("Could not check for conflicts with next.");
  await audit(page);
  await shows({ conflicts: ["a", "b", "c", "d", "e", "f"], baseReadAt: "2026-12-21T09:00:00Z" });
  await expect(part).toContainText("Conflicts with next in 6 files:abcdeAnd 1 more file.");
  await shows({ conflicts: ["web/src/screens/Needs\u202E.tsx"], baseReadAt: "2026-12-21T09:00:00Z" });
  await expect(part).toContainText("Conflicts with next in 1 file:web/src/screens/Needs[U+202E].tsx");
  await expect(part.locator("time[datetime='2026-12-21T09:00:00Z']")).toBeVisible();
  await audit(page);
  await part.getByRole("button", { name: "Open pull request" }).click();
  await expect(part).toContainText("Opening on tide/timer…");
});

test("one that did not get to the end is finished with a tap, or tried anew", async ({ page, orchard }) => {
  const task = accepted(orchard);
  const { mock } = orchard;
  mock.github = "lost";
  const part = await look(page, orchard);
  await expect(part).toContainText("tide/timer · Private");
  await expect(part).not.toContainText("Everybody can read this");
  await part.getByLabel("Title").fill("My title");
  await part.getByRole("button", { name: "Open pull request" }).click();
  await expect(part).toContainText("Opening on tide/timer…");
  mock.sent(task);
  await expect(part).toContainText("Did not finish.");
  await expect(part).toContainText("Nobody knows whether the pull request was opened.");
  await audit(page);

  // As long as it can still arrive, there is no other one.
  mock.wouldSend = "The pull request from before can still arrive, and a new one would be a second one. Finish it, or send it anew in 9 minutes.";
  await part.getByRole("button", { name: "Try anew" }).click();
  await expect(part).toContainText("send it anew in 9 minutes");
  mock.wouldSend = {};
  await part.getByRole("button", { name: "Try again" }).click();
  await expect(part).toContainText("Replaces the incomplete pull request.");
  await expect(part).toContainText("orchard/t-index at tide/timer");
  await audit(page);
  // What they wrote for the one before is still theirs.
  await expect(part.getByLabel("Title")).toHaveValue("My title");
  await part.getByRole("button", { name: "Cancel" }).click();

  mock.github = "takes";
  await part.getByRole("button", { name: "Finish" }).click();
  await expect(part).toContainText("Opening on tide/timer…");
  const { body, path } = orchard.sent().at(-1)!;
  expect([path, body.shown]).toEqual([`${PATH}/finish`, { id: expect.any(String), tries: 1 }]);
  mock.sent(task);
  await expect(part.getByRole("link", { name: "GitHub" })).toHaveAttribute("href", /tide\/timer\/pull\/7$/);
});

test("one that waits for the owner stands under what needs them, and leads to its card", async ({ page, orchard }) => {
  const task = accepted(orchard);
  const { mock } = orchard;
  const row = page.getByRole("link", { name: "Pull request: List every journey in one index" });
  const others = page.getByRole("table", { name: "Needs you" }).getByRole("row");
  await orchard.open("needs-you");
  await expect(others.filter({ has: row })).toContainText("Its pull request waits for you to open it.");
  mock.github = "lost";
  const part = await look(page, orchard);
  await part.getByRole("button", { name: "Open pull request" }).click();
  await expect(part).toContainText("Opening on tide/timer…");
  mock.sent(task);
  await expect(part).toContainText("Did not finish.");
  await page.goto(`${orchard.url}#/needs-you`);
  await expect(others.first()).toBeVisible();
  await expect(row).toHaveCount(0);

  mock.waitedLong = true;
  mock.changed([task.id], [task.projectId]);
  await expect(row).toBeVisible();
  const word = { number: 90, by: "repository" as const, point: "merged" as const, reached: true, resultId: "res-index-r", at: "2026-12-23T10:00:00Z", readAt: "2026-12-23T10:00:00Z", fresh: true, proof: "" };
  task.plan.words.push(word);
  mock.changed([task.id], [task.projectId]);
  await expect(row).toHaveCount(0);
  task.plan.words.push({ ...word, number: 91, reached: false });
  mock.changed([task.id], [task.projectId]);
  await expect(row).toBeVisible();
  await expect(page.getByRole("row").filter({ has: row })).toContainText("It stopped halfway");
  await audit(page);
  await row.click();
  await expect(card(page)).toContainText("Did not finish.");
  // They leave it as it is, and can still finish it later. Only what they read is left.
  task.pullRequest!.problem = "Nobody knows whether the pull request was opened. GitHub was slow.";
  mock.changed([task.id], []);
  await expect(dock(page)).toContainText("Changed while you were here: how far it came");
  await expect(dock(page).getByRole("button", { name: "Dismiss" })).toHaveAttribute("aria-disabled", "true");
  await dock(page).getByRole("button", { name: "I read what changed" }).click();
  await card(page).getByRole("button", { name: "Dismiss" }).click();
  await expect(card(page)).toContainText("Dismissed.");
  await expect(card(page)).toContainText("Nobody knows whether the pull request was opened.");
  await expect(card(page).getByRole("heading", { name: "Pull request" })).toBeFocused();
  await expect(dock(page).getByRole("button")).toHaveText(["Try anew", "Finish"]);
  expect(orchard.sent().at(-1)).toMatchObject({ path: `${PATH}/leave`, body: { shown: { tries: 1 }, problem: expect.stringContaining("Nobody knows") } });
  await page.goto(`${orchard.url}#/needs-you`);
  await expect(others.first()).toBeVisible();
  await expect(row).toHaveCount(0);
  await page.goBack();
  mock.github = "takes";
  await card(page).getByRole("button", { name: "Finish" }).click();
  await expect(card(page)).toContainText("Opening on tide/timer…");
  mock.sent(task);
  await expect(card(page).getByRole("heading", { name: /#7$/ })).toBeVisible();
  await page.goto(`${orchard.url}#/needs-you`);
  await expect(others.first()).toBeVisible();
  await expect(row).toHaveCount(0);
});

test("nothing is sent that the owner has not read, and their words stay", async ({ page, orchard }) => {
  accepted(orchard);
  const { mock } = orchard;
  mock.wouldSend = { title: "Fixes #12", titleProblem: "The title says “Fixes #12”, and GitHub would close that issue." };
  const part = await look(page, orchard);
  const send = part.getByRole("button", { name: "Open pull request" });
  await expect(send).toHaveAccessibleDescription("Change the title first.");
  await expect(part).toContainText("GitHub would close that issue");
  await part.getByLabel("Title").fill("");
  await expect(send).toHaveAccessibleDescription("Write a title first.");
  await part.getByLabel("Title").fill("One index");

  // It became public after the page showed it.
  mock.wouldSend = { ...mock.wouldSend, sends: { ...sends(), public: true } };
  await send.click();
  await expect(part).toContainText("What would be sent has changed.");
  await expect(part).toContainText("Changed while you were here: who can read the repository.");
  await expect(part).toContainText("tide/timer · Public");
  await expect(send).toHaveAccessibleDescription("Off until you have read what changed.");
  await expect(part.getByLabel("Title")).toHaveValue("One index");
  await part.getByRole("button", { name: "I read what changed" }).click();
  await send.click();
  await expect(part).toContainText("Opening on tide/timer…");
  expect(orchard.sent().at(-1)!.body).toMatchObject({ title: "One index", sends: { public: true } });
});

test("a project without a repository on GitHub leads to its settings", async ({ page, orchard }) => {
  accepted(orchard);
  delete orchard.mock.project("prj-orchard").upstream;
  await orchard.open("tasks/t-index?show=pull-request");
  await expect(card(page).getByRole("button", { name: "Open pull request" })).toHaveCount(0);
  await page.getByRole("link", { name: "project settings" }).click();
  await page.getByRole("button", { name: "Change where it is on GitHub" }).click();
  await expect(page.getByLabel("Repository on GitHub")).toBeVisible();
});

/** Accepts another result of the last phase. */
function later(task: ReturnType<typeof accepted>, id = "res-later") {
  const last = task.phaseDetails.at(-1)!;
  last.result = { ...last.result!, id };
  if (task.pullRequest) task.pullRequest.holdsAccepted = task.pullRequest.resultId === id;
}

test("another one takes the place of what stopped, once, and says what stays at GitHub", async ({ page, orchard }) => {
  const task = accepted(orchard);
  const { mock } = orchard;
  mock.github = "lost";
  const part = await look(page, orchard);
  await part.getByRole("button", { name: "Open pull request" }).click();
  await expect(part).toContainText("Opening on tide/timer…");
  mock.sent(task);
  await part.getByRole("button", { name: "Try anew" }).click();
  await part.getByRole("button", { name: "Open pull request" }).click();
  await expect(part).toContainText("Opening on tide/timer…");
  expect(orchard.sent().at(-1)!.body.instead).toEqual({ id: expect.any(String), tries: 1 });
  await expect(part).toContainText("Earlier branch may still be on GitHub");
  await page.goBack();
  mock.sent(task);
  await expect(part.getByRole("button", { name: "Finish" })).toBeVisible();
});

test("a later result goes onto the open pull request, and opens another one after that is closed", async ({ page, orchard }) => {
  const task = accepted(orchard);
  const { mock } = orchard;
  const part = await look(page, orchard);
  await part.getByRole("button", { name: "Open pull request" }).click();
  await expect(part).toContainText("Opening on tide/timer…");
  mock.sent(task);
  await expect(part.getByRole("heading", { name: /#7$/ })).toBeVisible();
  await expect(dock(page).getByRole("button", { name: /pull request|latest commit/ })).toHaveCount(0);
  const { commit } = task.pullRequest!;

  later(task);
  task.phaseDetails.at(-1)!.result!.summary = "Schedule recalculates on wake. Nothing else changed.";
  // Somebody changed the words at GitHub.
  mock.words.set(task.id, { title: "One index for all", text: "It is **faster**." });
  mock.wouldSend = { conflicts: ["notes.txt"] };
  mock.changed([task.id], [task.projectId]);
  await part.getByRole("button", { name: "Add latest commit" }).click();
  await expect(part).toContainText("Onto #7 in tide/timer");
  // Its title and text are at GitHub. Only the commit title and read-only base are inputs.
  const line = part.getByLabel("Commit title");
  await expect(line).toHaveValue("Schedule recalculates on wake");
  const stays = part.getByRole("region", { name: "Current text of #7" });
  await expect(stays).toContainText("One index for all");
  await expect(stays.locator("strong")).toHaveText("faster");
  await expect(stays.getByRole("link", { name: "#7 on GitHub" })).toHaveAttribute("href", "https://github.com/tide/timer/pull/7");
  await expect(part).toContainText("Conflicts with next in 1 file:notes.txt");
  await audit(page);
  await line.fill("Recalculate on wake");
  mock.github = "lost";
  await part.getByRole("button", { name: "Add commit to #7" }).click();
  await expect(part).toContainText("Opening on tide/timer…");
  const { sends: sent, ...words } = orchard.sent().at(-1)!.body;
  expect(sent).toMatchObject({ onto: 7, parent: commit });
  expect(words).toMatchObject({ title: "Recalculate on wake", text: "" });
  mock.sent(task);
  await expect(part).toContainText("Did not finish. Commit for #7 at tide/timer.");
  mock.github = "takes";
  await part.getByRole("button", { name: "Finish" }).click();
  await expect(part).toContainText("Opening on tide/timer…");
  mock.sent(task);
  await expect(card(page).getByRole("heading", { name: /#7$/ })).toBeVisible();
  await part.getByText("What was sent").click();
  await expect(part).toContainText("Last commitRecalculate on wake");

  // After the later commit, another pull request needs a whole text.
  task.pullRequest!.stands = "closed";
  mock.changed([task.id], [task.projectId]);
  await part.getByRole("button", { name: "Open another pull request" }).click();
  await expect(part.getByLabel("Text", { exact: true })).toHaveValue(/^It comes after #7, which was closed\.\n\n\S/);
  await part.getByRole("button", { name: "Cancel" }).click();
  task.pullRequest!.stands = "open";

  // Somebody goes on with it there.
  later(task, "res-even-later");
  task.pullRequest!.changed = true;
  mock.changed([task.id], [task.projectId]);
  await expect(part).toContainText("Close this pull request on GitHub before opening a new one.");
  await part.getByRole("button", { name: "Add latest commit" }).click();
  await expect(part).toContainText("so Orchard sends nothing there. Close pull request #7 at GitHub.");
  task.pullRequest!.stands = "closed";
  mock.changed([task.id], [task.projectId]);
  await expect(part.getByLabel("Text", { exact: true })).toHaveValue(/^It comes after #7, which was closed\./);
  await expect(part).toContainText("Earlier branch may stay on GitHub");
  await part.getByRole("button", { name: "Cancel" }).click();
  await part.getByRole("button", { name: "Open another pull request" }).click();
  await part.getByRole("button", { name: "Open pull request" }).click();
  await expect(part).toContainText("Opening on tide/timer…");
  mock.sent(task);
  await expect(part.getByRole("heading", { name: /#8$/ })).toBeVisible();

  // The same result again. Others changed what was merged.
  task.pullRequest!.stands = "closed";
  mock.wouldSend = { mergedUnsure: true };
  mock.changed([task.id], [task.projectId]);
  await part.getByRole("button", { name: "Open another pull request" }).click();
  await expect(part.getByLabel("Text", { exact: true })).toHaveValue(/^It comes after #8, which was closed\./);
  await expect(part).toContainText("Base branch next changed lines merged earlier.");
});

test("other words about a failure do not ask GitHub again", async ({ page, orchard }) => {
  const task = accepted(orchard);
  const { mock } = orchard;
  mock.github = "lost";
  const part = await look(page, orchard);
  await part.getByRole("button", { name: "Open pull request" }).click();
  await expect(part).toContainText("Opening on tide/timer…");
  mock.sent(task);
  await part.getByRole("button", { name: "Try anew" }).click();
  await expect(part.getByRole("button", { name: "Open pull request" })).toBeVisible();
  let asked = 0;
  page.on("request", (request) => { if (request.method() === "GET" && request.url().endsWith(PATH)) asked++; });
  for (const after of ["21 ms", "34 ms", "19 ms"]) {
    task.pullRequest!.problem = `The host did not answer after ${after}.`;
    mock.changed([task.id], [task.projectId]);
    await expect(part).toContainText(after);
  }
  expect(asked).toBe(0);
});

test("an address that was left open hides neither how it went nor Finish", async ({ page, orchard }) => {
  const task = accepted(orchard);
  const { mock } = orchard;
  mock.github = "lost";
  const part = await look(page, orchard);
  task.pullRequest = {
    shown: { id: "elsewhere", tries: 1 }, state: "sending", resultId: "res-index-r", host: "github.com", repository: "tide/timer", base: "next",
    branch: "orchard/t-index", commit: "8fb29250", title: "One index", letBe: false, sentAt: "2026-12-23T10:00:00Z", left: [], changed: false, onto: false, draft: false, notLinked: false, beforeYes: false, holdsAccepted: true, work: "8fb29250",
  };
  mock.sent(task);
  await expect(part).toContainText("Did not finish.");
  await expect(part.getByRole("button", { name: "Finish" })).toBeVisible();
});

test("what changed behind a refusal is still a change, and a new place or result asks GitHub again", async ({ page, orchard }) => {
  const task = accepted(orchard);
  const { mock } = orchard;
  const part = await look(page, orchard);
  const send = part.getByRole("button", { name: "Open pull request" });
  await expect(send).toBeEnabled();
  await part.getByLabel("Title").fill("My title");
  await part.getByLabel("Text", { exact: true }).fill("My text");

  mock.wouldSend = "The branches of tide/timer could not be read.";
  mock.project("prj-orchard").upstream!.branch = "main";
  mock.changed([], ["prj-orchard"]);
  await expect(part).toContainText("could not be read");
  mock.wouldSend = { sends: { ...sends(), base: "main", public: true, author: "Kim <kim@example.com>" }, changes: { of: "sent", from: "c0", to: "c1", files: [], more: [{ path: "a", added: 1, removed: 0 }] } };
  await part.getByRole("button", { name: "Try again" }).click();
  await expect(part).toContainText("Changed while you were here: who can read the repository, the branch it is for, the author and the files.");
  await expect(send).toHaveAccessibleDescription("Off until you have read what changed.");

  // Words for an earlier result are never sent for a later one by themselves.
  later(task);
  mock.wouldSend = {};
  mock.changed([task.id], [task.projectId]);
  await expect(part.getByRole("blockquote")).toHaveText(["My title", "My text"]);
  await part.getByLabel("Title").fill("New title,");
  await part.getByRole("button", { name: "Use it here" }).first().click();
  await expect(part.getByLabel("Title")).toHaveValue("New title, My title");
  await expect(part.getByRole("blockquote")).toHaveText(["My text"]);
});

test("signs that nobody can see are marked before they are sent, and can be taken out", async ({ page, orchard }) => {
  accepted(orchard);
  orchard.mock.wouldSend = { title: "One\u202Eindex", text: "Fine\nhid\u200Bden\n<!-- only here -->" };
  const part = await look(page, orchard);
  await expect(part).toContainText("Invisible characters found.");
  await expect(part).toContainText("Remove them from the title before opening.");
  await expect(part).toContainText("One[U+202E]index");
  await expect(part.getByRole("button", { name: "Open pull request" })).toHaveAccessibleDescription("Remove invisible characters from the title first.");
  await expect(part).toContainText("hid[U+200B]den");
  await expect(part).toContainText("Hidden HTML comment (<!--).");
  await audit(page);
  await part.getByRole("button", { name: "Remove them" }).click();
  await expect(part).not.toContainText("Invisible characters found.");
  await expect(part.getByLabel("Title")).toHaveValue("Oneindex");
  await expect(part.getByLabel("Text", { exact: true })).toHaveValue("Fine\nhidden\n<!-- only here -->");
});

test("the card says what is true of a pull request once the task went on", async ({ page, orchard }) => {
  const task = accepted(orchard);
  const { mock } = orchard;
  const one = task.pullRequest = {
    shown: { id: "s", tries: 1 }, letBe: false, state: "opened" as "opened" | "half", stands: "open" as "open" | "closed" | "merged", resultId: "res-index-r", host: "github.com", repository: "tide/timer",
    base: "next", branch: "orchard/t-index", commit: "8fb29250", title: "One index", sentAt: "2026-12-23T10:00:00Z", left: [], changed: false as boolean, onto: false, draft: false, notLinked: false, beforeYes: false, holdsAccepted: true, work: "8fb29250", number: 7, address: "https://github.com.example/tide/timer/pull/7",
  };
  await orchard.open("tasks/t-index");
  const part = card(page);
  const says = async (what: string, change: () => void) => {
    change();
    mock.changed([task.id], [task.projectId]);
    await expect(part).toContainText(what);
  };
  await says("One index #7Open", () => {});
  await says("merge with a merge commit", () => { one.changed = true; });
  one.changed = false;
  // Only an address at the host that it was sent to is a link.
  await expect(part.getByRole("link", { name: "GitHub" })).toHaveCount(0);
  await says("Closed without merging.", () => { one.stands = "closed"; });
  await says("GitHub says so, but Orchard has not found this work in next yet.", () => { one.stands = "merged"; mock.looked = false; });
  const word = { point: "merged" as const, resultId: "res-index-r", at: "2026-12-23T11:00:00Z", readAt: "2026-12-23T11:00:00Z", fresh: true, proof: "" };
  await says("Marked as not merged in next.", () => { task.plan.words = [{ ...word, number: 1, by: "owner", reached: false }]; mock.merged(task.id); });
  expect(task.stage).toBe("on_its_way");
  await expect(step(page, "Merged")).toHaveText(/, later$/);
  const known = await more(page, "Say whether it is merged…");
  await expect(known.getByRole("region", { name: "Is it merged?" })).toContainText("Counts as not merged.");
  await page.keyboard.press("Escape");
  task.plan.words.push({ ...word, number: 999, by: "owner", reached: true });
  mock.changed([task.id], [task.projectId]);
  await expect(step(page, "Merged")).toHaveText(/, done$/);
  await says("Newer result accepted.", () => { task.plan.words.pop(); later(task); });
  later(task, "res-index-r");
  task.plan.words = [];
  await says("Newer result accepted.", () => { one.stands = "open"; later(task); });
  await says("This attempt will not continue.", () => { one.state = "half"; });
  await expect(dock(page).getByRole("button")).toHaveText(["Dismiss", "Try anew"]);
  await says("Nothing further will be sent.", () => { task.stage = "dropped"; });
  await expect(dock(page).getByRole("button")).toHaveCount(0);
  await says("Close it on GitHub if it should not be merged.", () => { one.state = "opened"; });
});

test("the filled button is what helps now: more work while something is wrong there, a merge once nothing stands in its way", async ({ page, orchard }) => {
  const task = accepted(orchard);
  const { mock } = orchard;
  task.pullRequest = {
    shown: { id: "s", tries: 1 }, letBe: false, state: "opened", stands: "open", resultId: "res-index-r", host: "github.com", repository: "tide/timer", notLinked: false, beforeYes: false, holdsAccepted: true, work: "8fb29250", number: 7,
    base: "next", branch: "orchard/t-index", commit: "8fb29250", title: "One index", sentAt: "2026-12-23T10:00:00Z", left: [], changed: false, onto: false, draft: false,
  };
  mock.linked(task);
  const one = mock.artifacts.get(task.pullRequest.artifactId!);
  const stands = (now: Record<string, [value: string, tone: "good" | "warn" | "bad"]>) => {
    one.fields = [...one.fields.filter(({ name }) => !(name in now)), ...Object.entries(now).map(([name, [value, tone]]) => ({ name, title: name, type: "choice" as const, value, tone }))];
    mock.artifacts.changed(one);
    mock.changed([task.id], [task.projectId]);
  };
  await orchard.open("tasks/t-index");
  const [again, merge] = [dock(page).getByRole("button", { name: "Ask for changes" }), dock(page).getByRole("button", { name: "Merge…" })];
  const filled = /bg-primary/;

  stands({ checks: ["failed", "bad"], merge: ["not_allowed_yet", "warn"] });
  await expect(again).toHaveClass(filled);
  await expect(merge).toHaveCount(0);
  await expect(dock(page)).toContainText("Then it is merged");
  // GitHub may take it all the same, so the menu has it.
  await page.getByRole("button", { name: "More about this task" }).click();
  await tapRow(page.getByRole("menuitem", { name: "Merge…" }));
  await expect(page.getByRole("dialog").getByRole("heading", { name: /merge/i }).first()).toBeVisible();
  await audit(page);
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);

  stands({ checks: ["waiting", "warn"], merge: ["not_allowed_yet", "warn"] });
  await expect(again).not.toHaveClass(filled);
  await expect(merge).toHaveCount(0);

  stands({ checks: ["passed", "good"], merge: ["ready", "good"] });
  await expect(merge).toHaveClass(filled);
  await expect(again).not.toHaveClass(filled);
  await page.getByRole("button", { name: "More about this task" }).click();
  await expect(page.getByRole("menuitem", { name: "Merge…" }), "it stands in one place").toHaveCount(0);
  await page.keyboard.press("Escape");

  // GitHub would take it, and somebody still wants changes.
  one.fields = [...one.fields.filter(({ name }) => name !== "changes_requested"), { name: "changes_requested", title: "Reviewers who want changes first", type: "number", value: 1 }];
  stands({});
  await expect(merge).toHaveCount(0);
  await expect(again).toHaveClass(filled);

  // The pull request itself says the same.
  await orchard.open(`tasks/t-index?panel=artifact.t-index.${one.id}`);
  const overview = page.getByRole("region", { name: "Artifact overview" });
  const more = overview.getByRole("button", { name: "Ask for changes" });
  // On a wide screen the task stands beside it with its own bar, and one filled button is enough.
  if (wide()) await expect(more).not.toHaveClass(filled);
  else await expect(more).toHaveClass(filled);
  await expect(overview.getByRole("button", { name: "Merge…" })).toHaveCount(0);
  await audit(page);
  await overview.getByRole("button", { name: /^More actions for / }).click();
  await tapRow(page.getByRole("menuitem", { name: "Merge…" }));
  await expect(page.getByRole("dialog").getByRole("heading", { name: /merge/i }).first()).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await overview.getByRole("button", { name: "Ask for changes" }).click();
  await expect(doing(page).getByRole("heading", { name: /^Reopen / })).toBeVisible();
  // It is another tab, and Back leads to the one before.
  await page.goBack();
  await expect(doing(page)).toHaveCount(0);
  one.fields = one.fields.filter(({ name }) => name !== "changes_requested");
  stands({});
  await expect(overview.getByRole("button", { name: "Merge…" })).toHaveClass(filled);
  await expect(overview.getByRole("button", { name: "Ask for changes" })).toHaveCount(0);
  expect(orchard.sent()).toEqual([]);
});

/** It is open on GitHub, and nothing stands in the way of its merge. */
function mergeable(orchard: Orchard): string {
  const task = accepted(orchard);
  const { mock } = orchard;
  task.pullRequest = {
    shown: { id: "s", tries: 1 }, letBe: false, state: "opened", stands: "open", resultId: "res-index-r", host: "github.com", repository: "tide/timer", notLinked: false, beforeYes: false, holdsAccepted: true, work: "8fb29250", number: 7,
    base: "next", branch: "orchard/t-index", commit: "8fb29250", title: "One index", sentAt: "2026-12-23T10:00:00Z", left: [], changed: false, onto: false, draft: false,
  };
  mock.linked(task);
  const one = mock.artifacts.get(task.pullRequest.artifactId!);
  one.fields = [...one.fields.filter(({ name }) => name !== "checks" && name !== "merge"), { name: "checks", title: "Checks", type: "choice", value: "passed", tone: "good" }, { name: "merge", title: "Merge", type: "choice", value: "ready", tone: "good" }];
  mock.artifacts.changed(one);
  return one.id;
}

const asksToMerge = (page: Page) => page.getByRole("dialog").getByRole("heading", { name: /merge/i }).first();

test("the question before a merge is gone when a panel had hidden its page meanwhile, and nothing was merged", async ({ page, orchard }) => {
  await page.setViewportSize({ width: 900, height: 800 });
  mergeable(orchard);
  await orchard.open("tasks/t-index");
  const merge = dock(page).getByRole("button", { name: "Merge…" });
  await page.goto(`${orchard.url}#/tasks/t-index?panel=task.t-index`);
  await expect(merge).toHaveCount(0);
  await page.goBack();
  await merge.click();
  await expect(asksToMerge(page)).toBeVisible();
  await page.goForward();
  await expect(asksToMerge(page)).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(merge).toBeVisible();
  // It would come a moment later.
  await reads(page, "/api/inbox", () => orchard.mock.changed());
  await expect(page.locator("[role=dialog]")).toHaveCount(0);
  await merge.click();
  await expect(asksToMerge(page)).toBeVisible();
  expect(orchard.sent()).toEqual([]);
});

test("a question in a panel opens, also if a menu of the page behind it never finished closing", async ({ page, orchard }) => {
  await page.setViewportSize({ width: 900, height: 800 });
  const id = mergeable(orchard);
  await orchard.open("tasks/t-index");
  await page.locator("#more").click();
  await expect(page.getByRole("menu")).toBeVisible();
  await asItFades(page, `Object.assign(document.createElement("a"), { href: "#/tasks/t-index?panel=artifact.t-index.${id}" }).click()`);
  const overview = page.getByRole("region", { name: "Artifact overview" });
  await expect(overview).toBeVisible();
  await expect(page.locator("[role=menu][data-closed]")).toBeHidden();
  await overview.getByRole("button", { name: "Merge…" }).click();
  await expect(asksToMerge(page)).toBeVisible();
});

test("reopening says before the tap what becomes of the pull request", async ({ page, orchard }) => {
  const task = accepted(orchard);
  const { mock } = orchard;
  const send = (await look(page, orchard)).getByRole("button", { name: "Open pull request" });
  await send.click();
  await expect(card(page)).toContainText("Opening on tide/timer…");
  await orchard.open("tasks/t-index?phase=t-index-review");
  const main = await more(page, "Reopen Review…");
  await main.getByLabel("What should change?").fill("Look again.");
  await expect(main).toContainText("Orchard is opening this on tide/timer now. Reopening does not stop it.");
  mock.sent(task);
  await expect(main).toContainText("#7 at tide/timer stays open on GitHub. New work can be added onto it.");
  await expect(main).toContainText("Changed while you were here: how the pull request stands");
  const sent = task.pullRequest!;
  const says = async (change: Partial<typeof sent>, words: string) => {
    Object.assign(sent, change);
    mock.changed([task.id], [task.projectId]);
    await expect(main).toContainText(words);
  };
  await says({ changed: true }, "Because it was changed on GitHub, close it there before opening another.");
  await audit(page);
  await says({ stands: "closed" }, "#7 at tide/timer stays closed. New work can go into another pull request.");
  await says({ stands: "merged" }, "#7 at tide/timer stays merged in next. New work will need another pull request.");
  delete sent.stands;
  await says({ state: "half" }, "Incomplete pull request stays on GitHub. Reopening ends Finish for this attempt.");
  await page.getByRole("button", { name: "I read what changed" }).click();
  await page.getByRole("button", { name: "Reopen Review" }).click();
  await expect(main).toHaveCount(0);
  await expect(card(page).getByRole("button", { name: "Finish" })).toHaveCount(0);
});

test("toggling Draft switches the main button between Open pull request and Open draft", async ({ page, orchard }) => {
  const { mock } = orchard;
  const task = accepted(orchard);
  mock.kindFinds = false;
  const part = await look(page, orchard);
  await expect(part).not.toContainText("by itself");
  const draft = part.getByRole("checkbox", { name: "Draft" });
  await expect(draft).not.toBeChecked();
  await expect(part.getByRole("button", { name: "Open pull request" })).toBeVisible();
  await draft.check();
  await expect(part.getByRole("button", { name: "Open draft" })).toBeVisible();
  // It is part of what the owner wrote.
  await page.goto(`${orchard.url}#/needs-you`);
  await expect(page.locator("#needs")).toBeVisible();
  await page.goBack();
  await expect(draft).toBeChecked();
  await audit(page);
  await part.getByRole("button", { name: "Open draft" }).click();
  await expect(part).toContainText("Opening on tide/timer…");
  expect(orchard.sent().at(-1)!.body).toMatchObject({ draft: true, sends: { becomes: { kindId: "orchard/pull-request", opens: true } } });

  mock.sent(task);
  await expect(part).toContainText("Linking pull request to this task…");
  await audit(page);
  mock.linked(task);
  await expect(part).not.toContainText("Linking pull request");
  const row = part.getByRole("button", { name: "All about this pull request" });
  await expect(row).toBeVisible();
  await expect(page.getByRole("region", { name: "Linked to this task" }).getByRole("listitem")).toHaveCount(0);
  await audit(page);
  await row.click();
  await expect(page.getByRole("status").filter({ hasText: "DraftNot ready for review yet." })).toBeVisible();
  await expect(page.getByRole("button", { name: "Make ready for review…" }).first()).toBeVisible();
  await expect(page.getByRole("region", { name: "A link that you did not make" })).toHaveCount(0);
});

test("a later commit is no draft and opens nothing", async ({ page, orchard }) => {
  const task = accepted(orchard);
  task.pullRequest = {
    shown: { id: "s-1", tries: 1 }, letBe: false, state: "opened", stands: "open", resultId: "res-older", host: "github.com", repository: "tide/timer", base: "next", branch: "orchard/t-index", commit: "8fb29250",
    title: "One index", sentAt: "2026-12-23T10:00:00Z", left: [], changed: false, onto: false, draft: false, notLinked: false, beforeYes: false, holdsAccepted: false, work: "8fb29250", number: 7, address: "https://github.com/tide/timer/pull/7",
  };
  await orchard.open("tasks/t-index");
  await card(page).getByRole("button", { name: "Add latest commit" }).click();
  await expect(card(page).getByRole("button", { name: "Add commit to #7" })).toBeVisible();
  await expect(card(page).getByRole("checkbox", { name: "Draft" })).toHaveCount(0);
});

test("what a rule does by itself then is named before each tap that leads to it", async ({ page, orchard }) => {
  const { mock } = orchard;
  const task = accepted(orchard);
  byItself(mock, "merge");
  mock.github = "lost";
  const part = await look(page, orchard);
  const says = "Merge can then happen by itself, by your rule, also right away.";
  await expect(part).toContainText(says);
  await part.getByRole("button", { name: "Open pull request" }).click();
  await expect(part).toContainText("Opening on tide/timer…");
  mock.sent(task);
  await expect(part).toContainText(says);
  await audit(page);
  byItself(mock, "close");
  Object.assign(task.pullRequest!.becomes!, { byItself: mock.artifacts.would(task.id, "orchard/pull-request", "tide/timer#7").byItself });
  mock.changed([task.id], [task.projectId]);
  await expect(part).toContainText("Changed while you were here: how it is opened and followed, and what happens by itself.");
  await expect(part).toContainText("Close without a merge can then happen by itself, by your rule, also right away. Merge can then happen by itself, by your rule, also right away.");
  await part.getByRole("button", { name: "I read what changed" }).click();
  // One less is no news to whoever said yes to it.
  task.pullRequest!.becomes!.byItself.shift();
  mock.changed([task.id], [task.projectId]);
  await expect(part).toContainText(says);
  await expect(part).not.toContainText("Changed while you were here");
  mock.github = "takes";
  await part.getByRole("button", { name: "Finish" }).click();
  await expect(part).toContainText("Opening on tide/timer…");
  expect(orchard.sent().findLast(({ path }) => path.endsWith("/pull-request/finish"))).toMatchObject({ body: { byItself: [{ action: "merge" }] } });
  mock.sent(task);
  await expect(card(page).getByRole("heading", { name: /#7$/ })).toBeVisible();
  await expect(part).not.toContainText("by themselves");

  task.pullRequest!.resultId = "res-older";
  task.pullRequest!.holdsAccepted = false;
  mock.changed([task.id], [task.projectId]);
  await part.getByRole("button", { name: "Add latest commit" }).click();
  await expect(part).toContainText("Close without a merge can then happen by itself, by your rule, also right away. Merge can then happen by itself, by your rule, also right away.");
  await audit(page);
});

test("a rule that begins after the page showed what can happen holds the send back, and one that ended does not", async ({ page, orchard }) => {
  const { mock } = orchard;
  const task = accepted(orchard);
  byItself(mock, "merge");
  const part = await look(page, orchard);
  await expect(part).toContainText("Merge can then happen by itself, by your rule, also right away.");
  byItself(mock, "close");
  const send = part.getByRole("button", { name: "Open pull request" });
  await send.click();
  await expect(part).toContainText("What would be sent has changed.");
  await expect(part).toContainText("Close without a merge can then happen by itself, by your rule, also right away. Merge can then happen by itself, by your rule, also right away.");
  await expect(part).toContainText("Changed while you were here: how it is opened and followed, and what happens by itself.");
  await expect(send).toBeDisabled();
  expect(task.pullRequest).toBeUndefined();
  await audit(page);
  await part.getByRole("button", { name: "I read what changed" }).click();
  mock.artifacts.rules = () => ({ rules: [], everywhere: [] });
  await send.click();
  await expect(part).toContainText("Opening on tide/timer…");
});

test("a tap during which the button begins to send something else does not count, also if it says the same", async ({ page, orchard }) => {
  const { mock } = orchard;
  const task = accepted(orchard);
  byItself(mock, "merge");
  byItself(mock, "close");
  mock.github = "lost";
  const part = await look(page, orchard);
  await part.getByRole("button", { name: "Open pull request" }).click();
  await expect(part).toContainText("Opening on tide/timer…");
  mock.sent(task);
  await expect(part).toContainText("Close without a merge can then happen by itself, by your rule, also right away. Merge can then happen");
  const finish = part.getByRole("button", { name: "Finish" });
  await expect(finish).toBeEnabled();
  await rested(finish);
  const before = orchard.sent().length;
  const { x, y } = (await finish.boundingBox())!;
  const lift = await presses(page, { x: x + 20, y: y + 20 });
  // A rule that ended takes nothing from what the owner read, so the button stays on.
  task.pullRequest!.becomes!.byItself.shift();
  mock.changed([task.id], [task.projectId]);
  await expect(part).not.toContainText("Close without a merge");
  await expect(finish).toBeEnabled();
  await rested(finish);
  await lift();
  await expect(part.getByText(NOTHING_SENT)).toBeVisible();
  expect(orchard.sent()).toHaveLength(before);
  mock.github = "takes";
  await rested(finish);
  await finish.click();
  await expect.poll(() => orchard.sent().at(-1)).toMatchObject({ path: expect.stringMatching(/\/pull-request\/finish$/), body: { byItself: [{ action: "merge" }] } });
});

test("who opens it can change while the owner reads, and then nothing is sent", async ({ page, orchard }) => {
  const { mock } = orchard;
  accepted(orchard);
  const part = await look(page, orchard);
  await part.getByText(/^Details · /).click();
  await expect(part).toContainText("Opened byPull request");
  mock.project("prj-orchard").upstream!.opens = "gh";
  mock.project("prj-orchard").upstream!.branch = "main";
  mock.changed([], ["prj-orchard"]);
  await expect(part).toContainText("Changed while you were here: the branch it is for, how it is opened and followed, and what happens by itself.");
  await expect(part.getByRole("button", { name: "Open pull request" })).toHaveAccessibleDescription("Off until you have read what changed.");
  expect(orchard.sent()).toEqual([]);
});

test("one that was open already is linked by Orchard, and the owner still confirms it belongs here", async ({ page, orchard }) => {
  const { mock } = orchard;
  const task = accepted(orchard);
  mock.project("prj-orchard").upstream!.opens = "gh";
  const part = await look(page, orchard);
  await part.getByRole("button", { name: "Open pull request" }).click();
  await expect(part).toContainText("Opening on tide/timer…");
  mock.kindFinds = false;
  mock.sent(task);
  mock.linked(task, false);
  await part.getByRole("button", { name: "All about this pull request" }).click();
  const asks = page.getByRole("region", { name: "A link that you did not make" });
  await expect(asks).toContainText("Orchard linked this as “The pull request of this work”. Your rules do not count for it before you say that it belongs here.");
  await asks.getByRole("button", { name: "It belongs here" }).click();
  await expect(asks).toHaveCount(0);
});

/** What is different for the owner at how a pull request is opened, by its place. */
function differs({ mock }: Orchard, places: Record<string, object>) {
  const pull = mock.artifacts.kind("orchard/pull-request");
  const text = JSON.stringify({ format: 1, kind: pull.id, places: Object.fromEntries(Object.entries(places).map(([place, create]) => [place, { actions: { create } }])) });
  pull.override = { number: 1, text, changes: [], rests: [], unusedPlaces: [], by: "Drew", at: "2026-12-21T09:00:00Z" };
}

test("how the owner wants it opened at this repository stands before the tap, and at another one nothing does", async ({ page, orchard }) => {
  accepted(orchard);
  const mine = { title: "Open it for the shop", says: "Opens it with the template.", with: { draft: true }, starts: { text: "Ask @kim. Fixes #12" } };
  differs(orchard, { "github.com/tide/clock": mine });
  let part = await look(page, orchard);
  const draft = () => part.getByRole("checkbox", { name: "Draft" });
  await expect(draft()).toBeEnabled();
  await expect(draft()).not.toBeChecked();
  await draft().check();
  await draft().uncheck();

  differs(orchard, { "github.com/tide/timer": mine });
  await page.reload();
  part = card(page);
  await expect(draft()).toBeChecked();
  await expect(draft()).toBeDisabled();
  await expect(part).toContainText("Fixed (from you, for github.com/tide/timer).");
  await expect(part).toContainText("Open it for the shop: Opens it with the template. (from you, for github.com/tide/timer)");
  const words = part.getByLabel("Text");
  await expect(words).toHaveValue("Ask @kim. Fixes #12");
  await expect(words).toBeEditable();
  const does = "On GitHub, “@kim” would call them, “Fixes #12” would close that issue.";
  await expect(part).toContainText(does);
  await audit(page);
  await part.getByRole("button", { name: "Open draft" }).click();
  await expect(part).toContainText("Opening on tide/timer…");
  expect(orchard.sent().at(-1)!.body).toMatchObject({ draft: true, text: "Ask @kim. Fixes #12", sends: { becomes: { opens: true, shown: expect.stringContaining("for the shop") } } });
});

test("a proposal that becomes a draft has to be read first, also if a key was down already", async ({ page, orchard }) => {
  const { mock } = orchard;
  const task = accepted(orchard);
  const part = await look(page, orchard);
  await part.getByRole("button", { name: "Open pull request" }).focus();
  await page.keyboard.down("Space");
  mock.wouldSend = { draft: true };
  // The page asks for the proposal again, because an agent will want one later. That is nothing to read yet.
  mock.asks(task, {}, { state: "waits" });
  await expect(part.getByRole("button", { name: "Open draft" })).toBeFocused();
  await page.keyboard.up("Space");
  await expect(part).toContainText("Changed while you were here: whether it opens as a draft. Nothing was sent.");
  expect(orchard.sent()).toEqual([]);
  await part.getByRole("button", { name: "I read what changed" }).click();
  await part.getByRole("button", { name: "Open draft" }).click();
  await expect.poll(() => orchard.sent().at(-1)?.body).toMatchObject({ draft: true });
});

test("one that begins as a draft can be sent as none, and a fixed text stays", async ({ page, orchard }) => {
  accepted(orchard);
  differs(orchard, { "github.com/tide/timer": { starts: { draft: true }, with: { text: "Read the ticket." } } });
  const part = await look(page, orchard);
  const draft = part.getByRole("checkbox", { name: "Draft" });
  await expect(draft).toBeChecked();
  await draft.uncheck();
  await expect(part.getByLabel("Text")).toHaveValue("Read the ticket.");
  await expect(part.getByLabel("Text")).not.toBeEditable();
  await part.getByRole("button", { name: "Open pull request" }).click();
  await expect(part).toContainText("Opening on tide/timer…");
  const { body } = orchard.sent().at(-1)!;
  expect(body).toMatchObject({ text: "Read the ticket." });
  expect(body).not.toHaveProperty("draft");
});

test("where opening one is hidden the page says so, and where nobody knows the place too", async ({ page, orchard }) => {
  const { mock } = orchard;
  accepted(orchard);
  differs(orchard, { "github.com/tide/timer": { hide: true } });
  await orchard.open("tasks/t-index");
  let part = card(page);
  await expect(part).toContainText("You hid “Open a pull request” of the artifact type Pull request for github.com/tide/timer, so nobody can use it there. GitHub's program gh can open it instead");
  await expect(part.getByRole("button", { name: "Try again" })).toBeVisible();
  await expect(part.getByRole("button", { name: "Open pull request" })).toHaveCount(0);
  await audit(page);

  delete mock.artifacts.kind("orchard/pull-request").override;
  const create = mock.artifacts.opening(mock.project("prj-orchard").upstream!)!;
  const unsure = "Nobody knows for sure where this is, and at some places you changed this action.";
  mock.wouldSend = { create: { ...create, unsure } };
  await page.reload();
  part = card(page);
  await expect(part).toContainText(unsure);
  await audit(page);
});

test("whoever comes from the sidebar finds what waits to be sent there, and the one filled button leads to it", async ({ page, orchard }) => {
  const task = accepted(orchard);
  const { mock } = orchard;
  task.pullRequest = {
    shown: { id: "s", tries: 1 }, letBe: false, state: "opened", stands: "open", resultId: "res-index-r", host: "github.com", repository: "tide/timer", notLinked: false, beforeYes: false, holdsAccepted: true, work: "8fb29250", number: 7,
    base: "next", branch: "orchard/t-index", commit: "8fb29250", title: "One index", sentAt: "2026-12-23T10:00:00Z", left: [], changed: false, onto: false, draft: false,
  };
  mock.linked(task);
  const one = mock.artifacts.get(task.pullRequest.artifactId!);
  mock.artifacts.fill();
  const other = mock.artifacts.get("art-pull");
  one.entries = structuredClone(other.entries);
  const draft = structuredClone(other.actions.find(({ state }) => state === "asks")!);
  one.actions = [{ ...draft, id: "act-reply", artifactId: one.id, artifact: one.title, taskId: task.id, version: one.version ?? draft.version }];
  // What is wrong there would fill the button for more work.
  one.fields = [...one.fields.filter(({ name }) => name !== "checks"), { name: "checks", title: "Checks", type: "choice", value: "failed", tone: "bad" }];
  mock.artifacts.changed(one);
  mock.changed([task.id], [task.projectId]);

  await orchard.open("needs-you");
  await (await sidebar(page)).getByRole("link", { name: new RegExp(task.title) }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(task.title);
  expect(page.url(), "the sidebar opens no artifact by itself").not.toContain("artifact");
  const waits = page.getByRole("main").getByRole("region", { name: `${draft.title}: One index` });
  await expect(waits).toContainText("Something to send");
  await expect(waits).toContainText(draft.why!);
  const read = waits.getByRole("button", { name: "Read and decide" });
  await expect(read).toBeInViewport({ ratio: 1 });
  const again = dock(page).getByRole("button", { name: "Ask for changes" });
  await expect(again).toBeVisible();
  const filled = /(^| )bg-primary/;
  await expect(read).toHaveClass(filled);
  await expect(again).not.toHaveClass(filled);
  await audit(page);
  if (process.env.SHOT) await page.screenshot({ path: `${process.env.SHOT}/waits-${test.info().project.name}.png` });

  // Nor is a merge what to do next while an answer waits.
  one.fields = [...one.fields.filter(({ name }) => name !== "checks" && name !== "merge"), { name: "checks", title: "Checks", type: "choice", value: "passed", tone: "good" }, { name: "merge", title: "Merge", type: "choice", value: "ready", tone: "good" }];
  mock.artifacts.changed(one);
  mock.changed([task.id], [task.projectId]);
  const merge = dock(page).getByRole("button", { name: "Merge…" });
  await expect(merge).not.toHaveClass(filled);
  await expect(read).toHaveClass(filled);

  await read.click();
  const reply = page.getByRole("region", { name: "The worker drafted a reply" });
  await expect(reply.getByLabel("Reply")).toHaveValue(/A long name now wraps/);
  await reply.getByRole("button", { name: "Send reply" }).click();
  await expect.poll(() => orchard.sent().length).toBe(1);
  // Then nothing waits there, and the merge is next.
  await orchard.open("tasks/t-index");
  await expect(merge).toHaveClass(filled);
  await expect(waits).toHaveCount(0);
});

test("what waits to be sent leaves the filled button to another decision of the same task", async ({ page, orchard }) => {
  const { mock } = orchard;
  mock.artifacts.fill();
  await orchard.open("tasks/t-pays");
  const read = page.getByRole("main").getByRole("button", { name: "Read and decide" });
  const filled = /(^| )bg-primary/;
  await expect(read).toHaveClass(filled);
  mock.phase("t-pays-review")[0].status = "continue";
  mock.changed(["t-pays"], ["prj-orchard"]);
  await expect(page.getByRole("main").getByRole("button", { name: /^Continue/ }).first()).toBeVisible();
  await expect(read).not.toHaveClass(filled);
});

for (const where of ["local", "send", "open", "automatic", "offline", "waiting", "merging"] as const) {
  test(`final acceptance describes the next action for ${where} work`, async ({ page, orchard }) => {
    const task = accepted(orchard);
    if (where === "local") delete orchard.mock.project(task.projectId).upstream;
    const last = task.phaseDetails.at(-1)!;
    if (where === "offline") {
      orchard.mock.wouldSend = "GitHub could not be reached.";
    }
    if (where === "open" || where === "automatic" || where === "waiting" || where === "merging") {
      if (where === "waiting") task.merging = "It merges by itself once a reviewer approves.";
      if (where === "merging") task.merging = "The merge is in progress.";
      if (where === "automatic") task.merging = "GitHub can merge it automatically.";
      const pr = orchard.mock.artifacts.get(mergeable(orchard));
      Object.assign(task.pullRequest!, { beforeYes: true, holdsAccepted: false, work: last.result!.commit });
      pr.fields.push({ name: "auto_merge", title: "Automatic merge", type: "yes_no", value: where === "automatic" });
      orchard.mock.artifacts.changed(pr);
    }
    task.stage = "open";
    last.status = "result";
    delete last.result!.decision;
    delete last.result!.offer;
    last.result!.gaps = [];
    const next = {
      local: "Merge the change yourself after accepting.",
      send: "Orchard will try to send the change to GitHub.",
      open: "The pull request stays open.",
      automatic: "GitHub can merge it automatically.",
      offline: cases.opening.find((one) => one.right && !one.reachable)!.before.replace("{task}", task.shortName),
      waiting: "It merges by itself once a reviewer approves.",
      merging: "The merge is in progress.",
    }[where];
    task.afterAcceptance = {
      accept: task.merging || where === "offline" ? [{ fact: { kind: task.merging ? "merge" : "open", target: "tide/timer", later: false, then: [] }, says: next }] : [],
      nothing: where === "send" || task.merging ? "Accepting sends nothing." : next,
      sendDraft: [],
      send: [{ fact: { kind: "send", target: "tide/timer", later: false, then: [] }, says: "Orchard will try to send the change to GitHub." }],
      onlyAccept: task.merging ? [{ fact: { kind: "merge", target: "tide/timer", later: false, then: [] }, says: next }] : [],
      hasWork: !!task.pullRequest,
    };
    await orchard.open("tasks/t-index");
    await expect(dock(page).getByText(next, { exact: true })).toBeInViewport();
  });
}

test("an opened draft no longer offers to stop publication", async ({ page, orchard }) => {
  mergeable(orchard);
  const sent = orchard.mock.task("t-index").pullRequest!;
  Object.assign(sent, { wish: "wish-9", draft: true, beforeYes: true });
  await orchard.open("tasks/t-index");
  await expect(card(page)).toContainText("One index");
  await expect(card(page)).not.toContainText("Stops it before it is open");
  await expect(card(page).getByRole("button", { name: "Decline" })).toHaveCount(0);
});

test("a delivered branch is history after the merge", async ({ page, orchard }) => {
  const task = orchard.mock.task("t-index");
  const last = task.phaseDetails.at(-1)!;
  task.plan.merged = [last.result!.id];
  last.delivery = { branch: "already-landed", state: "delivered" };
  await orchard.open("tasks/t-index");
  await expect(card(page)).toContainText("already-landed");
  await expect(card(page)).not.toContainText("Merging is up to you");
});

test("a review returns to its task and an answer through Orchard leaves the conversation open", async ({ page, orchard }) => {
  const id = mergeable(orchard);
  const { artifacts } = orchard.mock;
  const of = artifacts.of.bind(artifacts);
  const question = { id: "line-1", sort: "Comment on a line", by: "Sam", place: "clock.js:3", text: "<button>Run it</button>", edited: true, ours: false };
  const answer = { ...question, id: "line-2", replyTo: question.id, by: "Lee", text: "The alarm still rings.", edited: false, ours: true };
  const talk = { id: "thread", comments: [question, answer], resolved: false, outdated: false, partial: false };
  artifacts.of = (task) => of(task).map((link) => link.artifact.id === id ? { ...link, conversations: [talk] } : link);
  await orchard.open("tasks/t-index");
  const pr = page.getByRole("region", { name: /One index #7/ });
  await pr.getByText("1 review conversation").click();
  await expect(pr.getByRole("heading", { name: "Open", exact: true })).toBeVisible();
  await expect(pr.getByText("Sam", { exact: true })).toBeVisible();
  await expect(pr.getByText("edited", { exact: true })).toBeVisible();
  await expect(pr.getByText(question.text)).toBeVisible();
  await expect(pr.getByRole("button", { name: "Run it" })).toHaveCount(0);
  await expect(pr.getByText("answered through Orchard")).toBeVisible();
  await expect(pr.getByText(answer.text)).toBeVisible();
  Object.assign(talk, { resolved: true, outdated: true, partial: true, comments: [question] });
  orchard.mock.changed(["t-index"], ["prj-orchard"]);
  await expect(pr.getByRole("heading", { name: "Resolved · Line changed · Some comments missing" })).toBeVisible();
  await expect(pr.getByText("answered through Orchard")).toHaveCount(0);
});

test("the pull request counts the whole change even after a read-only review", async ({ page, orchard }) => {
  const pr = orchard.mock.artifacts.get(mergeable(orchard));
  orchard.mock.world.changes.set(orchard.mock.task("t-index").phaseDetails.at(-1)!.result!.commit, []);
  pr.fields = pr.fields.filter(({ name }) => name !== "files");
  pr.fields.push({ name: "files", title: "Changed files", type: "number", value: 17 });
  orchard.mock.artifacts.changed(pr);
  await orchard.open("tasks/t-index");
  await expect(page.getByRole("region", { name: /One index #7/ })).toContainText("17 files");
});

test("a passing check on a linked pull request does not change what Accept does", async ({ page, orchard }) => {
  const task = accepted(orchard);
  delete orchard.mock.project(task.projectId).upstream;
  task.stage = "open";
  const last = task.phaseDetails.at(-1)!;
  last.status = "result";
  delete last.result!.decision;
  delete last.result!.offer;
  last.result!.gaps = [];
  const show = (row: typeof cases.linked[number]) => {
    const merges = row.effect === "merges" ? [{ fact: { kind: "merge" as const, target: "tide/timer#42", later: false, then: [] }, says: row.before }] : [];
    task.afterAcceptance = { accept: merges, nothing: row.before, sendDraft: merges, send: merges, onlyAccept: merges, hasWork: false };
    orchard.mock.changed([task.id], [task.projectId]);
  };
  show(cases.linked[1]!);
  await orchard.open("tasks/t-index");
  const accept = dock(page).getByRole("button", { name: "Accept", exact: true });
  await expect(dock(page)).toContainText(cases.linked[1]!.before);
  await expect(accept).toBeEnabled();
  show(cases.linked[2]!);
  await expect(dock(page)).toContainText(cases.linked[2]!.before);
  await expect(accept).toBeEnabled();
  show(cases.linked[3]!);
  await expect(accept).toBeDisabled();
  await expect(dock(page)).toContainText("what accepting does");
});

for (const change of ["time", "draft", "destination", "automatic merge", "second request"] as const) {
  test(`Accept waits for another look after a change of ${change}`, async ({ page, orchard }) => {
    const task = accepted(orchard);
    delete orchard.mock.project(task.projectId).upstream;
    task.stage = "open";
    const last = task.phaseDetails.at(-1)!;
    last.status = "result";
    delete last.result!.decision;
    delete last.result!.offer;
    last.result!.gaps = [];
    const opening = { fact: { kind: "open" as const, target: "tide/timer/main", later: false, then: [] }, says: "Can open a pull request in tide/timer." };
    const merge = { fact: { kind: "merge" as const, target: "tide/timer#42", later: false, then: [] }, says: "The merge of #42 is in progress." };
    const before = change === "time" ? { ...opening, fact: { ...opening.fact, later: true }, says: "It waits for the project to go on." }
      : change === "automatic merge" ? { ...opening, fact: { ...opening.fact, then: [{ action: "merge", shown: "merge-v1", conditions: [] }] }, says: "Opens and merges a pull request." }
      : change === "draft" ? { ...opening, fact: { ...opening.fact, kind: "draft" as const }, says: "It can open a draft." }
      : { ...opening, fact: { ...opening.fact, target: "tide/clock/main" }, says: "It can open a pull request in tide/clock." };
    task.afterAcceptance = { accept: change === "second request" ? [merge] : [merge, before], sendDraft: [], send: [], onlyAccept: [merge], nothing: "Accepting sends nothing.", hasWork: false };
    await orchard.open("tasks/t-index");
    const accept = dock(page).getByRole("button", { name: "Accept", exact: true });
    await expect(accept).toBeEnabled();
    task.afterAcceptance.accept = [merge, opening];
    orchard.mock.changed([task.id]);
    await expect(accept).toBeDisabled();
    await expect(dock(page)).toContainText("what accepting does");
    await expect(dock(page).getByRole("list", { name: "After you accept" })).toContainText(opening.says);
    await expect(dock(page).getByRole("list", { name: "Happens anyway" })).toContainText(merge.says);
    await expect(dock(page).getByText(merge.says, { exact: true })).toBeInViewport();
    await expect(dock(page).getByText(opening.says, { exact: true })).toBeInViewport();
  });
}

test("a stale acceptance shows the new list and keeps the result for another look", async ({ page, orchard }) => {
  const task = accepted(orchard);
  delete orchard.mock.project(task.projectId).upstream;
  task.stage = "open";
  const last = task.phaseDetails.at(-1)!;
  last.status = "result";
  delete last.result!.decision;
  delete last.result!.offer;
  last.result!.gaps = [];
  const fact = { kind: "draft" as const, target: "tide/timer/main", later: true, then: [] };
  task.afterAcceptance = { accept: [{ fact, says: "Opens a draft when the project goes on." }], sendDraft: [], send: [], onlyAccept: [], nothing: "Accepting sends nothing.", hasWork: false };
  await orchard.open("tasks/t-index");
  const accept = dock(page).getByRole("button", { name: "Accept", exact: true });
  await expect(accept).toBeEnabled();
  await expect(dock(page)).toContainText("Opens a draft when the project goes on.");
  // No event reaches this page before the POST.
  task.afterAcceptance.accept = [{ fact: { ...fact, later: false }, says: "Opens a draft now." }];
  await accept.click();
  await expect(page.getByText("This changed. Look again.", { exact: true })).toBeVisible();
  await expect(dock(page)).toContainText("Opens a draft now.");
  expect(orchard.sent().at(-1)!.body).toMatchObject({ effects: [fact] });
  expect(last.result!.decision).toBeUndefined();
});

for (const pick of ["Wait", "Propose a separate flag", "Accept"]) {
  test(`a change behind a flag offers ${pick} beside the audience`, async ({ page, orchard }) => {
    const task = accepted(orchard);
    delete orchard.mock.project(task.projectId).upstream;
    task.stage = "open";
    const last = task.phaseDetails.at(-1)!;
    last.status = "result";
    delete last.result!.decision;
    delete last.result!.offer;
    last.result!.gaps = [];
    const says = "“Menu” · Flag “Preview” in “Production” · This change may reach people as soon as it goes live. “Staff, and 5% in Europe”. Deployment unknown.";
    const reading = (target: string) => [{ fact: { kind: "exposure" as const, target, later: false, then: [] }, says }];
    const seen = reading("first");
    task.afterAcceptance = { accept: seen, onlyAccept: seen, send: seen, sendDraft: seen, hasWork: false, nothing: "Accepting sends nothing." };
    await orchard.open("tasks/t-index");
    const part = dock(page);
    await expect(part.getByText(says, { exact: true })).toBeInViewport();
    await expect(part).not.toContainText("Happens anyway");
    if (pick === "Wait") {
      await part.getByRole("link", { name: pick }).click();
      await expect(page).toHaveURL(/#\/$/);
    } else if (pick === "Propose a separate flag") {
      await part.getByRole("button", { name: pick }).click();
      await expect(page.locator("textarea").first()).toBeVisible();
    } else {
      const accept = part.getByRole("button", { name: pick, exact: true });
      await expect(accept).toBeEnabled();
      const next = reading("different rules");
      task.afterAcceptance.accept = task.afterAcceptance.onlyAccept = next;
      orchard.mock.changed([task.id]);
      await expect(accept).toBeDisabled();
      await expect(part).toContainText("who gets the change");
      await part.getByRole("button", { name: "I read what changed" }).click();
      await accept.click();
      await expect.poll(() => orchard.sent().at(-1)?.body).toMatchObject({ decision: "accept", effects: [next[0]!.fact] });
      return;
    }
    expect(last.result!.decision).toBeUndefined();
    expect(orchard.sent()).toEqual([]);
  });
}

for (const last of ["Code", "Tests"]) test("accepting " + last + " last shows the effects on that review", async ({ page, orchard }) => {
  const task = accepted(orchard);
  delete orchard.mock.project(task.projectId).upstream;
  task.stage = "open";
  const review = task.phaseDetails.pop()!;
  const peers = ["Code", "Tests"].map((name) => {
    const peer = structuredClone(review);
    peer.name = name;
    peer.id += name;
    peer.result!.id += name;
    peer.partOf = "Review";
    if (name === last) {
      peer.status = "result";
      delete peer.result!.decision;
      delete peer.result!.offer;
      peer.result!.gaps = [];
    }
    return peer;
  });
  task.phaseDetails.push(...peers);
  const finishing = peers.find((step) => step.name === last)!;
  const merge = { fact: { kind: "merge" as const, target: "tide/timer#42", later: false, then: [] }, says: "Merges the reviewed change." };
  task.afterAcceptance = { endsWith: finishing.result!.id, accept: [merge], nothing: "", sendDraft: [], send: [], onlyAccept: [merge], hasWork: false };
  await orchard.open("tasks/t-index?phase=" + finishing.id);
  await expect(dock(page)).toContainText(merge.says);
  await dock(page).getByRole("button", { name: "Accept", exact: true }).click();
  await expect.poll(() => orchard.sent().find((one) => one.path.endsWith("/result"))?.body).toMatchObject({ resultId: finishing.result!.id, effects: [merge.fact], finishes: true });
});

test("a peer accepted while the owner reads the other review requires another look", async ({ page, orchard }) => {
  const task = accepted(orchard);
  delete orchard.mock.project(task.projectId).upstream;
  task.stage = "open";
  const code = task.phaseDetails.at(-1)!;
  const tests = structuredClone(code);
  tests.id += "-tests";
  tests.result!.id += "-tests";
  tests.name = "Tests";
  task.phaseDetails.push(tests);
  const decision = tests.result!.decision!;
  for (const step of [code, tests]) {
    step.status = "result";
    delete step.result!.decision;
    delete step.result!.offer;
    step.result!.gaps = [];
  }
  await orchard.open("tasks/t-index?phase=" + code.id);
  const accept = dock(page).getByRole("button", { name: "Accept", exact: true });
  await expect(accept).toBeEnabled();
  tests.status = "done";
  tests.result!.decision = decision;
  task.afterAcceptance = { endsWith: code.result!.id, accept: [], nothing: "Accepting sends nothing.", sendDraft: [], send: [], onlyAccept: [], hasWork: false };
  orchard.mock.changed([task.id], []);
  await expect(accept).toBeDisabled();
  await expect(dock(page)).toContainText("what accepting does");
});

test("a review can need the owner, or have an answer and still be open", async ({ page, orchard }) => {
  const id = mergeable(orchard);
  const { artifacts } = orchard.mock;
  const of = artifacts.of.bind(artifacts);
  const comment = { id: "line-1", sort: "Comment on a line", by: "Sam", place: "clock.js:3", text: "What about weekends?", edited: false, ours: false };
  const talk = {
    id: "thread", comments: [comment], resolved: false, outdated: false, partial: false,
    needsOwner: "This change goes beyond the design.", assessment: "<button>Change weekends</button>",
  };
  artifacts.of = (task) => of(task).map((link) => link.artifact.id === id ? { ...link, conversations: [talk] } : link);
  await orchard.open("tasks/t-index");
  const pr = page.getByRole("region", { name: /One index #7/ });
  await pr.getByText("1 review conversation · Needs you").click();
  await expect(pr).toContainText(talk.needsOwner);
  await expect(pr).toContainText(talk.assessment);
  await expect(pr.getByRole("button", { name: "Change weekends" })).toHaveCount(0);
  Object.assign(talk, { needsOwner: undefined, answered: true });
  orchard.mock.changed(["t-index"], ["prj-orchard"]);
  await expect(pr.getByRole("heading", { name: "Open · Answered", exact: true })).toBeVisible();
  await expect(pr).not.toContainText("Needs you");
});

test("the task distinguishes missing comments, a shortened review list and a failed reading from none", async ({ page, orchard }) => {
  const id = mergeable(orchard);
  const { artifacts } = orchard.mock;
  const of = artifacts.of.bind(artifacts);
  const at = "2026-12-20T10:00:00Z";
  const thread = { id: "thread", comments: [], resolved: false, outdated: false, partial: true, place: "clock.js:3" };
  const reading = { conversationCount: 3, conversations: [thread] };
  artifacts.of = (task) => of(task).map((link) => link.artifact.id === id
    ? { ...link, artifact: { ...link.artifact, readAt: at }, ...reading } : link);
  await orchard.open("tasks/t-index");
  const pr = page.getByRole("region", { name: /One index #7/ });
  await pr.getByText("1 of 3 review conversations").click();
  await expect(pr.getByRole("heading", { name: "Open · Comments unavailable" })).toBeVisible();
  await expect(pr.getByText("clock.js:3")).toBeVisible();
  const last = pr.getByText(/Last read/).locator("time");
  await expect(last).toHaveAttribute("datetime", at);
  const refresh = (next: object) => {
    Object.assign(reading, next);
    orchard.mock.changed(["t-index"], ["prj-orchard"]);
  };
  refresh({ conversationsUnread: true, conversations: undefined });
  await expect(pr).toContainText("Cannot read review conversations now.");
  await expect(pr).toContainText("Last seen · 3 review conversations");
  await expect(last).toHaveAttribute("datetime", at);
  await expect(pr).not.toContainText("clock.js:3");
  refresh({ conversationCount: undefined });
  await expect(pr).not.toContainText("Last seen");
  await expect(pr).toContainText("Cannot read review conversations now.");
  await expect(pr).not.toContainText("0 review conversations");
  refresh({ conversationsUnread: undefined, conversationCount: 1, conversations: [{ ...thread, place: "clock.js:4" }] });
  await expect(pr.getByText("clock.js:4")).toBeVisible();
  await expect(pr).not.toContainText("clock.js:3");
  refresh({ conversationCount: 0, conversations: undefined });
  await expect(pr).toContainText("0 review conversations");
  await expect(pr).not.toContainText("Cannot read review conversations now.");
  await audit(page);
});
