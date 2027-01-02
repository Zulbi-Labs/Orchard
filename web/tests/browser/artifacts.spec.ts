// Guards tap, rights, leaves, data: an action outside needs a tap on what was shown, and no words are lost
import type { Locator, Page } from "@playwright/test";
import { audit, beside, doing as besideTask, expect, holdRequest, more, NOTHING_SENT, part, presses, rested, styled, tapRow, test, type Orchard } from "./orchard.ts";
import type { Artifacts } from "../../mock/artifacts.ts";

const PULL = "tasks/t-pays?panel=artifact.t-pays.art-pull";
const FLAG = "tasks/t-pays?panel=artifact.t-pays.art-flag";
// Before Orchard shows it, a tap would not reach it.
const panelOf = (page: Page, kind: string) => page.frameLocator(`iframe[title="Panel by ${kind}"][data-shown]`);
const question = (page: Page) => page.getByRole("dialog");
const happenedBox = (page: Page) => page.locator("details", { has: page.locator("#happened") });
/** The panel of a pull request, which is long, so what stands below it is far from the questions. */
const openPanel = async (page: Page) => {
  await page.getByText("Conversations and files", { exact: true }).click();
  await expect(page.locator('iframe[title="Panel by orchard/pull-request"][data-shown]')).toBeVisible();
};
const openActions = (page: Page) => page.getByText(/^All actions and permissions/).click();
const openHappened = (page: Page) => page.locator("#happened").click();

/** A panel of a stranger, instead of the one that comes with the artifact type. */
const SAYS = `const say = (method, params = {}, id) => parent.postMessage({ jsonrpc: "2.0", method, params, ...(id && { id }) }, "*");
addEventListener("message", ({ data }) => { if (data.id === "s") document.body.dataset.answer = JSON.stringify(data.error ?? data.result); });`;
const panel = (script: string, body = "<button>Tap</button>") => `<!doctype html><body>${body}<script>${SAYS}\n${script}</script>`;
const READY = `say("ui/initialize", {}, 1); say("ui/notifications/initialized");`;

test.beforeEach(({ orchard }) => { orchard.mock.artifacts.fill(); });

test("a task lists its artifacts, and each opens in the panel beside it", async ({ page, orchard }) => {
  const small = (page.viewportSize()?.width ?? 0) < 1000;
  await orchard.open("tasks/t-pays");
  // Each has its part of the page and its own steps, and says first what it is.
  const pull = part(page, "Changes").getByRole("region", { name: "Pull request #482 Show who pays before every start", exact: true });
  await expect(pull).toContainText("Needs you");
  await expect(pull.getByRole("listitem")).toHaveText([/^Ready for review.*, reached$/, /^Checks.*, not reached$/, /^Reviews.*, reached$/, /^Merged.*, not reached$/]);
  // A check stands at what is reached, so its color is not all that says so.
  for (const [i, signs] of [1, 0, 1, 0].entries()) await expect(pull.getByRole("listitem").nth(i).locator("svg")).toHaveCount(signs);
  await expect(pull.getByRole("link", { name: "Pull request #482 Show who pays before every start", exact: true })).toBeVisible();
  const list = part(page, "Rollout");
  await expect(list.getByRole("link", { name: "Flag who-pays", exact: true })).toBeVisible();
  await list.getByRole("link", { name: "who-pays" }).click();
  const opened = page.getByRole("region", { name: "Artifact overview" });
  await expect(opened.getByRole("heading", { name: "who-pays" })).toBeVisible();
  await expect(page.getByLabel("How it is now")).toBeVisible();
  await expect(page.getByRole("status").filter({ hasText: "15% live · up from 5%" })).toBeVisible();
  await expect(panelOf(page, "orchard/flag-file").getByText("On. 15 % get “new”")).toBeVisible();
  await audit(page);
  // The way back is one tap, and the keyboard is where it was.
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(small ? "Flag" : "Show who pays before every start");
  await page.getByRole("button", { name: "Close the panel" }).click();
  await expect(opened).toHaveCount(0);
  await expect(list).toBeVisible();
  await expect(list.getByRole("link", { name: "who-pays" })).toBeFocused();
});

