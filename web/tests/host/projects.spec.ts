// Guards tap, data: a project is deleted only when it should be
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { useRepository, newTask, pick } from "../browser/orchard.ts";
import { expect, test } from "./orchard.ts";

// A project against the real Host, from its folder to its end: chosen, archived, brought back, and deleted.

test("a repository is chosen from its folder and brings its checks, comes back from the archive, and is deleted without its folder", async ({ page, orchard, wrong }) => {
  writeFileSync(join(orchard.repo, "Cargo.toml"), "[package]\n");
  mkdirSync(join(orchard.dir, "notes"));
  await orchard.open("projects/new");
  await useRepository(page);
  await page.getByLabel("Repository folder").fill(`${orchard.dir}/`);
  const folders = page.getByRole("region", { name: "Folders" });
  // Repositories stand first.
  await expect(folders.getByRole("listitem").first()).toContainText("Git repository");
  await expect(folders.getByRole("button", { name: "notes" })).toBeVisible();
  await folders.getByRole("button", { name: /^repo/ }).click();
  await expect(page.getByLabel("Repository folder")).toHaveValue(orchard.repo);
  await expect(page.getByRole("region", { name: "Checks" })).toContainText("cargo test");
  await expect(page.getByLabel("Branch new work starts from")).toHaveValue("main");
  await page.getByLabel("Name", { exact: true }).fill("Bells");
  await page.getByRole("button", { name: "Add project" }).click();
  await expect(page.locator("h1")).toHaveText("Bells");
  const id = /projects\/([^/?]+)/.exec(page.url())![1]!;

  await pick(page, "Archive");
  const archived = page.getByRole("region", { name: "Just archived" });
  await expect(archived).toContainText("Bells is archived.");
  await archived.getByRole("button", { name: "Undo" }).click();
  await expect(page.locator("h1")).toHaveText("Bells");
  await expect(page.getByRole("heading", { name: "Paused" })).toBeVisible();
  await expect(page.getByText("Nothing starts then.", { exact: true })).toBeVisible();
  await expect(page.getByRole("heading", { name: "May go on after Resume" })).toHaveCount(0);

  await pick(page, "Archive");
  await expect(archived).toBeVisible();
  const kept = () => readdirSync(join(orchard.dir, "data"), { recursive: true, encoding: "utf8" }).filter((path) => path.split("/").some((part) => part.startsWith(id)));
  await page.goto(`${orchard.url}#/projects`);
  await page.getByRole("button", { name: "Delete…" }).click();
  const dialog = page.getByRole("dialog", { name: "Delete Bells?" });
  await dialog.getByRole("textbox").fill("Bells");
  await dialog.getByRole("button", { name: "Delete", exact: true }).click();
  await expect(page.getByRole("region", { name: "Archived" })).toHaveCount(0);
  expect(kept()).toEqual([]);
  expect(existsSync(join(orchard.repo, "README.md"))).toBe(true);
  expect(execFileSync("git", ["log", "--format=%s"], { cwd: orchard.repo, encoding: "utf8" })).toBe("Bells\n");
  // Its folder can be added again, as if it had never been there.
  await page.goto(`${orchard.url}#/projects/new`);
  await useRepository(page);
  await page.getByLabel("Repository folder").fill(orchard.repo);
  await page.getByLabel("Name", { exact: true }).fill("Bells");
  await expect(page.getByRole("button", { name: "Add project" })).toHaveAttribute("aria-disabled", "false");
  // The folder around it is no repository, which the page asked while it was in the field. And the page of the project can
  // look at it once more between the archive and the way home.
  const expected = [/^404 .*\/api\/repository\?/, new RegExp(`^422 .*/api/projects/${id}/(archive|pause|lead/messages)$`)];
  wrong.splice(0, wrong.length, ...wrong.filter((what) => !expected.some((one) => one.test(what))));
});

test("a project gets an emoji and another key, and the old name of its task still opens it", async ({ page, orchard, wrong }) => {
  await orchard.open("projects/new");
  await useRepository(page);
  await page.getByLabel("Repository folder").fill(orchard.repo);
  await page.getByLabel("Name", { exact: true }).fill("Bells");
  await page.getByRole("button", { name: "Add project" }).click();
  await expect(page.locator("h1")).toHaveText("Bells");
  const id = /projects\/([^/?]+)/.exec(page.url())![1]!;
  await newTask(page, id, { title: "Quiet hours", outcome: "Nothing rings at night", workflow: "Small change" });
  await expect(page.locator("#main [data-task-name]").first()).toHaveText("BEL-1");

  await page.goto(`${orchard.url}#/projects/${id}/settings`);
  const area = page.getByRole("region", { name: "Icon, color and key" });
  await area.getByRole("button", { name: "Change the icon, color and key" }).click();
  await area.getByLabel("Or any emoji").fill("👩‍🚀");
  await area.getByRole("textbox", { name: "Key" }).fill("rgw");
  await area.getByRole("button", { name: "Change key", exact: true }).click();
  await expect(area).toContainText("Tasks are called RGW-1, RGW-2 and so on");
  await expect(area.locator("[data-mark='👩‍🚀']").first()).toBeVisible();
  for (const name of ["BEL-1", "rgw-1"]) {
    await page.goto(`${orchard.url}#/tasks/${name}`);
    await expect(page.locator("h1")).toHaveText("Quiet hours");
    await expect(page.locator("#main [data-task-name]").first()).toHaveText("RGW-1");
    await page.goto(`${orchard.url}#/settings`);
  }
  const missing = page.waitForResponse(`${orchard.url}api/task-names/CHI-1`);
  await page.goto(`${orchard.url}#/tasks/CHI-1`);
  expect((await missing).status()).toBe(404);
  await expect(page.locator("#main")).toContainText("This task does not exist");
  // A live refresh can ask for the missing name again until the page closes.
  await page.close();
  wrong.splice(0, wrong.length, ...wrong.filter((what) => !/^404 .*\/api\/(task-names\/CHI-1|repository\?)/.test(what)));
});

