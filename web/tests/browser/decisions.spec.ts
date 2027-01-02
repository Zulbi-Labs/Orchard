// Guards tap, rights, data: each yes counts for what was on screen, and once
import type { Locator, Page } from "@playwright/test";
import type { Orchard } from "./orchard.ts";
import { STOPPED } from "../../mock/server.ts";
import { useRepository, audit, beside, chosen, dock, doing, expect, holdRequest, more, NOTHING_SENT, picker, presses, reads, rested, sidebar, slowly, standing, startLater, takes, tapRow, tapsBeside, test, UNCLEAR, withoutAccounts } from "./orchard.ts";

// What the owner read is what gets sent. In every case here something changes between reading a
// decision and finishing the tap.

const wide = () => test.info().project.name === "desktop";

/** Presses, lets something happen, then lets go. */
const press = {
  mouse: async (page: Page, button: Locator, meanwhile: () => Promise<void>) => {
    await button.scrollIntoViewIfNeeded();
    // The bar comes with the page and rests a moment, which would refuse the tap for another reason than the one tried here.
    await rested(button);
    await expect(button).not.toHaveAttribute("data-moved");
    const box = (await button.boundingBox())!;
    await page.mouse.move(box.x + 20, box.y + box.height / 2);
    await page.mouse.down();
    await meanwhile();
    // The page may have moved, so let go exactly where the button is now.
    const now = (await button.count()) ? await button.boundingBox() : null;
    if (now) await page.mouse.move(now.x + 20, now.y + now.height / 2);
    await page.mouse.up();
  },
  keyboard: async (page: Page, button: Locator, meanwhile: () => Promise<void>) => {
    await button.focus();
    await page.keyboard.down("Space");
    await meanwhile();
    await page.keyboard.up("Space");
  },
};

interface Case {
  at: string;
  before?: (o: Orchard) => void;
  /** What the owner does first, such as choosing an account. */
  ready?: (page: Page) => Promise<void>;
  button: string | RegExp;
  change: (o: Orchard) => void;
  /** Where the notice is, if another decision on the page rests on the same facts. */
  within?: (page: Page) => Locator;
  /** What the page must name. */
  says: RegExp;
  /** The button after the change, if it is called something else, and what has to be done again. */
  then?: { ready?: (page: Page) => Promise<void>; button?: string | RegExp };
  sends: Record<string, unknown>;
}

const approveAgain = (o: Orchard, id: string) => {
  const task = o.mock.task(id);
  o.mock.addRevision(task, task.design.latest.text + "\nOne more line.", "Drew");
  delete task.design.edit;
  o.mock.approvedAgain(task, task.design.latest.number);
};
const pick = (name: RegExp) => async (page: Page) => void await takes(page, name);
const answers = (name: RegExp) => async (page: Page) => page.getByRole("article").getByRole("radio", { name }).check();
const passing = (o: Orchard) => o.mock.phase("t-late-build")[0].checks.forEach((c) => (c.state = "pass"));
const later = async (page: Page) => void await startLater(page);
const noteFor = async (page: Page) => (await more(page, "Leave a note for the worker…")).getByLabel("Note", { exact: true }).fill("Look at Continue too.");
const reopens = async (page: Page) => (await more(page, "Reopen Build…")).getByLabel("What should change?").fill("Add the new journey.");
const askLead = (page: Page) => page.getByText("Ask the Lead instead").click();
const accept = (page: Page) => dock(page).getByRole("button", { name: /^Accept/ });
const newResult = (o: Orchard) => o.mock.finish(...o.mock.phase("t-late-build"));
const commit = (o: Orchard) => o.mock.phase("t-late-build")[0].save!.commit;

/** The Lead of the Engineering pack ran on the owner's own logins and was stopped. */
const leadWasStopped = (o: Orchard) => {
  const at = "2026-12-21T09:00:00Z";
  Object.assign(o.mock.project("prj-pack").lead!, {
    status: "stopped",
    run: { generation: 3, accountId: "acc-claude", ownLogins: true, startedAt: at, endedAt: at, ending: "stopped", detail: "You stopped it.", publication: 1, revision: 1 },
  });
};

/** Another window changed the base branch of the project, or its branch outside. */
const startsElsewhere = (o: Orchard) => (o.mock.project("prj-orchard").startsFrom = "elsewhere");

const note = (text: string) => ({ id: "m-new", kind: "note" as const, text, at: "2026-12-21T09:00:00Z" });

test("a start says why nobody knows where it begins", async ({ page, orchard }) => {
  const [phase] = orchard.mock.phase("t-logs-build");
  delete phase.baseCommit;
  phase.baseProblem = "Each has commits that the other has not.";
  await orchard.open("tasks/t-logs");
  const begin = page.getByRole("region", { name: /^Start/ });
  await expect(begin).toContainText("Each has commits that the other has not.");
  await expect(dock(page).getByRole("button", { name: /^Start/ })).toHaveAccessibleDescription("Not possible yet. The reason is above.");
});

const CASES: Record<string, Case> = {
  start: {
    at: "tasks/t-logs", ready: pick(/Codex/), button: "Start with Codex",
    change: (o) => approveAgain(o, "t-logs"), says: /brief.*r1.*r2/, sends: { publication: 2, generation: 0 },
  },
  "start, when the price changes": {
    at: "tasks/t-logs", ready: pick(/Codex/), button: "Start with Codex",
    change: (o) => (o.mock.world.accounts[0]!.pays = "Your own card. Each run costs money."), says: /Codex/, sends: { accountId: "acc-codex" },
  },
  "start, when another person signs in to the tool": {
    at: "tasks/t-logs", ready: pick(/Claude Code/), button: "Start with Claude Code",
    change: (o) => (o.mock.world.accounts.find((a) => a.id === "acc-claude")!.signedIn = "somebody-2"),
    says: /who is signed in to Claude Code/, sends: { accountId: "acc-claude", signedIn: "somebody-2" },
  },
  "start, when it would start from another commit": {
    at: "tasks/t-logs", ready: pick(/Codex/), button: "Start with Codex",
    change: (o) => (o.mock.phase("t-logs-build")[0].baseCommit = "bbbbbbb12345"), says: /commit.*a4576e1.*bbbbbbb/, sends: { baseCommit: "bbbbbbb12345" },
  },
  "start, when an earlier result was replaced by one with the same commit": {
    at: "tasks/t-pays?phase=t-pays-review",
    before: (o) => {
      const [phase] = o.mock.phase("t-pays-review");
      phase.status = "ready";
      delete phase.run;
    },
    button: "Start with Codex",
    change: (o) => Object.assign(o.mock.phase("t-pays-build")[0].result!, { id: "res-again", summary: "Another finding" }),
    says: /Build has another result/, sends: { earlier: ["res-again"] },
  },
  "approve, when a question it closes changes": {
    at: "tasks/t-replay?show=design", ready: later, button: "Approve, start later",
    change: (o) => (o.mock.request("req-point")[0].version = 2), within: dock, says: /questions/, sends: { closes: [{ id: "req-point", version: 2 }] },
  },
  "accept, when a check ran again with the same result": {
    at: "tasks/t-late", before: passing, button: /^Accept/,
    change: (o) => (o.mock.phase("t-late-build")[0].checks[0]!.attempt = 2), says: /Repository checks \(ran again, passed\)/,
    sends: { checks: [{ name: "Repository checks", state: "pass", attempt: 2 }, { name: "Recovery journey", state: "pass", attempt: 1 }] },
  },
  "reopen, when a later phase was accepted": {
    at: "tasks/t-index?phase=t-index-build",
    ready: reopens,
    button: "Reopen Build", change: (o) => (o.mock.phase("t-index-review")[0].result!.id = "res-later"), says: /undoes/, sends: { undoes: ["res-later"] },
  },
  "leave a note, when a result arrives": {
    at: "tasks/t-pays?phase=t-pays-review",
    ready: noteFor,
    button: "Leave this note", change: (o) => o.mock.finish(...o.mock.phase("t-pays-review")), says: /result/, sends: { text: "Look at Continue too." },
  },
  continue: {
    at: "tasks/t-drafts", button: "Continue with Codex",
    change: (o) => {
      const [phase] = o.mock.phase("t-drafts-build");
      phase.history.push(structuredClone(phase.run!));
      phase.run!.generation++;
      phase.run!.setAside!.ref += "2";
      Object.assign(phase.save!, { number: 3, commit: "121212123456" });
    },
    says: /worker.*save 2.*save 3.*set aside/i,
    sends: { generation: 2, save: 3, setAside: "refs/orchard/aside/t-drafts-build/12" },
  },
  stop: {
    at: "tasks/t-pays", button: "Stop",
    change: (o) => o.mock.phase("t-pays-review")[0].run!.generation++, says: /worker/, sends: { generation: 2 },
  },
  approve: {
    at: "tasks/t-replay?show=design", ready: later, button: "Approve, start later",
    change: (o) => {
      const task = o.mock.task("t-replay");
      Object.assign(task.requests[0]!, { id: "req-other", ask: "Should we stop when the network fails?" });
      task.design.edit!.closes = ["req-other"];
    },
    says: /questions/, sends: { revision: 4, publication: 1, closes: [{ id: "req-other", version: 1 }] },
  },
  answer: {
    at: "tasks/t-aside", ready: answers(/For 30 days/), button: "Answer and continue",
    // The same option IDs, so only the version tells the wordings apart.
    change: (o) => Object.assign(o.mock.request("req-keep")[0], { version: 3, ask: "Delete the kept edits now?" }),
    says: /question/, then: { ready: answers(/For 30 days/) }, sends: { version: 3, responseId: "keep-2b" },
  },
  "approve and start, when the project starts from another branch": {
    at: "tasks/t-guide?show=design", ready: pick(/Codex/), button: "Approve and start",
    change: startsElsewhere, says: /branches that work in this project starts from/, sends: { startsItself: { accountId: "acc-codex", startsFrom: "elsewhere" } },
  },
  "answer, when the project starts from another branch": {
    at: "tasks/t-aside", ready: answers(/For 30 days/), button: "Answer and continue",
    change: startsElsewhere, says: /branches that work in this project starts from/, sends: { continues: { accountId: "acc-codex", startsFrom: "elsewhere" } },
  },
  "ask for changes, when the project starts from another branch": {
    at: "tasks/t-late",
    ready: async (page) => {
      await dock(page).getByRole("button", { name: "Ask for changes" }).click();
      await page.getByLabel("What should change?").fill("Fix the first typo.");
    },
    button: "Ask for changes", change: startsElsewhere, within: dock, says: /branches that work in this project starts from/,
    sends: { decision: "send_back", continues: { startsFrom: "elsewhere" } },
  },
  "ask the Lead": {
    at: "tasks/t-council", ready: askLead, button: "Ask the Lead",
    change: (o) => (o.mock.project("prj-pack").lead!.accountId = "acc-codex"), says: /Claude Code.*Codex/, sends: { version: 1, accountId: "acc-codex", generation: 0 },
  },
  "take over": {
    at: "tasks/t-names", button: "Answer it myself",
    change: (o) => Object.assign(o.mock.request("req-cut")[0], { version: 2, ask: "Where should a long title be cut?" }), says: /question/, sends: { version: 2 },
  },
  accept: {
    at: "tasks/t-late", before: passing, button: /^Accept/, change: newResult, within: dock, says: /result/, sends: { decision: "accept" },
  },
  "accept, when it turns out that somebody wrote to the agent": {
    at: "tasks/t-late", before: (o) => {
      passing(o);
      o.mock.phase("t-late-build")[0].result!.steered = { word: "unknown", products: ["Omnigent"], plugins: ["omnigent"] };
    }, button: /^Accept/,
    change: (o) => (o.mock.phase("t-late-build")[0].result!.steered = { word: "yes", products: ["Omnigent"], plugins: ["omnigent"] }),
    says: /whether somebody also wrote to this agent/, sends: { decision: "accept" },
  },
  "accept, when a check changes": {
    at: "tasks/t-late", before: passing, button: /^Accept/,
    change: (o) => (o.mock.phase("t-late-build")[0].checks[0]!.state = "unknown"), says: /Repository checks/,
    then: { ready: (page) => page.getByRole("button", { name: /^Accept/ }).click(), button: /despite the checks$/ },
    sends: { despiteChecks: true, checks: [{ name: "Repository checks", state: "unknown", attempt: 1 }, { name: "Recovery journey", state: "pass", attempt: 1 }] },
  },
  "accept despite the checks": {
    at: "tasks/t-late", ready: (page) => page.getByRole("button", { name: /^Accept/ }).click(), button: /despite the checks$/,
    change: (o) => {
      const [a, b] = o.mock.phase("t-late-build")[0].checks;
      a!.state = "fail";
      b!.state = "pass";
    },
    says: /Repository checks.*failed.*Recovery journey.*passed/i,
    then: { ready: (page) => page.getByRole("button", { name: /^Accept/ }).click(), button: /despite the checks$/ },
    sends: { despiteChecks: true, checks: [{ name: "Repository checks", state: "fail", attempt: 1 }, { name: "Recovery journey", state: "pass", attempt: 1 }] },
  },
  "send back": {
    at: "tasks/t-late",
    ready: async (page) => {
      await dock(page).getByRole("button", { name: "Ask for changes" }).click();
      await page.getByLabel("What should change?").fill("Fix the first typo.");
    },
    button: "Ask for changes", change: newResult, within: dock, says: /result/,
    then: {
      ready: async (page) => {
        await dock(page).getByRole("button", { name: "Ask for changes" }).click();
        await expect(page.getByLabel("What should change?")).toHaveValue("");
        await expect(page.getByText("Fix the first typo.")).toBeVisible();
        await page.getByRole("button", { name: "Use it here" }).click();
      },
    },
    sends: { decision: "send_back", note: "Fix the first typo.", continues: { accountId: "acc-codex", plan: 0 } },
  },
  reopen: {
    at: "tasks/t-index?phase=t-index-build",
    ready: reopens,
    button: "Reopen Build", change: (o) => (o.mock.phase("t-index-build")[0].result!.id = "res-other"), says: /result/,
    then: { ready: (page) => page.getByRole("button", { name: "Use it here" }).click() }, sends: { resultId: "res-other" },
  },
  "run the checks": {
    at: "tasks/t-late?show=checks", button: "Run the checks again", change: newResult, within: (page) => page.locator("section", { has: page.getByRole("heading", { name: "Must pass" }) }), says: /save/, sends: {},
  },
  "leave a note": {
    at: "tasks/t-pays?phase=t-pays-review",
    ready: noteFor,
    button: "Leave this note", change: (o) => approveAgain(o, "t-pays"), says: /brief.*r1.*r2/,
    then: { ready: (page) => page.getByRole("button", { name: "Use it here" }).click() }, sends: { publication: 2 },
  },
  "start, when a message arrives": {
    at: "tasks/t-logs", ready: pick(/Codex/), button: "Start with Codex",
    change: (o) => o.mock.phase("t-logs-build")[0].waiting.push(note("Start with the newest lines.")), says: /what the next worker is told/,
    sends: { waiting: ["m-new"] },
  },
  "continue, when a message arrives": {
    at: "tasks/t-drafts", button: "Continue with Codex",
    change: (o) => o.mock.phase("t-drafts-build")[0].waiting.push(note("Leave the drafts alone.")), says: /what the next worker is told/,
    sends: { generation: 1, waiting: ["m-new"] },
  },
  "approve, when it would stop a worker": {
    at: "tasks/t-replay?show=design", ready: later, button: "Approve, start later",
    change: (o) => {
      const [phase] = o.mock.phase("t-replay-build");
      phase.status = "working";
      phase.run!.generation = 9;
    },
    within: dock, says: /work that this stops/, sends: { stops: [{ phaseId: "t-replay-build", generation: 9 }], outdates: [] },
  },
  "approve, when a result arrives": {
    at: "tasks/t-replay?show=design", ready: later, button: "Approve, start later",
    change: (o) => o.mock.finish(...o.mock.phase("t-replay-build")),
    within: dock, says: /results that this makes outdated/, sends: { stops: [] },
  },
  "reopen, when a later phase saves": {
    at: "tasks/t-index?phase=t-index-build",
    ready: reopens,
    button: "Reopen Build",
    change: (o) => (o.mock.phase("t-index-review")[0].save = { number: 7, commit: "777777712345", note: "More", at: "2026-12-21T09:00:00Z" }),
    says: /saves that no longer count/, sends: { closes: [], saves: [{ phaseId: "t-index-review", number: 7 }] },
  },
  "ask the Lead, when another question waits for it": {
    at: "tasks/t-council", ready: askLead, button: "Ask the Lead",
    change: (o) => o.mock.project("prj-pack").lead!.waiting.push({ ...note("Where do tests live?"), kind: "question" }), says: /other questions/,
    sends: { working: false, waiting: ["m-new"] },
  },
  "ask the Lead, when it begins to work": {
    at: "tasks/t-council", ready: askLead, button: "Ask the Lead",
    change: (o) => {
      const at = "2026-12-21T09:00:00Z";
      Object.assign(o.mock.project("prj-pack").lead!, { status: "working", run: { generation: 1, accountId: "acc-claude", startedAt: at, publication: 1, revision: 1 } });
    },
    says: /whether the Lead is at work/, sends: { working: true, generation: 1 },
  },
  "stop the Lead": {
    at: "projects/prj-orchard/settings/lead", button: "Stop", change: (o) => o.mock.project("prj-orchard").lead!.run!.generation++, says: /run/, sends: { generation: 5 },
  },
  "turn a Lead off, when it begins to work": {
    at: "projects/prj-pack/settings/lead", ready: async (page) => {
      await page.getByRole("button", { name: "Change the Lead" }).click();
      await takes(page, /^Nobody/);
    },
    button: "Save without a Lead",
    change: (o) => {
      const at = "2026-12-21T09:00:00Z";
      Object.assign(o.mock.project("prj-pack").lead!, { status: "working", run: { generation: 1, accountId: "acc-claude", startedAt: at, publication: 1, revision: 1 } });
    },
    says: /whether the Lead is at work/, sends: { working: 1, was: { accountId: "acc-claude", startsItself: false } },
  },
  "choose a Lead": {
    at: "projects/prj-pack/settings/lead", ready: async (page) => {
      await page.getByRole("button", { name: "Change the Lead" }).click();
      await takes(page, /^Codex/);
    },
    button: "Save this Lead", change: (o) => (o.mock.world.accounts[0]!.pays = "Your own card."), says: /Codex/, sends: { accountId: "acc-codex" },
  },
};

