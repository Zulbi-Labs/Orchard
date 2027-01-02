// Guards tap, data: edits survive another save and restoring creates a version
import { execFileSync } from "node:child_process";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import type { Page } from "@playwright/test";
import { dock, useRepository, newTask } from "../browser/orchard.ts";
import { expect, plays, QUIET_PLAN, test, toTask } from "./orchard.ts";

test.use({ packs: fileURLToPath(new URL("packs", import.meta.url)) });

test("the owner’s own workflow has a page, which says how many of their tasks use it", async ({ page, orchard }) => {
  await orchard.open("projects/new");
  await useRepository(page);
  await page.getByLabel("Repository folder").fill(orchard.repo);
  await page.getByLabel("Name", { exact: true }).fill("Bells");
  await page.getByRole("button", { name: "Add project" }).click();
  await expect(page).toHaveURL(/#\/projects\/(?!new)/);
  const project = /projects\/([^/?]+)/.exec(page.url())![1]!;

  await page.goto(`${orchard.url}#/packs`);
  const row = page.getByRole("link", { name: /^Ship it/ });
  await expect(row).toContainText("Rollout, optional, 2 steps");
  await expect(row).toContainText("No open task");

  await newTask(page, project, { title: "Quiet hours", outcome: "At night nothing rings.", workflow: "Ship it" });
  await expect(page.getByRole("list", { name: "The way of this task" })).toBeVisible();

  // The page hears of the new task by itself.
  await page.goto(`${orchard.url}#/packs`);
  await expect(row).toContainText("1 open task");
  await row.click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Ship it");
  await expect(page.locator("#main")).toContainText("1 open task uses it.");
  await page.getByRole("list", { name: "Phases of Ship it" }).getByRole("link", { name: /^“Switch it on”/ }).click();
  await expect(page.getByText("Prepare the flag.")).toBeVisible();
  await expect(page.getByText("The flag is off for everybody.")).toBeVisible();
  // The project has no Lead, so there is nothing to change about who accepts.
  await expect(page.getByRole("link", { name: "Choose a Lead for Bells" })).toBeVisible();
});

test("edit a copy, compare two editors and restore the supplied steps", async ({ page, orchard }) => {
  await orchard.open("packs");
  await page.getByRole("link", { name: /^Build a change/ }).click();
  const button = (name: string | RegExp) => page.getByRole("button", { name, exact: typeof name === "string" });
  await button("Edit a copy").click();
  await expect(button("Add a read-only step to Design")).toHaveCount(0);
  await button(/^Implement/).click();
  await page.getByRole("textbox", { name: "Instruction", exact: true }).fill("Keep both doors open.");
  await button("Add a read-only step to Build").click();
  await page.getByRole("textbox", { name: "Instruction", exact: true }).fill("Read the tests.");
  await page.getByRole("textbox", { name: "Done when", exact: true }).fill("Name the tests.");
  await button("Move up").click();
  await page.getByText("Compare with the original", { exact: true }).click();
  await expect(page.locator("details").getByText("Read the tests.", { exact: true })).toBeVisible();
  await button("Save new version").click();
  await expect(page.getByText(/All projects · Version 1/)).toBeVisible();
  await button("Edit a copy").click();
  await button(/^Read through/).click();
  await button("Remove").click();
  await button(/^Implement/).click();
  await page.getByRole("textbox", { name: "Instruction", exact: true }).fill("Keep my edit.");

  const other = await page.context().newPage();
  try {
    await other.goto(page.url());
    await other.getByText("Compare with the supplied version", { exact: true }).click();
    await other.getByRole("button", { name: "Restore supplied version" }).click();
    await expect(other.getByText(/All projects · Version 2/)).toBeVisible();
    await expect(page.getByText(/Your edits are here/)).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Instruction", exact: true })).toHaveValue("Keep my edit.");
    await page.getByText("Compare with the latest version", { exact: true }).click();
    await button("Use the latest version as the base").click();
    await button("Save new version").click();
    await expect(page.getByText(/All projects · Version 3/)).toBeVisible();
    await expect(button(/^Read through/)).toHaveCount(0);
  } finally {
    await other.close();
  }
});

test("the count includes another project's task even when this copy has never been used", async ({ page, orchard }) => {
  const second = join(orchard.dir, "second");
  execFileSync("git", ["clone", "--quiet", orchard.repo, second]);
  await orchard.open("projects/new");
  for (const [name, folder] of [["Bells", orchard.repo], ["Lights", second]] as const) {
    await page.goto(`${orchard.url}#/projects/new`);
    await useRepository(page);
    await page.getByLabel("Repository folder").fill(folder);
    await page.getByLabel("Name", { exact: true }).fill(name);
    await page.getByRole("button", { name: "Add project" }).click();
    await expect(page).toHaveURL(/#\/projects\/(?!new)/);
    if (name === "Bells") {
      const project = /projects\/([^/?]+)/.exec(page.url())![1]!;
      await newTask(page, project, { title: "Quiet hours", outcome: "At night nothing rings.", workflow: "Build a change" });
    }
  }
  await page.goto(`${orchard.url}#/packs`);
  await page.getByRole("link", { name: /^Build a change/ }).click();
  await page.getByRole("radio", { name: "Lights" }).check();
  await page.getByRole("button", { name: "Edit a copy" }).click();
  await page.getByRole("button", { name: /^Implement/ }).click();
  await page.getByRole("textbox", { name: "Instruction", exact: true }).fill("Only change the lights.");
  await page.getByText("Compare with the original", { exact: true }).click();
  await page.getByRole("button", { name: "Save new version" }).click();
  await expect(page.getByText(/Project copy · Version 1/)).toBeVisible();
  await expect(page.getByText(/All projects and versions · 1 open task uses it/)).toBeVisible();
});

test("a blocked shared copy still leads from Settings to an editable project copy", async ({ page, orchard }) => {
  await orchard.open("projects/new");
  await useRepository(page);
  await page.getByLabel("Repository folder").fill(orchard.repo);
  await page.getByLabel("Name", { exact: true }).fill("Bells");
  await page.getByRole("button", { name: "Add project" }).click();
  await expect(page).toHaveURL(/#\/projects\/(?!new)/);
  const bells = page.getByRole("radio", { name: /^Bells(?: · Own copy)?$/ });
  const change = async (text: string, version: number) => {
    await bells.check();
    await page.getByRole("button", { name: "Edit a copy" }).click();
    await page.getByRole("button", { name: /^Implement/ }).click();
    await page.getByRole("textbox", { name: "Instruction", exact: true }).fill(text);
    await page.getByText("Compare with the original", { exact: true }).click();
    await page.getByRole("button", { name: "Save new version" }).click();
    await expect(page.getByText(`Project copy · Version ${version}`, { exact: false })).toBeVisible();
  };
  const open = async () => {
    await page.goto(`${orchard.url}#/packs`);
    await page.getByRole("link", { name: /^Build a change/ }).click();
  };
  await open();
  await change("Keep the bells.", 1);
  // Only the absent shared provider is simulated. The project edits reach the real Host.
  await page.route("**/api/workflow-copies", async (route) => {
    const response = await route.fetch();
    const [copy] = await response.json();
    await route.fulfill({ response, json: [{ ...copy, scope: "all", blocked: "Enable the original pack.", target: undefined }, copy] });
  });
  await page.goto(`${orchard.url}#/packs`);
  await page.reload();
  await page.getByRole("link", { name: /Build a change.*Enable the original pack/ }).click();
  await expect(page.getByText(/Enable the original pack/)).toBeVisible();
  await expect(page.getByRole("button", { name: "Edit a copy" })).toHaveCount(0);
  await change("Keep the bells quiet.", 2);
  // A refresh after saving may still be fetching through the proxy when the fixture closes it.
  await page.unrouteAll({ behavior: "wait" });
});

function taskFromProjectCopy(page: Page) {
  return page.evaluate(async () => {
    const headers = { accept: "application/json", "content-type": "application/json", "x-orchard-page-key": localStorage.getItem("orchard.page-key") ?? "" };
    const [copy] = await (await fetch("/api/workflow-copies", { headers })).json();
    const body = { requestId: crypto.randomUUID(), title: "Evening bells", outcome: "Quiet at night.", workflow: copy.flow.id, fingerprint: copy.flow.fingerprint, design: "## Outcome\n\nQuiet at night." };
    const response = await fetch(`/api/projects/${copy.scope}/tasks`, { method: "POST", headers, body: JSON.stringify(body) });
    if (!response.ok) throw new Error(await response.text());
    return (await response.json()).id;
  });
}

test("before Send a brief names the copy it kept, even after another save", async ({ page, orchard }) => {
  await toTask(page, orchard, "Build a change");
  const send = page.getByRole("region", { name: "Send brief r1" });
  await expect(send).toBeVisible();
  await expect(send).not.toContainText("Version");
  await expect(send).not.toContainText("Supplied version");
  const firstTask = page.url();
  await page.goto(`${orchard.url}#/packs`);
  await page.getByRole("link", { name: /^Build a change/ }).click();
  await page.getByRole("radio", { name: "Bells" }).check();
  const settings = page.url();
  const save = async (instruction: string, version: number) => {
    await page.getByRole("button", { name: "Edit a copy" }).click();
    await page.getByRole("button", { name: /^Draft the design/ }).click();
    await page.getByRole("textbox", { name: "Instruction", exact: true }).fill(instruction);
    await page.getByText("Compare with the original", { exact: true }).click();
    await page.getByRole("button", { name: "Save new version" }).click();
    await expect(page.getByText(`Project copy · Version ${version}`, { exact: false })).toBeVisible();
  };
  await save("Include the quiet hours.", 1);
  await page.goto(firstTask);
  await expect(send).toContainText("Build a change · Supplied version (newer copy saved)");
  await expect(send).not.toContainText("Version 1");
  const id = await taskFromProjectCopy(page);
  await page.goto(`${orchard.url}#/tasks/${id}`);
  await expect(send).toContainText("Build a change · This project · Version 1");
  await expect(send).not.toContainText("newer copy saved");
  await page.goto(settings);
  await save("Include the morning bells.", 2);
  await page.goto(`${orchard.url}#/tasks/${id}`);
  await expect(send).toContainText("Build a change · This project · Version 1");
  await expect(send).toContainText("newer copy saved");
  await expect(send).not.toContainText("Version 2");
});

test("a shared edit and restore name the project that keeps its own copy", async ({ page, orchard }) => {
  await orchard.open("projects/new");
  await useRepository(page);
  await page.getByLabel("Repository folder").fill(orchard.repo);
  await page.getByLabel("Name", { exact: true }).fill("Lights");
  await page.getByRole("button", { name: "Add project" }).click();
  await expect(page).toHaveURL(/#\/projects\/(?!new)/);
  await page.goto(`${orchard.url}#/packs`);
  await page.getByRole("link", { name: /^Build a change/ }).click();
  const button = (name: string | RegExp) => page.getByRole("button", { name, exact: typeof name === "string" });
  const edit = async (text: string) => {
    await button("Edit a copy").click();
    await button(/^Implement/).click();
    await page.getByRole("textbox", { name: "Instruction", exact: true }).fill(text);
    await page.getByText("Compare with the original", { exact: true }).click();
  };
  await page.getByRole("radio", { name: "Lights" }).check();
  await edit("Keep the lights on.");
  await button("Save new version").click();
  await expect(page.getByText(/Project copy · Version 1/)).toBeVisible();
  await page.getByRole("radio", { name: /All projects/ }).check();
  await expect(page.getByRole("radio", { name: /Lights · Own copy/ })).toBeVisible();
  await edit("Keep the bells quiet.");
  const except = "All projects except Lights";
  await expect(page.getByRole("region", { name: "Edit a copy" })).toContainText(except);
  await button("Save new version").click();
  await expect(page.getByText(`${except} · Version 1`, { exact: false })).toBeVisible();
  await page.getByText("Compare with the supplied version", { exact: true }).click();
  await expect(page.locator("details[open]").filter({ has: button("Restore supplied version") })).toContainText(except);
  await button("Restore supplied version").click();
  await expect(page.getByText(`${except} · Version 2`, { exact: false })).toBeVisible();
  await page.getByRole("radio", { name: /Lights · Own copy/ }).check();
  await expect(page.getByText(/Project copy · Version 1/)).toBeVisible();
});

test("each change gets exactly the Build steps from the approved copy", async ({ page, orchard, wrong }) => {
  test.setTimeout(120_000);
  await toTask(page, orchard, "Build a change");
  await page.goto(`${orchard.url}#/packs`);
  await page.getByRole("link", { name: /^Build a change/ }).click();
  await page.getByRole("radio", { name: "Bells" }).check();
  await page.getByRole("button", { name: "Edit a copy" }).click();
  await page.getByRole("button", { name: "Add a read-only step to Build" }).click();
  await page.getByRole("textbox", { name: "Instruction", exact: true }).fill("Read the tests.");
  await page.getByRole("textbox", { name: "Done when", exact: true }).fill("Name the tests.");
  await page.getByRole("button", { name: "Move up" }).click();
  await page.getByText("Compare with the original", { exact: true }).click();
  await page.getByRole("button", { name: "Save new version" }).click();
  await expect(page.getByText(/Project copy · Version 1/)).toBeVisible();

  const change = (name: string) => ["", "```change", "name: " + name, "title: The " + name, "stands on: nothing", "```", ""].join("\n");
  const text = QUIET_PLAN + change("data") + change("page");
  plays(orchard, "draft-the-design", [`call get_brief {}\ncall write_design ${JSON.stringify({ after: 1, text, answered: [] })}\ncall finish_phase {"summary":"Two changes.","gaps":[]}\nfinish\n`]);
  plays(orchard, "review-the-design", ['call get_brief {}\ncall finish_phase {"summary":"Checked.","gaps":[],"review":"clear","findings":[]}\nfinish\n']);
  plays(orchard, "implement", ["call get_brief {}\nhang\n"]);
  const id = await taskFromProjectCopy(page);
  await page.goto(`${orchard.url}#/tasks/${id}`);
  await dock(page).getByRole("button", { name: "Send", exact: true }).click();
  const card = page.getByRole("region", { name: "Approve v1" });
  await expect(card).toContainText("This project · Version 1", { timeout: 60_000 });
  await expect(card).toContainText("names 2 changes");
  const names = ["Implement", "Verify", "Read through", "Review"];
  await card.getByRole("button", { name: "Another agent for a step" }).click();
  await expect(page.getByRole("option")).toHaveText(names);
  await page.keyboard.press("Escape");

  const submit = async () => {
    const answer = page.waitForResponse((response) => response.url().endsWith("/approve"));
    await dock(page).getByRole("button", { name: /^Approve the design and start/ }).click();
    return answer;
  };
  await page.route("**/approve", async (route) => {
    const body = route.request().postDataJSON();
    const starts = body.startsItself;
    const read = starts.choices.find((one: { stepName: string }) => one.stepName === "Read through");
    const keep = (step: { phaseId: string }) => step.phaseId !== read.phaseId;
    const postData = { ...body, startsItself: { ...starts, choices: starts.choices.filter(keep), phases: starts.phases.filter(keep) } };
    await route.continue({ postData: JSON.stringify(postData) });
  }, { times: 1 });
  const refused = await submit();
  expect(refused.status(), await refused.text()).toBe(409);
  expect(wrong.shift()).toBe("409 " + refused.url());
  await page.reload();
  await expect(card).toBeVisible();
  const response = await submit();
  expect(response.ok(), await response.text()).toBe(true);
  const task = await response.json();
  expect(response.request().postDataJSON().startsItself.choices.map((one: { stepName: string }) => one.stepName)).toEqual(names);
  expect(task.changes).toHaveLength(2);
  for (const change of task.changes) {
    const steps = task.phaseDetails.filter((step: { id: string }) => change.phaseIds.includes(step.id));
    expect(steps.map((step: { name: string }) => step.name)).toEqual(names);
  }
  expect(task.startsItself.phaseIds).toEqual(task.changes.flatMap((change: { phaseIds: string[] }) => change.phaseIds));
});

test("a copy asks for replies independently of the other actions", async ({ page, orchard }) => {
  await orchard.open("packs");
  await page.getByRole("link", { name: /^Build a change/ }).click();
  const button = (name: string | RegExp) => page.getByRole("button", { name, exact: typeof name === "string" });
  const edit = async () => {
    await button("Edit a copy").click();
    await button(/^Implement/).click();
  };
  await edit();
  const reply = page.getByRole("checkbox", { name: "Reply", exact: true });
  await reply.click();
  await page.getByText("Compare with the original", { exact: true }).click();
  await expect(page.locator("details").getByText("Implement · Reply")).toBeVisible();
  await button("Save new version").click();
  await expect(page.getByText(/All projects · Version 1/)).toBeVisible();
  await page.reload();
  await edit();
  await expect(reply).toBeChecked();
  await expect(page.getByRole("checkbox", { name: "Merge", exact: true })).not.toBeChecked();
  await expect(page.getByRole("checkbox", { name: "Make ready", exact: true })).toBeDisabled();
});
