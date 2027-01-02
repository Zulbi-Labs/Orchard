// Guards tap: what the owner is asked about says first who did what
import type { Orchard } from "./orchard.ts";
import { audit, dock, doing, expect, standing, step, test } from "./orchard.ts";

// A task that waits for the owner says so, once, and in the same way on its page, on Home and in the lists.

const asked = (page: Parameters<typeof standing>[0]) => page.getByRole("region", { name: "What is asked of you" });
const USED_UP = "Recovery journey failed, and both tries are used up.";
/** Longer than its box, with the one failure far from both ends. */
const lines = (failed: string) => [...Array.from({ length: 60 }, (_, i) => `✔ before ${i} (1.2ms)`), failed, ...Array.from({ length: 90 }, (_, i) => `✔ after ${i} (1.2ms)`)].join("\n");

/** Its last try failed, and the Host left the output with the phase for whoever comes next, as it does. */
function usedUp({ mock }: Orchard, output: string) {
  const [phase] = mock.phase("t-late-build");
  const check = phase.checks[1]!;
  phase.checks.forEach((one) => (one.state = "pass"));
  Object.assign(check, { state: "fail", output });
  const { commit, at } = phase.result!;
  phase.tries = { all: [], next: { is: "owner", says: USED_UP } };
  phase.waiting = [{ id: "m1", kind: "check", text: `${check.name}: fail`, at, check: { name: check.name, state: "fail", commit, output } }];
  return phase;
}

/** Accepted, and nothing was sent. */
function accepted({ mock }: Orchard) {
  const task = mock.task("t-late");
  for (const phase of task.phaseDetails) {
    phase.status = "done";
    phase.checks.forEach((one) => (one.state = "pass"));
    if (phase.result) phase.result.decision = { kind: "accepted", by: "Drew", at: "2026-12-21T09:00:00Z" };
  }
  task.phaseDetails.at(-1)!.result ??= structuredClone(task.phaseDetails[0]!.result!);
  for (const one of task.requests) if (one.state === "open") one.state = "closed";
  task.stage = "on_its_way";
  mock.project(task.projectId).upstream ??= { host: "github.com", repository: "drew/orchard", branch: "main" } as never;
  return task;
}

/** Its pull request is open and has all of it. */
function opened(task: ReturnType<typeof accepted>) {
  const delivered = task.phaseDetails.at(-1)!.result!.id;
  task.pullRequest = {
    shown: { id: "s1", tries: 1 }, state: "opened", stands: "open", holdsAccepted: true, number: 7, resultId: delivered, host: "github.com", repository: "drew/orchard", base: "main", branch: "orchard/late",
    commit: "0123456789ab", title: task.title, sentAt: "2026-12-21T09:00:00Z", letBe: false, left: [], changed: false, onto: false, draft: false, notLinked: false,
  } as never;
}

test("a result whose tries are used up says why it waits for the owner, and promises no next worker", async ({ page, orchard }) => {
  const phase = usedUp(orchard, lines("✖ keeps the day (3.1ms)"));
  phase.waiting.push({ id: "m2", kind: "note", text: "Ring twice.", at: phase.result!.at });
  await orchard.open("tasks/t-late");
  await expect(asked(page).locator("p").first()).toHaveText(USED_UP);
  await expect(asked(page)).toContainText("It is yours to decide.");
  await expect(page.getByText(USED_UP), "it is said once").toHaveCount(1);
  await expect(page.getByText("Waiting for the next worker")).toHaveCount(0);
  await expect(page.getByRole("heading", { name: "Only if this result goes back, the next worker gets this" })).toHaveCount(1);
  await expect(page.getByText("Ring twice.")).toBeVisible();
  await audit(page);
});

test("what a failed check printed stands there once, opened at the first failure", async ({ page, orchard }) => {
  const phase = usedUp(orchard, lines("✖ keeps the day (3.1ms)"));
  await orchard.open("tasks/t-late");
  const output = page.locator("#main pre").filter({ hasText: "before 1 " });
  await expect(output).toHaveCount(1);
  const sees = (text: string) => output.evaluate((box, text) => {
    const walk = document.createTreeWalker(box, NodeFilter.SHOW_TEXT);
    for (let node = walk.nextNode(); node; node = walk.nextNode()) {
      const at = node.nodeValue!.indexOf(text);
      if (at < 0) continue;
      const range = document.createRange();
      range.setStart(node, at);
      range.setEnd(node, at + text.length);
      const [line, { top, bottom }] = [range.getBoundingClientRect(), box.getBoundingClientRect()];
      return line.top >= top && line.bottom <= bottom;
    }
    return false;
  }, text);
  await expect.poll(() => sees("✖ keeps the day")).toBe(true);
  // Without a line that says what failed, the end is the best guess.
  phase.checks[1]!.output = phase.waiting[0]!.check!.output = lines("✔ keeps the day (3.1ms)");
  await page.reload();
  await expect.poll(() => sees("✔ after 89")).toBe(true);
});