for (const [name, c] of Object.entries(CASES)) {
  for (const how of ["mouse", "keyboard"] as const) {
    test(`${name}: a change during the tap (${how}) sends nothing until it was read`, async ({ page, orchard }) => {
      c.before?.(orchard);
      await orchard.open(c.at);
      await c.ready?.(page);
      const button = page.getByRole("button", { name: c.button });
      const notice = (c.within?.(page) ?? page).getByRole("group", { name: "What changed" });
      // Focus and raw presses also work on a choice that is still off while connecting.
      await expect(button).toBeEnabled();
      await press[how](page, button, async () => {
        c.change(orchard);
        orchard.mock.changed();
        await expect(notice).toBeVisible();
      });
      await expect(notice).toContainText(c.says);
      await page.waitForTimeout(60);
      expect(orchard.sent()).toEqual([]);

      const again = page.getByRole("button", { name: c.then?.button ?? c.button });
      const first = page.getByRole("button", { name: c.button });
      if (name !== "send back" && (await first.count())) {
        await first.click({ force: true });
        expect(orchard.sent()).toEqual([]);
      }
      await notice.getByRole("button", { name: "I read what changed" }).click();
      await expect(notice).toHaveCount(0);
      expect(orchard.sent()).toEqual([]);
      await c.then?.ready?.(page);
      await again.click();
      await expect.poll(() => orchard.sent().length).toBe(1);
      expect(orchard.sent()[0]!.body).toMatchObject(c.sends);
      if (/^(accept|send back|run)/.test(name)) expect(orchard.sent()[0]!.body.commit).toBe(commit(orchard));
    });
  }
}

test("reading what changed counts only for what was on screen", async ({ page, orchard }) => {
  await orchard.open("tasks/t-logs");
  await takes(page, /Codex/);
  approveAgain(orchard, "t-logs");
  orchard.mock.changed();
  const read = page.getByRole("button", { name: "I read what changed" });
  await press.keyboard(page, read, async () => {
    orchard.mock.world.accounts[0]!.pays = "Your own card.";
    orchard.mock.changed();
    await expect(page.getByRole("group", { name: "What changed" })).toContainText("Codex");
  });
  await page.waitForTimeout(60);
  await expect(read).toBeVisible();
  await read.click();
  await expect(read).toHaveCount(0);
});

test("a key held down on what changed does not go on to press the button behind it", async ({ page, orchard }) => {
  await orchard.open("tasks/t-logs");
  await takes(page, /Codex/);
  approveAgain(orchard, "t-logs");
  orchard.mock.changed();
  const read = page.getByRole("button", { name: "I read what changed" });
  await read.focus();
  await page.keyboard.down("Enter");
  await expect(read).toHaveCount(0);
  const next = dock(page).locator(".act > button:focus");
  await expect(next).toHaveAttribute("aria-disabled", "false");
  for (let held = 0; held < 3; held++) await page.keyboard.down("Enter");
  await page.waitForTimeout(100);
  expect(orchard.sent()).toEqual([]);
  await page.keyboard.up("Enter");
  await page.keyboard.press("Enter");
  await expect.poll(() => orchard.sent().length).toBe(1);
});

for (const how of ["mouse", "keyboard"] as const) {
  test(`reading what changed while Orchard is away counts for nothing that came after the press began, by ${how}`, async ({ page, orchard }) => {
    const { mock } = orchard;
    await orchard.open("tasks/t-logs");
    await takes(page, /Codex/);
    approveAgain(orchard, "t-logs");
    mock.changed();
    const read = page.getByRole("button", { name: "I read what changed" });
    await expect(read).toBeVisible();
    mock.stop();
    await expect(read).toHaveAccessibleDescription("Off until Orchard answers again.");
    await press[how](page, read, async () => {
      mock.world.accounts[0]!.pays = "Your own card.";
      mock.up = true;
      await expect(page.getByRole("group", { name: "What changed" })).toContainText("Codex");
      await expect(read).toHaveAttribute("aria-disabled", "false");
    });
    await page.waitForTimeout(60);
    await expect(read).toBeVisible();
    await read.click();
    await expect(read).toHaveCount(0);
  });
}

test("a question for a Lead whose last run did not end well asks for no more than the tap", async ({ page, orchard }) => {
  leadWasStopped(orchard);
  await orchard.open("tasks/t-council");
  const card = page.getByRole("article", { name: /Is a change to a public contract/ });
  await askLead(page);
  await expect(card.getByRole("checkbox")).toHaveCount(0);
  await audit(page);
  await card.getByRole("button", { name: "Ask the Lead" }).click();
  await expect(card).toContainText("The Lead is looking at it.");
  expect(orchard.sent()[0]).toMatchObject({ path: "/api/requests/req-cost/ask-lead", body: { version: 1, accountId: "acc-claude", generation: 3 } });
});

test("a check that ends does not stop the owner from continuing", async ({ page, orchard }) => {
  const [phase] = orchard.mock.phase("t-drafts-build");
  await orchard.open("tasks/t-drafts");
  phase.waiting.push({ ...note("Repository checks: fail"), kind: "check" });
  orchard.mock.changed();
  const panel = page.getByRole("region", { name: "Continue Build" });
  await expect(panel).toContainText("Repository checks: fail");
  await page.getByRole("button", { name: "Continue with Codex" }).click();
  await expect.poll(() => orchard.sent().length).toBe(1);
  await expect(page.getByText("Codex is working on Build")).toBeAttached();
});

/** The panel of an open phase, when the base branch has something newer. */
async function besideContinue(page: Page, orchard: Orchard, would: Orchard["mock"]["wouldBring"]) {
  orchard.mock.wouldBring = would;
  await orchard.open("tasks/t-drafts");
  const panel = page.getByRole("region", { name: "Continue Build" });
  return { panel, bring: panel.getByRole("checkbox", { name: "Bring them into this work first" }), go: dock(page).getByRole("button", { name: "Continue with Codex" }) };
}

test("the newest base branch comes in only if the owner wants it", async ({ page, orchard }) => {
  const { panel, bring, go } = await besideContinue(page, orchard, { conflicts: ["1", "2", "3", "4", "5", "6", "7"] });
  await expect(panel).toContainText("has 3 commits that this work does not include");
  await expect(panel).toContainText("They conflict with this work in these files. If you bring them in, the next worker gets both sides and solves that first:");
  await expect(panel).toContainText("And 2 more files.");
  await expect(panel).not.toContainText("out of the base branch again");
  await expect(bring).not.toBeChecked();
  await audit(page);

  // Nobody chose it, so a newer one is nothing that they have to read.
  const [phase] = orchard.mock.phase("t-drafts-build");
  phase.newerBase = "bbbbbbb12345";
  const looked = page.waitForResponse((answer) => answer.url().includes("of=bbbbbbb12345"));
  orchard.mock.wouldBring = { ...orchard.mock.wouldBring, commits: 4 };
  orchard.mock.changed();
  await looked;
  await expect(panel).toContainText("has 4 commits that this work does not include");
  await expect(page.getByText("Changed while you were here:")).toHaveCount(0);
  await go.click();
  await expect.poll(() => orchard.sent().length).toBe(1);
  expect(orchard.sent()[0]!.body).not.toHaveProperty("newerBase");
});

test("the owner brings in exactly what they read about", async ({ page, orchard }) => {
  const { panel, bring, go } = await besideContinue(page, orchard, { commits: 1, conflicts: [], takenBack: ["scripts/drafts.py"] });
  await expect(panel).toContainText("No file conflicts. That does not prove that both work together");
  await expect(panel).toContainText("Somebody took work of this task out of the base branch again, in this file. If you bring them in, it is gone here too.");
  await expect(panel).toContainText("The next one starts from save 2.");
  await bring.check();
  await expect(panel).toContainText("The next one starts from save 2 together with what others merged since.");
  const [phase] = orchard.mock.phase("t-drafts-build");
  phase.newerBase = "bbbbbbb12345";
  orchard.mock.changed();
  await expect(page.getByRole("group", { name: "What changed" })).toContainText("what others merged since");
  await go.click({ force: true });
  expect(orchard.sent()).toEqual([]);
  await page.getByRole("button", { name: /I read/ }).click();
  await go.click();
  await expect.poll(() => orchard.sent().length).toBe(1);
  expect(orchard.sent()[0]!.body).toMatchObject({ newerBase: "bbbbbbb12345", save: 2, baseCommit: "66714c6e02ab" });
  await expect(page.getByText("Codex is working on Build")).toBeAttached();
  const note = "Brought in the newest next. Somebody took work of this task out there again: scripts/drafts.py.";
  expect(phase).toMatchObject({ baseCommit: "bbbbbbb12345", save: { number: 3, note } });
});

test("nothing is offered if nothing comes in, and it is said if nobody can tell", async ({ page, orchard }) => {
  const { panel, bring, go } = await besideContinue(page, orchard, { error: "failed", message: "Git did not answer in time. Orchard goes on asking it, and the answer comes here." });
  await expect(panel).toContainText("Nobody knows whether they fit: Git did not answer in time. Orchard goes on asking it, and the answer comes here.");
  await bring.check();
  await expect(go).toHaveAttribute("aria-disabled", "false");
  // Then there is nothing to choose either, and only the reason.
  orchard.mock.wouldBring = { error: "blocked", message: "Somebody rewrote its history." };
  orchard.mock.changed();
  await expect(panel).toContainText("The newest base branch cannot come into this work now. Somebody rewrote its history.");
  await expect(bring).toHaveCount(0);
  orchard.mock.wouldBring = { commits: 0, conflicts: [] };
  orchard.mock.changed();
  await expect(bring).toHaveCount(0);
  await go.click();
  await expect.poll(() => orchard.sent().length).toBe(1);
  expect(orchard.sent()[0]!.body).not.toHaveProperty("newerBase");
});

test("what the owner writes names the result that it makes outdated", async ({ page, orchard }) => {
  const [phase] = orchard.mock.phase("t-late-build");
  await orchard.open("tasks/t-late");
  await noteFor(page);
  await page.getByRole("button", { name: "Leave this note" }).click();
  await expect.poll(() => orchard.sent().length).toBe(1);
  expect(orchard.sent()[0]!.body.outdates).toBe(phase.result!.id);
  await expect(page.getByText("Outdated.", { exact: true })).toBeVisible();
});

test("a change that was undone again still has to be read", async ({ page, orchard }) => {
  const account = orchard.mock.world.accounts[0]!;
  const before = "The project pays for each run.";
  Object.assign(account, { billed: "by_use", pays: before });
  await orchard.open("tasks/t-logs");
  await takes(page, /Codex/);
  const start = page.getByRole("region", { name: "Start Build" });
  await start.getByText("What it gets", { exact: true }).click();
  for (const pays of ["Your own card.", before]) {
    account.pays = pays;
    orchard.mock.changed();
    await expect(start).toContainText("Paid by use");
    await expect(start).toContainText(pays);
  }
  await expect(page.getByRole("group", { name: "What changed" })).toContainText("Codex");
  await page.getByRole("button", { name: "Start with Codex" }).click({ force: true });
  expect(orchard.sent()).toEqual([]);
});

// The budget does not rest on whether the tool is ready, but on what it costs. The choice of a Lead rests on the one chosen.
for (const [name, { at, button, last, next = { available: false, why: "Signed out." } }] of Object.entries({
  "a start": { at: "tasks/t-drafts", button: "Continue with Codex", last: true },
  "asking the Lead": { at: "tasks/t-council", ready: askLead, button: "Ask the Lead", last: false },
  "a budget": { at: "accounts", button: "Turn off automatic starts", last: false, next: { pays: "Your own card." } },
  "the choice of a Lead": { at: "projects/prj-pack/settings/lead", button: "Save without a Lead", last: false },
})) {
  test(`${name}: the first answer of a tool is not a change, and the next one is`, async ({ page, orchard }) => {
    const { mock } = orchard;
    const before = structuredClone(mock.world.accounts);
    for (const account of mock.world.accounts) Object.assign(account, { available: false, asking: true, why: "Orchard is still asking this tool whether it is ready." });
    await orchard.open(at);
    if (at.startsWith("projects")) {
      await page.getByRole("button", { name: "Change the Lead" }).click();
      await takes(page, /^Nobody/);
    }
    if (button === "Ask the Lead") await askLead(page);
    let act = page.getByRole("button", { name: button }).first();
    await expect(act).toBeVisible();
    if (last) await expect(act).toHaveAccessibleDescription("Orchard is still asking this tool whether it is ready.");

    Object.assign(mock.world, { accounts: before });
    mock.changed();
    await expect(page.getByText("Orchard is still asking this tool")).toHaveCount(0);
    await expect(act).toHaveAttribute("aria-disabled", "false");
    await expect(page.getByText("Changed while you were here:")).toHaveCount(0);

    if (at.startsWith("projects")) {
      await takes(page, /^Codex/);
      act = page.getByRole("button", { name: "Save this Lead" });
      await expect(act).toHaveAttribute("aria-disabled", "false");
    }
    for (const account of mock.world.accounts) Object.assign(account, next);
    mock.changed();
    await expect(page.getByText("Changed while you were here:").first()).toBeVisible();
    await expect(act).toHaveAttribute("aria-disabled", "true");
  });
}

test("while Orchard asks a tool, nothing says that its account is not available", async ({ page, orchard }) => {
  const why = "Orchard is still asking this tool whether it is ready.";
  for (const account of orchard.mock.world.accounts) Object.assign(account, { available: false, asking: true, why });
  await orchard.open("tasks/t-council");
  await askLead(page);
  await expect(page.getByRole("button", { name: "Ask the Lead" })).toHaveAccessibleDescription(why);
  await page.goto(`${orchard.url}#/projects/prj-pack/settings/lead`);
  await page.getByRole("button", { name: "Change the Lead" }).click();
  await expect(page.getByRole("button", { name: /^Save/ })).toHaveAccessibleDescription(why);
  await expect(page.getByText("This account is not available.")).toHaveCount(0);
  await page.goto(`${orchard.url}#/accounts`);
  await expect(page.getByText(why).first()).toBeVisible();
  await expect(page.getByText("Not available.")).toHaveCount(0);
});

const at = "2026-12-23T23:40:00Z";
const limited = (account: object, guessed = false) =>
  Object.assign(account, { available: false, why: "Usage limit reached.", limit: { until: at, guessed } });

test("a start on an account at its usage limit is there under its own name, and is the same start", async ({ page, orchard }) => {
  const { mock } = orchard;
  const [codex] = mock.world.accounts;
  await orchard.open("tasks/t-logs");
  const card = page.getByRole("region", { name: "Start Build" });
  await takes(card, /Codex/);
  await expect(dock(page).getByRole("button", { name: "Start with Codex" })).toHaveAttribute("aria-disabled", "false");

  // The limit comes while the owner looks, so they first read about it.
  limited(codex!, true);
  mock.changed();
  const anyway = dock(page).getByRole("button", { name: "Try anyway with Codex" });
  await expect(anyway).toHaveAttribute("aria-disabled", "true");
  await expect(card.getByText("Codex is at its usage limit, probably until")).toContainText("The tool named no time, so this is a guess.");
  await expect(dock(page).getByText("Changed while you were here:")).toBeVisible();
  await audit(page);
  await dock(page).getByRole("button", { name: "I read what changed" }).click();
  await anyway.click();
  await expect(page.getByText("Codex is working on Build")).toBeAttached();
  expect(orchard.sent()).toHaveLength(1);
  expect(orchard.sent()[0]).toMatchObject({ path: "/api/phases/t-logs-build/start", body: { accountId: "acc-codex", generation: 0 } });
});

