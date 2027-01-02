// Guards tap: a prompt starts the Lead that the page names
import { useRepository, sidebar, tapRow, takes, SEND } from "../browser/orchard.ts";
import { expect, loses, QUIET_PLAN, test } from "./orchard.ts";

test("a new task is a prompt: the project's first Lead, its list for that message, and the owner's yes", async ({ page, orchard }) => {
  await orchard.open("projects/new");
  await useRepository(page);
  await page.getByLabel("Repository folder").fill(orchard.repo);
  await page.getByLabel("Name", { exact: true }).fill("Bells");
  await expect(page.getByLabel("Branch new work starts from")).toHaveValue("main");
  await page.getByRole("button", { name: "Add project" }).click();
  await expect(page.locator("h1")).toHaveText("Bells");

  await (await sidebar(page)).getByRole("button", { name: "New", exact: true }).click();
  await tapRow(page.getByRole("menuitem", { name: "Task" }));
  const wish = page.getByLabel("What should be done?");
  await wish.fill("Make the export fast again.");
  await expect(page.getByText("Bells has no Lead yet.")).toBeVisible();
  await takes(page, /^Stand-in/);
  await expect(wish).toHaveValue("Make the export fast again.");

  const list = { message: 1, why: "It is slow.", tasks: [{ key: "cache", title: "Cache the export", outcome: "It is fast.", workflow: "engineering/small-change", waits: [], design: { text: "# Cache it", accept: false } }, { key: "time", title: "Time the export", outcome: "Its time is known.", workflow: "engineering/small-change", waits: [{ onNew: "cache", why: "It times the cache." }], design: { text: "# Time it", accept: false } }] };
  orchard.script("lead", `call take_messages {}\ncall propose_tasks ${JSON.stringify(list)}\ncall reply_to_owner {"answers": 1, "text": "One task waits for you."}\ncall finish {"note": "Proposed one"}\nfinish\n`);
  await page.getByRole("button", { name: SEND }).click();
  // A phone has no room beside the page.
  const beside = test.info().project.name !== "phone";
  const lead = beside ? page.getByRole("complementary", { name: "The Lead" }) : page.getByRole("main");
  await expect(lead.getByText("Make the export fast again.").first()).toBeVisible();
  await expect(lead.getByText("One task waits for you.")).toBeVisible();
  // The reply comes before finish. Start fresh asks a different question while the Lead works.
  await expect(lead.getByRole("button", { name: "Stop", exact: true })).toHaveCount(0);
  await expect(page.locator("h1")).toHaveText(beside ? "Bells" : "The Lead of Bells");

  await lead.getByRole("link", { name: "Read its list of new tasks and decide" }).click();
  await expect(page).toHaveURL(/proposal\?message=1$/);
  await expect(page.getByText("For your message “Make the export fast again.”")).toBeVisible();
  // One of the two is left out, and the Host makes no task of it.
  await expect(page.getByRole("region", { name: "Cache the export", exact: true })).toContainText("“Time the export” waits for this one.");
  await page.getByRole("region", { name: "Time the export", exact: true }).getByRole("button", { name: "Leave it out" }).click();
  await page.getByRole("button", { name: "Accept 1 task", exact: true }).click();
  await expect(page.getByText("1 task of this list exists now, and you left out 1.")).toBeVisible();
  await expect(page.getByRole("region", { name: "Time the export", exact: true }).getByRole("link")).toHaveCount(0);
  await page.getByRole("main").getByRole("link", { name: "Cache the export" }).first().click();
  await expect(page.locator("h1")).toHaveText("Cache the export");
  const [, taskId] = /#\/tasks\/([^/?]+)/.exec(page.url())!;

  // From that task to the Lead, which begins anew first. The Host refuses other words for the task than its own.
  if (beside) await page.getByRole("navigation", { name: "Where you are" }).getByRole("link", { name: /^Lead\b/ }).click();
  else {
    await page.getByRole("button", { name: "More about this task" }).click();
    await tapRow(page.getByRole("menuitem", { name: "Ask the Lead" }));
  }
  orchard.script("lead", `call take_messages {}\ncall reply_to_owner {"answers": 3, "text": "Yes, it is."}\ncall finish {"note": "Said so"}\nfinish\n`);
  await page.getByRole("button", { name: "Start fresh", exact: true }).click();
  await page.getByRole("dialog", { name: "Start fresh with a new Lead?" }).getByRole("button", { name: "Start fresh", exact: true }).click();
  await expect(lead.getByRole("group", { name: "A new Lead began" })).toBeVisible();
  expect(orchard.sent().filter(({ path }) => path.endsWith("/lead/refresh")).map(({ body }) => body.working)).toEqual([false]);
  await page.getByRole("textbox", { name: "Write to the Lead" }).fill("Is it needed?");
  await expect(lead.getByText("Task: Cache the export")).toBeVisible();
  await page.getByRole("button", { name: SEND }).click();
  const about = lead.getByRole("group", { name: "You" }).last().getByRole("link", { name: "Task BEL-1, Ready to approve: Cache the export", exact: true });
  await expect(about).toBeVisible();
  await expect(about).toHaveAttribute("href", new RegExp(`(#/tasks/|[?&]panel=task\\.)${taskId}$`));
  await expect(lead.getByText("Yes, it is.")).toBeVisible();
  await expect(lead.getByText("Make the export fast again.").first()).toBeVisible();
});

