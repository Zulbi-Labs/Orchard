// Guards tap: the owner asks a bot, and sees what came of it
import { readdirSync, unlinkSync, utimesSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import type { Page, Request } from "@playwright/test";
import { dock, more, sidebar } from "../browser/orchard.ts";
import { expect, test } from "./orchard.ts";

/** The demo has a repository `ridgeline/doors`, where only a bot merges. Each look lets the job of the bot go on. */
// The link comes once the whole story was played, and a busy computer takes its time for that.
test.describe.configure({ timeout: 180_000 });
test.use({ demo: true });

/** Orchard opens what was added: beside the task, or on a phone as a page of its own. */
async function add(page: Page, link: string) {
  const field = page.getByLabel("Paste a link or a path");
  if (!await field.isVisible()) await more(page, "Add an artifact…");
  await field.fill(link);
  await page.getByRole("button", { name: "Look what it is" }).click();
  // A page-wide match backtracks over every task separator and blocks the browser while the answer arrives.
  const permissions = page.getByRole("region", { name: "What linking allows" });
  await expect(permissions.getByText(/^(ridgeline-web · \S+ “Show free places before signing in”) — Orchard can do “Merge with the bot” by itself, even right away\. \1 — Orchard needs Change to do “Run CI”\.$/)).toBeVisible();
  await page.getByRole("button", { name: "Add it to this task" }).click();
}

/** Opens the task, and gives what the tests do there. `added` is where the artifact comes up. */
async function atTheTask(page: Page, start: () => Promise<{ url: string; dir: string; link: () => Promise<string> }>) {
  // Without the proxy, because a panel comes only from the Host's own port.
  const { dir, link } = await start();
  await page.goto(await link());
  const main = page.getByRole("main");
  await expect(main).toBeVisible();
  await (await sidebar(page)).getByRole("link", { name: "ridgeline-web", exact: true }).click();
  await main.getByRole("link", { name: "Show free places before signing in" }).click();
  await expect(main.getByText("free-places").first()).toBeVisible();
  const task = page.url();
  const added = test.info().project.name === "phone" ? main : page.locator("[data-panel]");
  const lookUntil = async (text: RegExp) => {
    await expect(async () => {
      await added.getByRole("button", { name: "Look again" }).click();
      await expect(added.getByText(text).first()).toBeVisible({ timeout: 500 });
    }).toPass();
  };
  return { added, task, dir, lookUntil };
}

test("the owner adds what a bot has to merge, and reads why it failed and what comes next", async ({ page, start }) => {
  const { added, task, lookUntil } = await atTheTask(page, start);
  await add(page, "https://github.com/ridgeline/doors/pull/41");
  await expect(added.getByRole("heading", { name: "Open the door ten minutes before a class", exact: true })).toBeVisible();
  await added.getByText(/^What happened/).click();
  await lookUntil(/It looks like a fault of the machines/);
  await expect(added.getByText(/Next retry/).first()).toBeVisible();

  await page.goto(task);
  await add(page, "https://github.com/ridgeline/doors/pull/42");
  await expect(added.getByRole("heading", { name: "Let the desk pause a pass", exact: true })).toBeVisible();
  await added.getByText(/^What happened/).click();
  await lookUntil(/Another try would fail as well/);
  await expect(added.getByText(/Next retry/)).toHaveCount(0);
});

test("a job that is missing is asked for first, and then the bot merges at the first try", async ({ page, start }) => {
  const { added, lookUntil } = await atTheTask(page, start);
  await add(page, "https://github.com/ridgeline/doors/pull/43");
  await expect(added.getByRole("heading", { name: "Read a pass without a network", exact: true })).toBeVisible();
  const change = added.getByRole("region", { name: "Access for this task" }).getByRole("checkbox", { name: "Change" });
  await expect(change).not.toBeChecked();
  await change.click();
  await expect(change).toBeChecked();
  await added.getByText(/^What happened/).click();
  const happened = added.locator("details", { has: page.locator("#happened") }).getByRole("listitem");
  await expect(happened.filter({ hasText: /Run CI was asked for/ })).toHaveCount(1);
  await expect(happened.filter({ hasText: /Merge with the bot was asked for/ })).toHaveCount(0);
  await lookUntil(/Merge with the bot was asked for, and it happened/);
  await expect(happened.filter({ hasText: /Run CI was asked for, and it happened/ })).toHaveCount(1);
  await expect(happened.filter({ hasText: /^Merge with the bot was asked for/ })).toHaveCount(1);
  await expect(added.getByRole("region", { name: "Artifact overview" }).getByRole("status")).toHaveText(/Merged\s*Into main\./);
});

test("a reviewer who only commented is waited for by name, until they approve", async ({ page, start }) => {
  const { added, dir, lookUntil } = await atTheTask(page, start);
  await add(page, "https://github.com/ridgeline/doors/pull/44");
  await expect(added.getByRole("heading", { name: "Write the name of the gym on the reader", exact: true })).toBeVisible();
  // GitHub would merge it, and Jo is on no list of GitHub's any more.
  await expect(added.getByRole("region", { name: "Reviewers" })).toContainText("Commented · approval needed");
  await added.getByText("Conversations and files", { exact: true }).click();
  const jo = page.frameLocator("iframe[data-shown]").getByRole("listitem").filter({ hasText: "jo" });
  await expect(jo).toContainText("commented. Was asked and did not approve what it is now");
  await added.getByText(/^All actions and permissions/).click();
  await expect(added.getByText(/“Asked for a review and did not approve what it is now” is at most 0 \(now: 1\)/)).toBeVisible();
  await expect(added.getByText(/Can it be merged” is “yes”/).first()).toBeVisible();
  await added.getByRole("button", { name: "Look again" }).click();
  await added.getByText(/^What happened/).click();
  await expect(added.getByText(/Merge with the bot was asked for/)).toHaveCount(0);

  // A minute later. The demo counts from the time of this file.
  const demo = readdirSync(dir).find((name) => name.startsWith("orchard-demo-"))!;
  const earlier = new Date(Date.now() - 60_000);
  utimesSync(join(dir, demo, "reviewers-count"), earlier, earlier);
  await lookUntil(/Merge with the bot was asked for, and it happened/);
  await expect(jo).toHaveText(/^jo\s*approved$/);
  await expect(added.getByRole("region", { name: "Artifact overview" }).getByRole("status")).toHaveText(/Merged\s*Into main\./);
});

test("a hold stops a new request and leaves an earlier request with the bot", async ({ page, start }) => {
  const { added, dir, lookUntil } = await atTheTask(page, start);
  const demo = readdirSync(dir).find((name) => name.startsWith("orchard-demo-"))!;
  const running = join(dir, demo, "keep-bot-running");
  writeFileSync(running, "");
  const url = "https://github.com/ridgeline/doors/pull/42";
  await add(page, url);
  await added.getByText(/^What happened/).click();
  await expect(added.getByText(/Merge with the bot was asked for/).first()).toBeVisible();
  await added.getByRole("button", { name: /^More actions for / }).click();
  await page.getByRole("menuitem", { name: "Hold the merge" }).click();
  const hold = added.getByRole("region", { name: "On hold", exact: true });
  await expect(hold).toContainText("It can still be merged");
  await expect(hold.getByRole("link", { name: "Open the pull request" })).toHaveAttribute("href", url);
  unlinkSync(running);
  await lookUntil(/Another try would fail as well/);
  await expect(hold).not.toContainText("It can still be merged");
  await hold.getByRole("button", { name: "Take the hold away" }).click();
  await expect(hold).toHaveCount(0);
});

test("a second review of the same files leaves the pull request ready for the owner to merge", async ({ page, start, wrong }) => {
  const { url, link } = await start();
  await page.goto(await link());
  const main = page.getByRole("main");
  await expect(main).toBeVisible();
  await (await sidebar(page)).getByRole("link", { name: "ridgeline-web", exact: true }).click();
  await main.getByRole("link", { name: "Say what to bring to a class" }).click();
  const previews: Request[] = [];
  page.on("request", (one) => {
    if (one.method() === "GET" && /\/pull-request(\?result=\w+)?$/.test(one.url())) previews.push(one);
  });
  for (const phase of ["Implement", "Verify"]) {
    await expect(page.getByRole("region", { name: `Result of ${phase}` })).toBeVisible();
    await dock(page).getByRole("button", { name: "Accept", exact: true }).click();
    await dock(page).getByRole("button", { name: /^Start with / }).click();
  }
  await dock(page).getByRole("button", { name: "Accept and open the pull request" }).click();
  const ready = "Pull request #213 is ready for you to merge.";
  await expect(main).toContainText(ready, { timeout: 45_000 });
  await dock(page).getByRole("button", { name: "Ask for changes" }).click();
  await page.getByLabel("What should change?").fill("Review it once more.");
  await page.getByRole("button", { name: "Reopen Review", exact: true }).click();
  await dock(page).getByRole("button", { name: /^Continue with / }).click();
  await expect(page.getByRole("region", { name: "Result of Review" })).toBeVisible();
  await dock(page).getByRole("button", { name: "Accept", exact: true }).click();
  await expect(main).toContainText(ready);
  await expect(dock(page).getByRole("button", { name: "Merge…" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Add latest commit" })).toHaveCount(0);
  await expect(main).not.toContainText("Newer result accepted.");
  await page.goto(`${url}#/needs-you`);
  const needs = main.getByRole("table", { name: "Needs you" }).getByRole("row").filter({ hasText: "Say what to bring to a class" });
  await expect(needs).toContainText(ready);
  await expect(needs).not.toContainText("What you accepted last is not in its pull request yet.");
  // A preview can finish after acceptance or while the first commit is on its way.
  for (const request of previews) {
    const preview = await request.response();
    if (!preview || ![409, 422].includes(preview.status())) continue;
    const expected = preview.status() === 409 ? [
      "This result does not wait for you any more. Look at it again.", "This task or its project changed a moment ago. Look again.",
    ] : [
      "Orchard is sending this task's work right now.", "Pull request #213 was opened for this result already.",
      "This result has the same files as what you sent before, so there is nothing to send.",
    ];
    expect(expected).toContain((await preview.json()).message);
    const index = wrong.indexOf(`${preview.status()} ${preview.url()}`);
    if (index >= 0) wrong.splice(index, 1);
  }
});