test("the next worker is promised only where one comes, with who it is and why", async ({ page, orchard }) => {
  const [phase] = orchard.mock.phase("t-late-build");
  phase.waiting = [{ id: "m2", kind: "note", text: "Ring twice.", at: phase.result!.at }];
  phase.tries = { all: [], next: { is: "again", says: "Recovery journey failed. Orchard sends the work back by itself, for try 1 of 2." } };
  await orchard.open("tasks/t-late");
  const told = asked(page).locator("section").filter({ has: page.getByRole("heading", { name: "Waiting for the next worker" }) });
  await expect(told).toContainText(/\S+ goes on by itself, because a check failed\./);
});

test("the box of what is asked goes away if nothing in it can be seen", async ({ page, orchard }) => {
  const task = accepted(orchard);
  const { mock } = orchard;
  opened(task);
  mock.linked(task);
  const pull = mock.artifacts.get(mock.task("t-late").pullRequest!.artifactId!);
  mock.artifacts.fill();
  const draft = mock.artifacts.get("art-pull").actions.find(({ id }) => id === "act-draft")!;
  pull.actions.push({ ...draft, id: "act-late", artifactId: pull.id, artifact: pull.title, taskId: task.id, version: pull.version! });
  await orchard.open("tasks/t-late");
  await expect(page.getByText("Something to send").first()).toBeVisible();
  await expect(page.locator("section:has(> #asked)")).toBeHidden();
});

test("accepted work whose pull request only the owner can open needs them, on its page and on Home", async ({ page, orchard }) => {
  const task = accepted(orchard);
  await orchard.open("needs-you");
  const row = page.getByRole("table", { name: "Needs you" }).getByRole("row").filter({ hasText: task.title });
  await expect(row).toContainText("It is accepted. Its pull request waits for you to open it.");
  await expect(page.getByRole("table", { name: "Working" }).getByRole("row").filter({ hasText: task.title })).toHaveCount(0);
  await row.getByRole("link").click();
  await expect(standing(page)).toContainText("Pull request to open");
  await expect(step(page, "Pull request")).toHaveText(/, needs you$/);
  await expect(asked(page)).toContainText("It is accepted. Its pull request waits for you to open it.");
  await audit(page);
});

test("the page and Home say the same while checks run, and while nobody is at accepted work", async ({ page, orchard }) => {
  const { mock } = orchard;
  const [phase, task] = mock.phase("t-late-build");
  phase.checks.forEach((one) => (one.state = "running"));
  phase.tries = { all: [], next: { is: "later", says: "Its checks have not all ended." } };
  const listed = (name: string) => page.getByRole("table", { name }).getByRole("row").filter({ hasText: task.title });
  const says = page.getByRole("list", { name: "The way of this task" }).locator(":scope > li").filter({ hasText: "Build" });
  await orchard.open("needs-you");
  await expect(listed("Working")).toHaveCount(1);
  await orchard.open("tasks/t-late");
  await expect(standing(page)).toHaveText("Working");
  await expect(says.first()).toContainText("Working");
  await expect(says.first()).not.toContainText("Waiting");

  // The owner said no to a pull request, so nobody has to do anything, and nobody does.
  accepted(orchard).saidNo = { id: "no", by: "Drew", at: "2026-12-21T09:00:00Z" } as never;
  delete phase.tries;
  mock.changed([task.id], [task.projectId]);
  await orchard.open("needs-you");
  await expect(page.locator("#needs")).toBeVisible();
  await expect(listed("Working")).toHaveCount(0);
  await expect(listed("Needs you")).toHaveCount(0);
  await orchard.open("tasks/t-late");
  await expect(says.last()).toContainText("Waiting");

  // Once it is open, somebody is at it there.
  opened(task);
  mock.changed([task.id], [task.projectId]);
  await expect(says.last()).toContainText("Working");
  await page.goto(`${orchard.url}#/needs-you`);
  await expect(listed("Working")).toHaveCount(1);
});

const listed = (page: Parameters<typeof standing>[0], name: string, title: string) => page.getByRole("table", { name }).getByRole("row").filter({ hasText: title });
/** The button that stands for what is asked now. */
const filled = (page: Parameters<typeof standing>[0], name: string) => dock(page).locator("button.bg-primary", { hasText: name });

