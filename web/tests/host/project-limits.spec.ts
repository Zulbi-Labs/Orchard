// Guards rights, tap, data: a project waits without spending its approval
import type { Page } from "@playwright/test";
import type { Project, Task } from "../../src/api/types.ts";
import { dock, newTask, startLater } from "../browser/orchard.ts";
import { expect, test, toApprove, toTask, QUIET_PLAN, type Orchard } from "./orchard.ts";

const project = async (orchard: Orchard) => (await orchard.ask<Project[]>("/api/projects"))[0]!;
const approve = (page: Page) => dock(page).getByRole("button", { name: "Approve and start with Stand-in" });

async function limit(page: Page, orchard: Orchard, tasks: number, tokens: number) {
  const id = (await project(orchard)).id;
  await page.goto(`${orchard.url}#/projects/${id}/settings/work`);
  await page.getByRole("textbox", { name: "Tasks at once", exact: true }).fill(String(tasks));
  await page.getByRole("textbox", { name: "Token limit", exact: true }).fill(String(tokens));
  await expect.poll(async () => (await project(orchard)).limits).toMatchObject({ tasks, tokens });
  await page.reload();
  await expect(page.getByRole("textbox", { name: "Token limit", exact: true })).toHaveValue(String(tokens));
}

async function nextTask(page: Page, orchard: Orchard) {
  await newTask(page, (await project(orchard)).id, { title: "Mute the doorbell", outcome: "At night nothing rings.", workflow: "Small change", design: QUIET_PLAN });
  await approve(page).click();
}

test("an ended run can cross the limit and a tap can still start the next task", async ({ page, orchard, wrong }) => {
  const report = JSON.stringify({ type: "result", usage: { input_tokens: 12300, output_tokens: 50 }, total_cost_usd: 0.5 });
  await toApprove(page, orchard, [`call get_brief {}\nwrite usage.json ${report}\nrepeat claude usage.json\nfinish\n`]);
  const task = page.url();
  await limit(page, orchard, 2, 12000);
  await page.goto(task);
  await (await startLater(page)).click();
  await dock(page).getByRole("button", { name: /^Start with / }).click();
  await expect.poll(async () => (await project(orchard)).limits?.used).toBe("12350");
  expect((await project(orchard)).limits?.charge).toBeUndefined();
  orchard.script("implement", "call get_brief {}\nhang\n");
  await nextTask(page, orchard);
  const waiting = page.url();
  const wait = page.getByRole("link", { name: "Change limit" });
  await expect(wait).toBeVisible();
  await expect(page.getByRole("main")).toContainText("Token limit reached");
  const start = dock(page).getByRole("button", { name: /^Try anyway with / });
  await expect(start).toBeVisible();
  await expect.poll(async () => (await orchard.ask<Task>("/api/tasks/" + waiting.split("/tasks/")[1]!.split("?")[0])).startsItself?.stuck).toBe("Token limit reached");
  await wait.click();
  await expect(page.getByRole("region", { name: "Tokens used" })).toContainText("12,350");
  await page.goto(waiting);
  // A tap already on its way when the warning first appeared.
  await page.route("**/api/phases/*/start", async (route) => {
    const body = route.request().postDataJSON();
    expect(body.warning).toBe("Token limit reached");
    delete body.warning;
    await route.continue({ postData: JSON.stringify(body) });
  }, { times: 1 });
  const response = page.waitForResponse("**/api/phases/*/start");
  await start.click();
  const refused = await response;
  expect(refused.status(), await refused.text()).toBe(409);
  expect(wrong.shift()).toBe("409 " + refused.url());
  expect((await project(orchard)).limits?.running).toEqual([]);
  await expect(wait).toBeVisible();
  await start.click();
  await expect.poll(async () => (await project(orchard)).limits?.running.length).toBe(1);
});