test("the settings offer the branches of the folder, and a project without a Lead says only that", async ({ page, orchard, wrong }) => {
  execFileSync("git", ["-C", orchard.repo, "branch", "export/faster"]);
  await orchard.open("projects/new");
  await useRepository(page);
  await page.getByLabel("Repository folder").fill(orchard.repo);
  await page.getByLabel("Name", { exact: true }).fill("Bells");
  const field = page.getByLabel("Branch new work starts from");
  await expect(field).toHaveValue("main");
  await field.click();
  await page.getByRole("option", { name: "export/faster" }).click();
  await expect(field).toHaveValue("export/faster");
  await page.getByRole("button", { name: "Add project" }).click();
  await expect(page.locator("h1")).toHaveText("Bells");
  const id = /projects\/([^/?]+)/.exec(page.url())![1]!;
  await page.goto(`${orchard.url}#/projects/${id}?panel=lead.${id}`);
  await expect(page.getByText("Bells has no Lead yet.")).toBeVisible();
  await expect(page.getByText("Orchard has no such Lead.")).toHaveCount(0);
  expect(wrong).toEqual([]);
});

test("a name saves alone while a check stays a draft, including after reload", async ({ page, orchard, wrong }) => {
  await orchard.open("projects/new");
  await useRepository(page);
  await page.getByLabel("Repository folder").fill(orchard.repo);
  await page.getByLabel("Name", { exact: true }).fill("Bells");
  await page.getByRole("button", { name: "Add project" }).click();
  await expect(page.locator("h1")).toHaveText("Bells");
  const settings = page.url() + "/settings";
  await page.goto(settings + "/work");
  await page.getByRole("button", { name: "Add a check" }).click();
  await page.getByLabel("Name of check 1").fill("Hidden");
  await page.getByLabel("Command of check 1").fill("false");
  await page.goto(settings);
  const name = page.getByLabel("Name", { exact: true });
  await name.fill("Chimes");
  await expect(page.getByRole("button", { name: "Save the settings" })).toHaveCount(0);
  await expect(page.locator("h1")).toHaveText("Settings of Chimes");
  await name.fill("");
  await expect(page.getByText("Give the project a name.")).toBeVisible();
  await page.reload();
  await expect(page.locator("h1")).toHaveText("Settings of Chimes");
  await expect(name).toHaveValue("");
  await page.goto(settings + "/work");
  await expect(page.getByText(/None here, so nothing tests/)).toBeVisible();
  wrong.splice(0, wrong.length, ...wrong.filter((what) => !/^404 .*\/api\/repository\?/.test(what)));
});

test("two windows compare only the name and retry without starting work", async ({ page, orchard, wrong }) => {
  await orchard.open("projects/new");
  await useRepository(page);
  await page.getByLabel("Repository folder").fill(orchard.repo);
  await page.getByLabel("Name", { exact: true }).fill("Bells");
  await page.getByRole("button", { name: "Add project" }).click();
  await expect(page.locator("h1")).toHaveText("Bells");
  await page.goto(page.url() + "/settings");
  const other = await page.context().newPage();
  await other.goto(page.url());
  const name = page.getByLabel("Name", { exact: true });
  const began = Promise.withResolvers<void>();
  const release = Promise.withResolvers<void>();
  await page.route("**/api/projects/*/name", async (route) => {
    began.resolve();
    await release.promise;
    await route.continue();
  }, { times: 1 });
  const before = orchard.sent().length;
  await name.fill("Mine");
  await began.promise;
  await other.getByLabel("Name", { exact: true }).fill("Theirs");
  await expect(other.locator("h1")).toHaveText("Settings of Theirs");
  release.resolve();
  await expect(page.getByText("Saved elsewhere: Theirs")).toBeVisible();
  await expect(page.getByText("Yours: Mine")).toBeVisible();
  await page.getByRole("button", { name: "Keep mine" }).click();
  await expect(other.locator("h1")).toHaveText("Settings of Mine");
  await other.close();
  await expect(page.getByText("Saved", { exact: true })).toBeVisible();
  orchard.stop();
  await name.fill("Offline change");
  await expect(page.getByText("Offline. Not saved.")).toBeVisible();
  orchard.up = true;
  await page.getByRole("button", { name: "Retry", exact: true }).click();
  await expect(page.locator("h1")).toHaveText("Settings of Offline change");
  const writes = orchard.sent().slice(before);
  expect(writes.map(({ path }) => path.split("/").pop())).toEqual(["name", "name", "name", "name"]);
  for (const { body } of writes) expect(Object.keys(body).sort()).toEqual(["name", "requestId", "was"]);
  wrong.splice(0, wrong.length, ...wrong.filter((what) => !/^404 .*\/api\/repository\?|^409 .*\/name$/.test(what)));
});