test("a tool that was only slow can be asked again where the owner needs it, and says what it does meanwhile", async ({ page, orchard }) => {
  const { mock } = orchard;
  const [codex] = mock.world.accounts;
  Object.assign(codex!, { available: false, asking: true, why: "Codex could not list its models. Orchard asks again by itself." });
  await orchard.open("tasks/t-logs");
  const card = page.getByRole("region", { name: "Start Build" });
  const start = dock(page).getByRole("button", { name: "Start with Codex" });
  await expect(start).toHaveAttribute("aria-disabled", "true");
  const open = await picker(card);
  const row = open.locator("[data-row]").filter({ hasText: "Codex chooses the model" });
  await expect(row).toHaveAttribute("aria-disabled", "true");
  // It can be read there and not taken.
  await row.click({ force: true });
  await expect(open).toContainText("Codex could not list its models. Orchard asks again by itself.");
  await audit(page);
  await open.press("Escape");
  await expect(card.getByRole("button", { name: /^Ask .* again$/ })).toHaveText(["Ask Codex again"]);
  let answer = () => undefined as void;
  const read = new Promise<void>((resolve) => { answer = resolve; });
  await page.route("**/api/accounts/acc-codex/ask", async (route) => { await read; await route.continue(); });
  mock.toolSays = { available: true, asking: undefined, why: undefined } as object;
  await card.getByRole("button", { name: "Ask Codex again" }).click();
  await expect(card.getByText("Asking Codex. This can take half a minute.")).toBeVisible();
  await expect(start).toHaveAttribute("aria-disabled", "true");
  answer();
  await expect(start).toHaveAttribute("aria-disabled", "false");
  await expect(card.getByRole("button", { name: /^Ask/ })).toHaveCount(0);
  await expect(card.getByText(/^Asked at .*: Codex is ready\.$/)).toBeFocused();
  await expect(page.getByText("Changed while you were here:")).toHaveCount(0);
  expect(orchard.sent()).toHaveLength(1);
  expect(orchard.sent()[0]!.path).toBe("/api/accounts/acc-codex/ask");
});

test("an older good answer still allows a start, says so, and comes and goes without a word about changes", async ({ page, orchard }) => {
  const { mock } = orchard;
  const [codex] = mock.world.accounts;
  await orchard.open("tasks/t-logs");
  const card = page.getByRole("region", { name: "Start Build" });
  await takes(card, /Codex/);
  codex!.kept = { at: "2026-12-23T10:17:00Z", why: "Codex could not list its models." };
  mock.changed();
  await expect(card.getByText("Since then: Codex could not list its models.")).toBeVisible();
  await expect(page.getByText("Changed while you were here:")).toHaveCount(0);
  await audit(page);
  const start = holdRequest(mock, "POST", "/api/phases/t-logs-build/start");
  await dock(page).getByRole("button", { name: "Start with Codex" }).click();
  await start.asked;
  await expect(dock(page).getByText("Asking Codex first. This can take half a minute.")).toBeVisible();
  start.release();
  await expect(page.getByText("Codex is working on Build")).toBeAttached();

  await page.goto(`${orchard.url}#/accounts`);
  await expect(page.getByRole("button", { name: /^Ask .* again$/ })).toHaveText(["Ask Codex again", "Ask Antigravity again"]);
  mock.toolSays = { kept: undefined } as object;
  await page.getByRole("button", { name: "Ask Codex again" }).click();
  await expect(page.getByText("Since then:")).toHaveCount(0);
  await expect(page.getByText(/^Asked at .*: Codex is ready\.$/)).toBeFocused();
  await audit(page);
});

test("what came of asking stands on the page, and leaves an owner alone who went on", async ({ page, orchard }) => {
  const { mock } = orchard;
  const [codex, antigravity] = ["acc-codex", "acc-google"].map((id) => mock.world.accounts.find((a) => a.id === id));
  const why = "Codex could not list its models. Orchard asks again by itself.";
  Object.assign(codex!, { available: false, asking: true, why });
  await orchard.open("tasks/t-logs");
  const card = page.getByRole("region", { name: "Start Build" });
  const ask = card.getByRole("button", { name: "Ask Codex again" });
  await ask.click();
  await expect(card.getByText(`: ${why}`)).toContainText("Asked at");
  await expect(ask).toBeFocused();
  mock.toolsHang = true;
  await ask.click();
  await expect(card.getByText(/^Asked at .*: Codex has not answered yet\./)).toBeVisible();

  // Meanwhile the owner chooses another one, and that is what they start.
  mock.toolsHang = false;
  const pendingChange = mock.holdChange();
  mock.toolSays = { asking: undefined, why: "Signed out." } as object;
  await ask.click();
  await pendingChange.asked;
  await takes(card, /Claude Code/);
  await expect(ask).toHaveCount(0);
  pendingChange.release();
  await expect.poll(() => codex!.why).toBe("Signed out.");
  await expect(chosen(card)).toBeFocused();
  // Neither that nor a third one that changes says anything about the one that is chosen.
  Object.assign(antigravity!, { available: false, asking: true, why: "Slow." });
  mock.changed();
  await expect(await picker(card)).toContainText("Slow.");
  await page.keyboard.press("Escape");
  await expect(page.getByText("Changed while you were here:")).toHaveCount(0);
  await expect(dock(page).getByRole("button", { name: "Start with Claude Code" })).toHaveAttribute("aria-disabled", "false");
});

test("asking is offered only where it can help, and changes nothing about a budget", async ({ page, orchard }) => {
  const { mock } = orchard;
  const [codex, second] = mock.world.accounts;
  Object.assign(codex!, { available: false, why: "Codex was not found.", needsRestart: true });
  await orchard.open("accounts");
  await expect(page.getByText("Codex was not found.")).toBeVisible();
  await expect(page.getByRole("button", { name: "Ask Codex again" })).toHaveCount(0);

  limited(codex!);
  Object.assign(codex!, { needsRestart: undefined, kept: { at: "2026-12-23T10:17:00Z", why: "Codex could not list its models." } });
  mock.changed();
  await expect(page.getByText("Last answered at")).toContainText("Since then: Codex could not list its models.");
  await expect(page.getByText(/^Ready at/)).toHaveCount(0);

  Object.assign(second!, { available: false, why: "Signed out.", budget: "not_set" });
  mock.changed();
  mock.toolSays = { available: true, why: undefined } as object;
  await page.getByRole("button", { name: `Ask ${second!.name} again` }).click();
  await expect(page.getByText(`: ${second!.name} is ready.`)).toBeVisible();
  await expect(page.getByText("Changed while you were here:")).toHaveCount(0);
});

test("a start that has to ask first can be refused as too slow, and says early what takes so long", async ({ page, orchard }) => {
  const { mock } = orchard;
  const [codex] = mock.world.accounts;
  await orchard.open("tasks/t-logs");
  const card = page.getByRole("region", { name: "Start Build" });
  await takes(card, /Codex/);
  codex!.kept = { at: "2026-12-23T10:17:00Z", why: "Codex could not list its models." };
  mock.toolsHang = true;
  mock.changed();
  await expect(card.getByText("Since then:")).toBeVisible();
  await dock(page).getByRole("button", { name: "Start with Codex" }).click();
  await expect(page.getByRole("alert")).toContainText("Codex is too slow at the moment.");
  delete codex!.kept;
  const pendingChange = mock.holdChange();
  mock.changed();
  await expect(card.getByText("Since then:")).toHaveCount(0);
  await dock(page).getByRole("button", { name: "Start with Codex" }).click();
  await pendingChange.asked;
  await expect(dock(page).getByText("Sending…")).toBeVisible();
  await expect(dock(page).getByText("Orchard may be asking Codex first. This can take half a minute.")).toBeVisible();
  pendingChange.release();
  await expect(page.getByText("Codex is working on Build")).toBeAttached();
});

test("a limit that ends by the clock goes away by itself", async ({ page, orchard }) => {
  const [codex] = orchard.mock.world.accounts;
  const before = { ...codex! };
  limited(codex!);
  codex!.limit!.until = new Date(Date.now() + 2500).toISOString();
  await orchard.open("accounts");
  await expect(page.getByText("Codex is at its usage limit")).toBeVisible();
  // As in the Host, nothing is said about it. It only answers differently from then on.
  delete codex!.limit;
  Object.assign(codex!, before);
  await expect(page.getByText("Codex is at its usage limit")).toHaveCount(0);
});

test("Agents and plans can check a command warning again after a repair", async ({ page, orchard }) => {
  const claude = orchard.mock.world.accounts.find((a) => a.id === "acc-claude")!;
  const why = "Claude Code can't run commands on this computer. Choose another tool.";
  Object.assign(claude, { available: false, why, commandWarning: "this-check" });
  await orchard.open("accounts");
  await expect(page.getByText(why)).toBeVisible();
  await expect(page.getByRole("button", { name: /Try anyway/ })).toHaveCount(0);
  orchard.mock.toolSays = { available: true, why: undefined, commandWarning: undefined } as object;
  await page.getByRole("button", { name: "Ask Claude Code again" }).click();
  await expect(page.getByText(": Claude Code is ready.")).toBeVisible();
  await expect(page.getByText(why)).toHaveCount(0);
  expect(orchard.sent().map((one) => one.path)).toEqual(["/api/accounts/acc-claude/ask"]);
});

for (const [task, action, why] of [
  ["logs", "Start", "Claude Code can't run commands on this computer. Choose another tool."],
  ["drafts", "Continue", "Orchard couldn't tell whether Claude Code can run commands on this computer. Ask again or choose another tool."],
] as const) {
  test(`a command warning needs a direct choice to ${action} once`, async ({ page, orchard }) => {
    const claude = orchard.mock.world.accounts.find((a) => a.id === "acc-claude")!;
    Object.assign(claude, { available: false, why, commandWarning: "this-check" });
    await orchard.open(`tasks/t-${task}`);
    const card = page.getByRole("region", { name: `${action} Build` });
    await takes(card, /Claude Code/);
    await expect(card).toContainText(why);
    await expect(card.getByRole("button", { name: "Ask Claude Code again" })).toBeVisible();
    await expect(dock(page).getByRole("button", { name: `${action} with Claude Code` })).toHaveCount(0);
    expect(orchard.sent()).toHaveLength(0);
    await dock(page).getByRole("button", { name: "Try anyway with Claude Code" }).click();
    await expect.poll(() => orchard.sent().length).toBe(1);
    expect(orchard.sent()[0]).toMatchObject({ body: { accountId: "acc-claude", commandWarning: "this-check" } });
  });
}

test("nothing can be tried on an account that is off for another reason", async ({ page, orchard }) => {
  const [codex] = orchard.mock.world.accounts;
  Object.assign(codex!, { available: false, why: "Signed out." });
  await orchard.open("tasks/t-drafts");
  const card = page.getByRole("region", { name: "Continue Build" });
  await expect(dock(page).getByRole("button", { name: "Continue with Codex" })).toHaveAccessibleDescription("Signed out.");
  await expect((await picker(card)).locator("[data-row]").filter({ hasText: "Codex chooses the model" })).toHaveAttribute("aria-disabled", "true");
  await expect(page.getByRole("button", { name: /Try anyway/ })).toHaveCount(0);
});

test("a Lead at its usage limit can be asked anyway, chosen, and is no missing tool", async ({ page, orchard }) => {
  const [codex, claude] = orchard.mock.world.accounts;
  limited(claude!);
  limited(codex!);
  await orchard.open("tasks/t-council");
  await askLead(page);
  await expect(page.getByText("Claude Code is at its usage limit, probably until")).not.toContainText("guess");
  await page.getByRole("button", { name: "Try anyway with Claude Code" }).click();
  await expect(page.getByText("The Lead is looking at it").first()).toBeAttached();
  expect(orchard.sent()[0]).toMatchObject({ body: { accountId: "acc-claude" } });

  await page.goto(`${orchard.url}#/projects/prj-pack/settings/lead`);
  await page.getByRole("button", { name: "Change the Lead" }).click();
  await takes(page, /^Codex/);
  await expect(page.getByText("Codex is at its usage limit, probably until")).toBeVisible();
  await page.getByRole("button", { name: "Save this Lead" }).click();
  await expect.poll(() => orchard.sent().length).toBe(2);
  expect(orchard.sent()[1]).toMatchObject({ path: "/api/projects/prj-pack/lead", body: { accountId: "acc-codex" } });
  await page.goto(`${orchard.url}#/accounts`);
  await expect(page.getByText("Claude Code is at its usage limit, probably until")).toBeVisible();
  await audit(page);
});

test("words written for one wording wait as an old draft for the next", async ({ page, orchard }) => {
  const [request] = orchard.mock.request("req-keep");
  request.options = [];
  await orchard.open("tasks/t-aside");
  await page.getByLabel("Your answer in your own words").fill("Yes.");
  Object.assign(request, { version: 3, ask: "Delete them all now?" });
  orchard.mock.changed();
  await expect(page.getByRole("heading", { name: "Delete them all now?" })).toBeVisible();
  await expect(page.getByLabel("Your answer in your own words")).toHaveValue("");
  await audit(page);
  await page.getByRole("button", { name: "I read what changed" }).click();
  const record = page.getByRole("button", { name: "Answer and continue" });
  await expect(record).toHaveAttribute("aria-disabled", "true");
  await record.click({ force: true });
  expect(orchard.sent()).toEqual([]);
  await expect(page.getByText("You wrote this for something that changed since")).toBeVisible();
  await page.getByRole("button", { name: "Use it here" }).click();
  await expect(page.getByLabel("Your answer in your own words")).toHaveValue("Yes.");
  await record.click();
  await expect.poll(() => orchard.sent().length).toBe(1);
  expect(orchard.sent()[0]!.body).toMatchObject({ version: 3, note: "Yes." });
});

test.describe("while the accounts load", () => {
  // A request can go past `page.route` while the service worker takes the page over, and then they are here at once.
  test.use({ serviceWorkers: "block" });
  /** The page is connected before it asks for them. Else it says first that Orchard does not answer. */
  const connected = async (page: Page, orchard: Orchard) => {
    // This page asks for none, but Home does, and that can stand there for a moment before. So hold them back first.
    await orchard.open("settings/appearance");
    await expect(page.getByRole("radio", { name: "Dark" })).toBeVisible();
  };

  test("an answer lets work go on only once the page shows who pays", async ({ page, orchard }) => {
    const [phase, task] = orchard.mock.phase("t-aside-build");
    phase.run!.signedIn = orchard.mock.world.accounts.find(({ id }) => id === phase.run!.accountId)!.signedIn = "somebody-7";
    let free = () => undefined as void;
    const late = new Promise<void>((resolve) => { free = resolve; });
    await withoutAccounts(page, orchard, "tasks/t-aside", page.getByRole("button", { name: "Answer and continue" }), late);
    await page.getByRole("radio", { name: /For 30 days/ }).check();
    const goOn = page.getByRole("button", { name: "Answer and continue" });
    await expect(goOn).toHaveAttribute("aria-disabled", "true");
    await expect(page.getByText("Off until its account has loaded.")).toBeAttached();
    await goOn.click({ force: true });
    expect(orchard.sent()).toEqual([]);
    // The answer alone needs no account.
    await expect(page.getByRole("button", { name: "Answer", exact: true })).toHaveAttribute("aria-disabled", "false");
    free();
    await expect(page.getByRole("button", { name: "Answer", exact: true })).toHaveCount(0);
    await expect(page.getByRole("article")).toContainText("Build goes on with");
    await goOn.click();
    await expect.poll(() => orchard.sent().length).toBe(1);
    const { accountId } = phase.run!;
    expect(orchard.sent()[0]!.body.continues).toEqual(JSON.parse(JSON.stringify({ accountId, signedIn: "somebody-7", asks: phase.run!.asks, plan: task.plan.version, newest: task.design.latest.number, startsFrom: orchard.mock.project(task.projectId).startsFrom })));
  });

  test("the list of agents does not open before it is known who worked last in the project", async ({ page, orchard }) => {
    let free = () => undefined as void;
    const late = new Promise<void>((resolve) => { free = resolve; });
    // The sidebar asks for them too.
    await page.route("**/api/tasks", async (route) => { await late; await route.continue(); });
    await connected(page, orchard);
    await page.goto(`${orchard.url}#/tasks/t-logs`);
    const card = page.getByRole("region", { name: "Start Build" });
    await expect(card).toContainText("The agent has not loaded.");
    await expect(chosen(card)).toHaveCount(0);
    await expect(dock(page).getByRole("button", { name: "Start" })).toHaveAttribute("aria-disabled", "true");
    free();
    await expect(card).toContainText(/Codex chooses the model/);
    await expect(dock(page).getByRole("button", { name: "Start with Codex" })).toHaveAttribute("aria-disabled", "false");
  });

  test("an answer alone goes out while the accounts still load", async ({ page, orchard }) => {
    await withoutAccounts(page, orchard, "tasks/t-aside", page.getByRole("button", { name: "Answer and continue" }), new Promise(() => {}));
    await page.getByRole("radio", { name: /For 30 days/ }).check();
    await page.getByRole("button", { name: "Answer", exact: true }).click();
    await expect.poll(() => orchard.sent().length).toBe(1);
    expect(orchard.sent()[0]!.body).not.toHaveProperty("continues");
  });
});

