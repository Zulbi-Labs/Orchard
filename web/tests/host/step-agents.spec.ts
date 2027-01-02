// Guards tap, rights: one approval shows and keeps a different agent for review
import { dock, newTask, sidebar, startLater, tapRow } from "../browser/orchard.ts";
import { expect, plays, QUIET_PLAN, test, toTask } from "./orchard.ts";

test.use({ demo: true });
test.describe.configure({ timeout: 180_000 });

test("one approval names the agent for Review", async ({ page, orchard }) => {
  await orchard.open("needs-you");
  const link = (await sidebar(page)).getByRole("link", { name: "ridgeline-web", exact: true });
  const project = /projects\/([^/?]+)/.exec((await link.getAttribute("href"))!)![1]!;
  // Keep the approved list on screen across reload, before the demo can start Build.
  await link.click();
  await page.getByRole("button", { name: "More", exact: true }).click();
  await tapRow(page.getByRole("menuitem", { name: "Pause" }));
  const paused = page.getByRole("heading", { name: "Paused" });
  const confirm = page.getByRole("button", { name: /^Pause/ });
  await expect(paused.or(confirm)).toBeVisible();
  if (await confirm.isVisible()) await confirm.click();
  await expect(paused).toBeVisible();
  await newTask(page, project, { title: "Quiet hours", outcome: "At night nothing rings.", workflow: "Small change", design: QUIET_PLAN });
  const approve = page.getByRole("region", { name: "Approve r1" });
  const change = approve.getByRole("button", { name: "Another agent for a step" });
  const review = approve.getByRole("button", { name: /^Agent for Review:/ });
  await expect(review).toHaveCount(0);
  await expect(approve).toContainText("Nothing starts before the project goes on.");
  await change.click();
  await page.getByRole("option", { name: "Review" }).click();
  await review.click();
  const picker = page.getByRole("dialog", { name: "Agent for Review" });
  await picker.getByRole("searchbox").fill("sonnet");
  const predicted = page.waitForResponse((response) => {
    const url = new URL(response.url());
    return url.pathname === "/api/step-plan" && url.searchParams.get("stepName") === "Review"
      && url.searchParams.get("accountId") === "claude" && /sonnet/i.test(url.searchParams.get("model") ?? "");
  });
  await picker.getByRole("button", { name: /Sonnet/i }).first().click();
  const decision = await (await predicted).json();
  expect(decision.blocked).toBeUndefined();
  expect(decision.asks.model).toMatch(/sonnet/i);
  await expect(picker).toHaveCount(0);
  await expect(review).toContainText(/Sonnet/i);
  const submit = dock(page).getByRole("button", { name: "Approve and start", exact: true });
  await expect(submit).toBeEnabled();
  const answer = page.waitForResponse((response) => response.url().endsWith("/approve") && response.request().method() === "POST");
  await submit.click();
  const response = await answer;
  expect(response.ok(), await response.text()).toBe(true);
  const task = await response.json();
  const step = task.phaseDetails.find((one: { name: string }) => one.name === "Review");
  expect(decision.accountId).toBe("claude");
  expect(decision.phaseId).toBe(step.id);
  expect(task.startsItself.agents).toEqual([expect.objectContaining({ phaseId: step.id, accountId: decision.accountId, asks: decision.asks })]);
  await page.reload();
  const plan = page.getByRole("list", { name: "The way of this task" });
  await expect(plan).toContainText(/Review.*Sonnet.*on your Claude plan/i);
  await expect(page.getByRole("region", { name: "Starts by itself" })).not.toContainText("Sonnet");
  await page.goto(`${orchard.url}#/projects/${project}`);
  await expect(page.getByRole("heading", { name: "May go on after Resume" })).toBeVisible();
  await expect(page.getByRole("region", { name: "Paused" })).toContainText("Quiet hours");
  await expect(page.getByText("Nothing starts then.")).toHaveCount(0);
});

test.describe("another change", () => {
  test.use({ demo: false });

  test("the approval names Implement again only for the new change", async ({ page, orchard, wrong }) => {
    const change = (name: string) => ["", "```change", "name: " + name, "title: The " + name, "stands on: nothing", "```", ""].join("\n");
    plays(orchard, "implement", ['call get_brief {}\nwrite notes.md right\ncall finish_phase {"summary":"Built it","gaps":[]}\nfinish\n']);
    await toTask(page, orchard, "Small change", undefined, QUIET_PLAN + change("data"));
    await (await startLater(page)).click();
    await dock(page).getByRole("button", { name: /^Start with / }).click();
    await dock(page).getByRole("button", { name: "Accept", exact: true }).click();
    await expect(dock(page).getByRole("button", { name: /^Start with / })).toBeVisible();
    await page.goto(page.url().split("?")[0] + "?show=design");
    await page.getByRole("button", { name: "Edit the brief" }).click();
    const brief = page.getByRole("textbox", { name: "Brief" });
    await brief.fill(await brief.inputValue() + change("page"));
    await page.getByRole("button", { name: "Save as a new revision" }).click();
    const card = page.getByRole("region", { name: "Approve r2" });
    await expect(card).toContainText("The page");
    await expect(dock(page)).not.toContainText("Then Implement of “The data”");
    await card.getByRole("button", { name: "Change how often it tries again" }).click();
    await card.getByText("Once", { exact: true }).click();
    await expect(card).toContainText("up to 7 runs");
    await card.getByRole("button", { name: "Another agent for a step" }).click();
    await expect(page.getByRole("option", { name: "Implement" })).toBeVisible();
    await page.keyboard.press("Escape");

    // Lose both the step and its model in transit. The intact approval can still be used.
    await page.route("**/approve", async (route) => {
      const body = route.request().postDataJSON();
      const starts = body.startsItself;
      const build = starts.choices.find((one: { stepName: string }) => one.stepName === "Implement");
      const keep = (step: { phaseId: string }) => step.phaseId !== build.phaseId;
      const postData = { ...body, startsItself: { ...starts, choices: starts.choices.filter(keep), phases: starts.phases.filter(keep) } };
      await route.continue({ postData: JSON.stringify(postData) });
    }, { times: 1 });
    const submit = async () => {
      const answer = page.waitForResponse((response) => response.url().endsWith("/approve"));
      await dock(page).getByRole("button", { name: /^Approve and start/ }).click();
      return answer;
    };
    const refused = await submit();
    expect(refused.status(), await refused.text()).toBe(409);
    expect(wrong.shift()).toBe("409 " + refused.url());
    await page.reload();
    await expect(card).toBeVisible();
    const response = await submit();
    expect(response.ok(), await response.text()).toBe(true);
    const task = await response.json();
    const ids = task.phaseDetails.filter((step: {name: string}) => step.name === "Implement").map((step: {id: string}) => step.id);
    expect(ids).toHaveLength(2);
    expect(task.startsItself.phaseIds).toContain(ids[1]);
    expect(task.startsItself.phaseIds).not.toContain(ids[0]);
  });
});