test("one yes starts the Lead’s short plan even if its answer is lost", async ({ page, orchard }) => {
  await orchard.open("accounts");
  const account = page.getByRole("listitem").filter({ has: page.getByRole("heading", { name: "Stand-in", exact: true }) });
  await account.getByRole("button", { name: "Allow without a limit" }).click();
  await expect(account.getByRole("button", { name: "Allow without a limit" })).toHaveCount(0);
  await page.goto(`${orchard.url}#/projects/new`);
  await useRepository(page);
  await page.getByLabel("Repository folder").fill(orchard.repo);
  await page.getByLabel("Name", { exact: true }).fill("Bells");
  await expect(page.getByLabel("Branch new work starts from")).toHaveValue("main");
  await page.getByRole("button", { name: "Add project" }).click();
  await expect(page.locator("h1")).toHaveText("Bells");
  const project = page.url().split("/projects/")[1]!;

  const list = { message: 1, why: "The bell wakes people.", tasks: [{
    key: "quiet", title: "Quiet hours", outcome: "At night nothing rings.", workflow: "engineering/small-change", waits: [],
    askMe: [{ step: "Implement", actions: ["answer"] }],
    design: { text: QUIET_PLAN, accept: true }, starts: { account: "stand-in", phases: ["Implement", "Verify", "Review"] },
  }] };
  orchard.script("lead", `call take_messages {}\ncall propose_tasks ${JSON.stringify(list)}\ncall reply_to_owner {"answers": 1, "text": "The plan is ready."}\ncall finish {"note": "Proposed one"}\nfinish\n`);
  await (await sidebar(page)).getByRole("button", { name: "New", exact: true }).click();
  await tapRow(page.getByRole("menuitem", { name: "Task" }));
  await page.getByLabel("What should be done?").fill("Keep the bell quiet at night.");
  await takes(page, /^Stand-in/);
  await page.getByRole("button", { name: SEND }).click();
  await expect(page.getByText("The plan is ready.")).toBeVisible();
  await page.goto(`${orchard.url}#/projects/${project}/proposal`);
  const task = page.getByRole("region", { name: "Quiet hours" });
  await expect(task).toContainText("Small change: Build (Implement, Verify, Review)");
  const comparison = page.getByRole("region", { name: "Actions for this task" });
  await expect(comparison.getByText("Reply · No limit", { exact: true }).first()).toBeVisible();
  await expect(comparison.getByText("Reply · Ask me · This task", { exact: true }).first()).toBeVisible();
  await comparison.getByText("All steps and actions").click();
  await expect(comparison.getByText("Merge · No limit", { exact: true })).toBeVisible();
  for (const line of QUIET_PLAN.split("\n").filter((line) => line && !line.startsWith("#"))) {
    await expect(task.getByText(line.replace(/^- /, ""), { exact: true }).first()).toBeVisible();
  }
  await expect(page.getByRole("group", { name: "Starts with Stand-in" })).toContainText(/Stand-in.*costs nothing/i);
  const path = `/api/projects/${project}/proposals/accept`;
  await loses(page, orchard, path, () => page.getByRole("button", { name: "Accept and start when ready" }).click());
  await page.getByRole("main").getByRole("link", { name: "Quiet hours" }).first().click();
  await expect(page.getByRole("article", { name: "Which clock counts?" })).toBeVisible();
  await expect(comparison.getByText("Reply · Ask me · This task", { exact: true }).first()).toBeVisible();
  expect(orchard.sent().find((one) => one.path === path)?.body.limits).toHaveLength(1);
  expect(orchard.sent().filter((one) => one.path === path || one.path.endsWith("/approve") || one.path.endsWith("/start"))).toHaveLength(1);
});