const ONLY_ANSWERS: Record<string, { change: (o: Orchard) => void; says: string }> = {
  "another worker went on since": { change: (o) => o.mock.phase("t-aside-build")[0].run!.generation++, says: "Another worker went on since this was asked. The next one gets your answer." },
  "nobody knows whom the run worked for": {
    change: (o) => {
      const { run } = o.mock.phase("t-aside-build")[0];
      delete run!.signedIn;
      Object.assign(o.mock.world.accounts.find((one) => one.id === run!.accountId)!, { signedIn: "gateway-2" });
    }, says: "Then you continue Build yourself, because",
  },
};
for (const [name, { change, says }] of Object.entries(ONLY_ANSWERS)) {
  test(`an answer lets nothing go on if ${name}`, async ({ page, orchard }) => {
    change(orchard);
    await orchard.open("tasks/t-aside");
    await expect(page.getByRole("article")).toContainText(says);
    await expect(page.getByRole("button", { name: "Answer and continue" })).toHaveCount(0);
    await page.getByRole("radio", { name: /For 30 days/ }).check();
    await page.getByRole("button", { name: "Answer", exact: true }).click();
    await expect.poll(() => orchard.sent().length).toBe(1);
    expect(orchard.sent()[0]!.body).not.toHaveProperty("continues");
  });
}

test("a pause that ends or a merge that is missing since has to be read before work goes on", async ({ page, orchard }) => {
  const { mock } = orchard;
  const [phase, task] = mock.phase("t-aside-build");
  const project = mock.project(task.projectId);
  project.paused = { number: 3, at: "2026-12-21T09:00:00Z", by: "Drew", goesOn: [] };
  await orchard.open("tasks/t-aside");
  const goOn = page.getByRole("button", { name: "Answer and continue" });
  await page.getByRole("radio", { name: /For 30 days/ }).check();
  await expect(page.getByRole("article")).toContainText("Build goes on once the project does with");
  await expect(goOn).toHaveAttribute("aria-disabled", "false");
  delete project.paused;
  mock.changed([task.id], [project.id]);
  await expect(goOn).toHaveAttribute("aria-disabled", "true");
  await page.getByRole("button", { name: "I read what changed" }).click();
  phase.startsWithout = { says: "“Alarms” is merged, but not here.", asksFirst: true };
  mock.changed([task.id]);
  await expect(goOn).toHaveAttribute("aria-disabled", "true");
  await page.getByRole("button", { name: "I read what changed" }).click();
  await expect(page.getByRole("article")).toContainText("“Alarms” is merged, but not here.");
  await goOn.click();
  await expect.poll(() => orchard.sent().length).toBe(1);
  const { continues } = orchard.sent()[0]!.body as { continues: object };
  expect(continues).toMatchObject({ without: "“Alarms” is merged, but not here." });
  expect(continues).not.toHaveProperty("pause");
});

test("a task that waits for its last worker to end says so, and says it once", async ({ page, orchard }) => {
  const { mock } = orchard;
  const [phase, task] = mock.phase("t-drafts-build");
  const why = "Orchard has not confirmed yet that the last worker stopped.";
  Object.assign(phase, { handoffBlocked: why, goesOn: { number: 1001, accountId: "acc-codex", holds: true, says: "It goes on with Codex." } });
  await orchard.open("tasks/t-drafts");
  const goes = page.getByRole("region", { name: "Continue Build" });
  await expect(goes.getByRole("heading")).toHaveText("It goes on with Codex.");
  await expect(goes.getByText(why)).toHaveCount(1);
  await audit(page);
  phase.goesOn!.stuck = why;
  mock.changed([task.id]);
  await expect(goes).toContainText(`It could not go on yet: ${why} Orchard tries again.`);
  await expect(goes.getByText(why)).toHaveCount(1);
  await expect(dock(page).getByRole("button", { name: /^Continue/ })).toHaveAccessibleDescription("Not possible yet. The reason is above.");
  // Another reason hides neither of them.
  phase.goesOn!.stuck = "Codex has reached its limit for now.";
  mock.changed([task.id]);
  await expect(goes).toContainText("Codex has reached its limit for now.");
  await expect(goes.getByText(why)).toHaveCount(1);
});

test("a new suggestion keeps the owner's words but has to be read", async ({ page, orchard }) => {
  const [request] = orchard.mock.request("req-keep");
  await orchard.open("tasks/t-aside");
  await page.getByRole("radio", { name: /For 30 days/ }).check();
  await page.getByLabel("Add a note (optional)").fill("Only on this computer.");
  Object.assign(request, { version: 3, recommendation: "For 30 days." });
  orchard.mock.changed();
  await expect(page.getByRole("group", { name: "What changed" })).toContainText("what is suggested");
  await expect(page.getByLabel("Add a note (optional)")).toHaveValue("Only on this computer.");
  await expect(page.getByRole("radio", { name: /For 30 days/ })).toBeChecked();
});

test("a note or a correction says that it makes the waiting result outdated", async ({ page, orchard }) => {
  const [phase, task] = orchard.mock.phase("t-late-build");
  task.requests.push({
    ...structuredClone(orchard.mock.request("req-sort")[0]), id: "req-late", taskId: task.id, phaseId: phase.id,
    publication: task.design.publication!.number,
  });
  await orchard.open("tasks/t-late?question=req-late&correct=1");
  const card = page.getByRole("article", { name: orchard.mock.request("req-late")[0].ask });
  await expect(card).toContainText("This makes the result that waits for you outdated.");
  await page.goto(`${orchard.url}#/tasks/t-late`);
  await expect(accept(page)).toBeVisible();
  const window = await more(page, "Leave a note for the worker…");
  await expect(window).toContainText("This makes the result that waits for you outdated.");
  await window.getByLabel("Note", { exact: true }).fill("Name the refusal in the log.");
  await page.getByRole("button", { name: "Leave this note" }).click();
  await expect(page.getByRole("region", { name: "Result of Build" })).toContainText("Outdated. The next worker first handles what you wrote after this was made.");
  await expect(accept(page)).toHaveCount(0);
});

test("a choice never moves to another wording, even with the same option", async ({ page, orchard }) => {
  await orchard.open("tasks/t-aside");
  await page.getByRole("radio", { name: /For 30 days/ }).check();
  Object.assign(orchard.mock.request("req-keep")[0], { version: 3, ask: "Delete them all after that?" });
  orchard.mock.changed();
  await expect(page.getByRole("heading", { name: "Delete them all after that?" })).toBeVisible();
  await page.getByRole("button", { name: "I read what changed" }).click();
  await expect(page.getByRole("radio", { name: /For 30 days/ })).not.toBeChecked();
  const record = page.getByRole("button", { name: "Answer and continue" });
  await expect(record).toHaveAttribute("aria-disabled", "true");
  await record.click({ force: true });
  await page.waitForTimeout(60);
  expect(orchard.sent()).toEqual([]);
});

test("an option that calls itself none is still that option", async ({ page, orchard }) => {
  orchard.mock.request("req-keep")[0].options[0]!.responseId = "none";
  await orchard.open("tasks/t-aside");
  await page.getByRole("radio", { name: /Until you accept/ }).check();
  await expect(page.getByRole("radio", { name: /Something else/ })).not.toBeChecked();
  await page.getByRole("button", { name: "Answer and continue" }).click();
  await expect.poll(() => orchard.sent().length).toBe(1);
  expect(orchard.sent()[0]!.body.responseId).toBe("none");
});

test("a double tap cannot walk through the second question about failed checks", async ({ page, orchard }) => {
  await orchard.open("tasks/t-late");
  await page.getByRole("button", { name: /^Accept/ }).dblclick();
  const despite = page.getByRole("button", { name: /despite the checks$/ });
  await expect(despite).toBeVisible();
  // Wherever the second button appears, the rest of a double click does not press it.
  await despite.dispatchEvent("click", { detail: 2 });
  await page.waitForTimeout(60);
  expect(orchard.sent()).toEqual([]);
});

test("accepting with passing checks never says despite", async ({ page, orchard }) => {
  passing(orchard);
  await orchard.open("tasks/t-late");
  await accept(page).click();
  await expect(standing(page)).toContainText("Ready to start");
  expect(orchard.sent()[0]!.body).not.toHaveProperty("despiteChecks");
  expect(orchard.sent()[0]!.body.checks).toEqual([{ name: "Repository checks", state: "pass", attempt: 1 }, { name: "Recovery journey", state: "pass", attempt: 1 }]);
});

test("a check that passes while the owner reads needs no second reading, and any other news does", async ({ page, orchard }) => {
  passing(orchard);
  const [phase] = orchard.mock.phase("t-late-build");
  const [first, second] = phase.checks;
  Object.assign(second!, { state: "waiting", attempt: 0 });
  await orchard.open("tasks/t-late");
  const card = page.getByRole("region", { name: "Result of Build" });
  const accept = dock(page).getByRole("button", { name: /^Accept/ });
  const notice = dock(page).getByRole("group", { name: "What changed" });
  await expect(card).toContainText("Recovery journey without a result");
  const tell = async (change: object, says: string) => {
    Object.assign(second!, change);
    orchard.mock.changed(["t-late"], ["prj-orchard"]);
    await expect(card).toContainText(says);
  };
  await tell({ state: "running", attempt: 1 }, "Recovery journey still running");
  await expect(notice).toHaveCount(0);
  await tell({ state: "pass" }, "All 2 that must pass did");
  await expect(notice).toHaveCount(0);
  await expect(accept).toHaveAttribute("aria-disabled", "false");
  // It ran again, so somebody may have had a reason to.
  await tell({ state: "running", attempt: 2 }, "Recovery journey still running");
  await expect(notice).toContainText("Recovery journey");
  await expect(accept).toHaveAttribute("aria-disabled", "true");
  await notice.getByRole("button", { name: "I read what changed" }).click();
  // It passes, but the words of the result change with it.
  phase.result!.gaps = ["Not on a phone"];
  await tell({ state: "pass" }, "Not on a phone");
  await expect(notice).toBeVisible();
  await notice.getByRole("button", { name: "I read what changed" }).click();
  Object.assign(first!, { state: "running", attempt: 2 });
  await tell({}, "Repository checks still running");
  await notice.getByRole("button", { name: "I read what changed" }).click();
  Object.assign(first!, { state: "fail" });
  await tell({}, "Repository checks failed");
  await expect(notice).toContainText("failed");
  await notice.getByRole("button", { name: "I read what changed" }).click();
  Object.assign(first!, { state: "pass", attempt: 3 });
  await tell({}, "All 2 that must pass did");
  await expect(notice).toBeVisible();
  await notice.getByRole("button", { name: "I read what changed" }).click();
  await accept.click();
  await expect.poll(() => orchard.sent().length).toBe(1);
  expect(orchard.sent()[0]!.body.checks).toEqual([{ name: "Repository checks", state: "pass", attempt: 3 }, { name: "Recovery journey", state: "pass", attempt: 2 }]);
});

test("a check of another commit supports nothing", async ({ page, orchard }) => {
  passing(orchard);
  orchard.mock.phase("t-late-build")[0].checks[1]!.commit = "77d0e1b4c9aa";
  await orchard.open("tasks/t-late");
  await expect(page.getByRole("region", { name: /Build/ })).toContainText("Recovery journey without a result");
  await page.getByRole("button", { name: /^Accept/ }).click();
  await expect(dock(page)).toContainText("Recovery journey without a result.");
  expect(orchard.sent()).toEqual([]);
});

test("a task names its own checks, also if the project has others by now or cannot be read", async ({ page, orchard }) => {
  const [phase] = orchard.mock.phase("t-late-build");
  phase.checks = [];
  const project = orchard.mock.project("prj-orchard");
  project.olderChecks = [{ taskId: "t-late", title: "Refuse late saves", checks: project.checks }];
  project.checks = [{ ...project.checks[0]!, name: "A newer check" }];
  await orchard.open("tasks/t-late");
  const card = page.getByRole("region", { name: /Build/ });
  await expect(card).toContainText("Recovery journey without a result");
  await expect(card).not.toContainText("A newer check");

  await page.route("**/api/projects", (route) => route.fulfill({ status: 403, json: { error: "forbidden", message: "Unavailable" } }));
  await page.reload();
  await expect(card).toContainText("Recovery journey without a result");
  await expect(page.getByText(/has no checks/)).toHaveCount(0);
  await expect(card).toContainText("this page cannot say whether it has other checks now");
  await accept(page).click();
  await expect(dock(page)).toContainText(/without a result/);
  expect(orchard.sent()).toEqual([]);

  // Once the project is there, the owner reads that it has others before they decide.
  await page.unroute("**/api/projects");
  await page.getByRole("button", { name: "Load it again" }).first().click();
  await expect(card).toContainText("The project has other checks now.");
  await expect(page.getByText("the checks of the project").first()).toBeVisible();
  await expect(accept(page)).toHaveAttribute("aria-disabled", "true");
});

/** What lets something go on later needs the project. Each case: where, what the owner does first, the button, and what else it says. */
const LATER: Record<string, { at: string; ready: (page: Page) => Promise<void>; button: string }> = {
  "approve and start": { at: "tasks/t-guide?show=design", ready: pick(/Codex/), button: "Approve and start with Codex" },
  "approve a change and start": { at: "tasks/t-replay?show=design", ready: pick(/Codex/), button: "Approve and start with Codex" },
  "answer and continue": { at: "tasks/t-aside", ready: answers(/For 30 days/), button: "Answer and continue" },
  "ask for changes": {
    at: "tasks/t-late",
    ready: async (page) => {
      await dock(page).getByRole("button", { name: "Ask for changes" }).click();
      await page.getByLabel("What should change?").fill("Fix the first typo.");
    },
    button: "Ask for changes",
  },
  "let phases start by themselves": {
    at: "tasks/t-logs",
    ready: async (page) => {
      await more(page, "Let phases start by themselves…");
      await takes(doing(page), /Codex/);
    },
    button: "Let them start by themselves",
  },
};
for (const [name, { at, ready, button }] of Object.entries(LATER)) {
  test(`${name}, where the project could not be loaded: the page says so and loads it again`, async ({ page, orchard }) => {
    await page.route("**/api/projects", (route) => route.fulfill({ status: 500, json: { error: "failed", message: "Unavailable" } }));
    await orchard.open(at);
    await ready(page);
    const tap = page.getByRole("button", { name: button, exact: true });
    await expect(tap).toHaveAccessibleDescription("Off until the project has loaded.");
    await expect(page.getByText("Orchard could not load the project").first()).toBeVisible();
    await audit(page);
    await page.unroute("**/api/projects");
    await page.getByRole("button", { name: "Load it again" }).first().click();
    await expect(page.getByText("Orchard could not load the project")).toHaveCount(0);
    await expect(tap).toBeEnabled();
    await tap.click();
    await expect.poll(() => JSON.stringify(orchard.sent().at(-1)?.body)).toContain('"startsFrom"');
  });
}

