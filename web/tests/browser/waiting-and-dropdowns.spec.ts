// Guards leaves: an external artifact opens only the exact address shown
import type { Page } from "@playwright/test";
import { audit, expect, part, sidebar, tapRow, test } from "./orchard.ts";

// Keep page.route deterministic across repeated runs without the service worker bypassing it.
test.use({ serviceWorkers: "block" });

const PULL = "https://github.example/orchard/orchard/pull/482";
const PLACE = "https://github.example/orchard/orchard/deployments/production";
const HOUR = 3_600_000;

const group = async (page: Page, name: "Working" | "Waiting" | "Snoozed" | "Settled") =>
  (await sidebar(page)).getByRole("button", { name: new RegExp(`^${name} ?,`) });
const row = async (page: Page, id: string) => (await sidebar(page)).locator(`[data-thread="${id}"]`);
const dialog = (page: Page) => page.getByRole("dialog", { name: "Open this outside of Orchard?" });
const closeDrawer = async (page: Page) => { if (test.info().project.name === "phone") await page.keyboard.press("Escape"); };
const pick = async (page: Page, trigger: ReturnType<Page["locator"]>, menu: RegExp, choice: string) => {
  await trigger.click();
  await tapRow(page.getByRole("menu", { name: menu }).getByRole("menuitemradio", { name: choice, exact: true }));
  await expect(page.getByRole("menu", { name: menu })).toHaveCount(0);
};

test("the sidebar groups threads into Working, Waiting, Snoozed and Settled, folded with counts, and keeps what needs the owner visible", async ({ page, orchard }) => {
  const { threads } = orchard.mock;
  const working = threads.start({ text: "Working on indexing", accountId: "acc-codex" });
  const waiting = threads.start({ text: "Waiting on cleanup", accountId: "acc-codex" });
  threads.ends(waiting, "stopped", "Stopped.");
  waiting.isEnding = true;
  const failedEnding = threads.start({ text: "Failed while cleaning up", accountId: "acc-codex" });
  threads.ends(failedEnding, "failed", "Tool exited with an error.");
  failedEnding.isEnding = true;
  const lostEnding = threads.start({ text: "Lost while cleaning up", accountId: "acc-codex" });
  threads.ends(lostEnding, "lost", "Orchard ended while it ran.");
  lostEnding.isEnding = true;
  const needsOwner = threads.start({ text: "Needs a tap now", accountId: "acc-codex" });
  threads.ends(needsOwner, "lost", "Orchard ended while it ran.");
  threads.put(orchard.mock.thread("h1"), { newest: 2, away: true });
  threads.put(orchard.mock.thread("h2"), { newest: 4, away: true, until: Date.now() + HOUR });

  await orchard.open("settings");
  const nav = await sidebar(page);
  const turn = nav.getByRole("list", { name: "Your turn" });

  // What needs the owner, including a failed or lost run still cleaning up, stays visible above the folded groups.
  await expect(turn.locator(`[data-thread="${needsOwner.id}"]`)).toBeVisible();
  await expect(turn.locator(`[data-thread="${needsOwner.id}"]`)).toHaveAccessibleName(/^Needs a tap now ?, your message waits$/);
  await expect(turn.locator(`[data-thread="${failedEnding.id}"]`)).toBeVisible();
  await expect(turn.locator(`[data-thread="${failedEnding.id}"]`)).toHaveAccessibleName("Failed while cleaning up");
  await expect(turn.locator(`[data-thread="${lostEnding.id}"]`)).toBeVisible();
  await expect(turn.locator(`[data-thread="${lostEnding.id}"]`)).toHaveAccessibleName("Lost while cleaning up");

  // All four groups stand in the agreed order, folded by default, with their count.
  const folds = nav.locator('button[data-fold^="threads "]');
  await expect(folds).toHaveText(["Working, 1", "Waiting, 1", "Snoozed, 1", "Settled, 1"]);
  for (const [name, id] of [["Working", working.id], ["Waiting", waiting.id], ["Snoozed", "h2"], ["Settled", "h1"]] as const) {
    const fold = await group(page, name);
    await expect(fold).toHaveAttribute("aria-expanded", "false");
    await expect(await row(page, id)).toHaveCount(0);
  }

  // Open Working and Waiting by keyboard and check agreed state words and non-amber waiting glyph.
  for (const [name, id, state] of [["Working", working.id, "working"], ["Waiting", waiting.id, "waiting"]] as const) {
    const fold = await group(page, name);
    await fold.focus();
    await page.keyboard.press("Enter");
    await expect(fold).toHaveAttribute("aria-expanded", "true");
    const link = await row(page, id);
    await expect(link).toBeVisible();
    await expect(link).toHaveAccessibleName(new RegExp(`, ${state}$`));
    await expect(link.locator(".fill-needs-fill")).toHaveCount(0);
  }
  await audit(page);

  // Once cleanup finishes, the thread needs a tap and moves straight to Your turn, never staying folded.
  waiting.isEnding = false;
  orchard.mock.changed([], [], [waiting.id]);
  await expect(await group(page, "Waiting")).toHaveCount(0);
  await expect(turn.locator(`[data-thread="${waiting.id}"]`)).toBeVisible();
  await expect(turn.locator(`[data-thread="${waiting.id}"]`)).toHaveAccessibleName(/^Waiting on cleanup ?, your message waits$/);

  // Chips use the agreed state words ("Working" and "Waiting"), never "At work".
  await closeDrawer(page);
  waiting.isEnding = true;
  orchard.mock.changed([], [], [waiting.id]);
  const said = orchard.mock.world.leadTalk.get("prj-orchard")!;
  said.push({ ...said.at(-1)!, n: 3, at: new Date().toISOString(), text: `${orchard.url}#/threads/${working.id}\n\n${orchard.url}#/threads/${waiting.id}` });
  await orchard.open("projects/prj-orchard/lead");
  const last = page.getByRole("log", { name: "What you and the Lead wrote" }).locator("[data-row]").last();
  await expect(last.locator("[data-chip]").first().locator("[data-state]")).toHaveText("Working");
  await expect(last.locator("[data-chip]").nth(1).locator("[data-state]")).toHaveText("Waiting");
  await audit(page);
});