test("a result that came after its pull request was closed or merged needs the owner, on Home and with a filled button", async ({ page, orchard }) => {
  const task = accepted(orchard);
  opened(task);
  Object.assign(task.pullRequest!, { stands: "closed", resultId: "an earlier one", holdsAccepted: false });
  for (const stands of ["closed", "merged"] as const) {
    task.pullRequest!.stands = stands;
    orchard.mock.changed([task.id], [task.projectId]);
    await orchard.open("needs-you");
    await expect(listed(page, "Needs you", task.title)).toContainText("Its pull request waits for you to open it.");
    await orchard.open("tasks/t-late");
    await expect(asked(page)).toContainText("Its pull request waits for you to open it.");
    await expect(asked(page)).not.toContainText("Nothing needs you now.");
    await expect(filled(page, "Open another pull request")).toBeVisible();
  }
});

test("a closed pull request with the newest work waits, and nothing on the page claims more", async ({ page, orchard }) => {
  const task = accepted(orchard);
  opened(task);
  task.pullRequest!.stands = "closed";
  await orchard.open("tasks/t-late");
  await expect(asked(page)).toContainText("It is accepted and not merged, and nobody works on it.");
  await expect(dock(page).getByRole("button", { name: "Open another pull request" })).toBeVisible();
  await expect(filled(page, "Open another pull request")).toHaveCount(0);
});

test("a linked pull request goes on only while it is open and the owner knows it", async ({ page, orchard }) => {
  const { mock } = orchard;
  const task = accepted(orchard);
  mock.artifacts.fill();
  const pull = mock.artifacts.get("art-pull");
  const link = { ...pull.links[0]!, id: "link-late", taskId: task.id, confirmed: true };
  pull.links.push(link);
  // Else its news would ask the owner too.
  pull.news = [];
  const state = pull.fields.find(({ name }) => name === "state")!;
  const now = async () => {
    mock.changed([task.id], [task.projectId]);
    await page.goto(`${orchard.url}#/needs-you`);
    await expect(page.locator("#needs")).toBeVisible();
  };
  await orchard.open("needs-you");
  await expect(listed(page, "Working", task.title)).toHaveCount(1);
  await orchard.open("tasks/t-late");
  await expect(asked(page)).toContainText("Nothing needs you now.");
  await expect(asked(page)).not.toContainText("whenever you like");
  await expect(dock(page).getByRole("button", { name: "Open pull request" })).toBeVisible();
  await expect(filled(page, "Open pull request")).toHaveCount(0);
  link.confirmed = false;
  await now();
  await expect(listed(page, "Needs you", task.title).filter({ hasText: "Its pull request waits for you to open it." })).toHaveCount(1);
  Object.assign(link, { confirmed: true });
  state.value = "closed";
  await now();
  await expect(listed(page, "Needs you", task.title).filter({ hasText: "Its pull request waits for you to open it." })).toHaveCount(1);
  await orchard.open("tasks/t-late");
  await expect(filled(page, "Open pull request")).toBeVisible();
});

test("work that GitHub calls merged and Orchard does not find asks the owner whether it is in, once", async ({ page, orchard }) => {
  const task = accepted(orchard);
  opened(task);
  Object.assign(task.pullRequest!, { stands: "merged" });
  orchard.mock.looked = false;
  await orchard.open("needs-you");
  await expect(listed(page, "Working", task.title)).toHaveCount(1);
  orchard.mock.looked = true;
  orchard.mock.changed([task.id], [task.projectId]);
  const says = "#7 was merged at GitHub, but Orchard does not find this work in main. Say whether it is in.";
  await orchard.open("needs-you");
  await expect(listed(page, "Needs you", task.title)).toContainText(says);
  await expect(listed(page, "Working", task.title)).toHaveCount(0);
  await listed(page, "Needs you", task.title).getByRole("link").click();
  await expect(standing(page)).toContainText("Merged or not");
  await expect(step(page, "Pull request")).toHaveText(/, needs you$/);
  await expect(page.getByText(says)).toHaveCount(1);
  await expect(page.getByText("has not found this work")).toHaveCount(0);
  await audit(page);
  await filled(page, "Say whether it is merged…").click();
  await expect(doing(page).getByRole("region", { name: "Is it merged?" })).toBeVisible();
  await page.keyboard.press("Escape");

  const { mock } = orchard;
  task.plan.words = [{ number: 1, by: "owner", point: "merged", reached: false, resultId: task.pullRequest!.resultId, at: "2026-12-23T11:00:00Z", readAt: "2026-12-23T11:00:00Z", fresh: true, proof: "" }];
  mock.changed([task.id], [task.projectId]);
  await expect(asked(page)).toContainText("It is accepted and not merged, and nobody works on it.");
  await expect(filled(page, "Say whether it is merged…")).toHaveCount(0);
});
