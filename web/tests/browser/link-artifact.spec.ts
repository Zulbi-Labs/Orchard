// Guards tap, leaves, rights: typing calls no outside service, guided choice uses only read project artifacts, and linking carries the rules that were shown
import type { Page } from "@playwright/test";
import { audit, doing, expect, more, test } from "./orchard.ts";

// Linking an artifact: instant local kind recognition with chip logos/short names, helpful no-match guidance,
// guided choice from what Orchard already read for this project, Host-owned meaning & stale-rule checks before
// the tap, keyboard continuity across steps, and one shared part.

const panel = (page: Page) => doing(page);

test("typing an address shows the artifact type logo and short name at once without asking outside", async ({ page, orchard }) => {
  const { artifacts } = orchard.mock;
  artifacts.withKind("deployment");
  artifacts.withKind("jira-ticket");
  const findCalls: string[] = [];
  page.on("request", (req) => {
    if (new URL(req.url()).pathname === "/api/artifacts/find") findCalls.push(req.url());
  });

  await orchard.open("tasks/t-late");
  await more(page, "Add an artifact…");
  const box = panel(page);
  const field = box.getByLabel("Paste a link or a path");

  for (const [address, id, short] of [
    ["https://github.com/cafe/shop/pull/42", "orchard/pull-request", "Pull request"],
    ["https://github.com/cafe/shop/deployments/production", "orchard/deployment", "Deployment"],
    ["/home/kim/flags.json#menu", "orchard/flag-file", "Flag"],
    ["https://acme.atlassian.net/browse/SHOP-12", "orchard/jira-ticket", "Ticket"],
  ] as const) {
    await field.fill(address);
    const badge = box.locator(`[data-detected="${id}"]`);
    await expect(badge).toBeVisible();
    await expect(badge).toHaveText(short);
    await expect(badge.locator("svg")).toHaveCount(1);
    await expect(box.getByRole("status").first()).toContainText(`Recognized as ${short}`);
  }
  await audit(page);
  expect(findCalls, "typing never calls /api/artifacts/find").toEqual([]);

  // Looking up an address, typing something else, and typing back does not ask outside again without a tap.
  await field.fill("https://github.com/cafe/shop/pull/42");
  await box.getByRole("button", { name: "Look what it is" }).click();
  await expect(box.getByRole("button", { name: "Add it to this task" })).toBeVisible();
  expect(findCalls).toHaveLength(1);
  // Changing the role on one artifact never carries that role over when typing another address.
  await box.getByLabel("What it is here").fill("The pull request that you may merge");
  await field.fill("/home/kim/flags.json#menu");
  await box.getByRole("button", { name: "Look what it is" }).click();
  await expect(box.getByLabel("What it is here")).toHaveValue("The local flagd flag of this task");
  expect(findCalls).toHaveLength(2);
  await field.fill("https://github.com/cafe/shop/pull/42");
  expect(findCalls, "typing back to a looked-up address asks nothing without a tap").toHaveLength(2);

  // Removing an artifact type from this Orchard stops matching its addresses.
  artifacts.kinds = artifacts.kinds.filter((one) => one.id !== "orchard/deployment");
  await page.reload();
  await expect(field).toBeVisible();
  await field.fill("https://github.com/cafe/shop/deployments/production");
  await expect(box.locator('[data-detected="none"]')).toContainText("No match");
  await expect(box.getByText("This address fits no artifact type here.")).toBeVisible();
});