test("a thread named in the owner's inbox never lands in a folded group", async ({ page, orchard }) => {
  const { threads } = orchard.mock;
  const one = threads.start({ text: "Inbox wins over waiting", accountId: "acc-codex" });
  threads.ends(one, "stopped", "Stopped.");
  one.isEnding = true;
  await page.route("**/api/inbox", async (route) => {
    const response = await route.fetch();
    const inbox = await response.json() as { threads: string[] };
    inbox.threads = [...new Set([...inbox.threads, one.id])];
    await route.fulfill({ response, json: inbox });
  });
  await orchard.open("settings");
  const nav = await sidebar(page);
  await expect(nav.getByRole("list", { name: "Your turn" }).locator(`[data-thread="${one.id}"]`)).toBeVisible();
  await expect(await group(page, "Waiting")).toHaveCount(0);
});

test("every replaced dropdown uses Orchard's shared menu with the same choices, words and saving", async ({ page, orchard }) => {
  orchard.mock.artifacts.fill();

  // 1. Design revision selector.
  await orchard.open("tasks/t-replay?show=design");
  await expect(page.locator("select, datalist")).toHaveCount(0);
  const revision = page.getByRole("button", { name: /^Revision: r4/ });
  await revision.focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("menuitemradio", { name: "r4 (newest)" })).toBeVisible();
  await tapRow(page.getByRole("menuitemradio", { name: "r3 (approved)" }));
  await expect(part(page, "Brief")).toContainText("Approved r3");
  await expect(page.getByRole("button", { name: "Revision: r3 (approved)" })).toBeVisible();
  await audit(page);

  // 2. Artifact type action editor: For, Who may, and Fixed values (choice and yes/no).
  const pullKind = orchard.mock.artifacts.kind("orchard/pull-request");
  pullKind.actions.find(({ name }) => name === "merge")!.input.push({
    name: "delete_branch", title: "Delete branch", type: "yes_no", values: [], valueTitles: {}, optional: true, entries: [],
  });
  await page.goto(`${orchard.url}#/artifact-types/orchard%2Fpull-request`);
  await page.getByRole("link", { name: "Merge", exact: true }).click();
  const form = (page.viewportSize()?.width ?? 0) >= 960 ? page.getByRole("complementary", { name: "Action" }) : page.locator("#main");
  await expect(page.locator("select, datalist")).toHaveCount(0);

  await form.getByRole("button", { name: "For: Everywhere" }).click();
  await tapRow(page.getByRole("menu", { name: /^For:/ }).getByRole("menuitemradio", { name: "Another repository…", exact: true }));
  await expect(page.getByRole("menu", { name: /^For:/ })).toHaveCount(0);
  await form.getByRole("textbox", { name: "Repository" }).fill("github.example/orchard/orchard");
  await pick(page, form.getByRole("button", { name: /^Who may:/ }), /^Who may:/, "You and the Lead");
  await pick(page, form.getByRole("button", { name: "How: Not fixed" }), /^How:/, "As one commit");
  await pick(page, form.getByRole("button", { name: "Delete branch: Not fixed" }), /^Delete branch:/, "Yes");
  await expect(form.getByRole("region", { name: "What would change" })).toContainText("The Lead may do “Merge” for github.example/orchard/orchard");
  await audit(page);
  await form.getByRole("button", { name: "Save" }).click();
  await expect(form.getByRole("button", { name: "Save" })).toHaveCount(0);
  await expect.poll(() => orchard.sent().filter(({ path }) => path.endsWith("/override")).length).toBe(1);
  const override = JSON.parse((orchard.sent().findLast(({ path }) => path.endsWith("/override"))!.body as { text: string }).text) as {
    places: Record<string, { actions: { merge: { who: { may: string }; with: Record<string, unknown> } } }>;
  };
  expect(override.places["github.example/orchard/orchard"]?.actions.merge).toMatchObject({
    who: { may: "lead" },
    with: { method: "squash", delete_branch: true },
  });

  // Re-open the action for that repository, verify saved fixed values appear, and clear them back to Not fixed.
  await page.getByRole("link", { name: "Merge", exact: true }).click();
  await pick(page, form.getByRole("button", { name: "For: Everywhere" }), /^For:/, "github.example/orchard/orchard");
  await expect(form.getByRole("button", { name: "How: As one commit" })).toBeVisible();
  await expect(form.getByRole("button", { name: "Delete branch: Yes" })).toBeVisible();
  await pick(page, form.getByRole("button", { name: "How: As one commit" }), /^How:/, "Not fixed");
  await pick(page, form.getByRole("button", { name: "Delete branch: Yes" }), /^Delete branch:/, "Not fixed");
  await form.getByRole("button", { name: "Save" }).click();
  await expect(form.getByRole("button", { name: "Save" })).toHaveCount(0);
  await expect.poll(() => orchard.sent().filter(({ path }) => path.endsWith("/override")).length).toBe(2);
  const cleared = JSON.parse((orchard.sent().findLast(({ path }) => path.endsWith("/override"))!.body as { text: string }).text) as {
    places: Record<string, { actions: { merge: { who: { may: string }; with?: Record<string, unknown> } } }>;
  };
  expect(cleared.places["github.example/orchard/orchard"]?.actions.merge.with).toBeUndefined();

  // 3. Artifact "What the task hears" event delivery selector.
  await page.goto(`${orchard.url}#/tasks/t-pays?panel=artifact.t-pays.art-pull`);
  await page.getByText("What the task hears", { exact: true }).click();
  await expect(page.locator("select, datalist")).toHaveCount(0);
  await pick(page, page.getByRole("button", { name: "An automatic check failed: Ends a wait" }), /^An automatic check failed:/, "Only on this page");
  await audit(page);
  await page.getByRole("button", { name: "Save", exact: true }).click();
  await expect.poll(() => orchard.sent().filter(({ path }) => path === "/api/links/link-pull").length).toBe(1);
  const wants = (orchard.sent().findLast(({ path }) => path === "/api/links/link-pull")!.body as { wants: { event: string; how: string }[] }).wants;
  expect(wants.find(({ event }) => event === "checks_failed")?.how).toBe("observe");
});