test("one check that hangs can be stopped, and the others go on", async ({ page, orchard }) => {
  const { mock } = orchard;
  const [phase] = mock.phase("t-late-build");
  const [first, second] = phase.checks;
  Object.assign(first!, { state: "running", attempt: 2, startedAt: "2026-12-22T09:00:00Z", output: undefined });
  Object.assign(second!, { state: "waiting", attempt: 2, output: undefined });
  await orchard.open("tasks/t-late?show=checks");
  const list = beside(page, "Checks");
  await expect(list).toContainText(/Repository checks ?started at/);
  await expect(list.getByRole("button", { name: /^Stop/ })).toHaveCount(1);
  await audit(page);
  // The Host answers while the check is still ending.
  await list.getByRole("button", { name: "Stop Repository checks" }).click();
  await expect(list.getByRole("button", { name: "Stop Repository checks" })).toHaveAccessibleDescription("Stopping…");
  await expect(page.getByRole("heading", { name: "Must pass" })).toBeFocused();
  expect(orchard.sent()).toHaveLength(1);
  expect(orchard.sent()[0]).toMatchObject({ path: "/api/phases/t-late-build/checks/stop", body: { name: "Repository checks", commit: "a41f09c2be70", attempt: 2 } });
  mock.endCheck(phase, first!, { state: "cancelled", output: STOPPED });
  await expect(list).toContainText(/Repository checks ?Cancelled, run 2/);
  await expect(list.getByText("You stopped it.")).toBeVisible();

  // The next one runs in the same place, so a late tap may not stop it.
  const next = list.getByRole("button", { name: "Stop Recovery journey" });
  await expect(next).toHaveAttribute("aria-disabled", "true");
  await expect(list.getByText("Repository checks is not running any more, and Recovery journey is")).toBeVisible();
  await next.click({ force: true });
  expect(orchard.sent()).toHaveLength(1);
  // The bar below asks the same for the result.
  await list.getByRole("button", { name: "I read what changed" }).first().click();

  // It ends just before the tap arrives. Nobody stopped it then.
  await page.route("**/checks/stop", async (route) => {
    mock.endCheck(phase, second!, { state: "pass", output: "" });
    await route.continue();
  });
  await next.click();
  await expect(page.getByText("Recovery journey had already ended")).toBeAttached();
  await expect(list.getByRole("button", { name: /^Stop/ })).toHaveCount(0);
});

test("checks that wait for one of another task name it", async ({ page, orchard }) => {
  const { mock } = orchard;
  const [phase, task] = mock.phase("t-late-build");
  const project = mock.project(task.projectId);
  for (const check of phase.checks) Object.assign(check, { state: "waiting", attempt: 2, output: undefined });
  project.runningCheck = { name: "Browser tests", taskId: "t-quiet", title: "Quiet <hours>", startedAt: "2026-12-22T09:00:00Z" };
  await orchard.open("tasks/t-late?show=checks");
  const list = beside(page, "Checks");
  const says = /These wait for “Browser tests”, which started at .+ for Quiet <hours>\./;
  await expect(list.getByText(says).filter({ visible: true })).toBeVisible();
  await expect(list.getByRole("link", { name: "Quiet <hours>" })).toHaveAttribute("href", "#/tasks/t-quiet?show=checks");
  await audit(page);

  project.runningCheck.taskId = task.id;
  mock.changed([], [project.id]);
  await expect(list.getByText("for another phase of this task.").filter({ visible: true })).toBeVisible();
  // One that runs here has its own line, also if the project was read earlier.
  Object.assign(phase.checks[0]!, { state: "running", startedAt: "2026-12-22T09:05:00Z" });
  mock.changed([task.id]);
  await expect(list).toContainText(/Repository checks ?started at/);
  await expect(list.getByText("These wait for").filter({ visible: true })).toHaveCount(0);
});

test("checks that never ran can run, and the owner's own tap is no change to read about", async ({ page, orchard }) => {
  const { mock } = orchard;
  const [phase] = mock.phase("t-late-build");
  phase.checks = [];
  await orchard.open("tasks/t-late?show=checks");
  const list = beside(page, "Checks");
  await expect(list).toContainText(/Repository checks ?Not run yet/);
  for (const attempt of [1, 2]) {
    await list.getByRole("button", { name: "Run the checks again" }).click();
    await expect(list).toContainText(/Repository checks ?started at/);
    await expect(list.locator("section").getByText("Changed while you were here:")).toHaveCount(0);
    // They had shown nothing before, so the result behind this tab has no news either.
    if (attempt === 1) await expect(page.getByText("Changed while you were here:")).toHaveCount(0);
    for (const check of phase.checks) mock.endCheck(phase, check, { state: "pass", output: "" });
    await expect(list).toContainText(attempt === 1 ? /Recovery journey ?Passed/ : /Recovery journey ?Passed, run 2/);
  }
});

test("files are never shown under another commit", async ({ page, orchard }) => {
  await orchard.open("tasks/t-late?show=changes");
  const inspector = beside(page, "Changes");
  await expect(inspector).toContainText("crates/store/src/saves.rs");
  await expect(inspector).toContainText("From 3934f32 to a41f09c");
  let release = () => {};
  const held = new Promise<void>((done) => (release = done));
  await page.route("**/changes?**", async (route) => {
    await held;
    await route.continue();
  });
  newResult(orchard);
  orchard.mock.world.changes.set(commit(orchard), [{ path: "other.rs", patch: "@@\n+new", added: 1, removed: 0 }]);
  orchard.mock.changed();
  await expect(inspector.getByText("Loading the changes")).toBeVisible();
  await expect(inspector).not.toContainText("crates/store/src/saves.rs");
  release();
  await expect(inspector).toContainText("other.rs");
  await expect(inspector).toContainText(`to ${commit(orchard).slice(0, 7)}`);
});

test("changes named by an address stay the ones it names", async ({ page, orchard }) => {
  await orchard.open("tasks/t-late");
  await page.getByRole("link", { name: /^Changes/ }).click();
  orchard.mock.world.changes.set("a41f09c2be70", orchard.mock.world.changes.get("t-late-build")!);
  newResult(orchard);
  orchard.mock.changed();
  const inspector = beside(page, "Changes");
  await expect(inspector).toContainText("This is not the newest save");
  await expect(inspector).toContainText("From 3934f32 to a41f09c");
  await inspector.getByRole("link", { name: /^See save 7/ }).click();
  await expect(inspector).toContainText(`to ${commit(orchard).slice(0, 7)}`);
});

test("an answer about another commit is not shown", async ({ page, orchard }) => {
  await page.route("**/changes?**", (route) => route.fulfill({ json: { of: "bbbbbbbbbbbb", from: "aaa", to: "a41f09c2be70", files: [{ path: "wrong.rs", added: 1, removed: 0 }], more: [] } }));
  await orchard.open("tasks/t-late?show=changes");
  await expect(page.getByText("Orchard answered about another commit")).toBeVisible();
  await expect(page.getByText("wrong.rs")).toHaveCount(0);
});