test("an address that fits no artifact type says so without moving the button off screen, and generic custom artifact types are not mislabeled", async ({ page, orchard }) => {
  const { artifacts } = orchard.mock;
  const findCalls: string[] = [];
  page.on("request", (req) => {
    if (new URL(req.url()).pathname === "/api/artifacts/find") findCalls.push(req.url());
  });

  await orchard.open("tasks/t-late");
  await more(page, "Add an artifact…");
  const box = panel(page);
  const field = box.getByLabel("Paste a link or a path");
  const look = box.getByRole("button", { name: "Look what it is" });
  const before = (await look.boundingBox())!;

  await field.fill("https://notes.example/unknown-page");
  await expect(box.locator('[data-detected="none"]')).toBeVisible();
  await expect(box.getByText("This address fits no artifact type here.")).toBeVisible();
  const after = (await look.boundingBox())!;
  expect(Math.abs(after.y - before.y), "Look what it is must not jump below the supported types list").toBeLessThan(60);

  const list = box.getByRole("list", { name: "Supported artifact types" });
  await expect(list).toContainText("Pull request");
  await expect(list).toContainText("https://github.com/cafe/shop/pull/12");
  await expect(list).toContainText("Flag");
  await expect(list).toContainText("/home/kim/flags.json#menu");
  await expect(list).toContainText("Ticket");
  await expect(list).toContainText("Not enabled");
  await expect(list).toContainText("https://tracker.example.com/T-1204");
  await audit(page);
  expect(findCalls).toEqual([]);

  // A custom artifact type with generic `starts: ["https://"]` does not get a false "fits no type" message for another host.
  const ticket = artifacts.kind("acme/ticket");
  ticket.agreedAt = new Date().toISOString();
  ticket.finds = [{ says: "Any ticket URL", example: "https://tracker.example.com/T-1204", starts: ["https://"] }];
  const origFind = artifacts.find.bind(artifacts);
  artifacts.find = (text) => (text.startsWith("https://issues.other.example/")
    ? { found: [{ kindId: "acme/ticket", theirs: "T-99", title: "Fix menu", link: text }], problems: [], hints: [] }
    : origFind(text));
  await page.reload();
  await field.fill("https://issues.other.example/T-99");
  await expect(box.locator('[data-detected="uncertain"]')).toContainText("Not recognized");
  await expect(box.getByText("This address fits no artifact type here.")).toHaveCount(0);
  await expect(box.getByText(/Orchard does not recognize this address yet/)).toBeVisible();
  await look.click();
  await expect(box.getByText("Fix menu")).toBeVisible();
  await expect(box.getByText(/Orchard does not recognize this address yet/)).toHaveCount(0);
});