test("a missing total stays unknown after review and the waiting task starts", async ({ page, orchard }) => {
  await toApprove(page, orchard, ["call get_brief {}\nfinish\n"]);
  const task = page.url();
  await limit(page, orchard, 1, 20000);
  await page.goto(task);
  await (await startLater(page)).click();
  await dock(page).getByRole("button", { name: /^Start with / }).click();
  await expect.poll(async () => (await project(orchard)).limits?.review).toBe(1);
  orchard.script("implement", "call get_brief {}\nhang\n");
  await nextTask(page, orchard);
  await page.getByRole("link", { name: "Change limit" }).click();
  await page.getByText("0 tokens from 0 of 1 run").click();
  await expect(page.getByRole("region", { name: "Tokens used" })).toContainText("Quiet hours");
  await page.getByRole("button", { name: "Allow starts with these totals missing" }).click();
  await expect.poll(async () => (await project(orchard)).limits?.running.length).toBe(1);
  await expect(page.getByRole("region", { name: "Tokens used" })).toContainText("Unknown");
  await page.getByRole("region", { name: "Token limit", exact: true }).getByRole("button", { name: "No limit" }).click();
  await expect.poll(async () => (await project(orchard)).limits?.tokens).toBe(0);
});

test("a waiting approval gets the next task place after the limit changes", async ({ page, orchard }) => {
  await toApprove(page, orchard, ["call get_brief {}\nhang\n"]);
  const task = page.url();
  await limit(page, orchard, 1, 20000);
  await page.goto(task);
  await (await startLater(page)).click();
  await dock(page).getByRole("button", { name: /^Start with / }).click();
  await expect.poll(async () => (await project(orchard)).limits?.running.length).toBe(1);
  await nextTask(page, orchard);
  await expect(page.getByRole("main")).toContainText("1 task running");
  await expect(dock(page).getByRole("button", { name: /with Stand-in/ })).toBeDisabled();
  await page.getByRole("link", { name: "Change limit" }).click();
  const tasks = page.getByRole("textbox", { name: "Tasks at once", exact: true });
  await tasks.fill("0");
  await tasks.blur();
  await expect(page.getByText("Enter a whole number or choose No limit.")).toBeVisible();
  expect((await project(orchard)).limits?.tasks).toBe(1);
  await tasks.fill("2");
  await expect.poll(async () => (await project(orchard)).limits?.running.length).toBe(2);
});

for (const from of ["Home", "the result"]) test(`the warning stands with a continuation from ${from}`, async ({ page, orchard }) => {
  if (from === "Home") await toTask(page, orchard, "Small change");
  else await toApprove(page, orchard, ['call get_brief {}\nwrite quiet.txt Quiet.\ncall finish_phase {"summary":"Quiet","gaps":[],"handled":[]}\nfinish\n', "call get_brief {}\nhang\n"]);
  const task = page.url();
  await limit(page, orchard, 1, 20000);
  await page.goto(task);
  await (await startLater(page)).click();
  await dock(page).getByRole("button", { name: /^Start with / }).click();
  await expect.poll(async () => (await project(orchard)).limits?.review).toBe(1);
  if (from === "Home") {
    await page.goto(`${orchard.url}#/home`);
    const row = page.getByRole("row").filter({ hasText: "Which clock counts?" });
    await expect(row).toContainText("goes on with");
    await expect(row).toContainText("Token total unknown");
    await row.getByRole("button", { name: /The phone/ }).click();
    await expect.poll(() => orchard.sent().find(({ path }) => path.endsWith("/answer"))?.body).toMatchObject({ continues: { warning: "Token total unknown" } });
  } else {
    await expect(page.getByRole("link", { name: "Checks Unit tests failed" })).toBeVisible();
    await page.reload();
    await page.getByRole("button", { name: "Ask for changes" }).click();
    await expect(page.getByRole("textbox", { name: "What should change?" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Change limit" })).toBeVisible();
    await page.getByRole("textbox", { name: "What should change?" }).fill("Keep the alarm.");
    await dock(page).getByRole("button", { name: "Ask for changes", exact: true }).click();
    await expect.poll(() => orchard.sent().find(({ path }) => path.endsWith("/result"))?.body).toMatchObject({ continues: { warning: "Token total unknown" } });
  }
});