test("Open is always there on artifacts with an address, also while loading or unreadable, and opens the exact shown address", async ({ page, orchard }) => {
  orchard.mock.artifacts.fill();
  orchard.mock.artifacts.deploys();
  const pull = orchard.mock.artifacts.get("art-pull");
  const deploy = orchard.mock.artifacts.get("art-place");

  // 1. On the task page: OutsideCard (PR) and Linked row (Deployment) keep Open across known, new, unknown and gone.
  await orchard.open("tasks/t-pays");
  for (const state of ["known", "new", "unknown", "gone"] as const) {
    pull.state = state;
    deploy.state = state;
    orchard.mock.artifacts.changed(pull);
    orchard.mock.artifacts.changed(deploy);
    await expect(page.getByRole("link", { name: `Open ${pull.title} outside` })).toBeVisible();
    await expect(page.getByRole("link", { name: `Open ${deploy.title} outside` })).toBeVisible();
  }
  // An artifact without a web address (local flag file) has no Open button.
  await expect(page.getByRole("link", { name: "Open who-pays outside" })).toHaveCount(0);
  await audit(page);

  const outside = page.getByRole("link", { name: `Open ${deploy.title} outside` });
  await expect(outside).toHaveAttribute("href", PLACE);
  await expect(outside).toHaveAttribute("rel", "noopener noreferrer");
  await page.context().route(PLACE, (route) => route.fulfill({ body: "Deployment" }));
  const opened = page.context().waitForEvent("page");
  await outside.click();
  const tab = await opened;
  expect(page.url()).not.toContain("panel=artifact");
  deploy.link = "https://other.example/changed";
  orchard.mock.artifacts.changed(deploy);
  await expect(outside).toHaveAttribute("href", deploy.link);
  await expect(page.getByText(deploy.link, { exact: true })).toBeVisible();
  await expect(tab).toHaveURL(PLACE);
  await tab.close();
  await expect(dialog(page)).toHaveCount(0);

  // An unsafe or hidden-character address gets no Open button.
  deploy.link = "https://github.example/orchard/\u202e482";
  orchard.mock.artifacts.changed(deploy);
  await expect(page.getByRole("link", { name: `Open ${deploy.title} outside` })).toHaveCount(0);

  // 2. In the artifact panel while Orchard is still loading the artifact and kinds.
  let releaseArtifact = () => {};
  const holdArtifact = new Promise<void>((done) => { releaseArtifact = done; });
  await page.route("**/api/artifacts/art-pull", async (route) => { await holdArtifact; await route.continue(); });
  pull.state = "new";
  orchard.mock.artifacts.changed(pull);
  await page.goto(`${orchard.url}#/tasks/t-pays?panel=artifact.t-pays.art-pull`);
  await expect(page.getByText("Loading the artifact…")).toBeVisible();
  const panelOpen = page.getByRole("link", { name: "Open outside", exact: true });
  await expect(panelOpen).toBeVisible();
  await expect(panelOpen).toHaveAttribute("href", PULL);
  await expect(panelOpen).toHaveAttribute("target", "_blank");
  await expect(panelOpen).toHaveAttribute("rel", "noopener noreferrer");
  releaseArtifact();
  await expect(page.getByText("Orchard has not read it yet.")).toBeVisible();
  await expect(panelOpen).toBeVisible();
  await audit(page);

  // 3. In the artifact panel when Orchard could not read the artifact (500 refusal).
  await page.unroute("**/api/artifacts/art-pull");
  await page.route("**/api/artifacts/art-pull", (route) => route.fulfill({ status: 500, json: { error: "internal", message: "Could not read artifact." } }));
  await page.reload();
  await expect(page.getByText("Could not read artifact.")).toBeVisible();
  await expect(panelOpen).toBeVisible();
  await expect(panelOpen).toHaveAttribute("href", PULL);
  await expect(panelOpen).toHaveAttribute("target", "_blank");
  await expect(panelOpen).toHaveAttribute("rel", "noopener noreferrer");
});