test("guided choice keeps keyboard focus across steps and keeps the field open while typing or when news arrives", async ({ page, orchard }) => {
  const { mock } = orchard;
  const { artifacts } = mock;
  const projectId = mock.task("t-late").projectId;
  const notify = () => mock.changed(["t-late"], [projectId]);
  artifacts.fill();
  artifacts.withKind("deployment");
  const basePull = artifacts.get("art-pull");
  artifacts.all.set("art-unread", {
    ...structuredClone(basePull), id: "art-unread", theirs: "orchard/orchard#900", title: "Never read PR",
    link: "https://github.example/orchard/orchard/pull/900", state: "new", reading: 0,
    links: [{ id: "link-unread", taskId: "t-pays", role: "PR", wants: [], by: "owner", confirmed: true, number: 1 }],
  });
  artifacts.all.set("art-gone", {
    ...structuredClone(basePull), id: "art-gone", theirs: "orchard/orchard#901", title: "Deleted PR",
    link: "https://github.example/orchard/orchard/pull/901", state: "gone", reading: 2,
    links: [{ id: "link-gone", taskId: "t-pays", role: "PR", wants: [], by: "owner", confirmed: true, number: 1 }],
  });
  artifacts.all.set("art-other-proj", {
    ...structuredClone(basePull), id: "art-other-proj", theirs: "pack/other#12", title: "Other project PR",
    link: "https://github.example/pack/other/pull/12", place: "github.example/pack/other", state: "known", reading: 3,
    links: [{ id: "link-other-proj", taskId: "t-council", role: "PR", wants: [], by: "owner", confirmed: true, number: 1 }],
  });

  const findCalls: string[] = [];
  page.on("request", (req) => {
    if (new URL(req.url()).pathname === "/api/artifacts/find") findCalls.push(req.url());
  });
  const activeTag = () => page.evaluate(() => document.activeElement?.tagName ?? "");

  await orchard.open("tasks/t-late");
  await more(page, "Add an artifact…");
  const box = panel(page);

  const choices = box.getByRole("region", { name: "Choose by type" });
  await expect(choices.getByRole("button", { name: /Pull request.*1 known in this project/ })).toBeVisible();
  await expect(choices.getByRole("button", { name: /Flag.*1 known in this project/ })).toBeVisible();
  await audit(page);

  // Step 1 -> kind with nothing read yet -> address field is focused and stays open even if news brings one.
  await choices.getByRole("button", { name: /^Deployment/ }).click();
  await expect(box.getByText("Orchard has not read any deployment for this project yet. Paste its address below.")).toBeVisible();
  await expect(box.getByText("https://github.com/cafe/shop/deployments/production")).toBeVisible();
  const field = box.getByLabel("Paste a link or a path");
  await expect(field).toBeFocused();

  // News brings a known deployment while the empty field has focus: cursor stays in the field and next letters go into it.
  artifacts.all.set("art-deploy-new", {
    ...structuredClone(basePull), id: "art-deploy-new", kindId: "orchard/deployment", theirs: "orchard/orchard/production",
    kind: "Deployment", icon: "deployment", title: "production of orchard",
    link: "https://github.example/orchard/orchard/deployments/production", place: "github.example/orchard/orchard",
    state: "known", reading: 1, fields: [], links: [{ id: "link-dep", taskId: "t-pays", role: "Deployment", wants: [], by: "owner", confirmed: true, number: 1 }],
  });
  notify();
  await expect(box.getByRole("button", { name: "Choose from already read" })).toBeVisible();
  await expect(field).toBeFocused();
  await page.keyboard.type("https://github.com/cafe/shop/deployments/staging");
  await expect(field).toHaveValue("https://github.com/cafe/shop/deployments/staging");

  // Revoking the yes to the chosen type while typing keeps the field and shows the note; "All types" keeps typed letters.
  delete artifacts.kind("orchard/deployment").agreedAt;
  notify();
  await expect(field).toBeVisible();
  await expect(box.getByText(/waits for your yes/)).toBeVisible();
  await box.getByRole("button", { name: "All types" }).click();
  await expect(field).toHaveValue("https://github.com/cafe/shop/deployments/staging");
  await expect(field).toBeFocused();
  await field.fill("");

  // Step 1 -> Pull request (has known ones) -> focus moves into the list, never BODY.
  await choices.getByRole("button", { name: /^Pull request/ }).click();
  const knownPrs = box.getByRole("list", { name: "Known Pull request in this project" });
  await expect(knownPrs.getByRole("button")).toHaveCount(1);
  const prRow = knownPrs.getByRole("button", { name: /#482.*Open.*Show who pays before every start/ });
  await expect(prRow).toBeFocused();
  await expect(prRow.locator("[data-state]")).toHaveText("Open");
  await expect(knownPrs).not.toContainText("Never read PR");
  await expect(knownPrs).not.toContainText("Deleted PR");
  await expect(knownPrs).not.toContainText("Other project PR");
  await audit(page);

  // Pick a known PR -> focus moves to "What it is here"; "Change" returns focus to the list; "All types" returns to the artifact type button.
  await prRow.click();
  await expect(box.getByLabel("What it is here")).toBeFocused();
  expect(await activeTag()).not.toBe("BODY");
  await box.getByRole("button", { name: "Change" }).click();
  await expect(prRow).toBeFocused();
  await box.getByRole("button", { name: "All types" }).click();
  await expect(choices.getByRole("button", { name: /^Pull request/ })).toBeFocused();

  // Pick Flag (no URL, only `theirs`) and link it directly without calling /api/artifacts/find.
  await choices.getByRole("button", { name: /^Flag.*1 known in this project/ }).click();
  const knownFlags = box.getByRole("list", { name: "Known Flag in this project" });
  await knownFlags.getByRole("button", { name: /On.*who-pays/ }).click();
  expect(findCalls, "picking an already-read artifact never calls /api/artifacts/find").toEqual([]);
  await expect(box.getByLabel("What linking allows")).toContainText("Orchard may read it and show updates here. Nothing more is allowed by linking — any change outside waits for your tap.");
  await expect(box.getByRole("checkbox")).toHaveCount(0);
  await audit(page);

  await box.getByRole("button", { name: "Add it to this task" }).click();
  await expect(page.getByRole("region", { name: "Artifact overview" }).getByRole("heading", { name: "who-pays" })).toBeVisible();
  expect(orchard.sent().findLast(({ path }) => path === "/api/artifacts")).toMatchObject({
    body: { kindId: "orchard/flag-file", theirs: "/Users/you/shop/flags.json#who-pays", taskId: "t-late", wants: [], byItself: [], lead: [], worker: [] },
  });
});

test("what linking allows comes from the Host, notices live Lead and worker rule changes, and never lies when rules fail to load", async ({ page, orchard }) => {
  const { mock } = orchard;
  const { artifacts } = mock;
  const projectId = mock.task("t-late").projectId;
  const notify = () => mock.changed(["t-late"], [projectId]);
  artifacts.withKind("deployment");
  await orchard.open("tasks/t-late");
  await more(page, "Add an artifact…");
  const box = panel(page);
  const field = box.getByLabel("Paste a link or a path");
  const add = box.getByRole("button", { name: "Add it to this task" });

  // Read-only kind (Deployment has no actions and no override).
  await field.fill("https://github.com/cafe/shop/deployments/production");
  await field.press("Enter");
  await expect(box.getByLabel("What linking allows")).toContainText("Orchard may read it and show updates here. Nothing more is allowed: this type changes nothing outside.");
  await expect(box.getByRole("checkbox")).toHaveCount(0);
  await audit(page);

  // If `/api/artifacts/would` fails, never say "Nothing more is allowed" and keep the button disabled.
  await page.route("**/api/artifacts/would*", (route) => route.fulfill({ status: 500, contentType: "application/json", body: JSON.stringify({ error: "failed", message: "Rules could not be read." }) }));
  await field.fill("https://github.com/cafe/shop/pull/51");
  await field.press("Enter");
  await expect(box.getByText("Rules could not be read.")).toBeVisible();
  await expect(box.getByText(/Nothing more is allowed/)).toHaveCount(0);
  await expect(add).toBeDisabled();
  await page.unroute("**/api/artifacts/would*");

  // Place-only override action with worker rights, plus an everywhere Lead rule.
  const prKind = artifacts.kind("orchard/pull-request");
  prKind.override = {
    number: 1, by: "owner", at: new Date().toISOString(), changes: [], rests: [], unusedPlaces: [],
    text: JSON.stringify({
      format: 1, kind: "orchard/pull-request",
      defaults: { actions: { merge: { who: { may: "lead" } } } },
      places: {
        "github.com/cafe/shop": {
          actions: {
            run_ci: { title: "Run CI", says: "Runs CI.", does: "comment", with: { text: "/ci" }, who: { may: "worker" } },
          },
        },
      },
    }),
  };

  // At github.com/cafe/shop both the Lead rule and the place-only worker rule count.
  await field.fill("https://github.com/cafe/shop/pull/55");
  await field.press("Enter");
  const meaning = box.getByLabel("What linking allows");
  await expect(meaning).toContainText("Orchard may read it and show updates here.");
  await expect(meaning).toContainText("By your rule, the Lead may then do “Merge” without asking you.");
  await expect(meaning).toContainText("By your rule, the worker may then do “Run CI” without asking you.");
  await expect(meaning).not.toContainText("Nothing more is allowed");
  await expect(meaning).not.toContainText("Linking adds no new rights");
  await expect(box.getByRole("checkbox")).toHaveCount(0);
  await audit(page);

  // At another repository only the everywhere Lead rule counts, not the shop's Run CI rule.
  await field.fill("https://github.com/other/repo/pull/55");
  await field.press("Enter");
  await expect(meaning).toContainText("By your rule, the Lead may then do “Merge” without asking you.");
  await expect(meaning).not.toContainText("Run CI");

  // Adding a worker rule while the card stands triggers "Changed while you were here", blocks the tap, and travels with it after reading.
  const actionsNow = artifacts.allKinds().attached.find((k) => k.id === "orchard/pull-request")!.actions;
  const commentAction = actionsNow.find((a) => a.name === "comment")!;
  artifacts.change(["projects", "", "rules"], {
    requestId: "r-worker", kindId: "orchard/pull-request", action: "comment", who: "worker",
    conditions: [], input: [], shown: commentAction.shown, number: 0,
  } as never, projectId);
  notify();
  await expect(box.getByText("Changed while you were here: what a worker may do.")).toBeVisible();
  await expect(meaning).toContainText("By your rule, the worker may then do “Write a comment” without asking you.");
  await expect(add).toBeDisabled();
  await box.getByRole("button", { name: "I read what changed" }).click();
  await expect(add).toBeEnabled();

  // Adding a Lead rule while the card stands also triggers "Changed while you were here" and blocks the tap until read.
  const answerAction = actionsNow.find((a) => a.name === "answer")!;
  artifacts.change(["projects", "", "rules"], {
    requestId: "r-lead", kindId: "orchard/pull-request", action: "answer", who: "lead",
    conditions: [], input: [], shown: answerAction.shown, number: 0,
  } as never, projectId);
  notify();
  await expect(box.getByText("Changed while you were here: what the Lead may do.")).toBeVisible();
  await expect(meaning).toContainText("By your rule, the Lead may then do “Answer a comment on a line” without asking you. By your rule, the Lead may then do “Merge” without asking you.");
  await expect(add).toBeDisabled();
  await box.getByRole("button", { name: "I read what changed" }).click();
  await expect(add).toBeEnabled();

  await add.click();
  await expect(page.getByRole("region", { name: "Artifact overview" })).toBeVisible();
  expect(orchard.sent().findLast(({ path }) => path === "/api/artifacts")).toMatchObject({
    body: {
      kindId: "orchard/pull-request",
      theirs: "other/repo#55",
      lead: [
        expect.objectContaining({ action: "answer", title: "Answer a comment on a line" }),
        expect.objectContaining({ action: "merge", title: "Merge" }),
      ],
      worker: [expect.objectContaining({ action: "comment", title: "Write a comment" })],
    },
  });
});

test("a late-loading known list does not steal focus when the owner moved to Search, and focuses it when they waited", async ({ page, orchard }) => {
  orchard.mock.artifacts.fill();
  let release = () => {};
  const hold = () => new Promise<void>((done) => { release = done; });
  let waiting = hold();
  let held = true;
  await page.route("**/api/artifacts", async (route) => {
    if (route.request().method() === "GET" && held) await waiting;
    await route.continue();
  });

  await orchard.open("tasks/t-late");
  await more(page, "Add an artifact…");
  const box = panel(page);
  await box.getByRole("region", { name: "Choose by type" }).getByRole("button", { name: /^Pull request/ }).click();
  await expect(box.getByText("Loading what Orchard already read…")).toBeVisible();

  // Open Search and start typing while `/api/artifacts` is still in flight; releasing it must not hijack focus or press Space on the list.
  await page.keyboard.press("ControlOrMeta+k");
  const search = page.getByRole("combobox", { name: "Search" });
  await expect(search).toBeFocused();
  await page.keyboard.type("men");
  held = false;
  release();
  await expect(box.locator('[aria-label="Known Pull request in this project"]')).toBeVisible();
  await page.keyboard.type("u of");
  await expect(search).toBeFocused();
  await expect(search).toHaveValue("menu of");

  // Closing Search confirms the late list did not pick an artifact or swallow letters into its role.
  await page.keyboard.press("Escape");
  await expect(search).toHaveCount(0);
  await expect(box.getByLabel("What it is here")).toHaveCount(0);

  // Moving focus elsewhere on the page (with nothing on top) also prevents a late list from stealing focus.
  await box.getByRole("button", { name: "All types" }).click();
  held = true;
  waiting = hold();
  await page.reload();
  await expect(box.getByRole("region", { name: "Choose by type" })).toBeVisible();
  await box.getByRole("region", { name: "Choose by type" }).getByRole("button", { name: /^Pull request/ }).click();
  await expect(box.getByText("Loading what Orchard already read…")).toBeVisible();
  const closePanel = page.getByRole("button", { name: "Close the panel" });
  await closePanel.focus();
  await expect(closePanel).toBeFocused();
  held = false;
  release();
  await expect(box.getByRole("list", { name: "Known Pull request in this project" })).toBeVisible();
  await expect(closePanel).toBeFocused();

  // When the owner waits without moving elsewhere or opening anything on top, a late list moves focus cleanly into it.
  await box.getByRole("button", { name: "All types" }).click();
  held = true;
  waiting = hold();
  await page.reload();
  await expect(box.getByRole("region", { name: "Choose by type" })).toBeVisible();
  await box.getByRole("region", { name: "Choose by type" }).getByRole("button", { name: /^Pull request/ }).click();
  await expect(box.getByText("Loading what Orchard already read…")).toBeVisible();
  held = false;
  release();
  await expect(box.getByRole("list", { name: "Known Pull request in this project" }).getByRole("button").first()).toBeFocused();
});

test("both places that link an artifact open the same part", async ({ page, orchard }) => {
  const { artifacts } = orchard.mock;
  artifacts.fill();
  const flag = artifacts.get("art-flag");
  artifacts.all.set("art-ticket", { ...structuredClone(flag), id: "art-ticket", icon: "ticket", title: "ORC-12", links: flag.links.map((link) => ({ ...link, id: "link-ticket" })) });
  await orchard.open("tasks/t-pays");

  // Entry point 1: Add button on the "Linked to this task" list.
  await page.getByRole("region", { name: "Linked to this task" }).getByRole("button", { name: "Add" }).click();
  const box = panel(page);
  await box.getByLabel("Paste a link or a path").fill("https://github.com/cafe/shop/pull/99");
  await expect(box.locator('[data-detected="orchard/pull-request"]')).toHaveText("Pull request");
  await page.keyboard.press("Escape");

  // Entry point 2: "Add an artifact…" in the task's More menu opens the exact same panel and draft.
  await more(page, "Add an artifact…");
  await expect(box.getByLabel("Paste a link or a path")).toHaveValue("https://github.com/cafe/shop/pull/99");
  await expect(box.locator('[data-detected="orchard/pull-request"]')).toHaveText("Pull request");
});
