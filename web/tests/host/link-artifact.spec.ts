// Guards tap, leaves, rights: guided pick uses real Host theirs/place, and linking against a real Host carries place overrides and live worker rules
import { copyFileSync, mkdirSync, readFileSync, realpathSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import type { Page } from "@playwright/test";
import { doing, more, sidebar, tapRow } from "../browser/orchard.ts";
import { expect, test } from "./orchard.ts";

test.use({ prepared: true });

function writeFlags(repo: string): string {
  const path = join(repo, "flags.json");
  writeFileSync(path, JSON.stringify({
    flags: {
      menu: { state: "ENABLED", variants: { on: true, off: false }, defaultVariant: "on" },
      checkout: { state: "ENABLED", variants: { on: true, off: false }, defaultVariant: "off" },
    },
  }));
  return realpathSync(path);
}

async function openTask(page: Page, name: string) {
  await (await sidebar(page)).getByRole("link", { name: "ridgeline-web", exact: true }).click();
  const main = page.getByRole("main");
  await main.getByRole("link", { name }).click();
  await expect(main.getByRole("heading", { level: 1, name })).toBeVisible();
  return main;
}

test.describe("A published change", () => {
  test.use({ prepared: false, demo: true });
  test.describe.configure({ timeout: 180_000 });

  test("a task keeps open and resolved reviews apart", async ({ page, orchard }) => {
    await orchard.open();
    const projects = await orchard.ask<{ id: string; name: string }[]>("/api/projects");
    const project = projects.find(({ name }) => name === "ridgeline-web")!;
    const tasks = await orchard.ask<{ id: string; title: string }[]>(`/api/projects/${project.id}/tasks`);
    const task = tasks.find(({ title }) => title === "Send a reminder the evening before a class")!;
    await page.goto(`${orchard.url}#/tasks/${task.id}`);
    await expect(page.getByRole("heading", { level: 1 })).toHaveText(task.title);
    const pull = page.getByRole("main").getByRole("region", { name: /#212/ });
    await pull.locator("summary").getByText("2 review conversations", { exact: true }).click();
    const open = pull.locator("section").filter({ has: page.getByRole("heading", { name: "Open", exact: true }) });
    await expect(open).toContainText("mira");
    await expect(open).toContainText("src/reminders.js:2");
    await expect(open).toContainText("early enough to cancel?");
    const resolved = pull.locator("section").filter({ has: page.getByRole("heading", { name: "Resolved", exact: true }) });
    await expect(resolved).toContainText("It stays.");
    await expect(pull).not.toContainText("answered through Orchard");
  });
});

test("guided choice links an already-read flag on a real Host without asking outside, and a worker rule added while paused blocks a standing card until read", async ({ page, context, start }) => {
  // Without the proxy, because an artifact type's panel comes only from the Host's own port.
  const { url, repo, link } = await start();
  const flagFile = writeFlags(repo);
  await page.goto(await link());
  await expect(page.locator("#main")).toBeVisible();
  await page.goto(`${url}#/artifact-types`);
  await page.getByRole("link", { name: /Local flagd flag/ }).click();
  await page.getByRole("button", { name: "Let Orchard run “Local flagd flag”" }).click();

  const findCalls: string[] = [];
  const linkedBodies: Record<string, unknown>[] = [];
  page.on("request", (req) => {
    const { pathname } = new URL(req.url());
    if (pathname === "/api/artifacts/find") findCalls.push(req.url());
    if (req.method() === "POST" && pathname === "/api/artifacts") linkedBodies.push(req.postDataJSON() as Record<string, unknown>);
  });

  // First link `menu` to "Show free places before signing in" so the real Host reads it once.
  const firstMain = await openTask(page, "Show free places before signing in");
  await more(page, "Add an artifact…");
  const box = doing(page);
  const field = box.getByLabel("Paste a link or a path");
  await field.fill(`${flagFile}#menu`);
  await expect(box.locator('[data-detected="orchard/flag-file"]')).toHaveText("Flag");
  expect(findCalls, "typing locally asks nothing outside").toEqual([]);
  await box.getByRole("button", { name: "Look what it is" }).click();
  await box.getByRole("button", { name: "Add it to this task" }).click();
  const added = test.info().project.name === "phone" ? firstMain : page.locator("[data-panel]");
  await expect(added.getByRole("region", { name: "Artifact overview" }).getByRole("heading", { name: "menu" })).toBeVisible();
  expect(findCalls).toHaveLength(1);

  // Open another task in the same project and pick the already-read flag via guided choice (uses real Host `theirs` + `place`).
  const secondMain = await openTask(page, "Cancel a booking up to two hours before");
  findCalls.length = 0;
  await more(page, "Add an artifact…");
  await box.getByRole("region", { name: "Choose by type" }).getByRole("button", { name: /^Flag.*1 known in this project/ }).click();
  const knownFlags = box.getByRole("list", { name: "Known Flag in this project" });
  await knownFlags.getByRole("button", { name: /menu/ }).click();
  const meaning = box.getByLabel("What linking allows");
  await expect(meaning).toContainText("Orchard may read it and show updates here. Nothing more is allowed by linking — any change outside waits for your tap.");
  expect(findCalls, "guided pick of an already-read artifact never calls /api/artifacts/find").toEqual([]);

  // In a second tab, pause `ridgeline-web` and add a project-wide worker rule for "Switch the flag".
  const other = await context.newPage();
  await other.goto(`${url}#/needs-you`);
  await expect(other.locator("#main")).toBeVisible();
  await (await sidebar(other)).getByRole("link", { name: "ridgeline-web", exact: true }).click();
  await other.getByRole("button", { name: "More", exact: true }).click();
  await tapRow(other.getByRole("menuitem", { name: "Pause" }));
  const confirmPause = other.getByRole("button", { name: /^Pause/ });
  if (await confirmPause.isVisible().catch(() => false)) await confirmPause.click();
  await expect(other.getByRole("heading", { name: "Paused" })).toBeVisible();

  await other.getByRole("main").getByRole("link", { name: "Show free places before signing in" }).click();
  await other.getByRole("main").getByRole("link", { name: /menu/ }).first().click();
  await other.getByText(/^All actions and permissions/).click();
  await other.getByRole("button", { name: "Let somebody else: Switch the flag", exact: true }).click();
  const choose = other.getByRole("dialog");
  await choose.getByRole("radio", { name: /^The worker/ }).check();
  await choose.getByRole("radio", { name: "In the whole project" }).check();
  await choose.getByRole("button", { name: "Let this happen" }).click();
  await expect(choose).toBeHidden();
  await other.close();

  // Even while paused, the standing card notices the worker rule, disables the tap until read, and carries it on link.
  const add = box.getByRole("button", { name: "Add it to this task" });
  await expect(box.getByText("Changed while you were here: what a worker may do.")).toBeVisible();
  await expect(meaning).toContainText("Orchard may read it and show updates here.");
  await expect(meaning).toContainText("The worker needs Change to do “Switch the flag”.");
  await expect(meaning).not.toContainText("Nothing more is allowed");
  await expect(add).toBeDisabled();
  await box.getByRole("button", { name: "I read what changed" }).click();
  await expect(add).toBeEnabled();

  await add.click();
  const after = test.info().project.name === "phone" ? secondMain : page.locator("[data-panel]");
  await expect(after.getByRole("region", { name: "Artifact overview" }).getByRole("heading", { name: "menu" })).toBeVisible();
  expect(findCalls).toEqual([]);
  expect(linkedBodies.at(-1)).toMatchObject({
    kindId: "orchard/flag-file",
    theirs: `${flagFile}#menu`,
    worker: [expect.objectContaining({ action: "switch", title: "Switch the flag" })],
  });
});

test("a place-only override action with worker rights is named truthfully on a real Host before linking", async ({ page, start }) => {
  const { url, repo, link } = await start();
  const flagFile = writeFlags(repo);
  await page.goto(await link());
  await expect(page.locator("#main")).toBeVisible();
  await page.goto(`${url}#/artifact-types`);
  await page.getByRole("link", { name: /Local flagd flag/ }).click();
  await page.getByRole("button", { name: "Let Orchard run “Local flagd flag”" }).click();
  await page.getByText("Show the file").first().click();
  const override = JSON.stringify({
    format: 1,
    kind: "orchard/flag-file",
    places: {
      [flagFile]: {
        actions: {
          turn_on: { title: "Turn on menu", says: "Turns this flag on.", does: "switch", with: { state: "on" }, who: { may: "worker" } },
        },
      },
    },
  });
  await page.getByLabel("The whole text").fill(override);
  await page.getByRole("button", { name: "See what would change" }).click();
  await page.getByRole("button", { name: "Use this from now on" }).click();
  await expect(page.getByRole("region", { name: "What is different for you now" })).toBeVisible();

  const linkedBodies: Record<string, unknown>[] = [];
  page.on("request", (req) => {
    if (req.method() === "POST" && new URL(req.url()).pathname === "/api/artifacts") linkedBodies.push(req.postDataJSON() as Record<string, unknown>);
  });

  const main = await openTask(page, "Show free places before signing in");
  await more(page, "Add an artifact…");
  const box = doing(page);
  await box.getByLabel("Paste a link or a path").fill(`${flagFile}#menu`);
  await box.getByRole("button", { name: "Look what it is" }).click();

  const meaning = box.getByLabel("What linking allows");
  await expect(meaning).toContainText("Orchard may read it and show updates here.");
  await expect(meaning).toContainText("The worker needs Change to do “Turn on menu”.");
  await expect(meaning).not.toContainText("Nothing more is allowed");
  await expect(meaning).not.toContainText("Linking adds no new rights");

  await box.getByRole("button", { name: "Add it to this task" }).click();
  const added = test.info().project.name === "phone" ? main : page.locator("[data-panel]");
  await expect(added.getByRole("region", { name: "Artifact overview" }).getByRole("heading", { name: "menu" })).toBeVisible();
  expect(linkedBodies.at(-1)).toMatchObject({
    kindId: "orchard/flag-file",
    worker: [expect.objectContaining({ action: "turn_on", title: "Turn on menu" })],
  });
});

test("an older decision stays in reach but a retried attempt stands only in history", async ({ page, start }) => {
  const { url, repo, link, dir } = await start();
  const flagFile = writeFlags(repo);
  await page.goto(await link());
  await expect(page.locator("#main")).toBeVisible();
  await page.goto(`${url}#/artifact-types`);
  await page.getByRole("link", { name: /Local flagd flag/ }).click();
  await page.getByRole("button", { name: "Let Orchard run “Local flagd flag”" }).click();
  await openTask(page, "Show free places before signing in");
  await more(page, "Add an artifact…");
  const box = doing(page);
  await box.getByLabel("Paste a link or a path").fill(`${flagFile}#menu`);
  await box.getByRole("button", { name: "Look what it is" }).click();
  await box.getByRole("button", { name: "Add it to this task" }).click();
  await expect(page.getByRole("region", { name: "Artifact overview" }).getByRole("heading", { name: "menu" })).toBeVisible();

  // Give this test's flag a history of lost answers without interrupting a real write.
  const db = new DatabaseSync(join(dir, "data", "private", "orchard.db"));
  try {
    db.exec("PRAGMA busy_timeout=5000; BEGIN IMMEDIATE");
    const add = db.prepare(`INSERT INTO artifact_actions
      (space,id,artifact,action,input,version,digest,words,operation,state,by,at,decided_by,again_of)
      SELECT space,?,id,?,'{}',version,'old',?,?,?,'owner',?,'owner',?
      FROM artifacts WHERE kind='orchard/flag-file' AND theirs=?`);
    const put = (at: number, title: string, state: string, againOf: string | null = null) => {
      const words = JSON.stringify({ title, changes: "", protects: "", seen_by_others: false, can_be_undone: true });
      const action = title === "Switch the flag" ? "switch" : "set_default";
      expect(add.run(`attempt-${at}`, action, words, `call-${at}`, state, at, againOf, `${flagFile}#menu`).changes).toBe(1);
    };
    put(0, "Set the default", "unsure");
    for (let i = 1; i <= 48; i++) put(i, "Switch the flag", "declined");
    put(49, "Switch the flag", "unsure");
    put(50, "Switch the flag", "did", "attempt-49");
    put(51, "Set the default", "refused", "attempt-0");
    put(52, "Set the default", "did_not", "attempt-0");
    put(53, "Set the default", "unsure", "attempt-0");
    db.exec("COMMIT");
  } finally {
    db.close();
  }

  await page.reload();
  const question = page.getByRole("region", { name: /^Did “/ });
  await expect(question).toHaveCount(1);
  await expect(question).toHaveAccessibleName("Did “Set the default” happen?");
  await expect(question).toContainText("Retry");
  await expect(question.locator("time")).toBeVisible();
  await question.getByRole("button", { name: "It did not" }).click();
  await expect(question).toHaveCount(1);
  await expect(question).toContainText("First try");
  await expect(question.locator("time")).toBeVisible();
  await question.getByRole("button", { name: "Try again…" }).click();
  await expect(page.getByText("The previous attempt may have succeeded. Running again could repeat it.")).toBeVisible();
  await page.keyboard.press("Escape");
  await question.getByRole("button", { name: "It happened" }).click();
  await expect(question).toHaveCount(0);
});

test("the same review sections show a proposal outside Git without granting any action", async ({ page, start, wrong }) => {
  const { url, dir, link } = await start();
  const folder = join(dir, "data/artifact-types/proposal");
  mkdirSync(folder, { recursive: true, mode: 0o700 });
  const source = new URL("../../../contracts/artifact/readings/", import.meta.url);
  const sample = JSON.parse(readFileSync(new URL("outside-git.json", source), "utf8"));
  const parts = sample.answers[0].reading.details.parts;
  parts.targets.items[0].application = "applied";
  parts.targets.items[1].application = "failed";
  parts.checks.status = "partial";
  parts.diff.items[0].patch = "<button>Apply</button>";
  const discussion = sample.answers[0].reading.entries;
  discussion[0].link = "https://unrelated.example.org/comment/17";
  discussion.push({ id: "newest", type: "comment", text: "Read this warning first." });
  parts.discussion.status = "partial";
  writeFileSync(join(folder, "outside-git.json"), JSON.stringify(sample));
  writeFileSync(join(folder, "artifact-type.json"), JSON.stringify(sample.manifest));
  copyFileSync(new URL("proposal.mjs", source), join(folder, "proposal.mjs"));
  const writes: string[] = [];
  page.on("request", (request) => {
    if (request.method() === "POST") writes.push(new URL(request.url()).pathname);
  });
  await page.goto(await link());
  await expect(page.locator("#main")).toBeVisible();
  await page.goto(`${url}#/artifact-types`);
  await page.getByRole("link", { name: /Configuration proposal/ }).click();
  await expect(page.getByText(/diff on request/)).toBeVisible();
  await page.getByRole("button", { name: "Let Orchard run “Configuration proposal”" }).click();
  await openTask(page, "Show free places before signing in");
  await more(page, "Add an artifact…");
  const box = doing(page);
  let comparisons = 0;
  let outdated = "";
  await page.route(/\/api\/artifacts\/[^/]+\/diff\?/, async (route) => {
    comparisons++;
    if (comparisons === 1) {
      outdated = route.request().url();
      return route.fulfill({ status: 409, json: { error: "outdated", message: "The comparison changed." } });
    }
    if (comparisons === 2) return route.fulfill({ json: { part: JSON.stringify({ status: "unknown" }) } });
    return route.continue();
  });
  await box.getByLabel("Paste a link or a path").fill("proposal:17");
  await box.getByRole("button", { name: "Look what it is" }).click();
  await box.getByRole("button", { name: "Add it to this task" }).click();
  const section = (name: string) => page.getByRole("region", { name, exact: true });
  await expect(section("Checks")).toContainText("Only some checks are shown.");
  await expect(section("Checks")).toContainText(/Valid names · required\s*passed/);
  await expect(section("Reviews")).toContainText(/Person\s*reader7\s*waiting/);
  await expect(section("Reviews")).toContainText(/Team\s*catalog\s*required/);
  await expect(section("Reviews")).not.toContainText("not asked yet");
  await expect(section("Votes")).toHaveCount(0);
  await expect(section("Comments")).toContainText("Labels only.");
  await expect(section("Comments")).not.toContainText("Read this warning first.");
  await expect(section("Other entries")).toContainText("Read this warning first.");
  await expect(section("Comments")).toContainText(discussion[0].link);
  await expect(section("Comments").getByRole("link", { name: "Open", exact: true })).toHaveAttribute("href", discussion[0].link);
  await expect(section("Checks").getByRole("heading")).not.toContainText("1 passed");
  const looks = () => writes.filter((path) => path.endsWith("/look")).length;
  const before = looks();
  await section("Diff").getByRole("button", { name: "Look again" }).click();
  await section("Diff").getByRole("button", { name: "Try again" }).click();
  await expect(section("Diff")).toContainText("<button>Apply</button>");
  expect(looks()).toBe(before + 1);
  expect(comparisons).toBe(3);
  expect(wrong.shift()).toBe(`409 ${outdated}`);
  await expect(section("Diff").getByRole("heading")).not.toContainText("+");
  await expect(section("Targets")).toContainText(/env4\/menu\s*applied.*metadata · cfg4/s);
  await expect(section("Targets")).toContainText(/env4\/tea\s*failed.*metadata · cfg4/s);
  await expect(section("Diff").getByRole("button")).toHaveCount(0);
  expect(writes.filter((path) => /\/(act|start|run|merge|publish)$/.test(path))).toEqual([]);
});