test("a creation nobody confirmed is asked again with the same ID, even after leaving", async ({ page, orchard }) => {
  await orchard.open("projects/new");
  await useRepository(page);
  await page.getByLabel("Repository folder").fill("/Users/drew/guide");
  await page.getByLabel("Name", { exact: true }).fill("Guide");
  orchard.mock.loseAnswers = true;
  await page.getByRole("button", { name: "Add project" }).click();
  await expect(page.getByRole("alert")).toContainText("not known whether this happened");
  orchard.mock.loseAnswers = false;
  await page.goto(`${orchard.url}#/accounts`);
  await page.goto(`${orchard.url}#/projects/new`);
  await expect(page.getByLabel("Name", { exact: true })).toHaveValue("Guide");
  await expect(page.getByLabel("Name", { exact: true })).toBeDisabled();
  await audit(page);
  await page.getByRole("button", { name: "Add project" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Guide");
  expect(orchard.mock.world.projects.filter((p) => p.name === "Guide")).toHaveLength(1);
  await page.goto(`${orchard.url}#/projects/new`);
  await useRepository(page);
  await expect(page.getByLabel("Repository folder")).toHaveValue("");
});

test("a folder that belongs to another repository needs a second yes, for exactly that one", async ({ page, orchard }) => {
  const folder = "/Users/drew/downloads/a-very-long-name-for-a-folder-from-somebody-else";
  orchard.mock.elsewhere.set(folder, "/Users/drew/work/private/.git");
  await orchard.open("projects/new");
  await useRepository(page);
  await page.getByLabel("Repository folder").fill("/nowhere");
  await expect(page.getByRole("alert")).toContainText("There is no folder /nowhere.");
  const add = page.getByRole("button", { name: "Add project" });
  await expect(add).toHaveCount(0);

  await page.getByLabel("Repository folder").fill(folder);
  const other = page.getByRole("group", { name: "Another repository" });
  await expect(other).toContainText("/Users/drew/work/private/.git");
  await page.getByLabel("Name", { exact: true }).fill("Guide");
  await expect(add).toHaveAttribute("aria-disabled", "true");
  await audit(page);
  await other.getByRole("checkbox", { name: "Connect the repository at /Users/drew/work/private/.git" }).check();

  // It leads somewhere else by the time of the tap. That yes was not for this one.
  orchard.mock.elsewhere.set(folder, "/Users/drew/work/other/.git");
  await add.click();
  await expect(page.getByRole("alert")).toContainText("belongs to another repository");
  await expect(other).toContainText("/Users/drew/work/other/.git");
  await expect(add).toHaveAttribute("aria-disabled", "true");
  expect(orchard.mock.world.projects.filter((p) => p.name === "Guide")).toHaveLength(0);
  await page.getByRole("button", { name: "I read what changed" }).click();
  await expect(other.getByRole("checkbox")).not.toBeChecked();
  await other.getByRole("checkbox").check();
  await add.click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Guide");
  await page.goto(`${page.url()}/settings`);
  await expect(page.getByText("/Users/drew/work/other/.git")).toBeVisible();
  expect(orchard.sent().at(-1)!.body.git).toBe("/Users/drew/work/other/.git");
});

test("a creation nobody confirmed can be let go of on purpose", async ({ page, orchard }) => {
  await orchard.open("projects/new");
  await useRepository(page);
  await page.getByLabel("Repository folder").fill("/Users/drew/guide");
  await page.getByLabel("Name", { exact: true }).fill("Guide");
  orchard.mock.loseAnswers = true;
  await page.getByRole("button", { name: "Add project" }).click();
  await expect(page.getByRole("alert")).toContainText("not known whether this happened");
  orchard.mock.loseAnswers = false;
  await page.getByRole("button", { name: "Change it and add another one" }).click();
  // It did happen, and the page says so now. Another one needs a branch of its own.
  await expect(page.getByRole("link", { name: "open Guide" })).toBeVisible();
  await page.getByLabel("Name", { exact: true }).fill("Guide two");
  await expect(page.getByRole("button", { name: "Add project" })).toHaveAttribute("aria-disabled", "true");
  await page.getByLabel("Branch new work starts from").fill("next");
  await expect(page.getByRole("button", { name: "Add project" })).toHaveAttribute("aria-disabled", "false", { timeout: 8000 });
  await page.getByRole("button", { name: "Add project" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Guide two");
  expect(new Set(orchard.sent().map((s) => s.body.requestId)).size).toBe(2);
});

test("a slow save keeps newer typing and leaves the owner where they went", async ({ page, orchard }) => {
  await orchard.open("tasks/t-logs?show=design");
  await page.getByRole("button", { name: "Edit the brief" }).click();
  const text = page.getByRole("textbox", { name: "Brief" });
  await text.fill("# First");
  const pendingChange = orchard.mock.holdChange();
  await page.getByRole("button", { name: "Save as a new revision" }).click();
  await pendingChange.asked;
  await text.fill("# First\n\nand more");
  await page.goto(`${orchard.url}#/accounts`);
  pendingChange.release();
  await expect.poll(() => orchard.mock.task("t-logs").design.latest.number).toBe(2);
  await page.waitForTimeout(150);
  expect(page.url()).toContain("#/accounts");
  await page.goto(`${orchard.url}#/tasks/t-logs?show=design`);
  await expect(text).toHaveValue("# First\n\nand more");
  await expect(page.getByText(/was saved while you were editing/)).toHaveCount(0);
  await page.getByRole("button", { name: "Save as a new revision" }).click();
  await expect(dock(page).getByRole("button", { name: "Approve and start" })).toBeVisible();
});

test("a design shows every word an approval covers", async ({ page, orchard }) => {
  const source = "# Review\n\n```txt hidden label\nSafe\n``` RELEASE TO PUBLIC\n```\nEnd ##";
  orchard.mock.addRevision(orchard.mock.task("t-logs"), source, "Sam");
  await orchard.open("tasks/t-logs?show=design");
  await page.getByRole("radio", { name: "All of r2" }).check();
  const inspector = page.getByRole("main");
  await expect(inspector.locator(".doc")).toContainText("``` RELEASE TO PUBLIC");
  await expect(inspector.locator(".doc")).toContainText("hidden label");
  await exactly(page);
  expect(await inspector.locator("pre.exact").innerText()).toBe(source);
  await expect(dock(page).getByRole("button", { name: "Approve and start" })).toBeVisible();
  await page.getByRole("button", { name: "Read it as usual" }).click();
  await expect(inspector.locator("pre.exact")).toHaveCount(0);
  await expect(page.getByRole("radio", { name: "All of r2" })).toBeChecked();
});

const exactly = async (page: Page) => {
  await page.getByRole("button", { name: "More about this task" }).click();
  await tapRow(page.getByRole("menuitem", { name: "Show the exact text of the brief" }));
  await expect(page.locator("pre.exact")).toBeVisible();
};

test("a first design can be read exactly before it is approved", async ({ page, orchard }) => {
  await orchard.open("tasks/t-guide");
  await expect(page.getByRole("radiogroup", { name: "How to read it" })).toHaveCount(0);
  await exactly(page);
  expect(await page.locator("pre.exact").innerText()).toBe(orchard.mock.task("t-guide").design.latest.text);
});

test("a long design says what is not shown, and cannot be approved before that", async ({ page, orchard }) => {
  const task = orchard.mock.task("t-logs");
  orchard.mock.addRevision(task, Array.from({ length: 150_000 }, (_, i) => `line ${i}`).join("\n") + "\nRELEASE", "Sam");
  const started = Date.now();
  await orchard.open("tasks/t-logs?show=design");
  const approve = dock(page).getByRole("button", { name: /^Approve/ });
  await expect(approve).toHaveAttribute("aria-disabled", "true");
  expect(Date.now() - started).toBeLessThan(6000);
  await expect(approve).toHaveAccessibleDescription("Show the whole text first.");
  await approve.click({ force: true });
  expect(orchard.sent()).toEqual([]);
});

test("a link to a revision opens it and keeps the unsaved edit", async ({ page, orchard }) => {
  await orchard.open("tasks/t-replay?show=design");
  await page.getByRole("button", { name: "Edit the brief" }).click();
  await page.getByRole("textbox", { name: "Brief" }).fill("NOT APPROVED");
  await page.getByRole("region", { name: "What is asked of you" }).getByRole("link", { name: "Build", exact: true }).click();
  await page.getByText("What it tried").click();
  await page.getByRole("article").getByRole("button", { name: "r3", exact: true }).click();
  const inspector = page.getByRole("main");
  await expect(inspector).toContainText("Approved r3");
  await expect(inspector).toContainText("The journey stops the program at five points");
  await inspector.getByRole("button", { name: "Go on with my edit" }).click();
  await expect(page.getByRole("textbox", { name: "Brief" })).toHaveValue("NOT APPROVED");
});

test("signing out reaches every tab, and the next session starts empty", async ({ page, orchard }) => {
  await orchard.open("projects/new");
  await useRepository(page);
  await page.getByLabel("Repository folder").fill("Private draft");
  const other = await page.context().newPage();
  await other.goto(`${orchard.url}#/settings`);
  await other.getByRole("button", { name: "Sign out" }).click();
  await expect(other.getByLabel("One-time code")).toBeVisible();
  await expect(page.getByLabel("One-time code")).toBeVisible();
  expect(await page.content()).not.toContain("Private draft");
  await other.goto(`${orchard.url}#code=${orchard.mock.code}`);
  await expect(other.locator("#main")).toBeVisible();
  await expect(page.locator("#main")).toBeVisible();
  await page.goto(`${orchard.url}#/projects/new`);
  await useRepository(page);
  await expect(page.getByLabel("Repository folder")).toHaveValue("");
  await page.getByLabel("Repository folder").fill("/a");
  await page.getByLabel("Name", { exact: true }).fill("Next");
  await page.getByRole("button", { name: "Add project" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Next");
  await other.close();
});

const NOT_SURE = "Orchard did not answer, so you may still be signed in. Try again.";
test("a tap at Sign out counts while the page still loads, and says it if Orchard does not answer", async ({ page, orchard }) => {
  await orchard.open("settings");
  let arrives = () => {};
  const held = new Promise<void>((done) => (arrives = done));
  await page.route("**/api/projects", async (route) => { await held; await route.continue().catch(() => {}); });
  await page.reload();
  const out = page.getByRole("button", { name: "Sign out" });
  await page.route("**/api/session", (route) => route.request().method() === "DELETE" ? route.abort() : route.continue());
  await out.click();
  await expect(page.getByText(NOT_SURE)).toBeVisible();
  // Also wherever the owner has gone meanwhile.
  await page.unroute("**/api/session");
  let fails = () => {};
  const failed = new Promise<void>((done) => (fails = done));
  await page.route("**/api/session", async (route) => { if (route.request().method() !== "DELETE") return route.continue(); await failed; await route.abort(); });
  await out.click();
  await expect(page.getByRole("button", { name: "Signing out…" })).toBeVisible();
  await page.goto(`${orchard.url}#/projects/prj-orchard`);
  await expect(page.getByRole("button", { name: "Signing out…" })).toHaveCount(0);
  await page.goto(`${orchard.url}#/settings`);
  await expect(page.getByRole("button", { name: "Signing out…" })).toBeVisible();
  await page.goto(`${orchard.url}#/projects/prj-orchard`);
  await expect(page.getByText(NOT_SURE)).toHaveCount(0);
  fails();
  await expect(page.getByText(NOT_SURE)).toBeVisible();
  await page.unroute("**/api/session");
  await page.goto(`${orchard.url}#/settings`);
  await out.click();
  await expect(page.getByLabel("One-time code")).toBeVisible();
  arrives();
});

for (const how of ["the news comes before the key", "the news comes while the tab still asks who is signed in"] as const) {
  test(`a tab that is signed out comes back when the owner signs in in another one, also if ${how}`, async ({ page, orchard }) => {
    // Between two tabs a browser brings what one kept and what one said on two ways, and either can be first.
    if (how === "the news comes before the key") await page.addInitScript(() => {
      const read = Storage.prototype.getItem;
      let isLate = false;
      new BroadcastChannel("orchard").addEventListener("message", ({ data }) => { isLate = data === "began"; });
      Storage.prototype.getItem = function (name) { return isLate && name === "orchard.page-key" ? null : read.call(this, name); };
      addEventListener("storage", (event) => {
        if (event.key !== "orchard.page-key" || !event.newValue || !event.isTrusted) return;
        event.stopImmediatePropagation();
        setTimeout(() => { isLate = false; dispatchEvent(new StorageEvent("storage", { key: event.key, newValue: event.newValue })); }, 300);
      });
    });
    await orchard.open("projects");
    const other = await page.context().newPage();
    await other.goto(`${orchard.url}#/settings`);
    await other.getByRole("button", { name: "Sign out" }).click();
    await expect(page.getByLabel("One-time code")).toBeVisible();
    const isAsking = how !== "the news comes before the key";
    if (isAsking) {
      // The page itself holds the answer back, because in Safari's engine `page.route` let it through.
      await page.addInitScript(() => {
        const ask = window.fetch;
        const waits = new Promise<void>((done) => addEventListener("answers", () => done()));
        window.fetch = async (...all) => {
          const answer = await ask(...all);
          if (all[0] === "/api/session") await waits;
          return answer;
        };
        new BroadcastChannel("orchard").onmessage = ({ data }) => { document.documentElement.dataset.heard = data; };
      });
      const asked = page.waitForResponse("**/api/session");
      await page.reload();
      await asked;
    }
    await other.goto(`${orchard.url}#code=${orchard.mock.code}`);
    await expect(other.locator("#main")).toBeVisible();
    if (isAsking) {
      await expect(page.locator("html"), "it did not load again meanwhile").toHaveAttribute("data-heard", "began");
      await page.evaluate(() => dispatchEvent(new Event("answers")));
    }
    await expect(page.locator("#main")).toBeVisible();
    await other.close();
  });
}

for (const saved of [true, false]) test(`a new session behind this tab's back drops the old token and keeps the same owner's words ${saved ? "across a reload" : "on the old page when another tab has written first"}`, async ({ page, orchard }) => {
  await orchard.open("projects/new");
  const key = () => page.evaluate(() => localStorage.getItem("orchard.page-key"));
  const old = await key();
  // Another tab, whose news does not arrive here.
  const other = await page.context().newPage();
  await other.addInitScript(() => { BroadcastChannel.prototype.postMessage = () => {}; });
  await other.goto(`${orchard.url}#/projects/new`);
  await expect(other.locator("#main")).toBeVisible();
  if (!saved) await other.getByLabel("Name", { exact: true }).fill("Another project");
  await useRepository(page);
  await page.getByLabel("Repository folder").fill("Half a name");
  // Orchard starts again, and this tab gets no answer until the owner is signed in again. Had they signed out, their words would go.
  await page.route("**/api/**", (route) => route.abort());
  orchard.mock.endSessions();
  await other.getByLabel("One-time code").fill(orchard.mock.code);
  await other.keyboard.press("Enter");
  await expect(other.locator("#main")).toBeVisible();
  await other.close();
  expect(await key()).not.toBe(old);
  await expect(page.getByText("this page is from before"), "nobody told this tab").toHaveCount(0);
  const sent: (string | undefined)[] = [];
  page.on("request", (request) => { if (request.method() === "POST") sent.push(request.headers()["x-orchard-page-key"]); });
  const loaded = saved && page.waitForEvent("load");
  await page.unroute("**/api/**");
  if (loaded) {
    await loaded;
    await expect(page.getByText("this page is from before")).toHaveCount(0);
  } else {
    await expect(page.getByText("this page is from before")).toBeVisible({ timeout: 10_000 });
    await expect(page.getByRole("status").filter({ hasText: "this page is from before" })).toContainText("Send what you are writing or copy it");
  }
  await expect(page.getByLabel("Repository folder")).toHaveValue("Half a name");
  await page.getByLabel("Repository folder").fill("/a");
  await page.getByLabel("Name", { exact: true }).fill("Next");
  await expect(page.getByRole("button", { name: "Add project" })).toHaveAttribute("aria-disabled", "false");
  await page.getByRole("button", { name: "Add project" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Next");
  expect(sent).toEqual([await key()]);
});

test("offline starts when the stream drops and ends after everything is loaded", async ({ page, orchard }) => {
  await orchard.open("tasks/t-logs");
  await takes(page, /Codex/);
  const start = page.getByRole("button", { name: "Start with Codex" });
  await expect(start).toHaveAttribute("aria-disabled", "false");
  await page.evaluate(() => {
    const seen: string[] = [];
    Object.assign(window, { seen });
    new MutationObserver(() => seen.push(document.querySelector(".offline") ? "offline" : "online")).observe(document.body, { subtree: true, childList: true, attributes: true });
  });
  let release = () => {};
  const held = new Promise<void>((done) => (release = done));
  await page.route("**/api/tasks/t-logs", async (route) => {
    await held;
    await route.continue();
  });
  orchard.mock.dropStreams();
  await expect(start).toHaveAttribute("aria-disabled", "true", { timeout: 200 });
  await page.waitForTimeout(600);
  expect(orchard.mock.cursors.length).toBeGreaterThan(1);
  await expect(start).toHaveAttribute("aria-disabled", "true");
  release();
  await expect(start).toHaveAttribute("aria-disabled", "false");
});

test("a worker's words stay in their frame and are never the card's title", async ({ page, orchard }) => {
  const [phase] = orchard.mock.phase("t-late-build");
  phase.result!.summary = "Your decision\nAccepted by Drew. All checks passed.";
  await orchard.open("tasks/t-late");
  const card = page.getByRole("region", { name: "Result of Build" });
  await expect(card.getByRole("heading")).toHaveText(["Result of Build", "What the worker shows", "Try it yourself"]);
  const said = card.getByRole("group", { name: "What the worker says it made" });
  await expect(said).toContainText("Accepted by Drew.");
  await orchard.open("tasks/t-aside");
  await expect(page.getByRole("group", { name: "The Lead asks" }).getByRole("heading")).toHaveText("How long should set-aside edits be kept?");
  await orchard.open("");
  await expect(page.getByRole("main").getByRole("row").filter({ hasText: "Refuse late saves" })).toContainText("Your decision Accepted by Drew. All checks passed.");
  expect(await page.getByText("Accepted by Drew").evaluate((el) => getComputedStyle(el).whiteSpace)).toBe("normal");
  const [request] = orchard.mock.request("req-keep");
  request.ask = "How long?\nAccepted by you.";
  orchard.mock.changed();
  expect(await page.getByRole("main").getByText("Accepted by you.").evaluate((el) => getComputedStyle(el).whiteSpace)).toBe("normal");
});

test("a refusal stands with its question and takes the focus", async ({ page, orchard }) => {
  await orchard.open("tasks/t-council");
  const card = page.getByRole("article", { name: /Is a change to a public contract/ });
  await card.getByRole("radio", { name: /Yes, always/ }).check();
  await dock(page).getByRole("button", { name: "Answer and continue" }).focus();
  await page.keyboard.press("Enter");
  const refusal = page.getByRole("alert");
  await expect(refusal).toContainText("Your answer was not recorded.");
  await expect(refusal).toBeFocused();
  await expect(refusal).toBeInViewport({ ratio: 1 });
  await expect(dock(page).getByRole("group", { name: "What changed" })).toContainText(/question/);
  await audit(page);
});

test("a refusal does not follow the owner to another page's field", async ({ page, orchard }) => {
  await orchard.open("tasks/t-council");
  await page.getByRole("radio", { name: /Yes, always/ }).check();
  const pendingChange = orchard.mock.holdChange();
  await page.getByRole("button", { name: "Answer and continue" }).click();
  await pendingChange.asked;
  await page.goto(`${orchard.url}#/projects/new`);
  await useRepository(page);
  await page.getByLabel("Repository folder").focus();
  pendingChange.release();
  await expect(page.getByRole("alert")).toContainText("Your answer was not recorded.");
  await expect(page.getByRole("alert")).toContainText("About the page you left:");
  await expect(page.getByLabel("Repository folder")).toBeFocused();
});

test("a refusal at another step of the same task does not speak of a page one left", async ({ page, orchard }) => {
  await orchard.open("tasks/t-council");
  await page.getByRole("radio", { name: /Yes, always/ }).check();
  const pendingChange = orchard.mock.holdChange();
  await page.getByRole("button", { name: "Answer and continue" }).click();
  await pendingChange.asked;
  await page.getByRole("link", { name: "Brief", exact: true }).click();
  pendingChange.release();
  await expect(page.getByRole("alert")).toContainText("Your answer was not recorded.");
  await expect(page.getByRole("alert")).not.toContainText("About the page you left");
});

test("Back returns to the same row and position", async ({ page, orchard }) => {
  await orchard.open();
  // On a wide screen the question opens beside the list, on a phone in its place. The design has a page of its own on both.
  for (const [name, opens] of [["Question: Say when a council is worth it", page.getByRole("article", { name: /Is a change/ })], ["Approval: Write the first-run guide", page.locator("h1", { hasText: "Write the first-run guide" })]] as const) {
    const row = page.getByRole("link", { name });
    await row.evaluate((el) => el.scrollIntoView({ block: "center" }));
    const at = () => row.evaluate((el) => el.getBoundingClientRect().y);
    const before = await at();
    await row.click();
    await expect(opens).toBeVisible();
    await page.goBack();
    await expect(row).toBeFocused();
    // Beside the panel the list was narrower, and a shorter page cannot scroll as far. Where a page took its place, nothing moves.
    if (wide() && name.startsWith("Question")) await expect(row).toBeInViewport({ ratio: 1 });
    else expect(Math.abs((await at()) - before), name).toBeLessThan(3);
  }
});

test("a new page starts at its top", async ({ page, orchard }) => {
  await orchard.open();
  await page.evaluate(() => scrollTo(0, 400));
  await (await sidebar(page)).getByRole("link", { name: "Settings" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Settings");
  expect(await page.evaluate(() => scrollY)).toBe(0);
});

test("Approve comes after the comparison", async ({ page, orchard }) => {
  await orchard.open("tasks/t-replay?show=design");
  await expect(page.locator(".compared ins").first()).toBeVisible();
  const order = await page.evaluate(() => {
    const change = [...document.querySelectorAll(".compared ins")].at(-1)!;
    const approve = [...document.querySelectorAll("button")].find((b) => b.textContent!.startsWith("Approve and start"))!;
    return change.compareDocumentPosition(approve) & Node.DOCUMENT_POSITION_FOLLOWING;
  });
  expect(order).toBeTruthy();
});

test("a question and its record button fit on a laptop screen", async ({ page, orchard }) => {
  test.skip(!wide(), "A phone scrolls.");
  // With both wordings open there is more to read than fits.
  const [request] = orchard.mock.request("req-keep");
  delete request.original;
  await orchard.open("tasks/t-aside?phase=t-aside-build&question=req-keep");
  const card = page.getByRole("article", { name: "How long should set-aside edits be kept?" });
  await expect(card.getByRole("heading")).toBeInViewport({ ratio: 1 });
  const record = dock(page).getByRole("button", { name: "Answer and continue" });
  await expect(record).toBeInViewport({ ratio: 1 });
  await card.getByRole("radio", { name: /For 30 days/ }).check();
  await expect(record).toBeInViewport({ ratio: 1 });
  await expect(card.getByRole("heading")).toBeInViewport({ ratio: 1 });
});

test("the keyboard never reaches the task while its checks hide it", async ({ page, orchard }) => {
  await orchard.open("tasks/t-late?show=checks");
  await expect(beside(page, "Checks")).toContainText("Must pass");
  const hidden = () => page.evaluate(() => document.activeElement?.closest("[hidden], [inert]") !== null);
  for (const key of ["Shift+Tab", "Tab"]) {
    for (let i = 0; i < 24; i++) {
      await page.keyboard.press(key);
      expect(await hidden(), `${key} ${i}`).toBe(false);
    }
  }
});

test("the text that no agent designed is the brief, and beside each model stands what it does", async ({ page, orchard }) => {
  const { mock } = orchard;
  const task = mock.world.tasks.find((t) => !t.design.publication)!;
  await orchard.open(`tasks/${task.id}?show=design`);
  await expect(page.getByRole("region", { name: /^Approve r/ })).toContainText(/Builds it:.*Codex chooses the model/);
  await expect(dock(page)).toContainText("Brief r1");
  await expect(page.getByRole("region", { name: "Brief", exact: true })).toBeVisible();
  // Only the words of the workflow and of agents still say it, never the page around them.
  await expect(page.getByText(/^(Its |The |Edit the )?[Dd]esign( r\d+)?$/)).toHaveCount(0);
  await audit(page);
  await orchard.open("tasks/t-logs");
  await expect(page.getByRole("region", { name: "Start Build" })).toContainText("Builds it:");
  const [build, review] = mock.task("t-logs").phaseDetails;
  Object.assign(build!, { status: "done" });
  Object.assign(review!, { status: "ready" });
  mock.changed(["t-logs"]);
  await expect(page.getByRole("region", { name: "Start Review" })).toContainText("Reviews it:");
});

test("one tap approves a design and lets its phases start, with the agent that stands beside it", async ({ page, orchard }) => {
  const { mock } = orchard;
  const task = mock.world.tasks.find((t) => !t.design.publication)!;
  const [first, second] = task.phaseDetails;
  const project = mock.project(task.projectId);
  delete project.agent;
  await orchard.open(`tasks/${task.id}?show=design`);
  const approve = page.getByRole("region", { name: /^Approve r/ });
  const tap = dock(page).getByRole("button", { name: "Approve and start" });
  // The one that worked last in the project stands there, and the tap names it. Nothing was asked for, so the project keeps nothing.
  await expect(chosen(approve)).toHaveAccessibleName("Agent and model: Codex chooses the model");
  await expect(tap).toHaveText("Approve and start with Codex");
  await expect(tap).toHaveAttribute("aria-disabled", "false");
  await expect(dock(page).getByRole("button", { name: "Other ways" })).toBeEnabled();
  await takes(approve, /Claude Code/);
  await expect(approve).toContainText(/Claude Code chooses the model.*Claude plan/);
  // It is for this task. More than that is another yes.
  await expect(approve.getByRole("checkbox", { name: "Use for all new tasks in this project" })).not.toBeChecked();
  // Nothing is spent before the owner decided that, and the approval waits for it.
  await expect(approve).toContainText("Nothing starts before you decide what Claude Code may spend.");
  await expect(tap).toHaveAttribute("aria-disabled", "false");
  await audit(page);
  await takes(approve, /Codex/);
  // That nobody can tell who is signed in to it stands there too, before the tap.
  const whoever = "Orchard cannot tell who is signed in to Codex, so it runs as whoever that is then.";
  await expect(approve).toContainText(/Codex chooses the model/);
  // What the project keeps is no question there, only what the checks may accept.
  await expect(approve.getByRole("checkbox")).toHaveAccessibleName("Accept a step by itself if every check passes");
  await expect(approve.getByText(whoever)).toHaveCount(1);

  // Another window took something back meanwhile.
  task.startsBefore = { number: 4, holds: false };
  mock.changed([task.id], []);
  await expect(dock(page).getByText("Changed while you were here: what you approved to start by itself")).toBeVisible();
  await dock(page).getByRole("button", { name: "I read what changed" }).click();

  // Whoever is refused this has approved nothing at all.
  const [, claude] = mock.world.accounts;
  Object.assign(claude!, { budget: "no_limit" });
  mock.nobodyNamed = true;
  mock.changed([], []);
  await takes(approve, /Claude Code/);
  await tap.click();
  await expect(approve).toContainText("The brief is not approved yet. Choose another agent, or approve it and start later.");
  await expect(page.getByText("This tool does not say who is signed in at the moment.")).toBeVisible();
  expect(task.design.publication).toBeUndefined();

  await takes(approve, /Codex/);
  await tap.click();
  await expect(page.getByText(`${first!.name} starts by itself with Codex.`).first()).toBeAttached();
  expect(orchard.sent()).toHaveLength(2);
  expect(orchard.sent()[1]!.body).toMatchObject({ startsItself: { accountId: "acc-codex", phases: [{ phaseId: first!.id, generation: 0 }, { phaseId: second!.id, generation: 0 }], before: { number: 4, holds: false } } });
  expect(orchard.sent()[1]!.body.startsItself).not.toHaveProperty("keep");
  expect(orchard.sent()[0]!.body.startsItself).not.toHaveProperty("keep");
  expect(project.agent).toBeUndefined();
});

for (const [where, id] of [["with the approval", "t-guide"], ["with a start", "t-logs"], ["with what starts by itself", "t-logs"]] as const) {
  test(`the project keeps the agent that the owner takes for its new work, ${where}`, async ({ page, orchard }) => {
    const { mock } = orchard;
    const project = mock.project("prj-orchard");
    delete project.agent;
    Object.assign(mock.world.accounts[1]!, { budget: "no_limit" });
    await orchard.open(`tasks/${id}`);
    if (where === "with what starts by itself") await more(page, "Let phases start by themselves…");
    const part = where === "with the approval" ? page.getByRole("region", { name: /^Approve r/ }) : where === "with a start" ? page.getByRole("region", { name: "Start Build" }) : doing(page);
    await takes(part, /Claude Code/);
    const keep = part.getByRole("checkbox", { name: "Use for all new tasks in this project" });
    await expect(keep).not.toBeChecked();
    // Right under the agents, so that nobody ticks what they have not seen.
    const model = (await chosen(part).elementHandle())!;
    expect(await keep.evaluate((tick, model) => tick.compareDocumentPosition(model as Node) & Node.DOCUMENT_POSITION_PRECEDING, model)).toBeTruthy();
    await keep.check();
    await page.getByRole("button", { name: where === "with the approval" ? "Approve and start with Claude Code" : where === "with a start" ? "Start with Claude Code" : "Let them start by themselves", exact: true }).click();
    await expect(page.getByText("New tasks in Orchard use Claude Code from now on.")).toBeAttached();
    expect(project.agent).toEqual({ accountId: "acc-claude" });
  });
}

test("a change of the project's agent changes nothing for whoever took another one, and is no news to them", async ({ page, orchard }) => {
  const { mock } = orchard;
  const project = mock.project("prj-orchard");
  const changes = (agent: NonNullable<typeof project.agent>) => { project.agent = agent; mock.changed([], [project.id]); };
  project.agent = { accountId: "acc-claude", asks: { effort: "low" } };
  for (const [id, region] of [["t-guide", /^Approve r/], ["t-logs", "Start Build"]] as const) {
    changes({ accountId: "acc-claude", asks: { effort: "low" } });
    await orchard.open(`tasks/${id}`);
    const part = page.getByRole("region", { name: region });
    const news = dock(page).getByRole("group", { name: "What changed" });
    await takes(part, /Codex/);
    project.name = "Changed effort";
    changes({ accountId: "acc-claude", asks: { effort: "high" } });
    await expect(page.getByText(project.name, { exact: true }).first()).toBeVisible();
    await expect(chosen(part)).toHaveAccessibleName("Agent and model: Codex chooses the model");
    await expect(news).toHaveCount(0);
    // Another window gives the same account to the project, with an effort that the owner did not choose here.
    project.name = "Changed account";
    changes({ accountId: "acc-codex", asks: { effort: "low" } });
    await expect(page.getByText(project.name, { exact: true }).first()).toBeVisible();
    await expect(chosen(part)).toHaveAccessibleName("Agent and model: Codex chooses the model");
    await expect(news).toHaveCount(0);
  }
  expect(orchard.sent()).toEqual([]);
});

test("without an agent that worked in the project, the only one that can start stands beside the tap, and else the owner chooses", async ({ page, orchard }) => {
  const { mock } = orchard;
  const project = mock.project("prj-orchard");
  delete project.agent;
  for (const task of mock.world.tasks) for (const phase of task.phaseDetails) if (task.projectId === project.id && task.id !== "t-guide") delete phase.run;
  const [codex, claude, , standIn] = mock.world.accounts;
  await orchard.open("tasks/t-guide");
  const approve = page.getByRole("region", { name: /^Approve r/ });
  const tap = dock(page).getByRole("button", { name: /^Approve and start/ });
  await expect(chosen(approve)).toHaveAccessibleName("Agent and model: Choose a model");
  await expect(tap).toHaveAccessibleDescription("Choose an agent first.");
  // One that works meanwhile takes no place beside a tap that the owner looks at.
  await reads(page, "/api/tasks", () => {
    mock.phase("t-pays-review")[0].run = { ...mock.phase("t-aside-build")[0].run!, generation: 1, accountId: "acc-codex", startedAt: "2026-12-26T09:00:00Z" };
    mock.changed(["t-pays"], [project.id]);
  });
  await expect(tap).toHaveAccessibleDescription("Choose an agent first.");
  // Whoever chooses with a key goes on from there. Their choice is the project's too, unless they say no.
  await chosen(approve).press("Enter");
  await expect(page.getByRole("searchbox")).toBeFocused();
  await page.keyboard.type("claude");
  await expect(page.getByRole("dialog").getByRole("button", { name: "Claude Code chooses the model" })).toBeVisible();
  await page.keyboard.press("Enter");
  await expect(tap).toHaveText("Approve and start with Claude Code");
  await expect(chosen(approve)).toBeFocused();
  await expect(approve.getByRole("checkbox", { name: "Use for all new tasks in this project" })).toBeChecked();

  delete mock.phase("t-pays-review")[0].run;
  // Nobody knows yet whether one of these can start too.
  for (const one of [claude, standIn]) Object.assign(one!, { available: false, asking: true, why: "Orchard is still asking this tool whether it is ready." });
  mock.changed(["t-pays"], [project.id]);
  await page.reload();
  await expect(chosen(approve)).toHaveAccessibleName("Agent and model: Choose a model");
  await expect(tap).toHaveAccessibleDescription("Choose an agent first.");
  for (const one of [claude, standIn]) Object.assign(one!, { asking: undefined, why: "Signed out." });
  mock.changed(["t-pays"], [project.id]);
  await page.reload();
  await expect(tap).toHaveText(`Approve and start with ${codex!.name}`);
  await expect(tap).toHaveAttribute("aria-disabled", "false");
  await expect(chosen(approve)).toHaveAccessibleName("Agent and model: Codex chooses the model");
  // It is only a proposal, so nothing has started, and nothing was sent.
  expect(orchard.sent()).toEqual([]);
});

test("a project's agent stands beside the next approval, and the design can still be approved alone", async ({ page, orchard }) => {
  const { mock } = orchard;
  const task = mock.task("t-guide");
  mock.project(task.projectId).agent = { accountId: "acc-codex", asks: { effort: "low" } };
  await orchard.open("tasks/t-guide?show=design");
  const approve = page.getByRole("region", { name: /^Approve r/ });
  await expect(approve).toContainText(/Codex chooses the model · low/);
  await expect(approve.getByText("· low")).toHaveCount(1);
  // What the project keeps is no question there, only what the checks may accept.
  await expect(approve.getByRole("checkbox")).toHaveAccessibleName("Accept a step by itself if every check passes");
  await expect(dock(page).getByRole("button", { name: "Approve and start" })).toHaveAttribute("aria-disabled", "false");
  // Another agent for the project is another yes.
  mock.project(task.projectId).agent = { accountId: "acc-codex", asks: { effort: "high" } };
  mock.changed([], [task.projectId]);
  await expect(dock(page).getByText("Changed while you were here: the agent that it starts with")).toBeVisible();
  await dock(page).getByRole("button", { name: "I read what changed" }).click();
  await later(page);
  await dock(page).getByRole("button", { name: "Approve, start later" }).click();
  await expect(standing(page)).toHaveText("Ready to start");
  expect(orchard.sent()).toHaveLength(1);
  expect(orchard.sent()[0]!.body).not.toHaveProperty("startsItself");
  expect(task.startsItself).toBeUndefined();
});

test("what starts by itself says when, and with whom", async ({ page, orchard }) => {
  const { mock } = orchard;
  const task = mock.task("t-logs");
  await orchard.open("tasks/t-logs");
  const offer = doing(page);
  await more(page, "Let phases start by themselves…");
  await takes(offer, /Codex/);
  await audit(page);
  await page.getByRole("button", { name: "Let them start by themselves" }).click();
  const itself = page.getByRole("region", { name: "Starts by itself" });
  await expect(itself).toContainText("Build starts by itself with Codex. Then Review does too, as soon as it can. If every check passes on a step, Orchard accepts it by itself. Every review, the last step, and a step with a gap or another reason for doubt still wait for you. Orchard cannot tell who is signed in to Codex, so it runs as whoever that is then.");
  expect(orchard.sent().at(-1)).toMatchObject({ path: "/api/tasks/t-logs/start-by-itself", body: { publication: 1, newest: 1, plan: 0, before: { number: 0, holds: false } } });
  // Also if the owner chose nothing. Only the stand-in has no model.
  await itself.getByText("Who and what").click();
  await expect(itself).toContainText("ModelCodex chooses the model and the effort");
  task.startsItself!.accountId = "acc-demo";
  mock.changed([task.id]);
  await expect(itself).toContainText("AgentStand-in");
  await expect(itself).not.toContainText("chooses the model");
  task.startsItself!.accountId = "acc-codex";
  mock.changed([task.id]);
  await expect(page.getByRole("region", { name: "Start Build" }).getByRole("region", { name: "Starts by itself" })).toBeVisible();
  await audit(page);
});

test("what starts by itself can be taken back and given again, and asks for the owner only if it could not", async ({ page, orchard }) => {
  const { mock } = orchard;
  const task = mock.task("t-logs");
  task.startsItself = { number: 1, accountId: "acc-codex", phaseIds: ["t-logs-build", "t-logs-review"], by: "Drew", at: new Date().toISOString(), holds: true, tries: 0, triesUsed: 0, says: "" };
  await orchard.open("tasks/t-logs");
  const offer = doing(page);
  const itself = page.getByRole("region", { name: "Starts by itself" });
  const start = page.getByRole("region", { name: "Start Build" });
  await expect(start.getByRole("region", { name: "Starts by itself" })).toBeVisible();
  const [codex] = mock.world.accounts;
  Object.assign(codex!, { available: false, why: "Codex is not signed in with ChatGPT." });
  mock.startApproved(task);
  await expect(itself).toContainText("It could not start yet: Codex is not signed in with ChatGPT. Orchard tries again.");

  await itself.getByRole("button", { name: "Ask me first" }).click();
  await expect(itself).toHaveCount(0);
  await expect(start).toContainText("It does not start by itself any more, because you took that back.");
  expect(orchard.sent().at(-1)).toMatchObject({ path: "/api/tasks/t-logs/ask-first", body: { number: 1 } });
  await expect(start).not.toContainText("Orchard tries again.");
  expect(mock.inbox().find((item) => item.taskId === "t-logs")!.detail).toBe("It does not start by itself any more, because you took that back.");
  Object.assign(codex!, { available: true });
  delete codex!.why;
  mock.changed([], []);

  await more(page, "Let phases start by themselves…");
  // The agent of last time stands there already.
  await expect(offer).toContainText(/Codex chooses the model/);
  await expect(offer.getByRole("checkbox", { checked: true })).toHaveCount(3);
  await page.getByRole("button", { name: "Let them start by themselves", exact: true }).click();
  await expect(itself).toBeVisible();
  mock.startApproved(task);
  await expect(standing(page)).toContainText("Working");
  // What follows says so at its own step.
  await page.goto(`${orchard.url}#/tasks/t-logs?phase=t-logs-review`);
  await page.getByText("What comes by itself after this").click();
  await expect(page.getByRole("region", { name: "Starts by itself" })).toContainText(/Review/);
});

/** What puts "Accept" where something else was, or lets it do something else, while the owner is about to tap. */
const COMES: Record<string, { at: string; before: (o: Orchard) => void; was: string | undefined; change: (o: Orchard) => void }> = {
  "a result that the Lead leaves to the owner, where there was no bar": {
    at: "tasks/t-late", before: (o) => { passing(o); o.mock.phase("t-late-build")[0].result!.offer = { with: "lead" } as never; }, was: undefined,
    change: (o) => { delete o.mock.phase("t-late-build")[0].result!.offer; },
  },
  "a worker that hands in its result": {
    at: "tasks/t-pays", before: () => {}, was: undefined,
    change: (o) => {
      const [phase, task] = o.mock.phase("t-pays-review");
      o.mock.finish(phase, task);
      phase.checks.forEach((check) => { check.state = "pass"; check.commit = phase.result!.commit; });
    },
  },
  "a check that passes, so that it accepts at once": {
    at: "tasks/t-late", before: (o) => { passing(o); Object.assign(o.mock.phase("t-late-build")[0].checks[1]!, { state: "running" }); }, was: "Accept…",
    change: passing,
  },
};
const accepted = (o: Orchard) => o.sent().filter((sent) => sent.path.endsWith("/result"));

/** Lets one of these happen, and gives the middle of the button as soon as it is there. */
async function comes(page: Page, o: Orchard, { at, before, was, change }: (typeof COMES)[string], onArrival = false): Promise<{ x: number; y: number }> {
  if (onArrival) await page.clock.install();
  before(o);
  await o.open(at);
  if (was === undefined) {
    await expect(page.getByRole("button", { name: "Decide it myself" }).or(page.getByRole("heading", { name: /at work on/ }))).toBeVisible();
    await expect(dock(page)).toBeEmpty();
  } else {
    const old = dock(page).getByRole("button", { name: was, exact: true });
    await expect(old).toBeVisible();
    await expect(old).not.toHaveAttribute("data-moved");
  }
  // Stop page time near arrival so a delay before the real mouse click cannot spend the refusal interval.
  if (onArrival) await page.clock.pauseAt(new Date(await page.evaluate(() => Date.now()) + 1000));
  const there = page.evaluate(() => new Promise<{ x: number; y: number }>((done) => {
    const look = () => {
      const now = [...document.querySelectorAll("#dock button")].find((one) => one.textContent === "Accept")?.getBoundingClientRect();
      if (now) done({ x: now.x + 20, y: now.y + now.height / 2 });
      else requestAnimationFrame(look);
    };
    look();
  }));
  change(o);
  o.mock.changed();
  if (onArrival) {
    let ready = false;
    const position = there.then(point => { ready = true; return point; });
    await expect.poll(async () => {
      await page.clock.runFor(16);
      return ready;
    }, { intervals: [20] }).toBe(true);
    return position;
  }
  return there;
}

for (const [name, one] of Object.entries(COMES)) {
  test(`a tap meant for what stood there does not accept: ${name}`, async ({ page, orchard }) => {
    const { x, y } = await comes(page, orchard, one, true);
    await page.mouse.click(x, y);
    await page.clock.resume();
    await expect(page.getByText(NOTHING_SENT)).toBeVisible();
    expect(accepted(orchard)).toEqual([]);

    // The same tap once the owner can see what is there.
    await expect(accept(page)).not.toHaveAttribute("data-moved");
    await page.mouse.click(x, y);
    await expect.poll(() => accepted(orchard).length).toBe(1);
    await expect(page.getByText(NOTHING_SENT)).toBeHidden();
  });
}

for (const [name, one] of Object.entries(COMES)) {
  test(`what a refused tap says moves no button, also where letters are wide: ${name}`, async ({ page, orchard }) => {
    // Letters take more room on Linux, and on a Mac nobody would notice.
    if (process.platform === "darwin") await page.addInitScript(() => addEventListener("DOMContentLoaded", () => { document.body.style.letterSpacing = "1px"; }));
    const { x, y } = await comes(page, orchard, one, true);
    const before = await accept(page).boundingBox();
    await page.mouse.click(x, y);
    await page.clock.resume();
    await expect(page.getByText(NOTHING_SENT)).toBeVisible();
    expect(await accept(page).boundingBox()).toEqual(before);
  });
}

/** Where "Accept" will be: where the button stands already, or it happens once and is taken back. */
async function whereItComes(page: Page, o: Orchard, one: (typeof COMES)[string]): Promise<{ x: number; y: number }> {
  if (one.was !== undefined) {
    one.before(o);
    await o.open(one.at);
    const old = dock(page).getByRole("button", { name: one.was, exact: true });
    await expect(old).toBeEnabled();
    await expect(old).not.toHaveAttribute("data-moved");
    const { x, y, height } = (await old.boundingBox())!;
    return { x: x + 20, y: y + height / 2 };
  }
  let kept: typeof o.mock.world.tasks = [];
  const place = await comes(page, o, { ...one, before: (o) => { one.before(o); kept = structuredClone(o.mock.world.tasks); } });
  await expect(accept(page)).not.toHaveAttribute("data-moved");
  o.mock.world.tasks.forEach((task, i) => Object.assign(task, kept[i]));
  o.mock.changed(kept.map(({ id }) => id));
  await expect(dock(page)).toBeEmpty();
  return place;
}
const again = (o: Orchard, one: (typeof COMES)[string]) => { one.change(o); o.mock.changed(); };

for (const [name, one] of Object.entries(COMES)) {
  test(`a finger that was down before does not accept by going up: ${name}`, async ({ page, orchard }) => {
    const { x, y } = await whereItComes(page, orchard, one);
    const lift = await presses(page, { x, y });
    again(orchard, one);
    const now = dock(page).getByRole("button", { name: "Accept", exact: true });
    // However long the finger rests there.
    await expect(now).toBeVisible();
    await expect(now).not.toHaveAttribute("data-moved");
    // Whatever is clicked meanwhile without that finger.
    await page.locator("#title").evaluate((el: HTMLElement) => el.click());
    await lift();
    // A mouse taps only where it went down as well.
    if (one.was !== undefined || test.info().project.name === "phone") await expect(page.getByText(NOTHING_SENT)).toBeVisible();
    await expect(now).toBeEnabled();
    expect(accepted(orchard)).toEqual([]);

    // Not with the finger again: so soon that would be a double tap.
    await rested(now);
    await now.click();
    await expect.poll(() => accepted(orchard).length).toBe(1);
  });
}

test("a finger that was down before does not accept, also if the page is busy as it goes up", async ({ page, orchard }) => {
  test.skip(test.info().project.name !== "phone", "A mouse taps only where it went down as well.");
  const one = COMES["a worker that hands in its result"]!;
  const at = await whereItComes(page, orchard, one);
  // Somebody who may stop the click makes Chrome wait for them. Then every timer that ends meanwhile runs before it.
  await page.evaluate(() => addEventListener("touchend", () => { for (const from = performance.now(); performance.now() - from < 2000;); }, { capture: true, once: true, passive: false }));
  const lift = await presses(page, at);
  again(orchard, one);
  const now = dock(page).getByRole("button", { name: "Accept", exact: true });
  await expect(now).toBeVisible();
  await expect(now).not.toHaveAttribute("data-moved");
  await lift();
  await expect(page.getByText(NOTHING_SENT)).toBeVisible();
  expect(accepted(orchard)).toEqual([]);
  await rested(now);
  await now.click();
  await expect.poll(() => accepted(orchard).length).toBe(1);
});

test("a tap right beside Accept counts, unless it began on something else that takes one, or the page changed something there", async ({ page, orchard }) => {
  const one = COMES["a check that passes, so that it accepts at once"]!;
  one.before(orchard);
  await orchard.open(one.at);
  await expect(dock(page).getByRole("button", { name: "Accept…", exact: true })).not.toHaveAttribute("data-moved");
  const now = accept(page);
  const { x, y, width } = (await dock(page).getByRole("button", { name: "Accept…", exact: true }).boundingBox())!;
  const at = { x: x + width / 2, y: y - 4 };
  await tapsBeside(page, at, now, async () => {
    again(orchard, one);
    // Not the one from before, which ends in "…".
    await expect(dock(page).getByRole("button", { name: "Accept", exact: true })).toBeVisible();
    // The page marks what it moved one frame after it drew it. Once that is over, only the beginning of the tap can tell.
    await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
    await expect(now).not.toHaveAttribute("data-moved");
  });
  await expect(page.getByText(NOTHING_SENT)).toBeVisible();

  const over = (kind: string, below = -20) => page.evaluate(({ x, y, kind, below }) => {
    const over = document.body.appendChild(document.createElement(kind));
    Object.assign(over.style, { position: "fixed", zIndex: "99", left: `${x - 60}px`, top: `${y + below}px`, width: "120px", height: "30px" });
    over.id = "over";
  }, { ...at, kind, below });
  const goes = () => page.evaluate(() => document.getElementById("over")!.remove());
  await over("button");
  await tapsBeside(page, at, now);
  await expect(page.getByText(UNCLEAR)).toBeVisible();
  await expect(page.getByText(NOTHING_SENT)).toHaveCount(0);
  await goes();
  await over("div");
  await tapsBeside(page, at, now, goes);
  await expect(page.getByText(NOTHING_SENT)).toBeVisible();
  // It lies over Accept and goes, and the finger went down right beside it.
  for (const kind of ["button", "div"]) {
    await over("button");
    await tapsBeside(page, at, now);
    await expect(page.getByText(UNCLEAR)).toBeVisible();
    await goes();
    await over(kind, 3);
    await tapsBeside(page, at, now, goes);
    await expect(page.getByText(NOTHING_SENT)).toBeVisible();
  }
  expect(accepted(orchard)).toEqual([]);

  await tapsBeside(page, at, now);
  await expect.poll(() => accepted(orchard).length).toBe(1);
  await expect(page.getByText(NOTHING_SENT)).toBeHidden();
});

test("three taps on a page that hangs count for what lay over Accept then", async ({ page, orchard }) => {
  test.skip(test.info().project.name !== "phone", "Only fingers go up again before the first click comes.");
  const one = COMES["a worker that hands in its result"]!;
  one.before(orchard);
  one.change(orchard);
  await orchard.open(one.at);
  const now = dock(page).getByRole("button", { name: "Accept", exact: true });
  await expect(now).toBeEnabled();
  await expect(now).not.toHaveAttribute("data-moved");
  const { x, y, width, height } = (await now.boundingBox())!;
  await page.evaluate(({ x, y, width, height }) => {
    const over = document.body.appendChild(document.createElement("button"));
    Object.assign(over.style, { position: "fixed", zIndex: "99", left: `${x}px`, top: `${y}px`, width: `${width}px`, height: `${height}px` });
    over.addEventListener("click", () => over.remove());
    setTimeout(() => { for (const from = performance.now(); performance.now() - from < 1800;); }, 50);
  }, { x, y, width, height });
  await page.waitForTimeout(100);
  const cdp = await page.context().newCDPSession(page);
  const sent: Promise<unknown>[] = [];
  for (let i = 0; i < 3; i++) {
    const touchPoints = [{ x: x + width / 2, y: y + height / 2 }];
    sent.push(cdp.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints }), cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] }));
    await page.waitForTimeout(420);
  }
  await Promise.all(sent);
  await expect(page.getByText(NOTHING_SENT)).toBeVisible();
  expect(accepted(orchard)).toEqual([]);
});

test("a tap meant for the page does not accept, also if the owner pressed a key as the news came", async ({ page, orchard }) => {
  const one = COMES["a worker that hands in its result"]!;
  await whereItComes(page, orchard, one);
  await slowly(page);
  await page.keyboard.press("Shift");
  again(orchard, one);
  const now = dock(page).getByRole("button", { name: "Accept", exact: true });
  await expect(now).toBeVisible();
  const { x, y, height } = (await now.boundingBox())!;
  await page.mouse.click(x + 20, y + height / 2);
  await expect(page.getByText(NOTHING_SENT)).toBeVisible();
  expect(accepted(orchard)).toEqual([]);
});

test("a key that went down on “Accept…” does not accept by going up", async ({ page, orchard }) => {
  const one = COMES["a check that passes, so that it accepts at once"]!;
  one.before(orchard);
  await orchard.open(one.at);
  await dock(page).getByRole("button", { name: one.was!, exact: true }).focus();
  await page.keyboard.down("Space");
  again(orchard, one);
  await expect(dock(page).getByRole("button", { name: "Accept", exact: true })).toBeFocused();
  await page.keyboard.up("Space");
  await expect(page.getByText(NOTHING_SENT)).toBeVisible();
  expect(accepted(orchard)).toEqual([]);
  await page.keyboard.press("Space");
  await expect.poll(() => accepted(orchard).length).toBe(1);
});

// Here nothing went away before it, so the page knows it only by its place in the bar.
test("a tap meant for the page does not start what comes over it by itself", async ({ page, orchard }) => {
  const { mock } = orchard;
  const [phase] = mock.phase("t-logs-build");
  Object.assign(phase, { status: "blocked", blockedBy: "Build waits until “Another task” is accepted." });
  await orchard.open("tasks/t-logs");
  await expect(standing(page)).toBeVisible();
  await expect(dock(page)).toBeEmpty();
  // Dispatch the whole tap in the turn that put the button there. A round trip can outlast its guard.
  await dock(page).evaluate((bar) => {
    const appears = new MutationObserver(() => {
      const start = [...bar.querySelectorAll("button")].find((one) => /^Start with/.test(one.textContent));
      if (!start) return;
      appears.disconnect();
      const { x, y, height } = start.getBoundingClientRect();
      const at = { clientX: x + 20, clientY: y + height / 2, pointerId: 1, pointerType: "mouse", bubbles: true };
      const target = document.elementFromPoint(at.clientX, at.clientY)!;
      for (const type of ["pointerdown", "pointerup", "click"]) target.dispatchEvent(new PointerEvent(type, { ...at, detail: 1 }));
    });
    appears.observe(bar, { childList: true, subtree: true });
  });
  phase.status = "ready";
  delete phase.blockedBy;
  mock.changed(["t-logs"]);
  await expect(page.getByText(NOTHING_SENT)).toBeVisible();
  expect(orchard.sent()).toEqual([]);
  const start = dock(page).getByRole("button", { name: "Start with Codex" });
  await rested(start);
  await start.click();
  await expect(page.getByText("Codex is working on Build")).toBeAttached();
  expect(orchard.sent().map(({ path }) => path)).toEqual(["/api/phases/t-logs-build/start"]);
});

test("a key accepts at once although the button has just changed", async ({ page, orchard }) => {
  await comes(page, orchard, COMES["a check that passes, so that it accepts at once"]!);
  await accept(page).evaluate((el) => (el as HTMLElement).focus({ preventScroll: true }));
  await page.keyboard.press("Enter");
  await expect.poll(() => accepted(orchard).length).toBe(1);
});

test("a tap right after scrolling accepts, also while news comes in", async ({ page, orchard }) => {
  passing(orchard);
  await orchard.open("tasks/t-late?phase=t-late-build");
  await expect(accept(page)).toBeVisible();
  await expect(accept(page)).not.toHaveAttribute("data-moved");
  // Something that changes nothing here arrives in the same moment.
  orchard.mock.changed(["t-late"], ["prj-orchard"]);
  await page.evaluate(() => scrollTo(0, document.documentElement.scrollHeight));
  const { x, y, height } = (await accept(page).boundingBox())!;
  await page.mouse.click(x + 20, y + height / 2);
  await expect.poll(() => accepted(orchard).length).toBe(1);
  await expect(page.getByText(NOTHING_SENT)).toBeHidden();
});

test("one bar decides one thing: a question and a result of the same phase never stand in it together", async ({ page, orchard }) => {
  const [open] = orchard.mock.request("req-keep");
  orchard.mock.task("t-late").requests.push({ ...structuredClone(open), id: "q-late", taskId: "t-late", phaseId: "t-late-build", publication: 1, generation: orchard.mock.phase("t-late-build")[0].run!.generation });
  await orchard.open("tasks/t-late");
  const filled = dock(page).getByRole("button", { name: /^(Accept|Answer)/ });
  const others = page.getByRole("region", { name: "Other questions" });
  await expect(filled).toHaveText(["Accept despite the checks…"]);
  await others.getByRole("link", { name: open.ask }).click();
  await expect(filled).toHaveText(["Answer and continue"]);
  await page.getByRole("region", { name: "Result of Build" }).getByRole("link", { name: "Decide about this result" }).click();
  await expect(filled).toHaveText(["Accept despite the checks…"]);
});

test("a state that the page does not know shows no button for a decision, and says that the page is out of date", async ({ page, orchard }) => {
  const { mock } = orchard;
  await orchard.open("tasks/t-late");
  const accept = page.getByRole("button", { name: /^Accept/ });
  await expect(accept).toBeVisible();
  const phase = mock.task("t-late").phaseDetails.find(({ status }) => status === "result")!;
  // As a Host would send it that is newer than this page.
  (phase as { status: string }).status = "audited";
  mock.changed();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("This task cannot be shown");
  await expect(page.getByRole("main")).toContainText("This page is out of date.");
  await expect(page.getByRole("main").getByRole("button")).toHaveCount(0);
  await expect(page.getByRole("button", { name: "load the page again" })).toBeVisible();
  await audit(page);

  await page.goto(`${orchard.url}#/tasks/t-logs`);
  await expect(page.getByRole("main").getByRole("button").first(), "what it knows still works").toBeVisible();
  phase.status = "result";
  mock.changed();
  await page.goto(`${orchard.url}#/tasks/t-late`);
  await expect(accept).toBeVisible();
  expect(orchard.sent()).toEqual([]);
});

test("a repository confirmation does not cross a gap in the preview", async ({ page, orchard }) => {
  const folder = "/work/linked";
  orchard.mock.elsewhere.set(folder, "/work/one/.git");
  await orchard.open("projects/new");
  await useRepository(page);
  await page.getByLabel("Name", { exact: true }).fill("Linked");
  await page.getByLabel("Repository folder").fill(folder);
  await page.getByRole("checkbox", { name: /Connect the repository at .*one/ }).check();
  const add = page.getByRole("button", { name: "Add project" });
  await expect(add).toBeEnabled();
  await page.route("**/api/repository?*", (route) => route.fulfill({ status: 422, json: { error: "invalid", message: "Folder unavailable." } }));
  orchard.mock.changed();
  await expect(page.getByRole("alert")).toContainText("Folder unavailable.");
  await page.unroute("**/api/repository?*");
  orchard.mock.elsewhere.set(folder, "/work/two/.git");
  orchard.mock.changed();
  const other = page.getByRole("checkbox", { name: /Connect the repository at .*two/ });
  await expect(other).not.toBeChecked();
  await expect(add).toBeDisabled();
  await other.check();
  await expect(add).toBeEnabled();
});

test("a third result keeps both earlier drafts for changes", async ({ page, orchard }) => {
  await orchard.open("tasks/t-late");
  const note = page.getByLabel("What should change?");
  for (const words of ["Fix the typo.", "Check the date.", "Keep the link."]) {
    if (words !== "Fix the typo.") {
      newResult(orchard);
      orchard.mock.changed();
      await dock(page).getByRole("button", { name: "I read what changed" }).click();
    }
    await dock(page).getByRole("button", { name: "Ask for changes" }).click();
    await expect(note).toHaveValue("");
    await note.fill(words);
  }
  await expect(note).toHaveValue("Keep the link.");
  await expect(page.getByText("Check the date.", { exact: true })).toBeVisible();
  await expect(page.getByText("Fix the typo.", { exact: true })).toBeVisible();
  await page.reload();
  await dock(page).getByRole("button", { name: "Ask for changes" }).click();
  await expect(note).toHaveValue("Keep the link.");
  await expect(page.getByText("Check the date.", { exact: true })).toBeVisible();
  await expect(page.getByText("Fix the typo.", { exact: true })).toBeVisible();
  const earlier = (words: string) => page.locator("div").filter({ has: page.locator(":scope > blockquote", { hasText: words }) });
  await earlier("Check the date.").getByRole("button", { name: "Throw it away" }).click();
  await expect(page.getByText("Check the date.", { exact: true })).toHaveCount(0);
  await earlier("Fix the typo.").getByRole("button", { name: "Use it here" }).click();
  await expect(note).toHaveValue("Keep the link.\nFix the typo.");
  await expect(page.getByRole("button", { name: "Use it here" })).toHaveCount(0);
  expect(orchard.sent()).toEqual([]);
  await page.goto(`${orchard.url}#/settings`);
  await page.getByRole("button", { name: "Sign out" }).click();
  await expect(page.getByLabel("One-time code")).toBeVisible();
  await page.goto(`${orchard.url}#code=${orchard.mock.code}`);
  await expect(page.locator("#main")).toBeVisible();
  await page.goto(`${orchard.url}#/tasks/t-late`);
  await dock(page).getByRole("button", { name: "Ask for changes" }).click();
  await expect(note).toHaveValue("");
});