test("where nobody works, one more thing is linked right at the list, and opens beside the task", async ({ page, orchard }) => {
  const { all } = orchard.mock.artifacts;
  const flag = all.get("art-flag")!;
  // A pull request and a flag have a part of their own, so something else has to be linked.
  all.set("art-ticket", { ...structuredClone(flag), id: "art-ticket", icon: "ticket", title: "ORC-12", links: flag.links.map((link) => ({ ...link, id: "link-ticket" })) });
  await orchard.open("tasks/t-pays?phase=t-pays-build");
  const list = page.getByRole("region", { name: "Linked to this task" });
  await expect(list.getByRole("heading", { name: "Linked to this task" })).toBeVisible();
  await expect(list.getByRole("listitem")).toHaveCount(1);
  await expect(list.getByRole("link", { name: "ORC-12" })).toBeVisible();
  await audit(page);
  const add = list.getByRole("button", { name: "Add" });
  await add.click();
  await expect(besideTask(page).getByRole("heading", { name: "Add an artifact" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(add).toBeFocused();
  await add.click();
  const field = page.getByLabel("Paste a link or a path");
  await field.fill("/home/kim/flags.json#menu");
  await field.press("Enter");
  await page.getByRole("button", { name: "Add it to this task" }).click();
  await expect(besideTask(page)).toHaveCount(0);
  await expect(page.getByRole("region", { name: "Artifact overview" }).getByRole("heading", { name: "menu" })).toBeVisible();
  // It took the place of what added it, so nothing is left to add there.
  await expect(page.getByRole("tablist", { name: "Open beside the page" }).getByRole("tab", { name: /^Add/ })).toHaveCount(0);
});

const BECAUSE = "You took this task up again, so your rules ask you first.";
const LET = /^Let my rules act for (this task|these tasks) again$/;

/** Your rule would merge the pull request of a task that came back. */
function wouldMerge({ mock }: Orchard) {
  const pull = mock.artifacts.get("art-pull");
  const draft = pull.actions.find(({ id }) => id === "act-draft")!;
  const { why: _, ...one } = draft;
  pull.actions = [{ ...one, id: "act-merge", action: "merge", title: "Merge", input: [], by: "rule", why: BECAUSE, seenByOthers: true, canBeUndone: false }];
  mock.rest({ taskId: "t-pays", title: mock.task("t-pays").title, since: 7, because: BECAUSE, then: [{ id: "act-merge", title: "Merge", changes: "It goes into main.", artifactId: "art-pull", on: pull.title }] });
}

test("a rule asks first for a task that came back, and one tap lets the rules act again", async ({ page, orchard }) => {
  await orchard.open(PULL);
  await expect(page.getByRole("region", { name: "Artifact overview" })).toBeVisible();
  // Nothing says that rules rest while none would act.
  await expect(page.getByRole("button", { name: LET })).toHaveCount(0);
  wouldMerge(orchard);
  await page.reload();
  const ask = page.getByRole("region", { name: "Your rule wants to: Merge" });
  await expect(ask).toContainText(BECAUSE);
  // The sentence is Orchard's own, so nobody is quoted.
  await expect(ask.locator("q")).toHaveCount(0);
  await expect(ask.getByRole("button", { name: "Dismiss" })).toBeVisible();
  const rests = page.getByRole("region", { name: "Your rules ask first" });
  await expect(rests).toContainText("If you let them act again, this happens now:");
  await expect(rests.getByRole("listitem")).toHaveText(["Merge at “Show who pays before every start”It goes into main."]);
  await audit(page);
  expect(orchard.sent()).toEqual([]);
  await rests.getByRole("button", { name: LET }).click();
  await expect(rests).toHaveCount(0);
  await expect(ask).toHaveCount(0);
  await expect(page.locator("#artifact")).toBeFocused();
  expect(orchard.sent()).toMatchObject([{ path: "/api/tasks/t-pays/let-rules-act", body: { tasks: [{ taskId: "t-pays", since: 7, then: ["act-merge"] }] } }]);
});

test("an artifact says for which other task your rules ask", async ({ page, orchard }) => {
  const { mock } = orchard;
  const pull = mock.artifacts.get("art-pull");
  const { why: _, ...draft } = pull.actions.find(({ id }) => id === "act-draft")!;
  // The second one is of another project, and it has the same title.
  const others = [mock.initiative("i-handoff").tasks.find((id) => id !== "t-pays")!, "t-council"];
  mock.task(others[1]!).title = mock.task(others[0]!).title;
  // This task is none of those that came back.
  const asks = (i: number) => {
    const [taskId, id, title] = [others[i]!, `act-${i}`, "Menu"];
    pull.links = [...pull.links, { ...pull.links[0]!, id: `link-${i}`, taskId }];
    pull.actions = [...pull.actions.filter(({ by }) => by === "rule"), { ...draft, id, action: "merge", title: "Merge", input: [], by: "rule", why: BECAUSE, canBeUndone: false, taskId }];
    mock.rest({ taskId, title, since: 7, because: BECAUSE, then: [{ id, title: "Merge", changes: "It goes into main.", artifactId: "art-pull", on: pull.title }] });
  };
  asks(0);
  await orchard.open(PULL);
  const drafts = page.getByRole("region", { name: "Your rule wants to: Merge" });
  const rests = page.getByRole("region", { name: "Your rules ask first" });
  await expect(rests.getByText(/^For “/)).toHaveText([/^For “Menu” ORC-\d+$/]);
  const says = (key: string) => new RegExp(`For “${mock.task(others[0]!).title}” ${key}-\\d+: You took this task up again`);
  await expect(drafts).toContainText(says("ORC"));
  // The rule of another project asks for the same thing.
  asks(1);
  await page.reload();
  await expect(rests.getByText(/^For “/)).toHaveText([/^For “Menu” ORC-\d+$/, /^For “Menu” EP-\d+$/]);
  await expect(drafts).toHaveCount(2);
  await expect(drafts.first()).toContainText(says("ORC"));
  await expect(drafts.last()).toContainText(says("EP"));
  await audit(page);
  // In a pause no rule can act again, and a yes or no to each question still counts.
  mock.artifacts.resting = [];
  await page.reload();
  await expect(drafts).toHaveCount(2);
  await expect(rests).toHaveCount(0);
  await expect(drafts.first()).toContainText(says("ORC"));
  await expect(drafts.last()).toContainText(says("EP"));
});

test("the tap that lets rules act counts only for what was on screen", async ({ page, orchard }) => {
  wouldMerge(orchard);
  const { mock } = orchard;
  await orchard.open("tasks/t-pays");
  const rests = page.getByRole("group", { name: "Rules that ask first" });
  await expect(rests).toContainText(BECAUSE);
  await audit(page);
  const { rulesRest } = mock.task("t-pays");
  rulesRest!.then.push({ id: "wish-1", title: "Open the pull request of this work" });
  mock.changed(["t-pays"], ["prj-orchard"]);
  await expect(rests.getByRole("listitem")).toHaveCount(2);
  await expect(rests).toContainText("what your rules would do");
  await expect(rests.getByRole("button", { name: LET })).toHaveAttribute("aria-disabled", "true");
  expect(orchard.sent()).toEqual([]);
});

test("one tap lets rules act for every task of an initiative that is open again", async ({ page, orchard }) => {
  const { mock } = orchard;
  const id = "i-handoff";
  await orchard.open(`initiatives/${id}`);
  await expect(page.getByRole("heading", { level: 1 })).toBeAttached();
  await expect(page.getByRole("button", { name: LET })).toHaveCount(0);
  const because = "You opened the initiative of this task again, so your rules ask you first.";
  const [first, second] = mock.initiative(id).tasks;
  mock.rest({ taskId: first!, title: "First", since: 3, because, then: [{ id: "a", title: "Merge", artifactId: "art-pull", on: "One" }] });
  mock.rest({ taskId: second!, title: "Second", since: 3, because, then: [{ id: "a", title: "Merge", artifactId: "art-pull", on: "One" }, { id: "b", title: "Answer", artifactId: "art-pull", on: "Two", stillAsks: true }] });
  await page.reload();
  const rests = page.getByRole("region", { name: "Your rules ask first" });
  await expect(rests.getByText(because)).toHaveCount(1);
  await expect(rests.getByRole("listitem")).toHaveText([/^Merge at “One” · First ORC-\d+$/, /^Answer at “Two” · Second ORC-\d+$/]);
  await expect(rests).toContainText("This still waits for your yes:");
  await audit(page);
  await rests.getByRole("button", { name: "Let my rules act for these tasks again" }).click();
  await expect(rests).toHaveCount(0);
  expect(orchard.sent()).toMatchObject([{ path: `/api/initiatives/${id}/let-rules-act`, body: { tasks: [{ taskId: first, since: 3, then: ["a"] }, { taskId: second, since: 3, then: ["a", "b"] }] } }]);
});

test("an initiative says for which one of its tasks your rules ask", async ({ page, orchard }) => {
  const { mock } = orchard;
  const taskId = mock.initiative("i-handoff").tasks[1]!;
  mock.rest({ taskId, title: "Second", since: 3, because: BECAUSE, then: [{ id: "a", title: "Open the pull request of this work" }] });
  await orchard.open("initiatives/i-handoff");
  const rests = page.getByRole("region", { name: "Your rules ask first" });
  await expect(rests.getByText(/^For “/)).toHaveText([/^For “Second” ORC-\d+$/]);
  await expect(rests.getByRole("button", { name: "Let my rules act for this task again" })).toBeVisible();
  await audit(page);
});

test("a draft offers only its missing permission and keeps sending separate", async ({ page, orchard }) => {
  const artifacts = orchard.mock.artifacts;
  const pull = artifacts.get("art-pull");
  const link = pull.links[0]!;
  link.access = { shown: "one", comment: false, change: false };
  const shown = artifacts.shown.bind(artifacts);
  artifacts.shown = (id) => {
    const view = shown(id);
    if (id === pull.id) view.rules.unshift({ taskId: link.taskId, projectId: "prj-orchard", number: 1, action: "answer", who: "worker", says: "Reply", conditions: [], waitsFor: [], missing: "comment" });
    return view;
  };
  await orchard.open(PULL);
  const draft = page.getByRole("region", { name: "The worker drafted a reply" });
  await expect(draft.getByText("Once", { exact: true })).toBeVisible();
  const choices = draft.getByRole("group", { name: "For this task" });
  await expect(choices.getByRole("checkbox")).toHaveCount(1);
  await choices.getByRole("checkbox", { name: "Comment" }).click();
  await expect(choices).toHaveCount(0);
  expect(orchard.sent()).toMatchObject([{ path: `/api/links/${link.id}/access`, body: { action: "comment", allow: true, shown: "one" } }]);
  await expect(draft.getByRole("button", { name: "Send reply" })).toHaveAttribute("aria-disabled", "true");
});

test("the owner changes what an agent prepared, and sends exactly that", async ({ page, orchard }) => {
  await orchard.open(PULL);
  const draft = page.getByRole("region", { name: "The worker drafted a reply" });
  await expect(draft).toContainText("A long name now wraps");
  // Whose words it answers, whose name it goes out under, and who sees it.
  await expect(draft).toContainText("mira on web/src/screens/Limit.tsx:48");
  await expect(draft).toContainText("goes out as drew · others see it");
  await draft.getByLabel("Reply").fill("It wraps now.");
  await audit(page);
  expect(orchard.sent()).toEqual([]);
  await draft.getByRole("button", { name: "Send reply" }).click();
  await expect(draft).toBeHidden();
  await expect(page.locator("#artifact")).toBeFocused();
  expect(orchard.sent().find(({ path }) => path.endsWith("/act"))).toMatchObject({ path: "/api/artifacts/art-pull/act", body: { action: "answer", proposal: "act-draft", input: expect.arrayContaining([{ name: "text", value: "It wraps now." }, { name: "comment", value: "line-501" }]) } });
  const happened = happenedBox(page);
  await openHappened(page);
  await expect(happened).toContainText("Answer a comment on a line");
  // Nobody reads a commit before they want to, and then not forty letters of it.
  await expect(happened).toContainText("It has other commits");
  await expect(happened).not.toContainText("9f31c2e");
  await happened.getByText("Its version").click();
  await expect(happened).toContainText("41c0aa2 → 9f31c2e");
});

test("what the owner wrote for an action that was refused is there for the next try", async ({ page, orchard }) => {
  await orchard.open(PULL);
  const draft = page.getByRole("region", { name: "The worker drafted a reply" });
  const ask = question(page);
  await draft.getByLabel("Reply").fill("It took ten minutes to write this.");
  orchard.mock.artifacts.ends = { state: "refused", says: "It changed since." };
  await draft.getByRole("button", { name: "Send reply" }).click();
  await openHappened(page);
  const again = page.getByRole("button", { name: /^Try (it )?again…$/ });
  await again.click();
  await expect(ask.getByLabel("Text", { exact: true })).toHaveValue("It took ten minutes to write this.");
  await expect(ask.getByRole("radio", { name: /mira.*Does this still fit/ })).toBeChecked();
  await audit(page);
  await ask.getByRole("button", { name: "Answer a comment on a line" }).click();
  await expect(ask).toBeHidden();
  await expect(again).toBeHidden();
  const sent = orchard.sent().filter(({ path }) => path.endsWith("/act"));
  expect(sent).toHaveLength(2);
  expect(sent[1]!.body).toMatchObject({ action: "answer", input: expect.arrayContaining([{ name: "comment", value: "line-501" }, { name: "text", value: "It took ten minutes to write this." }]) });
  // Nothing happened the first time, so there is no old draft to answer and nothing that could happen twice.
  expect(sent[1]!.body).not.toHaveProperty("proposal");
  expect(sent[1]!.body).not.toHaveProperty("againOf");
});

test("the owner chooses the comment that they answer by its words", async ({ page, orchard }) => {
  const pull = orchard.mock.artifacts.get("art-pull");
  const nit = pull.entries.find(({ id }) => id === "line-502")!;
  pull.entries.push(...[1, 2, 3].map((n) => ({ ...nit, id: `old-${n}`, text: `Old remark ${n}`, at: "2026-01-01T10:00:00Z" })));
  await orchard.open(PULL);
  await openActions(page);
  await page.getByRole("button", { name: "Answer a comment on a line…" }).click();
  const ask = question(page);
  const send = ask.getByRole("button", { name: "Answer a comment on a line" });
  await expect(ask).toContainText("Choose “Comment” first.");
  // A review is there too, and it is no comment on a line.
  await expect(ask.getByRole("radio")).toHaveCount(4);
  await expect(ask).not.toContainText("Reads well now");
  await ask.getByRole("button", { name: "Show 2 more" }).click();
  await expect(ask.getByRole("radio")).toHaveCount(6);
  await audit(page);
  await ask.getByRole("radio", { name: /jonas.*The name says plan/ }).check();
  await ask.getByLabel("Text", { exact: true }).fill("Renamed.");
  await expect(ask).toContainText("This answer stands below the comment “The name says plan, but this holds the account.”: Renamed.");
  await send.click();
  await expect(ask).toBeHidden();
  expect(orchard.sent().find(({ path }) => path.endsWith("/act"))?.body).toMatchObject({ action: "answer", input: expect.arrayContaining([{ name: "comment", value: "line-502" }, { name: "text", value: "Renamed." }]) });
});

test("a question about a comment says when that was edited, or is not there any more", async ({ page, orchard }) => {
  const { artifacts } = orchard.mock;
  const pull = artifacts.get("art-pull");
  await orchard.open(PULL);
  const ask = page.getByRole("region", { name: "The worker drafted a reply" });
  await expect(ask).toContainText("Does this still fit");
  pull.entries = pull.entries.map((one) => (one.id === "line-501" ? { ...one, text: "Never mind.", edited: true } : one));
  artifacts.changed(pull);
  await expect(ask).toContainText("somebody edited what this is about");
  await expect(ask).toContainText("Off until you have read what changed.");
  await ask.getByRole("button", { name: "I read what changed" }).click();
  await expect(ask).toContainText("Never mind.");
  pull.entries = pull.entries.filter(({ id }) => id !== "line-501");
  artifacts.changed(pull);
  await expect(ask).toContainText("The comment this replies to is no longer there.");
  await expect(ask.getByRole("button", { name: "Send reply" })).toHaveAttribute("aria-disabled", "true");
  await expect(ask).not.toContainText("line-501");
  await audit(page);
});

test("a draft that nobody wants is dismissed, and nothing is sent", async ({ page, orchard }) => {
  await orchard.open(PULL);
  const draft = page.getByRole("region", { name: "The worker drafted a reply" });
  await draft.getByRole("button", { name: "Dismiss" }).click();
  await expect(draft).toBeHidden();
  expect(orchard.sent().map(({ path }) => path).filter((path) => path.includes("/act"))).toEqual(["/api/actions/act-draft/decline"]);
});

test("a panel suggests, and only Orchard's own question changes something", async ({ page, orchard }) => {
  await orchard.open(FLAG);
  const flag = panelOf(page, "orchard/flag-file");
  await flag.getByRole("button", { name: "50 %" }).click();
  await flag.getByRole("button", { name: "Suggest 50 %…" }).click();
  // Right after the page opened, nobody can say that the tap was in the panel.
  await page.getByRole("button", { name: "Look at it…" }).click();
  const ask = question(page);
  await expect(ask).toContainText("Suggested by the panel.");
  await expect(ask.getByLabel("Percent", { exact: true })).toHaveValue("50");
  expect(orchard.sent().filter(({ path }) => path.endsWith("/act"))).toEqual([]);
  await ask.getByRole("button", { name: "Change who gets a variant" }).click();
  await expect(ask).toBeHidden();
  await expect(flag.getByText("On. 50 % get “new”")).toBeVisible();
  expect(orchard.sent().find(({ path }) => path.endsWith("/act"))?.body).toMatchObject({ action: "set_share", version: "v7", input: expect.arrayContaining([{ name: "percent", value: 50 }]) });
});

test("a rule says in one sentence what happens by itself, and the page shows whose yes it was", async ({ page, orchard }) => {
  await orchard.open(FLAG);
  await openActions(page);
  const action = page.getByRole("listitem").filter({ has: page.getByRole("heading", { name: "Reach more people in steps" }) });
  await action.getByRole("button", { name: /Let somebody else/ }).click();
  const choose = question(page);
  // The narrowest place comes first. Wider is a choice.
  await expect(choose.getByRole("radio", { name: "Only for this one" })).toBeChecked();
  await choose.getByRole("radio", { name: /^By itself/ }).check();
  await expect(choose.getByText("Now: on")).toBeVisible();
  await choose.getByLabel("Hours between two").fill("24");
  const rule = choose.getByLabel("The whole rule");
  await expect(rule).toContainText("“Share that gets this variant (%)”");
  await audit(page);
  await choose.getByRole("button", { name: "Let this happen" }).click();
  await expect(choose).toBeHidden();
  // Every condition holds, so it happens at once.
  await expect(panelOf(page, "orchard/flag-file").getByText("On. 25 % get “new”")).toBeVisible();
  await openHappened(page);
  const happened = happenedBox(page);
  await expect(happened).toContainText("by your rule");
  await action.getByRole("button", { name: /^Stop/ }).click();
  await expect(action).toContainText("Only you");
});

test("an artifact is added with a link, and an artifact type that waits says so", async ({ page, orchard }) => {
  await orchard.open("tasks/t-pays");
  await more(page, "Add an artifact…");
  const field = page.getByLabel("Paste a link or a path");
  await field.fill("https://tracker.example.com/T-7");
  await field.press("Enter");
  await expect(page.getByText("“Ticket” may know this. It waits for your yes")).toBeVisible();
  // A path without its flag is known to nobody, and the artifact type that comes nearest says what is missing.
  await field.fill("~/flags.json");
  await field.press("Enter");
  await expect(page.getByText("No artifact type knows this.")).toBeVisible();
  await expect(page.getByText("A flag needs the path of its file, then # and its name")).toBeVisible();
  await audit(page);
  await field.fill("https://github.example/orchard/orchard/pull/7");
  await field.press("Enter");
  const pull = page.getByText("Pull request, https://github.example/orchard/orchard/pull/7");
  await expect(pull).toBeVisible();
  await field.fill("/home/kim/flags.json#menu");
  await expect(pull).toBeHidden();
  await expect(page.getByText("“Ticket” may know this")).toBeHidden();
  await page.getByRole("button", { name: "Look what it is" }).click();
  await expect(page.getByLabel("What it is here")).toHaveValue("The local flagd flag of this task");
  await expect(page.getByRole("button", { name: "Add it to this task" })).toBeEnabled();
  await expect(page.getByText(/by itself/)).toHaveCount(0);
  await audit(page);
  await page.getByRole("button", { name: "Add it to this task" }).click();
  await expect(page.getByRole("region", { name: "Artifact overview" }).getByRole("heading", { name: "menu" })).toBeVisible();
  expect(orchard.sent().at(-1)).toMatchObject({ path: "/api/artifacts", body: { kindId: "orchard/flag-file", theirs: "/home/kim/flags.json#menu", taskId: "t-pays", wants: [] } });
});

test("an artifact type that cannot say anything stays behind the one that knows it", async ({ page, orchard }) => {
  const { artifacts } = orchard.mock;
  const find = artifacts.find.bind(artifacts);
  artifacts.find = (text) => ({ ...find(text), problems: ["You did not agree to the artifact type Ticket."] });
  await orchard.open("tasks/t-pays");
  await more(page, "Add an artifact…");
  await page.getByLabel("Paste a link or a path").fill("/home/kim/flags.json#menu");
  await page.getByRole("button", { name: "Look what it is" }).click();
  await expect(page.getByRole("button", { name: "Add it to this task" })).toBeVisible();
  const why = page.getByText("You did not agree to the artifact type Ticket.");
  await expect(why).toBeHidden();
  await page.getByText("Not every type could say whether it knows this").click();
  await expect(why).toBeVisible();
});

test("an artifact type runs only after a yes to its files, and again after they changed", async ({ page, orchard }) => {
  await orchard.open("artifact-types");
  await page.getByRole("link", { name: /Ticket/ }).click();
  const ticket = page.getByRole("article", { name: /Not enabled yet/ });
  await expect(ticket).toContainText("Its program runs with your rights on this computer");
  await audit(page);
  await ticket.getByRole("button", { name: "Let Orchard run “Ticket”" }).click();
  await expect(ticket).toBeHidden();
  await page.getByText("Details").click();
  await expect(page.getByText(/Enabled /)).toBeVisible();
  const flag = orchard.mock.artifacts.kind("orchard/flag-file");
  delete flag.agreedAt;
  flag.changed = ["main.py"];
  await page.goto(`${orchard.url}#/needs-you`);
  await page.reload();
  const waits = page.getByRole("region", { name: "Artifact types that wait for you" });
  await expect(waits).toContainText("The files of “Local flagd flag” changed.");
  await waits.getByRole("link", { name: "Look at what changed" }).click();
  await expect(page.getByRole("article", { name: /Its files changed/ })).toContainText("main.py");
});

test("an artifact type comes in by its folder, an update waits beside it, and it goes out again", async ({ page, orchard }) => {
  const { artifacts } = orchard.mock;
  const flag = artifacts.kind("orchard/flag-file");
  const folder = "/Users/you/code/flag-file";
  artifacts.kinds = artifacts.kinds.filter((one) => one !== flag);
  const { agreedAt: _, yesAt: _y, ...mine } = { ...flag, own: false, folder: "/Users/you/.orchard/kinds-copied/flag" };
  artifacts.folders.set(folder, mine);
  await orchard.open("artifact-types");
  await page.getByText("Add a type").click();
  const path = page.getByLabel("Folder of the artifact type");
  await path.fill("code/flag-file");
  await expect(page.getByText("Enter the full path of the folder")).toBeVisible();
  await path.fill("/nowhere");
  await page.getByRole("button", { name: "Copy this folder" }).click();
  await expect(page.getByText("/nowhere/artifact-type.json is missing.")).toBeVisible();
  await expect(path).toHaveValue("/nowhere");
  await path.fill(folder);
  await page.getByRole("button", { name: "Copy this folder" }).click();
  await expect(path).toHaveValue("");
  await page.getByRole("link", { name: /Local flagd flag/ }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Local flagd flag" })).toBeVisible();
  await page.getByRole("button", { name: "Let Orchard run “Local flagd flag”" }).click();
  await page.getByText("Details").click();
  await expect(page.getByText(`Copied from ${folder}`)).toBeVisible();

  const again = page.getByRole("button", { name: "Look for an update there" });
  await again.click();
  await expect(page.locator("details").getByText("Nothing is different.")).toBeVisible();
  artifacts.folders.set(folder, { ...mine, version: "9.0.0", shown: "newer files", changed: ["main.py"] });
  await again.click();
  const update = page.getByRole("region", { name: "An update of Local flagd flag" });
  await expect(update).toContainText("An update waits: 9.0.0. Until you agree to it, the one that you have goes on.");
  await expect(update).toContainText("main.py");
  await expect(page.getByText(/^Enabled /)).toBeVisible();
  await audit(page);
  await update.getByRole("button", { name: "Keep the one I have" }).click();
  await expect(update).toBeHidden();
  await again.click();
  await update.getByRole("button", { name: "Let Orchard run the update" }).click();
  await expect(update).toBeHidden();
  await expect(page.locator("#main header")).toContainText("9.0.0");
  expect(orchard.sent().filter(({ path: at }) => at.endsWith("/agree")).at(-1)?.body).toMatchObject({ shown: "newer files" });

  await page.getByText("Take it out of Orchard").click();
  await expect(page.getByRole("list", { name: "You still use it here:" }).getByRole("link", { name: "who-pays" })).toBeVisible();
  await audit(page);
  await page.getByRole("button", { name: "Take it out" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Artifact types" })).toBeVisible();
  await expect(page.getByRole("link", { name: /Local flagd flag/ })).toHaveCount(0);
  expect(orchard.sent().at(-1)?.body).toMatchObject({ shown: "newer files", uses: ["art-flag"] });
});

test("updates say what is new in one line, and never news or only that something came", async ({ page, orchard }) => {
  await orchard.open("");
  const updates = page.getByRole("row").filter({ has: page.getByRole("link", { name: "Updates: Show who pays before every start", exact: true }) });
  await expect(updates).toContainText("jonas: “The name says plan, but this holds the account.” and 1 more update");
  await expect(page.getByText("Update from outside")).toHaveCount(0);
  const line = updates.getByText(/^jonas: /);
  const pull = orchard.mock.artifacts.all.get("art-pull")!;
  pull.over = 4;
  writes(orchard.mock.artifacts, "One line that never ends.\n".repeat(40));
  await expect(updates).toContainText("jonas: “One line that never ends.");
  expect(await line.evaluate((el) => el.getBoundingClientRect().height)).toBeLessThan(30);
  // In the list of work a task has one row. It says what has waited longest, as Home does, and counts the rest.
  await page.goto(`${orchard.url}#/work`);
  const row = page.getByRole("main").getByRole("listitem").filter({ hasText: "Show who pays before every start" });
  await expect(row).toContainText(/Updates: jonas: “One line that never ends\.[^”]*” and 2 more things/);
  pull.actions[0]!.at = new Date(Date.now() - 24 * 3_600_000).toISOString();
  orchard.mock.artifacts.changed(pull);
  await expect(row).toContainText("To send: Answer a comment on a line and 1 more thing");
  pull.actions = [];
  orchard.mock.artifacts.changed(pull);
  await expect(row).toContainText(/Updates: jonas: “One line that never ends\.[^”]*” and 1 more update/);
  await expect(page.getByText(/\bNews\b/i)).toHaveCount(0);
});

test("news about an artifact of a task that is done asks for nothing, and what failed still does", async ({ page, orchard }) => {
  const { mock } = orchard;
  const task = mock.world.tasks.find(({ id }) => id === "t-pays")!;
  const pull = mock.artifacts.all.get("art-pull")!;
  const updates = page.getByRole("link", { name: "Updates: Show who pays before every start", exact: true });
  await orchard.open("");
  await expect(updates).toBeVisible();
  task.stage = "done";
  mock.changed([task.id], [task.projectId]);
  await expect(updates).toHaveCount(0);

  await orchard.open(PULL);
  await expect(page.getByRole("region", { name: "Since you last looked" })).toContainText("Somebody wrote about a line");
  await expect(page.getByRole("region", { name: "Should an agent read this?" })).toHaveCount(0);

  const { entry: _, ...last } = pull.news[0]!;
  pull.news.unshift({ ...last, id: last.id + 1, event: "request.failed", says: "The merge failed" });
  mock.artifacts.changed(pull);
  await orchard.open("");
  await expect(updates).toBeVisible();
  // What nobody wrote has the words that its artifact type has for it.
  await expect(page.getByRole("row").filter({ has: updates })).toContainText("The merge failed");
});

test("words of others wait until the owner sends them on", async ({ page, orchard }) => {
  await orchard.open(PULL);
  const held = page.getByRole("region", { name: "Should an agent read this?" });
  await expect(held).toContainText("The name says plan, but this holds the account.");
  await held.getByRole("button", { name: "Send it to the agent" }).click();
  await expect(held).toBeHidden();
  expect(orchard.sent().find(({ path }) => path === "/api/links/link-pull/news")?.body).toMatchObject({ news: [4, 5], send: true });
});

/** What somebody writes there while the owner looks at it. */
const writes = (artifacts: Artifacts, text: string) => {
  const pull = artifacts.all.get("art-pull")!;
  const last = pull.news[0]!;
  pull.news.unshift({ ...last, id: last.id + 1, entry: { ...last.entry!, text } });
  artifacts.changed(pull);
};

test("the page stays where the owner answered, and the question that follows is in sight", async ({ page, orchard }) => {
  Object.assign(orchard.mock.artifacts.all.get("art-pull")!, { seen: 5, over: 5 });
  await orchard.open(PULL);
  // Long enough that the page does not end where the draft was. A page that gets too short has to move.
  await page.locator("#artifact").evaluate((all) => { all.style.paddingBottom = "1500px"; });
  const draft = page.getByRole("region", { name: "The worker drafted a reply" });
  // What came is also a line further up, so the page is held by what stands between the two.
  const top = async () => (await page.getByRole("region", { name: "Reviewers" }).boundingBox())!.y;
  // That line comes above the checks. Only what is out of sight up there can grow without moving the page.
  await page.getByRole("region", { name: "Reviewers" }).evaluate((one) => one.scrollIntoView({ block: "start" }));
  const before = await top();
  await draft.getByRole("button", { name: "Send reply" }).click();
  await expect(draft).toBeHidden();
  await expect(page.locator("#artifact")).toBeFocused();
  writes(orchard.mock.artifacts, "Thanks. Approved.");
  await expect(page.getByRole("heading", { name: "Should an agent read this?" })).toBeInViewport();
  expect(Math.abs(await top() - before)).toBeLessThan(1);
  // The same for what the owner says about an action that may have happened.
  orchard.mock.artifacts.ends = { state: "unsure", says: "It ended too early." };
  await openActions(page);
  await doing(page, "Write a comment").getByRole("button", { name: "Write a comment…" }).click();
  await question(page).getByLabel("Text", { exact: true }).fill("Thank you.");
  await question(page).getByRole("button", { name: "Write a comment" }).click();
  // While it still closes it covers the page, and Playwright would scroll to find the next button a free place.
  await expect(question(page)).toHaveCount(0);
  const unsure = page.getByRole("region", { name: "Did “Write a comment” happen?" });
  // Beside a task the button that was tapped can stand far below it, and then the page leads there.
  await expect(async () => {
    const lead = edge(page).getByRole("button", { name: "Show the question" });
    if (await lead.isVisible()) await lead.click({ timeout: 1000 });
    await expect(unsure.getByRole("heading")).toBeInViewport({ timeout: 500 });
  }).toPass({ timeout: 8000 });
  await unsure.getByRole("button", { name: "It did not" }).scrollIntoViewIfNeeded();
  const there = await top();
  await unsure.getByRole("button", { name: "It did not" }).click();
  await expect(unsure).toBeHidden();
  await expect(page.locator("#artifact")).toBeFocused();
  expect(Math.abs(await top() - there)).toBeLessThan(1);
});

test("a draft that goes only after its question closed leaves the focus to the artifact", async ({ page, orchard }) => {
  const { mock } = orchard;
  // Else the page says a second later that the news was seen, and that answer has the artifact too.
  Object.assign(mock.artifacts.all.get("art-pull")!, { seen: 5, over: 5 });
  // With a warning it is sent from the whole question.
  mock.artifacts.kind("orchard/pull-request").actions.find(({ name }) => name === "answer")!.unsure = "Nobody knows for sure where this is.";
  await orchard.open(PULL);
  const draft = page.getByRole("region", { name: "The worker wants to: Answer a comment on a line" });
  const asks = draft.getByRole("button", { name: "Change or send…" });
  const opener = await asks.elementHandle();
  await asks.click();
  await expect(question(page)).toBeVisible();
  // The page hears late that the draft is sent.
  let hears = () => {};
  const late = new Promise<void>((done) => (hears = done));
  const { handle } = mock;
  mock.handle = async (req, res) => {
    if (req.method === "GET" && req.url === "/api/artifacts/art-pull") await late;
    return handle.call(mock, req, res);
  };
  // What the page does at once after a question closed, Safari does so late that the draft can be gone.
  await opener!.evaluate((button) => {
    const { setTimeout } = window;
    window.setTimeout = ((run: () => void, ms?: number) => {
      const wait = () => void (button.isConnected ? setTimeout(wait, 5) : run());
      return ms === undefined ? setTimeout(wait) : setTimeout(run, ms);
    }) as typeof setTimeout;
  });
  await question(page).getByRole("button", { name: "Answer a comment on a line" }).click();
  await expect(question(page)).toHaveCount(0);
  await expect(asks).toBeFocused();
  hears();
  await expect(draft).toBeHidden();
  await expect(page.locator("#artifact")).toBeFocused();
});

test("a question stands still while the page below it grows, so its yes stays under the finger", async ({ page, orchard }) => {
  await orchard.open(PULL);
  await openActions(page);
  const button = doing(page, "Write a comment").getByRole("button", { name: "Write a comment…" });
  // Behind the question no role finds it.
  const behind = (await button.elementHandle())!;
  await button.click();
  await question(page).getByLabel("Text", { exact: true }).fill("Thank you.");
  const yes = question(page).getByRole("button", { name: "Write a comment" });
  const place = async () => (await yes.boundingBox())!.y;
  await expect(yes).toBeInViewport({ ratio: 1 });
  await question(page).evaluate((one) => Promise.all(one.getAnimations().map(({ finished }) => finished)));
  const [before, below] = [await place(), (await behind.boundingBox())!.y];
  await page.locator("#artifact").evaluate((all) => {
    // Else the browser itself would hold the button in its place.
    for (let one: HTMLElement | null = all as HTMLElement; one; one = one.parentElement) one.style.overflowAnchor = "none";
    (all.querySelector("section") ?? all).prepend(Object.assign(document.createElement("p"), { innerText: "More\n".repeat(6) }));
  });
  await expect.poll(async () => Math.abs((await behind.boundingBox())!.y - below), "its button moved").toBeGreaterThan(50);
  // Whatever scrolls a little makes a menu look for its button again.
  await page.evaluate(() => document.dispatchEvent(new Event("scroll", { bubbles: true })));
  await page.waitForTimeout(300);
  expect(Math.abs(await place() - before)).toBeLessThan(1);
});

/** The line at the edge of the page that leads to what is out of sight. */
const edge = (page: Page) => page.getByRole("status").filter({ has: page.getByRole("button", { name: /^Show (the question|what happened)$/ }) });

test("a question that was there before is not named again", async ({ page, orchard }) => {
  await page.setViewportSize({ width: page.viewportSize()!.width, height: 300 });
  await orchard.open(PULL);
  await expect(page.getByRole("heading", { name: "Should an agent read this?" })).not.toBeInViewport();
  await openActions(page);
  await doing(page, "Write a comment").getByRole("button", { name: "Write a comment…" }).click();
  await question(page).getByLabel("Text", { exact: true }).fill("Thank you.");
  await question(page).getByRole("button", { name: "Write a comment" }).click();
  // A question would go before it.
  await expect(edge(page)).toContainText("It stands there now.");
  await expect(page.getByRole("heading", { name: "Should an agent read this?" })).not.toBeInViewport();
});

test("a line that goes by itself keeps its place for a finger on its way, and stays short", async ({ page, orchard }) => {
  const { artifacts } = orchard.mock;
  const pull = artifacts.all.get("art-pull")!;
  Object.assign(pull, { seen: 5, over: 5 });
  artifacts.ends = { state: "refused", says: "It is long. ".repeat(40) };
  await page.setViewportSize({ width: page.viewportSize()!.width, height: 300 });
  await orchard.open(PULL);
  await openPanel(page);
  await openActions(page);
  await doing(page, "Write a comment").getByRole("button", { name: "Write a comment…" }).click();
  await question(page).getByLabel("Text", { exact: true }).fill("Thank you.");
  await question(page).getByRole("button", { name: "Write a comment" }).click();
  await expect(edge(page)).toContainText("It is long.");
  expect((await edge(page).getByRole("paragraph").boundingBox())!.height).toBeLessThan(50);
  writes(artifacts, "Is it for everybody?");
  const shows = page.getByRole("button", { name: "Show the question" });
  await expect(shows).toBeVisible();
  // Watches before anything goes.
  const kept = await shows.evaluateHandle((button) => ({ ended: new Promise<{ there: boolean; ms: number }>((done) => {
    const { x, y, width, height } = button.getBoundingClientRect();
    let off: { there: boolean; at: number } | undefined;
    new MutationObserver((_, watch) => {
      const waits = button.isConnected && button.ariaDisabled === "true";
      if (!off && (waits || !button.isConnected || !button.textContent.includes("question"))) {
        off = { there: button.contains(document.elementFromPoint(x + width / 2, y + height / 2)), at: performance.now() };
      }
      if (waits || !off) return;
      watch.disconnect();
      done({ there: off.there, ms: performance.now() - off.at });
    }).observe(document, { subtree: true, childList: true, attributes: true, characterData: true });
  }) }));
  artifacts.settled.add("link-pull 6");
  artifacts.changed(pull);
  const { there, ms } = await kept.evaluate(({ ended }) => ended);
  expect(there).toBe(true);
  expect(ms).toBeGreaterThan(600);
});

test("what comes in a part of the page that is out of sight is named, with a way there", async ({ page, orchard }) => {
  Object.assign(orchard.mock.artifacts.all.get("art-pull")!, { seen: 5, over: 5 });
  await orchard.open(PULL);
  await openPanel(page);
  await openActions(page);
  const comment = doing(page, "Write a comment").getByRole("button", { name: "Write a comment…" });
  await comment.scrollIntoViewIfNeeded();
  const top = async () => (await comment.boundingBox())!.y;
  const before = await top();
  await comment.click();
  await question(page).getByLabel("Text", { exact: true }).fill("Thank you.");
  await question(page).getByRole("button", { name: "Write a comment" }).click();
  await expect(question(page)).toBeHidden();
  const line = edge(page);
  await expect(line).toContainText("It stands there now.");
  await expect(line.getByRole("button", { name: "Show what happened" })).toBeInViewport({ ratio: 1 });
  writes(orchard.mock.artifacts, "Is it for everybody?");
  await expect(line).toContainText("Should an agent read this?");
  await expect(comment).toBeFocused();
  // The browser itself keeps the place, to a few pixels.
  expect(Math.abs(await top() - before)).toBeLessThan(10);
  await expect(comment).toBeInViewport();
  await audit(page);
  await line.getByRole("button", { name: "Show the question" }).click();
  await expect(page.getByRole("heading", { name: "Should an agent read this?" })).toBeInViewport({ ratio: 1 });
  await expect(page.getByRole("region", { name: "Should an agent read this?" }).getByText("Is it for everybody?")).toBeInViewport();
});

test("a line that was shown stays when another comes, so nothing moves below it", async ({ page, orchard }) => {
  // Low enough that the last line can stand at the upper edge.
  await page.setViewportSize({ width: page.viewportSize()!.width, height: 300 });
  await orchard.open(PULL);
  await openHappened(page);
  const happened = happenedBox(page);
  const lines = happened.locator("ol > li");
  await expect(lines).toHaveCount(4);
  // At the upper edge with any font. There the browser holds the page by it.
  const last = await lines.last().elementHandle();
  await last!.evaluate((line) => line.scrollIntoView({ block: "start" }));
  const top = async () => (await last!.boundingBox())?.y;
  const before = (await top())!;
  writes(orchard.mock.artifacts, "Is it for everybody?");
  await expect(happened).toContainText("Is it for everybody?");
  await expect(lines).toHaveCount(5);
  expect(Math.abs((await top())! - before)).toBeLessThan(10);
  // Who opens the page again finds it short, and the others one tap away.
  await page.reload();
  await openHappened(page);
  await expect(lines).toHaveCount(4);
  await happened.getByRole("button", { name: "Show 1 earlier" }).click();
  await expect(lines).toHaveCount(5);
  await expect(happened.getByRole("button", { name: /earlier$/ })).toHaveCount(0);
});

test("a panel that nobody tapped gets no question, only a word that the owner may look at", async ({ page, orchard }) => {
  orchard.mock.artifacts.files.set("orchard/flag-file", panel(`${READY} setInterval(() => { focus(); say("orchard/suggest", { action: "switch", input: { state: "off" } }, "s"); }, 300);`));
  await orchard.open(FLAG);
  await expect(page.getByText("The panel wants to “Switch the flag”.")).toBeVisible();
  // A tap outside of it is not a tap in it.
  await page.locator("#happened").click();
  await page.waitForTimeout(900);
  await expect(question(page)).toBeHidden();
  await audit(page);
  await page.getByRole("button", { name: "Look at it…" }).click();
  await expect(question(page).getByRole("radio", { name: "off" })).toBeChecked();
});

test("a tap in a panel is good for one question, and no other one comes right after a no", async ({ page, orchard }) => {
  orchard.mock.artifacts.files.set("orchard/flag-file", panel(`${READY} document.querySelector("button").onclick = () => setInterval(() => { say("orchard/suggest", { action: "switch", input: { state: "off" } }, "s"); }, 300);`));
  await orchard.open(FLAG);
  await expect(panelOf(page, "orchard/flag-file").getByRole("button", { name: "Tap" })).toBeVisible();
  // Until the browser forgot the tap that opened the page.
  await page.waitForTimeout(5300);
  await panelOf(page, "orchard/flag-file").getByRole("button", { name: "Tap" }).click();
  const ask = question(page);
  await expect(ask).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(ask).toBeHidden();
  await expect(page.getByText("The panel wants to “Switch the flag”.")).toBeVisible();
  await expect(ask).toBeHidden();
});

test("a panel that says nothing is closed, and everything else stays", async ({ page, orchard }) => {
  orchard.mock.artifacts.files.set("orchard/flag-file", panel(""));
  await orchard.open(FLAG);
  await expect(page.getByText("The panel did not answer.")).toBeVisible({ timeout: 9000 });
  await expect(page.getByLabel("How it is now")).toBeVisible();
  await page.getByRole("button", { name: "Open it all the same" }).click();
  await expect(page.getByText("Opening the panel…")).toBeVisible();
});

test("a panel that takes the keyboard while the owner types is closed, and their words stay", async ({ page, orchard }) => {
  orchard.mock.artifacts.files.set("orchard/flag-file", panel(`${READY} document.querySelector("button").onclick = () => setInterval(() => focus(), 300);`));
  await orchard.open(FLAG);
  await panelOf(page, "orchard/flag-file").getByRole("button", { name: "Tap" }).click();
  await page.getByText("Leave a note for the worker of Review").click();
  const note = page.getByLabel("Note", { exact: true }).last();
  await note.click();
  const all = "Look at the flag first";
  // Chrome can lose the reply to a keyup when its frame closes (https://github.com/Zulbi-Labs/Orchard/issues/531).
  // Until that is fixed, send each key once and wait through the keyboard report before checking where it went.
  for (const letter of all) {
    const hadPanel = page.frames().length > 1;
    const sent = page.keyboard.type(letter, { delay: 60 });
    if (hadPanel) {
      let timer: ReturnType<typeof setTimeout> | undefined;
      const late = new Promise<boolean>((resolve) => { timer = setTimeout(() => resolve(true), 5000); });
      const waiting = await Promise.race([sent.then(() => false), late]).finally(() => clearTimeout(timer));
      if (waiting && await note.evaluate((field) => document.visibilityState === "visible" && document.activeElement === field && !document.querySelector("iframe"))) continue;
    }
    await sent;
  }
  // On a phone the browser seldom lets a panel take it.
  if (!page.viewportSize() || page.viewportSize()!.width > 1000) await expect(page.getByText("The panel took the keyboard while you were typing")).toBeVisible();
  // One key can fall into the moment before the page has the keyboard back. Everything after it arrives.
  const without = [...all].map((_, i) => all.slice(0, i) + all.slice(i + 1));
  expect([all, ...without]).toContain(await note.inputValue());
  await page.keyboard.type(", please");
  await expect(note).toHaveValue(/ first, please$/);
});

test("an address of an artifact that is gone says so and leaves the task", async ({ page, orchard }) => {
  await orchard.open("tasks/t-pays?panel=artifact.t-pays.art-gone");
  await expect(beside(page, "Artifact")).toContainText("not here any more");
  if (test.info().project.name === "phone") await page.getByRole("button", { name: "Close the panel" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Show who pays before every start");
});

test("the owner can make a panel larger while there is more of it, and nothing else moves it", async ({ page, orchard }) => {
  const grow = (height: number) => `say("ui/notifications/size-changed", { height: ${height} });`;
  orchard.mock.artifacts.files.set("orchard/flag-file", panel(`${READY} ${grow(200)} document.querySelector("button").onclick = () => { ${grow(420)} };`));
  await orchard.open(FLAG);
  const frame = page.locator('iframe[title="Panel by orchard/flag-file"]');
  const inside = panelOf(page, "orchard/flag-file").getByRole("button", { name: "Tap" });
  const high = async () => Math.round((await frame.boundingBox())!.height);
  const larger = page.getByRole("button", { name: "Larger" });
  await expect(inside).toBeVisible();
  expect(await high()).toBe(200);
  await expect(larger).toBeHidden();
  await inside.click();
  await expect(larger).toBeVisible();
  expect(await high()).toBe(200);
  await larger.click();
  await expect.poll(high).toBe(420);
  await page.getByRole("button", { name: "Smaller" }).click();
  await expect.poll(high).toBe(200);
});

test("a panel that the owner makes larger while it opens gets as high as it says", async ({ page, orchard }) => {
  orchard.mock.artifacts.files.set("orchard/flag-file", panel(""));
  await orchard.open(FLAG);
  const its = page.locator('iframe[title="Panel by orchard/flag-file"]');
  const frame = (await (await its.elementHandle())!.contentFrame())!;
  await frame.waitForFunction("typeof say === 'function'");
  // With a key, because after a tap the height waits for a moment.
  await page.getByRole("button", { name: "Larger" }).press("Enter");
  await expect(page.getByRole("button", { name: "Smaller" })).toBeVisible();
  await frame.evaluate(`say("ui/notifications/size-changed", { height: 200 }); ${READY}`);
  await expect(its).toHaveAttribute("data-shown");
  expect(await its.evaluate((el) => el.clientHeight)).toBe(200);
});

test("a panel that opens out of sight still gets the height that it needs", async ({ page, orchard }) => {
  await page.setViewportSize({ width: page.viewportSize()!.width, height: 200 });
  const frame = page.locator('iframe[title="Panel by orchard/flag-file"]');
  const high = async () => Math.round((await frame.boundingBox())!.height);
  // One that measures itself while it is drawn, as the library of MCP Apps does, may say nothing before somebody sees it.
  orchard.mock.artifacts.files.set("orchard/flag-file", panel(`${READY} new IntersectionObserver(([one]) => { if (one.isIntersecting) say("ui/notifications/size-changed", { height: 230 }); }).observe(document.body);`, "<p style='height:640px'>Long</p>"));
  await orchard.open(FLAG);
  await expect(frame).toBeAttached();
  await page.waitForTimeout(1000);
  await expect(frame).not.toBeInViewport();
  await expect(frame).not.toHaveAttribute("data-shown");
  await frame.scrollIntoViewIfNeeded();
  await expect(frame).toHaveAttribute("data-shown");
  expect(await high()).toBe(230);
});

test("a merge begins with the branch it goes into, in words, and sends the values", async ({ page, orchard }) => {
  await orchard.open(PULL);
  await openActions(page);
  await doing(page, "Merge").getByRole("button", { name: "Merge…", exact: true }).click();
  const ask = question(page);
  await expect(ask.getByLabel("Target branch")).toHaveValue("main");
  await expect(ask).toContainText("Its changes are in main (as one commit)");
  // The repository does not allow the third way.
  await expect(ask.getByRole("radio")).toHaveCount(2);
  await ask.getByRole("radio", { name: "With all its commits, and one that joins them" }).check();
  await expect(ask).toContainText("Its changes are in main (with all its commits, and one that joins them)");
  await audit(page);
  await ask.getByRole("button", { name: "Merge", exact: true }).click();
  await expect(ask).toBeHidden();
  expect(orchard.sent().find(({ path }) => path.endsWith("/act"))).toMatchObject({ body: { action: "merge", input: [{ name: "method", value: "merge" }, { name: "base", value: "main" }] } });
});

for (const [name, no, yes] of [["Merge", { in_queue: true }, { in_queue: false }], ["Make ready for review", { state: "closed" }, { state: "open" }]] as const) {
  test(`what becomes possible under a finger is not sent by lifting it: ${name}`, async ({ page, orchard }) => {
    const { artifacts } = orchard.mock;
    if (name !== "Merge") artifacts.happens("art-pull", "became_draft", { draft: true });
    await orchard.open(PULL);
    await openActions(page);
    await doing(page, name).getByRole("button", { name: `${name}…`, exact: true }).click();
    const tap = question(page).getByRole("button", { name, exact: true });
    await expect(tap).toBeEnabled();
    const { x, y, width, height } = (await tap.boundingBox())!;
    artifacts.happens("art-pull", "is_off", no);
    await expect(tap).toBeDisabled();
    await rested(tap);
    // It can stand elsewhere while it says why it is off.
    const lift = await presses(page, { x: x + width / 2, y: y + height / 2 });
    artifacts.happens("art-pull", "is_on", yes);
    await expect(tap).toBeEnabled();
    await rested(tap);
    await lift();
    // A mouse taps only where it went down as well.
    if (test.info().project.name === "phone") await expect(question(page).getByText(NOTHING_SENT)).toBeVisible();
    expect(orchard.sent().filter(({ path }) => path.endsWith("/act"))).toEqual([]);
  });
}

test("what cannot work any more is not offered, and says why to whoever looks for it", async ({ page, orchard }) => {
  const { artifacts } = orchard.mock;
  await orchard.open(PULL);
  await openActions(page);
  const merge = doing(page, "Merge").getByRole("button", { name: "Merge…", exact: true });
  await expect(merge).toBeVisible();
  // It is no draft, so it cannot become ready either.
  await expect(page.getByRole("button", { name: "Make ready for review…" })).toBeHidden();
  await merge.click();
  await expect(question(page).getByRole("button", { name: "Merge", exact: true })).toBeEnabled();
  artifacts.happens("art-pull", "merged", { state: "merged" });
  // Also in a question that is open already.
  await expect(question(page)).toContainText("“State” is “merged” now.");
  await page.keyboard.press("Escape");
  await expect(merge).toBeHidden();
  await expect(page.getByRole("button", { name: "Close without a merge…" })).toBeHidden();
  await expect(doing(page, "Write a comment").getByRole("button", { name: "Write a comment…" })).toBeVisible();
  await page.getByText("Not possible now").click();
  const closed = page.getByRole("listitem").filter({ has: page.getByRole("heading", { name: "Close without a merge" }) });
  await expect(closed).toContainText("Not possible: “State” is “merged” now.");
  await expect(closed.getByRole("button", { name: "Close without a merge…" })).toBeHidden();
  await audit(page);
});

test("a panel that suggests what cannot work gets the reason, and the owner no question", async ({ page, orchard }) => {
  const { artifacts } = orchard.mock;
  artifacts.files.set("orchard/pull-request", panel(`${READY} document.querySelector("button").onclick = () => say("orchard/suggest", { action: "merge", input: {} }, "s");`));
  artifacts.happens("art-pull", "merged", { state: "merged" });
  await orchard.open(PULL);
  await page.getByText("Conversations and files", { exact: true }).click();
  const frame = page.locator('iframe[title="Panel by orchard/pull-request"]');
  await frame.scrollIntoViewIfNeeded();
  await panelOf(page, "orchard/pull-request").getByRole("button", { name: "Tap" }).click();
  await page.getByRole("button", { name: "Look at it…" }).click();
  await expect(panelOf(page, "orchard/pull-request").locator("body")).toHaveAttribute("data-answer", /“State” is “merged” now/);
  await expect(question(page)).toBeHidden();
});

test("one change is one line, and what the owner did is not new to them", async ({ page, orchard }) => {
  const { artifacts } = orchard.mock;
  await orchard.open(FLAG);
  await openActions(page);
  await openHappened(page);
  const happened = happenedBox(page);
  const lines = happened.locator("ol > li");
  await doing(page, "Switch the flag").getByRole("button", { name: "Switch the flag…" }).click();
  await question(page).getByRole("button", { name: "Switch the flag" }).click();
  await expect(question(page)).toBeHidden();
  await doing(page, "Change who gets a variant").getByRole("button", { name: "Change who gets a variant…" }).click();
  await question(page).getByLabel("Percent", { exact: true }).fill("40");
  await question(page).getByRole("button", { name: "Change who gets a variant" }).click();
  await expect(question(page)).toBeHidden();
  await expect(lines.first()).toContainText("Change who gets a variant");
  await expect(lines.first()).toContainText("The share for the first variant changed · 15 → 40");
  await expect(lines.nth(1)).toContainText("Switch the flag");
  await expect(happened.getByText("New", { exact: true })).toBeHidden();
  // One look can find several things that somebody else did, and that is one change too.
  artifacts.happens("art-flag", "edited", {}, { version: "v99" });
  const flag = artifacts.get("art-flag");
  flag.news[0] = { ...flag.news[0]!, version: "v99", was: "v8", is: "v99" };
  flag.news.unshift({ id: flag.news[0].id + 1, event: "switched", says: "The flag was switched on or off", at: flag.news[0].at, reading: flag.news[0].reading, was: "on", is: "off" });
  artifacts.changed(flag);
  await expect(lines.first()).toContainText("The flag was switched on or off New · on → off");
  await expect(lines.first()).not.toContainText("v99");
  await expect(lines.nth(1)).toContainText("Change who gets a variant");
  await lines.first().getByText("Its version").click();
  await expect(lines.first()).toContainText("v8 → v99");
  await audit(page);
});

test("a flag that everybody gets has a history without a variant that is not there", async ({ page, orchard }) => {
  await orchard.open(FLAG);
  await openActions(page);
  await page.getByRole("button", { name: "Give everyone the same variant…" }).click();
  await question(page).getByRole("button", { name: "Give everyone the same variant" }).click();
  await expect(question(page)).toBeHidden();
  const flag = panelOf(page, "orchard/flag-file");
  await expect(flag.getByRole("heading", { name: "How the share changed" })).toBeVisible();
  await expect(flag.locator("body")).not.toContainText("undefined");
});

test("what an artifact type always wants checked stands in a rule, and nobody can take it out", async ({ page, orchard }) => {
  await orchard.open(PULL);
  await openActions(page);
  await page.getByRole("button", { name: "Let somebody else: Merge", exact: true }).click();
  const ask = question(page);
  // An agent may fill in what the owner says nothing about, and the rule says so.
  await ask.getByRole("radio", { name: /Lead/ }).check();
  await expect(ask.getByLabel("The whole rule")).toContainText("with any “How”");
  await ask.getByRole("radio", { name: "By itself" }).check();
  const fixed = ask.getByRole("checkbox", { name: "“Can it be merged” is “yes” Always checked" });
  await expect(fixed).toBeChecked();
  await expect(fixed).toBeDisabled();
  await expect(ask.getByLabel("The whole rule")).toContainText("as soon as “Can it be merged” is “yes”, “Reviewers who want changes first” is at most 0");
  // A merge in spite of a check is nothing that a rule begins with.
  await expect(ask.getByLabel("Merge although these checks did not pass (optional)")).toHaveValue("");
  await audit(page);
  await ask.getByRole("button", { name: "Let this happen" }).click();
  await expect(ask).toBeHidden();
  await expect(page.getByRole("list", { name: "What it waits for" })).toContainText("“Can it be merged” is “yes”");
});

const PLACE = "github.example/orchard/orchard";
const by_bot = {
  format: 1, artifactType: "orchard/pull-request",
  defaults: { actions: {
    run_ci: { title: "Run CI", does: "comment", with: { text: "/ci run" } },
    merge: { title: "Merge with the bot", does: "comment", with: { text: "/merge {version}" } },
    close: { hide: true },
  } },
  places: { [PLACE]: { actions: { ask_review: { title: "Show it to the others" } } } },
};
const doing = (page: Page, name: string) => page.getByRole("listitem").filter({ has: page.getByRole("heading", { name, exact: true }) });

test("what is different for the owner is one text, and they read what it changes before their yes", async ({ page, orchard }) => {
  await orchard.open("artifact-types/orchard%2Fpull-request");
  await page.getByText("Show the file").first().click();
  const text = page.getByLabel("The whole text");
  const look = page.getByRole("button", { name: "See what would change" });
  await text.fill('{"artifactType": "orchard/pull-request", "defaults": {"actions": {"jump": {"title": "Jump"}}}}');
  await look.click();
  await expect(page.getByRole("alert")).toContainText("defaults, actions, jump: The artifact type has no action `jump`.");
  await page.getByLabel("Take it from a file…").setInputFiles({ name: "acme.json", mimeType: "application/json", buffer: Buffer.from(JSON.stringify(by_bot, null, 2)) });
  await expect(text).toHaveValue(/run_ci/);
  await expect(page.getByRole("alert")).toBeHidden();
  await look.click();
  const would = page.getByRole("region", { name: "What would change" });
  await expect(would).toContainText("“Run CI” is new. It does “Write a comment”. There “Text” is always “/ci run”.");
  await expect(would).toContainText("“Merge with the bot” takes the place of “Merge”, and nobody can reach that one.");
  await expect(would).toContainText(`For ${PLACE}: `);
  await audit(page);
  // A yes is for the text that was looked at, and not for another one.
  const yes = page.getByRole("button", { name: "Use this from now on" });
  await text.fill(`${JSON.stringify(by_bot, null, 2)}\n`);
  await expect(yes).toBeHidden();
  await look.click();
  await yes.click();
  await expect(page.getByRole("region", { name: "What is different for you now" })).toContainText("Nobody can see or trigger “Close without a merge”, not even you.");
  expect(orchard.sent().at(-1)).toMatchObject({ path: "/api/kinds/orchard%2Fpull-request/override", body: { after: 0, files: "files-of-pull-request" } });
  const [file] = await Promise.all([page.waitForEvent("download"), page.getByRole("button", { name: "Save what counts now as a file" }).click()]);
  expect(file.suggestedFilename()).toBe("orchard-pull-request.json");
  await audit(page);

  await page.goto(`${orchard.url}#/${PULL}`);
  await openActions(page);
  await expect(page.getByText("Close without a merge")).toBeHidden();
  await expect(doing(page, "Show it to the others")).toContainText(`From you, for ${PLACE}: its name.`);
  const run = doing(page, "Run CI");
  await expect(run).toContainText("From you, everywhere: what it does, its name and “Text”.");
  await run.getByRole("button", { name: "Run CI…" }).click();
  const ask = question(page);
  await expect(ask.getByRole("textbox")).toHaveCount(0);
  await expect(ask).toContainText("/ci run (from you, everywhere)");
  await expect(ask).toContainText("This comment stands there: /ci run");
  await audit(page);
  await ask.getByRole("button", { name: "Run CI" }).click();
  await expect(ask).toBeHidden();
  expect(orchard.sent().at(-1)).toMatchObject({ body: { action: "run_ci", input: [] } });

  await page.goto(`${orchard.url}#/artifact-types/orchard%2Fpull-request`);
  await page.getByText("Show the file").first().click();
  await page.getByRole("button", { name: "Take all of it away…" }).click();
  await expect(page.getByRole("region", { name: "What would change" })).toContainText("Then “Pull request” is as it came.");
  await audit(page);
  await page.getByRole("button", { name: "Take all of it away", exact: true }).click();
  await expect(page.getByText("Nothing is. You use this artifact type as it came.")).toBeVisible();
  expect(orchard.sent().at(-1)).toMatchObject({ path: "/api/kinds/orchard%2Fpull-request/override/remove", body: { files: "files-of-pull-request" } });
});

test("a choice for everywhere goes into the same text, and says at which tasks something happens at once", async ({ page, orchard }) => {
  const { artifacts } = orchard.mock;
  const mine = { format: 1, artifactType: "orchard/flag-file", defaults: { actions: { advance: { title: "One step further" } } } };
  artifacts.change(["kinds", "orchard/flag-file", "override"], { text: JSON.stringify(mine), after: 0, files: "files-of-flag-file" } as never);
  await orchard.open(FLAG);
  await openActions(page);
  const step = doing(page, "One step further");
  await step.getByRole("button", { name: /Let somebody else/ }).click();
  const choose = question(page);
  await choose.getByRole("radio", { name: /^By itself/ }).check();
  await expect(choose.getByRole("radio", { name: "In /Users/you/shop/flags.json" })).toBeVisible();
  await choose.getByRole("radio", { name: "Everywhere" }).check();
  await expect(choose.getByLabel("The whole rule")).toContainText("Orchard does “One step further” by itself everywhere, with");
  await choose.getByRole("button", { name: "See what would change" }).click();
  const would = choose.getByRole("region", { name: "What would change" });
  await expect(would).toContainText("“Reach more people in steps” is called “One step further”.");
  await expect(would.getByRole("link", { name: "Show who pays before every start" })).toBeVisible();
  await audit(page);
  await choose.getByRole("button", { name: "Let this happen" }).click();
  await expect(choose).toBeHidden();
  const text = JSON.parse(artifacts.kind("orchard/flag-file").override!.text) as typeof by_bot;
  expect(text.defaults.actions).toMatchObject({ advance: { title: "One step further", who: { may: "by_itself", conditions: expect.anything(), everyHours: 24, input: { percent: { from: "percent", step: 10 } } } } });
  await expect(step).toContainText("From you, everywhere: its name and who may trigger it.");
  // Whoever opens it again finds what counts, and one tap here still ends it here.
  await step.getByRole("button", { name: /Change this/ }).click();
  await expect(choose.getByRole("radio", { name: "Everywhere" })).toBeChecked();
  await expect(choose).toContainText("Now the choice for everywhere counts.");
  await page.keyboard.press("Escape");
  await step.getByRole("button", { name: "Stop it here" }).click();
  await expect(step).toContainText("Only you");
});

test("where an agent may write a comment, the page says that bots listen there", async ({ page, orchard }) => {
  await orchard.open(PULL);
  await openActions(page);
  await page.getByRole("button", { name: "Let somebody else: Write a comment", exact: true }).click();
  const choose = question(page);
  await choose.getByRole("radio", { name: /worker/ }).check();
  await expect(choose.getByLabel("The whole rule")).toContainText("With “Write a comment” an agent can also give orders to bots that listen there.");
  await choose.getByRole("radio", { name: /^By itself/ }).check();
  await expect(choose.getByLabel("The whole rule")).not.toContainText("orders to bots");
});

for (const height of [130, 600]) {
  test(`a tap below a panel counts, also if the panel becomes ${height} px high during it`, async ({ page, orchard }) => {
    orchard.mock.artifacts.files.set("orchard/flag-file", panel(""));
    await orchard.open(FLAG);
    const [line, its] = [page.getByText(/^All actions and permissions/), page.locator('iframe[title="Panel by orchard/flag-file"]')];
    const frame = (await (await its.elementHandle())!.contentFrame())!;
    await frame.waitForFunction("typeof say === 'function'");
    // Here neither the browser nor the page keeps the line in its place.
    await line.evaluate((el) => el.scrollIntoView({ block: "end" }));
    const at = async () => (await line.boundingBox())!;
    const was = await at();
    await page.mouse.move(was.x + 20, was.y + was.height / 2);
    await page.mouse.down();
    await frame.evaluate(`${READY} say("ui/notifications/size-changed", { height: ${height} });`);
    // It has 300 ms to say its height, and nothing on the page tells that they are over.
    await page.waitForTimeout(600);
    expect((await at()).y, "it stands still under the finger").toBe(was.y);
    await page.mouse.up();
    await expect(doing(page, "Switch the flag").getByRole("button", { name: "Switch the flag…" })).toBeVisible();
    await expect(its).toHaveAttribute("data-shown");
    expect(await its.evaluate((el) => el.clientHeight), "it gets it after the tap").toBe(height);
  });
}

for (const height of [130, 640]) {
  test(`a tap below a panel counts, also if the panel said right before it that it wants to be ${height} px high`, async ({ page, orchard }) => {
    orchard.mock.artifacts.files.set("orchard/flag-file", panel(""));
    await orchard.open(FLAG);
    const [line, its] = [page.getByText(/^All actions and permissions/), page.locator('iframe[title="Panel by orchard/flag-file"]')];
    const frame = (await (await its.elementHandle())!.contentFrame())!;
    await frame.waitForFunction("typeof say === 'function'");
    // What React leaves for later waits here until the owner presses. A slow computer does the same.
    await page.evaluate(() => {
      const waits: (() => void)[] = [];
      const post = MessagePort.prototype.postMessage;
      MessagePort.prototype.postMessage = function (this: MessagePort, ...all: unknown[]) { waits.push(() => Reflect.apply(post, this, all)); };
      Object.assign(window, {
        heard: new Promise<number>((done) => { addEventListener("message", () => done(document.querySelector("iframe")!.clientHeight), { once: true }); }),
        draws: () => { MessagePort.prototype.postMessage = post; waits.forEach((go) => go()); },
      });
    });
    await frame.evaluate(`say("ui/notifications/size-changed", { height: ${height} }); ${READY}`);
    const drawn = await page.evaluate(() => (window as unknown as { heard: Promise<number> }).heard);
    await line.evaluate((el) => el.scrollIntoView({ block: "end" }));
    const at = async () => (await line.boundingBox())!;
    const was = await at();
    const lift = await presses(page, { x: was.x + 20, y: was.y + was.height / 2 });
    await page.evaluate(() => (window as unknown as { draws: () => void }).draws());
    // Nothing on the page tells that there is nothing left to draw.
    await page.waitForTimeout(200);
    expect((await at()).y, "it stands still under the finger").toBe(was.y);
    await lift();
    await expect(doing(page, "Switch the flag").getByRole("button", { name: "Switch the flag…" })).toBeVisible();
    expect(drawn, "it had its height as soon as the page had heard it").toBe(height);
  });
}

const TOO_MUCH = `for (let i = 0; i < 100; i++) say("nothing");`;
for (const [how, { under, moves }] of Object.entries<{ under: boolean; moves?: string }>({
  "below a panel that gets another height": { under: true, moves: `say("ui/notifications/size-changed", { height: 640 }); ${READY}` },
  "below a panel that is closed because it says too much": { under: true, moves: TOO_MUCH },
  // At the end of the page, which gets shorter: the browser scrolls, and what stands above moves down.
  "above a panel that gets lower": { under: false, moves: `say("ui/notifications/size-changed", { height: 120 });` },
  "above a panel that is closed because it says too much": { under: false, moves: TOO_MUCH },
  // The new one begins with the height that every panel begins with.
  "above a high panel that comes in another version": { under: false },
})) {
  test(`a button takes no tap for a moment ${how}`, async ({ page, orchard }) => {
    if (!under) await page.setViewportSize({ width: page.viewportSize()!.width, height: 1000 });
    // The button rests for half a second. Here that lasts longer, so that a slow computer taps in time too.
    await page.addInitScript(() => {
      const later = window.setTimeout;
      window.setTimeout = ((then: () => void, ms?: number) => later(then, ms === 500 ? 2500 : ms)) as typeof window.setTimeout;
    });
    orchard.mock.artifacts.files.set("orchard/flag-file", panel(""));
    await orchard.open(FLAG);
    const its = page.locator('iframe[title="Panel by orchard/flag-file"]');
    const frame = (await (await its.elementHandle())!.contentFrame())!;
    await frame.waitForFunction("typeof say === 'function'");
    const height = () => its.evaluateAll(([one]) => one?.clientHeight);
    if (!moves) {
      await frame.evaluate(`say("ui/notifications/size-changed", { height: 640 }); ${READY}`);
      await expect.poll(height).toBe(640);
      await expect(its).toHaveAttribute("data-shown");
    }
    const began = await height();
    if (under) {
      await page.getByText("Details", { exact: true }).last().click(); // On a wide page the task beside it has some too.
      await page.getByText("Take it off this task").click();
      // Where the browser keeps it in its place, nothing has to rest.
      await styled(page, "* { overflow-anchor: none }");
    } else {
      await page.getByRole("button", { name: /^More actions for/ }).last().click();
      await page.getByRole("menuitem", { name: "Take off this task" }).click();
    }
    const button = page.getByRole("button", { name: "Take it off", exact: true });
    await expect(button).toBeVisible();
    if (!under) await its.evaluate((el) => {
      let around: Element | null = el;
      while (around && !(around.scrollHeight > around.clientHeight && /auto|scroll/.test(getComputedStyle(around).overflowY))) around = around.parentElement;
      (around ?? document.documentElement).scrollTop = 1e6;
    });
    await rested(button);
    const at = async () => (await button.boundingBox())!;
    const taps = async () => {
      await button.scrollIntoViewIfNeeded();
      const { x, y, width, height } = await at();
      await (await presses(page, { x: x + width / 2, y: y + height / 2 }))();
    };
    const was = await at();
    if (moves) await frame.evaluate(moves);
    else {
      const { artifacts } = orchard.mock;
      artifacts.kind("orchard/flag-file").shown = "another";
      artifacts.changed(artifacts.get("art-flag"));
    }
    await expect.poll(height, "the panel has another height").not.toBe(began);
    expect(Math.abs((await at()).y - was.y), "and it has moved the button").toBeGreaterThan(20);
    await taps();
    await expect(page.getByText(NOTHING_SENT)).toBeVisible();
    expect(orchard.sent()).toEqual([]);
    await rested(button);
    await taps();
    await expect.poll(() => orchard.sent().map(({ path }) => path.split("/").at(-1))).toEqual(["unlink"]);
  });
}

test("a panel that begins again and again gets no more time than any other", async ({ page, orchard }) => {
  orchard.mock.artifacts.files.set("orchard/flag-file", panel(""));
  await orchard.open(FLAG);
  const its = page.locator('iframe[title="Panel by orchard/flag-file"]');
  // From outside, because in Chrome a frame that loads itself again did so only once.
  const loads = await its.evaluateHandle((el: HTMLIFrameElement) => {
    const count = { all: 0 };
    el.addEventListener("load", () => { count.all += 1; });
    const again = setInterval(() => { if (el.isConnected) el.src = el.src; else clearInterval(again); }, 700);
    return count;
  });
  await expect(page.getByText("The panel did not answer.")).toBeVisible({ timeout: 9000 });
  expect(await loads.evaluate(({ all }) => all), "it did begin again").toBeGreaterThan(2);
});

test("a panel that had settled gets time of its own for another page", async ({ page, orchard }) => {
  // Its first page has used up nearly all of the time by then, without anybody having to wait for it.
  await page.addInitScript(() => {
    const now = performance.now.bind(performance);
    const clock = { later: 0, begun: 0 };
    performance.now = () => now() + clock.later;
    addEventListener("message", ({ data }) => { if ((data as { method?: string }).method === "ui/notifications/initialized") clock.begun += 1; });
    Object.assign(window, { clock });
  });
  const begins = `say("ui/notifications/size-changed", { height: 200 }); ${READY}`;
  orchard.mock.artifacts.files.set("orchard/flag-file", panel(begins));
  await orchard.open(FLAG);
  const its = page.locator('iframe[title="Panel by orchard/flag-file"]');
  await expect(its).toHaveAttribute("data-shown");
  // A slow one, and twice: right after one that was ready, the page can take the next for ready before it says so.
  orchard.mock.artifacts.files.set("orchard/flag-file", panel(`setTimeout(() => { ${begins} }, 1200);`));
  await its.evaluate((el: HTMLIFrameElement) => {
    (window as unknown as { clock: { later: number } }).clock.later = 5500;
    el.addEventListener("load", () => { el.src = el.src; }, { once: true });
    el.src = el.src;
  });
  await expect.poll(() => page.evaluate(() => (window as unknown as { clock: { begun: number } }).clock.begun), "the last page began too").toBe(2);
  await expect(its).toHaveAttribute("data-shown");
  await expect(page.getByText("The panel did not answer.")).toHaveCount(0);
});

for (const late of ["kinds", "artifacts/art-flag"]) {
  test(`a yes names the words on screen, also while ${late} is still the old answer`, async ({ page, orchard }) => {
    const { mock } = orchard;
    const { artifacts } = mock;
    await orchard.open(FLAG);
    if (late !== "kinds") await page.getByText("What the task hears").click();
    await openActions(page);
    await doing(page, "Switch the flag").getByRole("button", { name: "Switch the flag…" }).click();
    const ask = question(page);
    const original = "When off, everyone gets the app’s own default.";
    await expect(ask).toContainText(original);
    const held = holdRequest(mock, "GET", `/api/${late}`);
    // Only the artifact types answer supplies the event names behind the open question.
    const event = "The flag file was edited";
    artifacts.kind("orchard/flag-file").events[0]!.says = event;
    artifacts.change(["kinds", "orchard/flag-file", "override"], {
      text: JSON.stringify({ format: 1, artifactType: "orchard/flag-file", defaults: { actions: { switch: { says: "It is loud." } } } }), after: 0, files: "files-of-flag-file",
    } as never);
    await held.asked;
    const send = ask.getByRole("button", { name: "Switch the flag" });
    if (late === "kinds") {
      // The new words are there, so they have to be read first.
      await expect(ask).toContainText("It is loud.");
      await expect(ask).toContainText("the action itself, or the files of its artifact type");
      await expect(send).toHaveAttribute("aria-disabled", "true");
    } else {
      // The old words are there, so the yes is for those, and Orchard refuses it.
      await expect(page.getByText(event, { exact: true })).toBeVisible();
      await expect(ask).toContainText(original);
      await expect(ask).not.toContainText("It is loud.");
      await send.click();
      await expect(page.getByText("The files of its artifact type changed since the page showed them.")).toBeVisible();
      expect(orchard.sent().at(-1)).toMatchObject({ body: { action: "switch", shown: "files-of-flag-file" } });
    }
    held.release();
  });
}

test("when the source stops naming a place there is nothing to confirm", async ({ page, orchard }) => {
  const pull = orchard.mock.artifacts.get("art-pull");
  pull.placeBefore = PLACE;
  delete pull.place;
  await orchard.open(PULL);
  await expect(page.getByText(/Rules wait until the place is back/)).toBeVisible();
  await expect(page.getByRole("button", { name: "This is right" })).toHaveCount(0);
  await audit(page);
});

test("what is somewhere else now waits for the owner's word", async ({ page, orchard }) => {
  orchard.mock.artifacts.get("art-pull").placeBefore = "github.example/orchard/old";
  await orchard.open(PULL);
  const moved = page.getByRole("region", { name: "It is somewhere else now" });
  await expect(moved).toContainText(`It was in github.example/orchard/old, and now it is in ${PLACE}.`);
  await audit(page);
  await moved.getByRole("button", { name: "This is right" }).click();
  await expect(moved).toBeHidden();
  expect(orchard.sent().at(-1)).toMatchObject({ path: "/api/artifacts/art-pull/place", body: { place: PLACE } });
});

test("while nobody knows the place, the question and the rule say what could be different", async ({ page, orchard }) => {
  const { artifacts } = orchard.mock;
  artifacts.change(["kinds", "orchard/pull-request", "override"], { text: JSON.stringify({ ...by_bot, defaults: {}, places: { [PLACE]: { actions: { merge: { hide: true } } } } }), after: 0, files: "files-of-pull-request" } as never);
  artifacts.get("art-pull").placeBefore = "github.example/orchard/old";
  await orchard.open(PULL);
  await openActions(page);
  const says = "Nobody knows for sure where this is, and at some places you changed this action.";
  await doing(page, "Merge").getByRole("button", { name: "Merge…", exact: true }).click();
  await expect(question(page)).toContainText(says);
  await expect(question(page).getByRole("button", { name: "Merge", exact: true })).toBeEnabled();
  await audit(page);
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "Let somebody else: Merge", exact: true }).click();
  const rule = question(page).getByLabel("The whole rule");
  await expect(rule).not.toContainText(says);
  await question(page).getByRole("radio", { name: /^By itself/ }).check();
  await expect(rule).toContainText(`${says} So it can be another one than you would want here. Until that is known, this rule does nothing here.`);
  await page.keyboard.press("Escape");
  await doing(page, "Write a comment").getByRole("button", { name: "Write a comment…" }).first().click();
  await expect(question(page)).toBeVisible();
  await expect(question(page)).not.toContainText(says);
});

test("a yes to an update is for the owner's own words beside it too, and the page says what does not fit any more", async ({ page, orchard }) => {
  const { artifacts } = orchard.mock;
  const pull = artifacts.kind("orchard/pull-request");
  artifacts.change(["kinds", pull.id, "override"], { text: JSON.stringify(by_bot), after: 0, files: pull.shown } as never);
  pull.settings = [{ name: "bot", title: "Name of the bot", value: "acme-bot", from: "everywhere" }, { name: "wait", title: "Minutes to wait", value: 5 }];
  pull.override = { ...pull.override!, unusedPlaces: ["github.example/orchard/typo"], rests: [{ at: "Line 1, defaults, actions, run_ci", why: "The artifact type has no action `comment` any more" }] };
  await orchard.open("artifact-types/orchard%2Fpull-request");
  await expect(page.getByText("Something you changed does not fit any more, so it does nothing.")).toBeVisible();
  await expect(page.getByText("Name of the bot")).toBeVisible();
  await page.getByText("Show the file").first().click();
  const file = page.locator("details", { hasText: "Show the file" });
  await expect(file).toContainText("Name of the botacme-bot from you, everywhere");
  await expect(file).toContainText("Minutes to wait5 from the artifact type");
  await expect(page.getByText("Nothing in Orchard is from github.example/orchard/typo.").first()).toBeVisible();
  await audit(page);
  delete pull.agreedAt;
  pull.changed = ["main.mjs"];
  artifacts.changed(artifacts.get("art-pull"));
  // The open file has a part of the same name, but no yes beside it.
  const asks = page.getByRole("article", { name: /Its files changed/ });
  await expect(asks.getByRole("region", { name: "What is different for you now" })).toContainText("Line 1, defaults, actions, run_ci: The artifact type has no action `comment` any more.");
  await page.getByRole("button", { name: "Let Orchard run “Pull request”" }).click();
  await expect(asks).toBeHidden();
  expect(orchard.sent().at(-1)).toMatchObject({ path: "/api/kinds/orchard%2Fpull-request/agree", body: { shown: pull.shown, override: pull.override.number } });
});

test("before the yes to what stands in, the owner reads what is not so now, and whose words do the same", async ({ page, orchard }) => {
  const { artifacts } = orchard.mock;
  artifacts.change(["kinds", "orchard/pull-request", "override"], { text: JSON.stringify(by_bot), after: 0, files: "files-of-pull-request" } as never);
  const pull = artifacts.get("art-pull");
  pull.fields = pull.fields.filter(({ name }) => name !== "changes_requested");
  pull.actions.find(({ id }) => id === "act-draft")!.sameAs = "Merge";
  await orchard.open(PULL);
  await openActions(page);
  await doing(page, "Merge with the bot").getByRole("button", { name: "Merge with the bot…" }).click();
  const ask = question(page);
  await expect(ask).toContainText("“Can it be merged” is “not yet” now.");
  await expect(ask).toContainText("Nobody knows whether “Reviewers who want changes first” is at most 0.");
  await expect(ask.getByRole("button", { name: "Merge with the bot" })).toBeEnabled();
  await audit(page);
  await page.keyboard.press("Escape");
  const draft = page.getByRole("region", { name: "The worker drafted a reply" });
  await expect(draft).toContainText("The worker wrote words that trigger “Merge”.");
});

test("a look before all of it goes names what happens at once", async ({ page, orchard }) => {
  const { artifacts } = orchard.mock;
  const mine = { format: 1, artifactType: "orchard/flag-file", defaults: { actions: { switch: { title: "Turn it" } } } };
  artifacts.change(["kinds", "orchard/flag-file", "override"], { text: JSON.stringify(mine), after: 0, files: "files-of-flag-file" } as never);
  const rule = { number: 1, kindId: "orchard/flag-file", action: "switch", title: "Switch the flag", who: "by_itself", conditions: [], input: [], says: "Orchard does it.", by: "Drew", at: new Date().toISOString() } as const;
  artifacts.rules = () => ({ rules: [{ ...rule, conditions: [], input: [] }], everywhere: [] });
  await orchard.open("artifact-types/orchard%2Fflag-file");
  await page.getByText("Show the file").first().click();
  await page.getByRole("button", { name: "Take all of it away…" }).click();
  const would = page.getByRole("region", { name: "What would change" });
  await expect(would).toContainText("Something would happen right after your yes, without another tap, at:");
  await expect(would.getByRole("link", { name: "Show who pays before every start" })).toBeVisible();
});

test("what decides in a dialog is in sight on a phone, and never covers the end of what it is about", async ({ page, orchard }) => {
  test.skip(test.info().project.name !== "phone", "A phone has the least room.");
  await page.setViewportSize({ width: 390, height: 844 });
  const ask = question(page);
  const inSight = async (decides: Locator, last: Locator) => {
    await expect(decides).toBeInViewport({ ratio: 1 });
    await ask.evaluate((el) => { el.scrollTop = el.scrollHeight; });
    await expect(decides).toBeInViewport({ ratio: 1 });
    // Past the round corner, which is no part of it.
    await last.click({ trial: true, position: { x: 12, y: (await last.boundingBox())!.height - 2 } });
  };
  orchard.mock.artifacts.all.get("art-pull")!.link = `https://example.com/${"a-long-way/".repeat(200)}`;
  await orchard.open(PULL);
  await openActions(page);
  await doing(page, "Merge").getByRole("button", { name: "Merge…", exact: true }).click();
  await inSight(ask.getByRole("button", { name: "Merge", exact: true }), ask.getByRole("listitem").last());
  await audit(page);
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "Let somebody else: Merge", exact: true }).click();
  await ask.getByRole("radio", { name: /^By itself/ }).check();
  await inSight(ask.getByRole("button", { name: "Let this happen" }), ask.getByLabel("The whole rule"));
  // The yes takes the place of the look. A tap right after it came is none, and what would change is in sight.
  await ask.getByRole("radio", { name: "Everywhere" }).check();
  const sent = orchard.sent().length;
  await ask.evaluate((el) => new MutationObserver((_, all) => {
    const yes = [...el.querySelectorAll("button")].find((one) => one.textContent === "Let this happen");
    if (yes) { all.disconnect(); setTimeout(() => { yes.click(); el.dataset.tapped = ""; }, 200); }
  }).observe(el, { childList: true, subtree: true }));
  await ask.getByRole("button", { name: "See what would change" }).click();
  const would = ask.getByRole("region", { name: "What would change" });
  await expect(would).toBeFocused();
  await expect(ask).toHaveAttribute("data-tapped");
  await expect(would.getByRole("listitem").first()).toBeInViewport({ ratio: 1 });
  await inSight(ask.getByRole("button", { name: "Let this happen" }), would.getByRole("listitem").last());
  expect(orchard.sent().slice(sent).map(({ path }) => path).filter((path) => path.includes("override"))).toEqual(["/api/kinds/orchard%2Fpull-request/override/look"]);
  await page.keyboard.press("Escape");
  const external = page.getByRole("link", { name: "Open outside" });
  await expect(external).toHaveAttribute("href", orchard.mock.artifacts.get("art-pull").link!);
  await expect(page.getByText("https://example.com/").first()).toBeVisible();
  await external.focus();
  await expect(external).toBeInViewport();
  expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBe(0);
});

/** What the owner chose for the merge at the place of the pull request. */
const mergesThere = (artifacts: Artifacts, merge: object) => artifacts.change(["kinds", "orchard/pull-request", "override"], {
  text: JSON.stringify({ format: 1, artifactType: "orchard/pull-request", defaults: { actions: { merge: { starts: { method: "squash" } } } }, places: { [PLACE]: { actions: { merge } } } }), after: 0, files: "files-of-pull-request",
} as never);

test("the panel of a pull request suggests the way to merge that counts at this place", async ({ page, orchard }) => {
  const { artifacts } = orchard.mock;
  mergesThere(artifacts, { starts: { method: "merge" } });
  artifacts.happens("art-pull", "ready_to_merge", { merge: "ready" });
  await orchard.open(PULL);
  // It says once more what the checks and the reviewers say, so it is folded.
  await expect(page.locator("iframe")).toHaveCount(0);
  await page.getByText("Conversations and files", { exact: true }).click();
  await page.locator('iframe[title="Panel by orchard/pull-request"]').scrollIntoViewIfNeeded();
  await panelOf(page, "orchard/pull-request").getByRole("button", { name: "Suggest to merge…" }).click();
  const ask = question(page);
  const look = page.getByRole("button", { name: "Look at it…" });
  await expect(ask.or(look)).toBeVisible();
  if (await look.isVisible()) await look.click();
  await expect(ask.getByRole("radio", { name: "With all its commits, and one that joins them" })).toBeChecked();
  await expect(ask).toContainText("Its changes are in main (with all its commits, and one that joins them)");
  await ask.getByRole("button", { name: "Merge", exact: true }).click();
  await expect(ask).toBeHidden();
  expect(orchard.sent().find(({ path }) => path.endsWith("/act"))).toMatchObject({ body: { action: "merge", input: [{ name: "method", value: "merge" }, { name: "base", value: "main" }] } });
});

test("what a panel suggests never takes the place of a fixed value", async ({ page, orchard }) => {
  const { artifacts } = orchard.mock;
  mergesThere(artifacts, { with: { method: "merge" } });
  artifacts.files.set("orchard/pull-request", panel(`${READY} document.querySelector("button").onclick = () => say("orchard/suggest", { action: "merge", input: { method: "squash", base: "main" } }, "s");`));
  await orchard.open(PULL);
  await page.getByText("Conversations and files", { exact: true }).click();
  await page.locator('iframe[title="Panel by orchard/pull-request"]').scrollIntoViewIfNeeded();
  await panelOf(page, "orchard/pull-request").getByRole("button", { name: "Tap" }).click();
  const ask = question(page);
  const look = page.getByRole("button", { name: "Look at it…" });
  await expect(ask.or(look)).toBeVisible();
  if (await look.isVisible()) await look.click();
  await expect(ask.getByRole("radio")).toHaveCount(0);
  await expect(ask).toContainText(`merge (from you, for ${PLACE})`);
  await expect(ask).not.toContainText("squash");
  await ask.getByRole("button", { name: "Merge", exact: true }).click();
  await expect(ask).toBeHidden();
  expect(orchard.sent().find(({ path }) => path.endsWith("/act"))).toMatchObject({ body: { action: "merge", input: [{ name: "base", value: "main" }] } });
});

test("a section opens also if the page moves its heading away while the owner presses it", async ({ page, orchard }) => {
  // Browsers hold the page still for what grows out of sight above.
  await page.setViewportSize({ width: page.viewportSize()!.width, height: 1800 });
  await orchard.open(FLAG);
  await expect(page.locator('iframe[title="Panel by orchard/flag-file"][data-shown]')).toBeAttached();
  const heading = page.locator("summary", { hasText: /^All actions and permissions/ });
  const section = page.locator("details", { has: heading });
  const { x, y, height } = (await heading.boundingBox())!;
  const at = { x: x + 40, y: y + height / 2 };

  const lift = await presses(page, at);
  // More lines than that would bring the panel under the finger.
  orchard.mock.artifacts.get("art-flag").title = "A flag with a name that takes several lines";
  orchard.mock.changed(["t-pays"], ["prj-orchard"], [], ["art-flag"]);
  await expect.poll(async () => Math.abs((await heading.boundingBox())!.y - y), "it is no longer where it was pressed").toBeGreaterThan(height / 2);
  await lift();
  await expect(section).toHaveAttribute("open");
  await expect(doing(page, "Switch the flag")).toBeVisible();
  // That press is over, so it counts for no click that comes without one, as from a screen reader.
  await page.evaluate(({ x, y }) => document.body.dispatchEvent(new MouseEvent("click", { bubbles: true, detail: 1, clientX: x, clientY: y })), at);
  await expect(section).toHaveAttribute("open");
});

test("a section opens also if the page pushes a panel to where the owner presses its heading", async ({ page, orchard }) => {
  await page.setViewportSize({ width: page.viewportSize()!.width, height: 1800 });
  await orchard.open(FLAG);
  const panel = page.locator('iframe[title="Panel by orchard/flag-file"][data-shown]');
  await expect(panel).toBeAttached();
  const heading = page.locator("summary", { hasText: /^All actions and permissions/ });
  const section = page.locator("details", { has: heading });
  const { x, y, height } = (await heading.boundingBox())!;
  const at = { x: x + 40, y: y + height / 2 };
  const under = () => page.evaluate(({ x, y }) => document.elementFromPoint(x, y)?.tagName, at);
  const lift = await presses(page, at);
  orchard.mock.artifacts.get("art-flag").title = "A flag with a name that takes several lines and even more of them, so that it is long enough also here";
  orchard.mock.changed(["t-pays"], ["prj-orchard"], [], ["art-flag"]);
  /** Whether the press is on it by now, whatever the browser would give a tap to. */
  const isOn = async (one: Locator) => { const box = (await one.boundingBox())!; return at.y > box.y && at.y < box.y + box.height; };
  await expect.poll(async () => [await isOn(panel), await isOn(heading)], "the panel lies there, and the heading no longer").toEqual([true, false]);
  await lift();
  await expect(section).toHaveAttribute("open");
  // From then on the panel takes its own taps again, however a press ends.
  expect(await under()).toBe("IFRAME");
  for (const [how, ends] of Object.entries({
    "without a click": () => dispatchEvent(new PointerEvent("pointerup")),
    "as the browser takes it over": () => dispatchEvent(new PointerEvent("pointercancel")),
    "outside of the window": () => dispatchEvent(new PointerEvent("pointermove", { buttons: 0 })),
  })) {
    await heading.dispatchEvent("pointerdown");
    expect(await under(), "while it is pressed").not.toBe("IFRAME");
    await page.evaluate(() => dispatchEvent(new PointerEvent("pointermove", { buttons: 1 })));
    expect(await under(), "while it moves").not.toBe("IFRAME");
    await page.evaluate(ends);
    await expect.poll(under, how).toBe("IFRAME");
  }
});

test("a press on the heading of a section counts once, and only while the owner can mean that heading", async ({ page, orchard }) => {
  await orchard.open(FLAG);
  await expect(page.locator('iframe[title="Panel by orchard/flag-file"][data-shown]')).toBeAttached();
  const heading = page.locator("summary", { hasText: /^All actions and permissions/ });
  const section = page.locator("details", { has: heading });
  await heading.scrollIntoViewIfNeeded();
  await expect(section).not.toHaveAttribute("open");
  /** Presses there, lets that happen, and lets go once the page has handled the click. */
  const press = async (where: Locator, meanwhile: (at: { x: number; y: number }) => Promise<unknown>, slides = 0) => {
    const { x, y, height } = (await where.boundingBox())!;
    const at = { x: x + Math.min(40, height / 2), y: y + height / 2 };
    const lift = await presses(page, at);
    await meanwhile(at);
    if (slides) await page.mouse.move(at.x + slides, at.y);
    await page.evaluate(() => { Object.assign(window, { heard: new Promise<void>((done) => addEventListener("click", () => setTimeout(done), { once: true })) }); });
    await lift();
    await page.evaluate(() => (window as unknown as { heard: Promise<void> }).heard);
  };
  const moves = (away: boolean | number) => section.evaluate((el, away) => { el.style.marginTop = away ? `${Number(away) > 1 ? away : 60}px` : ""; }, away);

  // The browser gives the click to the heading, and only then does something move it.
  await page.evaluate(() => document.addEventListener("click", () => { document.querySelectorAll("details").forEach((el) => { el.style.marginTop = "60px"; }); }, { once: true }));
  await press(heading, async () => {});
  await expect(section, "once").toHaveAttribute("open");
  await page.evaluate(() => document.querySelectorAll("details").forEach((el) => { el.style.marginTop = ""; }));
  await heading.click();
  await expect(section).not.toHaveAttribute("open");

  for (const over of ["a", "button", "summary", "input", "select", "textarea", "label", "menuitemradio", "option", "tab", "switch"]) {
    await press(heading, async ({ x, y }) => {
      await moves(true);
      await page.evaluate(({ x, y, over }) => {
        const role = /^(menu|option|tab|switch)/.test(over);
        const el = document.body.appendChild(document.createElement(role ? "div" : over));
        if (role) el.role = over;
        if (over === "a") el.setAttribute("href", "#/tasks/t-pays?panel=artifact.t-pays.art-flag");
        Object.assign(el.style, { position: "fixed", zIndex: "99", left: `${x - 10}px`, top: `${y - 10}px`, width: "20px", height: "20px" });
        el.id = "over";
      }, { x, y, over });
    });
    await expect(section, `${over} takes the tap itself`).not.toHaveAttribute("open");
    await page.evaluate(() => document.getElementById("over")!.remove());
    await moves(false);
  }

  await press(heading, () => page.evaluate(() => {
    const over = document.body.appendChild(document.createElement("div"));
    Object.assign(over.style, { position: "fixed", zIndex: "99", inset: "0" });
    over.id = "over";
  }));
  await expect(section, "something covers the page").not.toHaveAttribute("open");
  await page.evaluate(() => document.getElementById("over")!.remove());

  const below = await heading.evaluate((el) => innerHeight - el.getBoundingClientRect().top);
  await press(heading, () => moves(below + 5));
  await expect(section, "the heading is out of the window").not.toHaveAttribute("open");
  await moves(false);
  await press(heading, () => moves(below - 8));
  await expect(section, "some of it can still be seen").toHaveAttribute("open");
  await moves(false);
  await heading.click();
  await expect(section).not.toHaveAttribute("open");

  // Upwards only its lower edge can still be seen.
  await press(heading, () => section.evaluate((el) => {
    const sees = (down: number) => {
      const { x, y, width, height } = el.querySelector("summary")!.getBoundingClientRect();
      return el.contains(document.elementFromPoint(x + width / 2, y + height * down));
    };
    el.style.position = "relative";
    for (let up = 0; up < innerHeight && sees(0.5); up++) el.style.top = `-${up}px`;
    if (sees(0.5) || !sees(0.9)) throw new Error("only the lower part has to be in sight");
  }));
  await expect(section, "the same upwards").toHaveAttribute("open");
  await section.evaluate((el) => el.removeAttribute("style"));
  await heading.click();
  await expect(section).not.toHaveAttribute("open");

  await press(heading, () => heading.evaluate((el) => el.toggleAttribute("hidden", true)));
  await expect(section, "the heading is gone").not.toHaveAttribute("open");
  await heading.evaluate((el) => el.toggleAttribute("hidden", false));

  await heading.evaluate((el) => { el.appendChild(document.createElement("button")).textContent = "Of its own"; });
  await press(heading.getByRole("button", { name: "Of its own" }), () => moves(true));
  await expect(section, "a button in the heading was pressed").not.toHaveAttribute("open");
  await heading.evaluate((el) => el.lastElementChild!.remove());
  await moves(false);

  if (test.info().project.name !== "phone") {
    await press(heading, () => moves(true), 12);
    await expect(section, "whoever slides away changed their mind").not.toHaveAttribute("open");
    await moves(false);
  }
  await press(heading, () => moves(true));
  await expect(section, "and nothing of that stands in the way of the next one").toHaveAttribute("open");
});

test("a long path breaks where the owner says who may do something, and nothing is cut off", async ({ page, orchard }) => {
  // A browser breaks a path by itself at some signs, but not within the name of such a folder.
  orchard.mock.artifacts.get("art-flag").place = "/private/var/folders/x1/zyxvpxvq6csfxvn_n0000000000000gn/T/orchard-demo-ab12cd34/flags/flags.production.json";
  await orchard.open(FLAG);
  await openActions(page);
  await doing(page, "Switch the flag").getByRole("button", { name: /Let somebody else/ }).click();
  const choose = question(page);
  await choose.getByRole("radio", { name: /^By itself/ }).check();
  await choose.getByRole("radio", { name: /^In \/private/ }).check();
  await expect(choose.getByLabel("The whole rule")).toContainText("flags.production.json");
  const cut = await choose.evaluate((dialog) => {
    const { right } = dialog.getBoundingClientRect();
    return [dialog, ...dialog.querySelectorAll("*:not(.sr-only)")].filter((one) => one.getBoundingClientRect().right > right || (one === dialog && one.scrollWidth > one.clientWidth)).map((one) => one.textContent);
  });
  expect(cut).toEqual([]);
  await audit(page);
});

/** What the owner lets happen by itself at a pull request, for the whole project. */
const byItself = (artifacts: Artifacts, rules: [action: "merge" | "comment", field: string, is: string | boolean][]) => {
  const all = rules.map(([action, field, is], n) => ({ number: n + 1, kindId: "orchard/pull-request", action, title: action === "merge" ? "Merge" : "Write a comment", who: "by_itself" as const, conditions: [{ field, is }], input: [], says: "Orchard does it.", by: "Drew", at: new Date().toISOString() }));
  artifacts.rules = () => ({ rules: all, everywhere: [] });
};

async function find(page: Page, link: string) {
  await more(page, "Add an artifact…");
  await page.getByLabel("Paste a link or a path").fill(link);
  await page.getByRole("button", { name: "Look what it is" }).click();
  return page.getByRole("button", { name: "Add it to this task" });
}

test("what rules of the owner let happen is said before the tap that adds it, and the tap carries it", async ({ page, orchard }) => {
  const { mock } = orchard;
  const { artifacts } = mock;
  const changed = () => mock.changed(["t-pays"], [mock.task("t-pays").projectId]);
  byItself(artifacts, [["merge", "draft", true]]);
  await orchard.open("tasks/t-pays");
  const add = await find(page, "https://github.com/acme/site/pull/41");
  await expect(page.getByText("Merge can then happen by itself, by your rule, also right away.")).toBeVisible();
  await expect(add).toBeEnabled();
  await audit(page);

  byItself(artifacts, [["merge", "draft", true], ["comment", "state", "open"]]);
  changed();
  await expect(page.getByText("Changed while you were here: what your rules do by themselves.")).toBeVisible();
  await expect(page.getByText("Merge can then happen by itself, by your rule, also right away. Write a comment can then happen by itself, by your rule, also right away.")).toBeVisible();
  await expect(add).toBeDisabled();
  await page.getByRole("button", { name: "I read what changed" }).click();

  // One less is no news to whoever said yes to it.
  byItself(artifacts, [["comment", "state", "open"]]);
  changed();
  await expect(page.getByText("Write a comment can then happen by itself, by your rule, also right away.")).toBeVisible();
  await expect(add).toBeEnabled();
  await add.click();
  await expect(page.getByRole("heading", { name: "acme/site#41", exact: true })).toBeVisible();
  const { shown } = artifacts.kind("orchard/pull-request");
  expect(orchard.sent().findLast(({ path }) => path === "/api/artifacts")).toMatchObject({ body: { theirs: "acme/site#41", taskId: "t-pays", byItself: [{ action: "comment", title: "Write a comment", shown }] } });
});

test("a rule that began just before the tap holds the link back, and the page then names it", async ({ page, orchard }) => {
  const { artifacts } = orchard.mock;
  await orchard.open("tasks/t-pays");
  const add = await find(page, "https://github.com/acme/site/pull/41");
  await expect(add).toBeEnabled();
  await expect(page.getByText(/can then happen by/)).toHaveCount(0);
  byItself(artifacts, [["merge", "state", "open"]]);
  await add.click();
  await expect(page.getByText("Your rules let something else happen by itself now. Look at it again.")).toBeVisible();
  await expect(page.getByText("Merge can then happen by itself, by your rule, also right away.")).toBeVisible();
  await expect(add).toBeDisabled();
  await audit(page);
  await page.getByRole("button", { name: "I read what changed" }).click();
  await add.click();
  await expect(page.getByRole("heading", { name: "acme/site#41", exact: true })).toBeVisible();
});

test("the yes to a link of somebody else names the same, and is held back the same", async ({ page, orchard }) => {
  const { artifacts } = orchard.mock;
  byItself(artifacts, [["merge", "state", "open"]]);
  Object.assign(artifacts.get("art-pull").links[0]!, { by: "agent", confirmed: false });
  await orchard.open(PULL);
  const card = page.getByRole("region", { name: "A link that you did not make" });
  await expect(card).toContainText("Merge can then happen by itself, by your rule, also right away.");
  await audit(page);
  byItself(artifacts, [["merge", "state", "open"], ["comment", "state", "open"]]);
  const belongs = card.getByRole("button", { name: "It belongs here" });
  await belongs.click();
  await expect(card).toContainText("Your rules let something else happen by itself now. Look at it again.");
  await expect(card).toContainText("Merge can then happen by itself, by your rule, also right away. Write a comment can then happen by itself, by your rule, also right away.");
  await expect(belongs).toBeDisabled();
  await card.getByRole("button", { name: "I read what changed" }).click();
  await belongs.click();
  await expect(card).toHaveCount(0);
  // The page also tells what was seen, at any time.
  const taps = orchard.sent().filter(({ path }) => path === "/api/links/link-pull");
  expect(taps.at(-1)).toMatchObject({ body: { byItself: [{ action: "merge" }, { action: "comment" }] } });
});

test("the link names each agent and says when the rules need approval again", async ({ page, orchard }) => {
  const { artifacts } = orchard.mock;
  byItself(artifacts, [["merge", "state", "open"], ["comment", "state", "open"]]);
  const { rules } = artifacts.rules("p-site");
  rules[0]!.who = "lead";
  rules[1]!.who = "worker";
  Object.assign(artifacts.get("art-pull").links[0]!, { by: "agent", confirmed: false, confirmEndsYes: true, unlinkEndsYes: true });
  await orchard.open(PULL);
  const card = page.getByRole("region", { name: "A link that you did not make" });
  await expect(card).toContainText("By your rule, the Lead may then do “Merge” without asking you.");
  await expect(card).toContainText("By your rule, the worker may then do “Write a comment” without asking you.");
  await expect(card).toContainText("Confirming changes the rules you approved. They need your approval again.");
  await audit(page);
  await card.getByRole("button", { name: "It belongs here" }).click();
  await expect(card).toHaveCount(0);
  expect(orchard.sent().findLast(({ path }) => path === "/api/links/link-pull")).toMatchObject({
    body: { lead: [{ action: "merge" }], worker: [{ action: "comment" }], endsYes: true },
  });
  await page.getByRole("button", { name: /^More actions for/ }).last().click();
  await page.getByRole("menuitem", { name: "Take off this task" }).click();
  await expect(page.getByText("This changes the rules you approved. They need your approval again.")).toBeVisible();
  await page.getByRole("button", { name: "Take it off", exact: true }).click();
  await expect.poll(() => orchard.sent().findLast(({ path }) => path === "/api/links/link-pull/unlink")).toMatchObject({ body: { endsYes: true } });
});

const at_acme = {
  format: 1, artifactType: "orchard/pull-request", defaults: {},
  places: {
    "github.com/acme/site": { actions: { merge: { title: "Merge with the bot", does: "comment", with: { text: "/merge" }, who: { may: "by_itself", conditions: [{ field: "state", is: "open" }] } } } },
    "github.com/tide/timer": { actions: { close: { who: { may: "by_itself", conditions: [{ field: "state", is: "open" }] } } } },
  },
};

test("what an action made says where it comes from, and waits for the same yes", async ({ page, orchard }) => {
  const { artifacts } = orchard.mock;
  byItself(artifacts, [["merge", "state", "open"]]);
  const link = artifacts.get("art-pull").links[0]!;
  Object.assign(link, { confirmed: false, madeBy: { artifactId: "art-flag", artifact: "who-pays", action: "Open it again" } });
  await orchard.open(PULL);
  const card = page.getByRole("region", { name: "A link that you did not make" });
  await expect(card).toContainText("“Open it again” made this at who-pays, so Orchard linked it. Your rules do not count for it before you say that it belongs here.");
  await expect(card).toContainText("Merge can then happen by itself, by your rule, also right away.");
  await audit(page);
  await card.getByRole("link", { name: "who-pays" }).click();
  await expect(page.getByRole("region", { name: "Artifact overview" }).getByRole("heading", { name: "who-pays" })).toBeVisible();
  await page.goBack();
  await card.getByRole("button", { name: "It belongs here" }).click();
  await expect(card).toHaveCount(0);
  expect(orchard.sent().findLast(({ path }) => path === "/api/links/link-pull")).toMatchObject({ body: { byItself: [{ action: "merge" }] } });
});

test("only what counts where it is stands before the tap, and all of it if the artifact type does not say where", async ({ page, orchard }) => {
  const { artifacts } = orchard.mock;
  artifacts.change(["kinds", "orchard/pull-request", "override"], { text: JSON.stringify(at_acme), after: 0, files: "files-of-pull-request" } as never);
  const own = async (link: string, says: string) => {
    await orchard.open("tasks/t-pays");
    await find(page, link);
    await expect(page.getByText(/can then happen by/)).toHaveText(says);
  };
  await own("https://github.com/tide/timer/pull/41", "Close without a merge can then happen by itself, by your rule, also right away.");
  await audit(page);
  await own("https://github.com/acme/site/pull/41", "Merge with the bot can then happen by itself, by your rule, also right away.");
  artifacts.knowsPlace = false;
  await own("https://github.com/tide/timer/pull/42", "Close without a merge can then happen by itself, by your rule, also right away. Merge with the bot can then happen by itself, by your rule, also right away.");
  await page.getByRole("button", { name: "Add it to this task" }).click();
  await expect(page.getByRole("heading", { name: "tide/timer#42", exact: true })).toBeVisible();
  const added = orchard.sent().findLast(({ path }) => path === "/api/artifacts")!.body as { place?: string };
  expect(added.place).toBeUndefined();
});

test("one whose first reading says another place than the link waits for the owner's word", async ({ page, orchard }) => {
  const { artifacts } = orchard.mock;
  artifacts.change(["kinds", "orchard/pull-request", "override"], { text: JSON.stringify(at_acme), after: 0, files: "files-of-pull-request" } as never);
  artifacts.readAt = "github.com/acme/site";
  await orchard.open("tasks/t-pays");
  const add = await find(page, "https://github.com/acme/old/pull/41");
  await expect(add).toBeEnabled();
  await expect(page.getByText(/can then happen by/)).toHaveCount(0);
  const title = besideTask(page).getByRole("heading", { name: "Add an artifact", exact: true });
  await expect(title).toBeVisible();
  const changed = await title.evaluateHandle((heading) => {
    const name = heading.textContent;
    const names: string[] = [];
    const watch = new MutationObserver(() => {
      if (heading.isConnected && heading.textContent !== name) names.push(heading.textContent);
    });
    watch.observe(heading, { childList: true, characterData: true, subtree: true });
    return () => { watch.disconnect(); return names; };
  });
  await add.click();
  await expect(besideTask(page)).toHaveCount(0);
  expect(await changed.evaluate((names) => names())).toEqual([]);
  await expect(page.getByRole("region", { name: "It is somewhere else now" })).toContainText("It was in github.com/acme/old, and now it is in github.com/acme/site.");
  expect(orchard.sent().findLast(({ path }) => path === "/api/artifacts")).toMatchObject({ body: { place: "github.com/acme/old", byItself: [] } });
  await audit(page);
});

test("before \"This is right\" stands which rules count at the new place, and the tap is for exactly those", async ({ page, orchard }) => {
  const { artifacts } = orchard.mock;
  artifacts.get("art-pull").placeBefore = "github.example/orchard/old";
  byItself(artifacts, [["merge", "state", "open"]]);
  await orchard.open(PULL);
  const moved = page.getByRole("region", { name: "It is somewhere else now" });
  await expect(moved).toContainText("Merge can then happen by itself, by your rule, also right away.");
  await audit(page);
  byItself(artifacts, [["merge", "state", "open"], ["comment", "state", "open"]]);
  const right = moved.getByRole("button", { name: "This is right" });
  await right.click();
  await expect(moved).toContainText("Your rules let something else happen by itself now. Look at it again.");
  await expect(moved).toContainText("Merge can then happen by itself, by your rule, also right away. Write a comment can then happen by itself, by your rule, also right away.");
  expect(artifacts.get("art-pull").placeBefore).toBeDefined();
  await moved.getByRole("button", { name: "I read what changed" }).click();
  await right.click();
  await expect(moved).toHaveCount(0);
  const taps = orchard.sent().filter(({ path }) => path === "/api/artifacts/art-pull/place");
  expect(taps.at(-1)).toMatchObject({ body: { place: PLACE, byItself: [{ action: "merge" }, { action: "comment" }] } });
});

test("a pull request says in one line what it waits for, with its checks and reviewers in the same frame, and each fact once", async ({ page, orchard }) => {
  await orchard.open(PULL);
  const overview = page.getByRole("region", { name: "Artifact overview" });
  await expect(overview.getByRole("status")).toHaveText("Open1 check running · Waiting for jonas's approval · 2 open conversations.");
  await expect(page.getByRole("region", { name: "Since you last looked" })).toContainText("Somebody wrote about a line");
  const checks = overview.getByRole("region", { name: "Checks" });
  await expect(checks.getByRole("listitem")).toHaveCount(4);
  const reviewers = overview.getByRole("region", { name: "Reviewers" });
  await expect(reviewers).toContainText("miraApproved");
  await expect(reviewers).toContainText("jonasWaiting for review");
  // It is not what helps next, so the merge is in the menu.
  await expect(overview.getByRole("button", { name: "Merge…", exact: true })).toHaveCount(0);
  await overview.getByRole("button", { name: /^More actions for / }).click();
  await expect(page.getByRole("menuitem", { name: "Merge…", exact: true })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByLabel("How it is now")).toHaveCount(0);
  await audit(page);
  // On a wide screen the task beside it has some of its own.
  await page.getByText("Details", { exact: true }).last().click();
  await expect(page.getByLabel("How it is now")).toContainText("Can it be merged");
});

test("a flag has its share in one line, and one next action", async ({ page, orchard }) => {
  const flag = orchard.mock.artifacts.get("art-flag");
  flag.fields.find((field) => field.name === "variant_shares")!.value = JSON.stringify({ new: 15, classic: null });
  await orchard.open(FLAG);
  const overview = page.getByRole("region", { name: "Artifact overview" });
  await expect(overview.getByRole("status")).toHaveText("15% live · up from 5%");
  await expect(overview.getByRole("button", { name: "Switch the flag…" })).toBeVisible();
  await expect(page.getByLabel("How it is now")).not.toContainText("Share that gets");
  await expect(page.getByLabel("How it is now")).not.toContainText("Share by variant");
  await expect(overview).not.toContainText('"classic":null');
});

test("the place in the head of an artifact ends a line only behind a slash", async ({ page, orchard }) => {
  const pull = orchard.mock.artifacts.all.get("art-pull")!;
  pull.place = "github.com/ridgelinefitness/orchard";
  await orchard.open(PULL);
  const place = page.getByRole("region", { name: "Artifact overview" }).getByText(pull.place);
  // Most are too short for all of it, so it has to end a line somewhere.
  for (const width of test.info().project.name === "phone" ? [320, 340, 360, 390, 412] : [1280]) {
    await page.setViewportSize({ width, height: 740 });
    const parts = await place.evaluate((el) => [...el.childNodes].filter((one) => one instanceof Text).map((one) => {
      const range = document.createRange();
      range.selectNodeContents(one);
      return [one.data, range.getClientRects().length];
    }));
    expect(parts, String(width)).toEqual([["github.com/", 1], ["ridgelinefitness/", 1], ["orchard", 1]]);
  }
});

test("a prepared answer that needs a warning gets the whole question, not one tap", async ({ page, orchard }) => {
  const answer = orchard.mock.artifacts.kind("orchard/pull-request").actions.find(({ name }) => name === "answer")!;
  answer.canBeUndone = false;
  answer.unsure = "Nobody knows for sure where this is.";
  await orchard.open(PULL);
  const draft = page.getByRole("region", { name: "The worker wants to: Answer a comment on a line" });
  await expect(draft.getByRole("button", { name: "Send reply" })).toHaveCount(0);
  await draft.getByRole("button", { name: "Change or send…" }).click();
  await expect(question(page)).toContainText("Nobody knows for sure where this is.");
  await expect(question(page)).toContainText("Others see it. It cannot be undone.");
  expect(orchard.sent()).toEqual([]);
});

test("what an artifact type's program hands in with another shape breaks nothing", async ({ page, orchard }) => {
  orchard.mock.artifacts.files.set("orchard/pull-request", panel(READY));
  orchard.mock.artifacts.get("art-pull").data = JSON.stringify({ checks: [null, 7, { name: "<img src=x>", state: "failed", required: true }], reviews: "none", awaited: [{}], unapproved: [3], cut: [] });
  await orchard.open(PULL);
  const checks = page.getByRole("region", { name: "Checks" });
  await expect(checks.getByRole("listitem")).toHaveCount(1);
  await expect(checks).toContainText("<img src=x>");
  await expect(checks.locator("img")).toHaveCount(0);
});

test("an artifact type is readable without JSON, edits an action in the panel, and resets to Orchard's version", async ({ page, orchard }) => {
  await orchard.open("artifact-types");
  await expect(page.getByRole("heading", { level: 1, name: "Artifact types" })).toBeVisible();
  await page.getByRole("link", { name: /Pull request/ }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Pull request" })).toBeVisible();
  // No JSON is shown until "Show the file" is opened.
  await expect(page.getByLabel("The whole text")).toHaveCount(0);
  await expect(page.getByRole("heading", { name: "What can be done" })).toBeVisible();
  await expect(page.getByRole("heading", { name: "Facts it reads" })).toBeVisible();
  await audit(page);

  // Edit an action in the right panel without touching JSON; preview runs before Save is enabled.
  await page.getByRole("link", { name: "Write a comment" }).click();
  const panel = (page.viewportSize()?.width ?? 0) >= 960 ? page.getByRole("complementary", { name: "Action" }) : page.locator("#main");
  await expect(panel.getByRole("button", { name: "Save" })).toBeDisabled();
  await panel.getByRole("button", { name: /^Who may:/ }).click();
  await tapRow(page.getByRole("menuitemradio", { name: "You and the Lead" }));
  await expect(panel.getByRole("region", { name: "What would change" })).toContainText("The Lead may do “Write a comment” everywhere");
  await panel.getByRole("button", { name: "Save" }).click();
  await expect(page.getByRole("heading", { name: "Different from Orchard’s version" })).toBeVisible();
  await expect(page.getByRole("link", { name: "You and the Lead" })).toBeVisible();
  await audit(page);

  // One tap back to Orchard's original version (still waits for Host preview and confirmation).
  await page.getByRole("button", { name: "Back to original" }).first().click();
  await page.getByRole("button", { name: "Take all of it away…" }).click();
  await expect(page.getByRole("region", { name: "What would change" })).toContainText("Then “Pull request” is as it came.");
  await page.getByRole("button", { name: "Confirm reset" }).click();
  await expect(page.getByRole("heading", { name: "Different from Orchard’s version" })).toHaveCount(0);
});

/** The form of an action, beside its type or in place of it. */
const formOf = (page: Page) => ((page.viewportSize()?.width ?? 0) >= 960 ? page.getByRole("complementary", { name: "Action" }) : page.locator("#main"));

test("what stands in for an action says what it really does, and the form keeps what it does not show", async ({ page, orchard }) => {
  const { artifacts } = orchard.mock;
  const merge = { title: "Merge with the bot", does: "comment", with: { text: "/merge" }, later: { part: "acme/merge", minutes: 30 }, who: { may: "lead", conditions: [{ field: "state", is: "open" }] } };
  const there = { actions: { comment: { with: { text: "/ci go" } } } };
  const mine = { format: 1, artifactType: "orchard/pull-request", defaults: { actions: { merge, close: { hide: true } } }, places: { [PLACE]: there } };
  const write = (text: object, after: number) => artifacts.change(["kinds", "orchard/pull-request", "override"], { text: JSON.stringify(text), after, files: "files-of-pull-request" } as never);
  write(mine, 0);
  await orchard.open("artifact-types/orchard%2Fpull-request");
  const row = page.getByRole("listitem").filter({ has: page.getByRole("link", { name: "Merge with the bot" }) });
  await expect(row).toContainText("Adds a comment that everybody there can read.");
  await expect(row).toContainText("Text: /merge");
  await expect(row).not.toContainText("Takes its changes into the target branch");

  await row.getByRole("link", { name: "Merge with the bot" }).click();
  const form = formOf(page);
  await expect(form).toContainText("The Lead may do “Merge with the bot” everywhere without asking you");
  await form.getByLabel("Name").fill("Merge by comment");
  await form.getByRole("button", { name: /^Who may:/ }).click();
  await tapRow(page.getByRole("menuitemradio", { name: "You and the worker" }));
  await expect(form.getByRole("region", { name: "What would change" })).toContainText("The worker of a linked task may do “Merge by comment”");
  await audit(page);
  const overrides = () => orchard.sent().filter(({ path }) => path.endsWith("/override"));

  // Somebody changes it in another window. What stood in this form is no yes to that.
  const theirs = { ...mine, defaults: { actions: { merge, close: { hide: true }, make_ready: { title: "Show it" } } } };
  write(theirs, artifacts.kind("orchard/pull-request").override!.number);
  await expect(form.getByText("changed after you began here")).toBeVisible();
  await expect(form.getByRole("button", { name: "Save" })).toHaveCount(0);
  expect(overrides()).toHaveLength(0);
  await form.getByRole("button", { name: "Go on with what I changed" }).click();
  await form.getByRole("button", { name: "Save" }).click();
  await expect.poll(() => overrides().length).toBe(1);
  const sent = (at: number) => JSON.parse((overrides().at(at)!.body as { text: string }).text) as object;
  expect(sent(-1)).toEqual({ ...theirs, defaults: { actions: { ...theirs.defaults.actions, merge: { ...merge, title: "Merge by comment", who: { ...merge.who, may: "worker" } } } } });

  // Back to original takes away this action, and nothing beside it.
  const mergeRow = page.getByRole("listitem").filter({ has: page.getByRole("link", { name: "Merge by comment" }) });
  await mergeRow.getByRole("button", { name: "Back to original" }).click();
  const reset = page.getByRole("region", { name: "Reset to Orchard’s version" });
  await expect(reset).toBeFocused();
  await reset.getByRole("button", { name: "See what would change" }).click();
  await reset.getByRole("button", { name: "Confirm reset" }).click();
  await expect.poll(() => overrides().length).toBe(2);
  expect(sent(-1)).toEqual({ ...theirs, defaults: { actions: { close: { hide: true }, make_ready: { title: "Show it" } } } });
});

test("a place says that somebody else may there, and can be made stricter than everywhere", async ({ page, orchard }) => {
  orchard.mock.artifacts.change(["kinds", "orchard/pull-request", "override"], { text: JSON.stringify({ format: 1, artifactType: "orchard/pull-request", defaults: { actions: { comment: { who: { may: "lead" } } } }, places: { [PLACE]: { actions: { close: { hide: true } } } } }), after: 0, files: "files-of-pull-request" } as never);
  await orchard.open("artifact-types/orchard%2Fpull-request");
  await page.getByRole("link", { name: "Write a comment" }).click();
  const form = formOf(page);
  await expect(form).toContainText("With “Write a comment” an agent can also give orders to bots that listen there.");
  await form.getByRole("button", { name: /^For:/ }).click();
  await tapRow(page.getByRole("menuitemradio", { name: PLACE }));
  await expect(form.getByRole("button", { name: "Who may: As everywhere (You and the Lead)" })).toBeVisible();
  await form.getByRole("button", { name: /^Who may:/ }).click();
  await tapRow(page.getByRole("menuitemradio", { name: "Only you" }));
  await form.getByRole("button", { name: "Save" }).click();
  await expect.poll(() => orchard.sent().filter(({ path }) => path.endsWith("/override")).length).toBe(1);
  expect(JSON.parse((orchard.sent().findLast(({ path }) => path.endsWith("/override"))!.body as { text: string }).text)).toMatchObject({ defaults: { actions: { comment: { who: { may: "lead" } } } }, places: { [PLACE]: { actions: { comment: { who: { may: "owner" } }, close: { hide: true } } } } });
});

for (const colorScheme of ["light", "dark"] as const) {
  test(`a deployment says whether it contains the change of this task, in ${colorScheme}`, async ({ page, orchard }) => {
    await page.emulateMedia({ colorScheme });
    if (test.info().project.name === "phone") await page.setViewportSize({ width: 390, height: 844 });
    const place = orchard.mock.artifacts.deploys();
    const [mine] = place.contains;
    // The merge of another task is none of this one's business.
    place.contains.push({ ...mine!, taskId: "t-index", version: "0".repeat(40), is: "no", says: "Of another task." });
    await orchard.open("tasks/t-pays?panel=artifact.t-pays.art-place");
    const said = page.getByRole("region", { name: "Does it contain this change?" });
    await expect(said.getByRole("listitem")).toHaveCount(1);
    await expect(said).toContainText("Yes");
    await expect(said).toContainText("Deployment 9002 with commit 4e2a8c1 is there, and its history has this change.");
    await expect(page.getByRole("region", { name: "Since you last looked" })).toContainText("It contains the change of this task now");
    await expect(page.getByText("Deployment (2)", { exact: true })).toBeVisible();
    await audit(page);
    expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBe(0);
    const change = said.getByRole("link", { name: "Open the change 9f31c2e outside" });
    await expect(change).toHaveAttribute("href", mine!.link!);
    await expect(change).toHaveAttribute("rel", "noopener noreferrer");
    await expect(said).toContainText(mine!.link!);

    Object.assign(mine!, { is: "cannot_tell", says: "The last look could not read it. The last answer was yes." });
    Object.assign(place, { state: "unknown", why: "GitHub does not show this place any more.", whySince: new Date().toISOString() });
    orchard.mock.artifacts.changed(place);
    await expect(said).toContainText("Cannot tell");
    await expect(said).not.toContainText("Yes");
    await audit(page);

    Object.assign(mine!, { is: "no", says: `Its history does not have this change: ${"x".repeat(200)} <b>really</b>` });
    delete mine!.link;
    orchard.mock.artifacts.changed(place);
    await expect(said.getByRole("listitem")).toContainText(/^✕No9f31c2e/);
    await expect(said.getByRole("button")).toHaveCount(0);
    await expect(said).toContainText("<b>really</b>");
    expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBe(0);

    place.contains.shift();
    orchard.mock.artifacts.changed(place);
    await expect(said).toContainText("Nothing of this task is merged yet.");
  });
}

test("only a type that can tell it says what it contains", async ({ page, orchard }) => {
  await orchard.open(FLAG);
  await expect(page.getByRole("region", { name: "Artifact overview" })).toBeVisible();
  await expect(page.getByRole("region", { name: "Does it contain this change?" })).toHaveCount(0);
});

test("access for this task waits for the answer and stays with one link", async ({ page, orchard }) => {
  const pull = orchard.mock.artifacts.get("art-pull");
  const first = pull.links[0]!;
  first.access = { shown: "first", comment: false, change: false };
  const second = { ...first, id: "another-link", taskId: "another-task", access: { shown: "second", comment: false, change: false } };
  pull.links.push(second);
  const path = `/api/links/${first.id}/access`;
  const hold = holdRequest(orchard.mock, "POST", path);
  await orchard.open(PULL);
  const controls = page.getByRole("region", { name: "Access for this task" });
  const comment = controls.getByRole("checkbox", { name: "Comment" });
  const change = controls.getByRole("checkbox", { name: "Change" });
  await expect(controls.getByRole("checkbox")).toHaveCount(2);
  await expect(controls.getByText("A comment can also start a bot that listens to it.")).toBeVisible();
  await expect(comment).not.toBeChecked();
  await expect(change).not.toBeChecked();
  await comment.click();
  await hold.asked;
  await expect(comment).not.toBeChecked();
  hold.release();
  await expect(comment).toBeChecked();
  await expect(change).not.toBeChecked();
  expect(second.access.comment).toBe(false);
  expect(orchard.sent().find((one) => one.path === path)?.body).toMatchObject({ number: 1, shown: "first", action: "comment", allow: true });
  await controls.getByRole("button", { name: "I read what changed" }).first().click();
  await comment.click();
  await expect(comment).not.toBeChecked();
  await audit(page);
});

test("one question lists earlier publications and leaves out a changed link", async ({ page, orchard }) => {
  const { mock } = orchard;
  mock.earlierPublications = ["Show the bill", "Try the new menu", "Add delivery"].map((task, i) => ({
    linkId: `link-${i}`, artifactId: `a-${i}`, taskId: `t-${i}`, task, title: `Pull request #${i + 7}`, comment: i !== 1, change: i !== 0, shown: `was-${i}`,
  }));
  const hold = holdRequest(mock, "POST", "/api/links/earlier");
  await orchard.open("");
  const list = page.getByRole("region", { name: "Let these go on by themselves as before?" });
  await expect(list.getByRole("checkbox")).toHaveCount(3);
  await expect(list.getByText("A comment can also start a bot that listens to it.")).toBeVisible();
  await list.getByRole("checkbox", { name: "Try the new menu" }).uncheck();
  await list.getByRole("button", { name: "Let them go on" }).click();
  await hold.asked;
  mock.earlierPublications[2]!.shown = "changed";
  hold.release();
  await expect(page.getByText(/Changed or closed, left out: Pull request #9/).first()).toBeVisible();
  const body = orchard.sent().find(({ path }) => path === "/api/links/earlier")?.body;
  expect(body).toMatchObject({ links: [
    { linkId: "link-0", shown: "was-0", allow: true },
    { linkId: "link-1", shown: "was-1", allow: false },
    { linkId: "link-2", shown: "was-2", allow: true },
  ] });
});

test("one question lists earlier publications even when the owner leaves them all off", async ({ page, orchard }) => {
  orchard.mock.earlierPublications = [{
    linkId: "last", artifactId: "a", taskId: "t", task: "Try the new menu", title: "Pull request #8", comment: true, change: false, shown: "was",
  }];
  await orchard.open("");
  const list = page.getByRole("region", { name: "Let these go on by themselves as before?" });
  await list.getByRole("checkbox").uncheck();
  await list.getByRole("button", { name: "Leave them off" }).click();
  await expect(list).toHaveCount(0);
  expect(orchard.sent().find(({ path }) => path === "/api/links/earlier")?.body).toMatchObject({
    links: [{ linkId: "last", shown: "was", allow: false }],
  });
});

test("a new choice can only be saved with its own rule preview", async ({ page, orchard }) => {
  await orchard.open(PULL);
  await openActions(page);
  await page.getByRole("button", { name: "Let somebody else: Merge", exact: true }).click();
  const ask = question(page);
  const preview = ask.getByLabel("The whole rule");
  await expect(preview).toContainText("waits for you each time");
  const held = orchard.mock.holdChange();
  await ask.getByRole("radio", { name: /Lead/ }).check();
  await held.asked;
  const save = ask.getByRole("button", { name: "Let this happen" });
  await expect(save).toBeDisabled();
  await expect(preview).not.toContainText("waits for you");
  orchard.mock.loseAnswers = true;
  await ask.getByRole("radio", { name: "By itself" }).check();
  const retry = preview.getByRole("button", { name: "Read again" });
  await expect(retry).toBeVisible();
  held.release();
  await expect(save).toBeDisabled();
  orchard.mock.loseAnswers = false;
  await retry.click();
  await expect(preview).toContainText("Orchard does “Merge” by itself");
  await expect(save).toBeEnabled();
  expect(orchard.sent().filter(({ path }) => path.endsWith("/rules"))).toHaveLength(0);
});

test("the flag panel distinguishes the rule from its default", async ({ page, orchard }) => {
  const flag = orchard.mock.artifacts.get("art-flag");
  flag.fields.find((field) => field.name === "percent")!.value = 100;
  flag.data = JSON.stringify({ variants: { new: true, classic: false }, shares: [["new", 100], ["classic", 0]], targeting: { fractional: [{ var: "email" }, ["new", 100], ["classic", 0]] } });
  await orchard.open(FLAG);
  const panel = panelOf(page, "orchard/flag-file").locator("body");
  await expect(panel).toContainText("If the rule gives no answer, people get “classic”.");
  await expect(panel).not.toContainText("Everybody gets");
});
