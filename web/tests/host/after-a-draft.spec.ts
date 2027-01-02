// Guards rights, tap: a rule acts after a draft only by the owner's yes to what is there
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { more, newTask, startLater, useRepository } from "../browser/orchard.ts";
import { expect, QUIET_PLAN, test } from "./orchard.ts";

const EXAMPLE = fileURLToPath(new URL("../../../contracts/artifact/example", import.meta.url));
const NAMES = "Orchard can do “Change how many people get it” by itself, even right away.";

/** The example of the contract, whose switch can be a draft too. That and what the rule changes are no part of its version, as at GitHub. */
function attach(dir: string): (change?: object) => { percent: number; draft: boolean } {
  const folder = join(dir, "data/kinds/switch-file");
  for (const one of [join(dir, "data/kinds"), folder]) mkdirSync(one, { mode: 0o700, recursive: true });
  const kind = JSON.parse(readFileSync(join(EXAMPLE, "artifact-type.json"), "utf8")) as { fields: object[]; actions: object[] };
  kind.fields.push({ name: "draft", title: "Draft", type: "yes_no" }, { name: "ever", title: "Ever a draft", type: "yes_no" }, { name: "again", title: "Times a draft again", type: "number" });
  kind.actions.unshift({ name: "ready", title: "Make it ready", says: "It is no draft any more.", input: [], changes: "It is ready.", protects: "Nothing.", possibleIf: [{ field: "draft", is: true }], sets: ["draft"], seenByOthers: true, canBeUndone: true });
  writeFileSync(join(folder, "kind.json"), JSON.stringify({ ...kind, draft: { field: "draft", ever: "ever", again: "again", ends: "ready" } }));
  const swaps = [
    ["last, ...own }", "last, draft = false, ...own }"], ["return { all, own", "return { all, draft, own"], ["const { own, test", "const { draft, own, test"], ["fields: { ", "fields: { draft, ever: true, again: 0, "], ["Object.entries(own)", "Object.entries({ ...own, percent: 0 })"],
    ["percent: input.percent, last", "...(asked.action === \"ready\" ? { draft: false } : input), last"],
  ] as const;
  writeFileSync(join(folder, "main.mjs"), swaps.reduce((text, [was, is]) => {
    expect(text.split(was)).toHaveLength(2);
    return text.replace(was, is);
  }, readFileSync(join(EXAMPLE, "main.mjs"), "utf8")));
  const file = join(dir, "menu.switch.json");
  writeFileSync(file, JSON.stringify({ title: "New menu", on: true, percent: 10, draft: true }));
  return (change = {}) => {
    const now = { ...JSON.parse(readFileSync(file, "utf8")) as { percent: number; draft: boolean }, ...change };
    if (Object.keys(change).length) writeFileSync(file, JSON.stringify(now));
    return now;
  };
}

test("a rule rests at a draft, and acts only after the owner's yes to what is there", async ({ page, orchard }) => {
  const there = attach(orchard.dir);
  await orchard.open("artifact-types");
  await page.getByRole("link", { name: /Switch in a file/ }).click();
  await expect(page.getByText("Move this folder from kinds to artifact-types and rename kind.json to artifact-type.json.")).toBeVisible();
  await page.getByRole("button", { name: "Let Orchard run “Switch in a file”" }).click();
  await page.getByText("Show the file").first().click();
  const who = { may: "by_itself", conditions: [{ field: "state", is: "on" }], input: { percent: { is: 50 } } };
  await page.getByLabel("The whole text").fill(JSON.stringify({ format: 1, artifactType: "example/switch-file", defaults: { actions: { set_percent: { who } } } }));
  await page.getByRole("button", { name: "See what would change" }).click();
  await page.getByRole("button", { name: "Use this from now on" }).click();
  await expect(page.getByRole("region", { name: "What is different for you now" })).toBeVisible();

  await orchard.open("projects/new");
  await useRepository(page);
  await page.getByLabel("Repository folder").fill(orchard.repo);
  await page.getByLabel("Name", { exact: true }).fill("Bells");
  await expect(page.getByLabel("Branch new work starts from")).toHaveValue("main");
  await page.getByRole("button", { name: "Add project" }).click();
  await expect(page.locator("h1")).toHaveText("Bells");
  const project = page.url().split("/projects/")[1]!;
  await newTask(page, project, { title: "New menu", outcome: "Half of them see it.", workflow: "Small change", design: QUIET_PLAN });
  await (await startLater(page)).click();
  await expect(page.getByRole("main").getByText(/approved by you/).first()).toBeVisible();
  await more(page, "Add an artifact…");
  await page.getByLabel("Paste a link or a path").fill(join(orchard.dir, "menu.switch.json"));
  await page.getByRole("button", { name: "Look what it is" }).click();
  await page.getByRole("button", { name: "Add it to this task" }).click();

  const rests = (why: string) => page.getByText(`It rests: ${why}`).first();
  const card = page.getByRole("region", { name: "It was a draft" });
  await expect(rests("It is a draft, and nothing happens at a draft by itself.")).toBeVisible();
  await expect(card).toHaveCount(0);
  const change = page.getByRole("region", { name: "Access for this task" }).getByRole("checkbox", { name: "Change" });
  const needs = /Bells · [^ ]+ “New menu” — Orchard needs Change to do “Change how many people get it”\./;
  await expect(page.getByText(needs).first()).toBeVisible();
  await page.getByRole("button", { name: "Change", exact: true }).click();
  const editor = page.getByRole("dialog");
  await expect(editor.getByLabel("The whole rule")).toContainText(needs);
  await page.keyboard.press("Escape");
  await expect(editor).toBeHidden();
  await expect(change).not.toBeChecked();
  await change.click();
  await expect(change).toBeChecked();
  expect(there().percent).toBe(10);

  // Somebody else ends it.
  there({ draft: false });
  await page.getByRole("button", { name: "Look again" }).click();
  await expect(card).toContainText(NAMES);
  await expect(rests("It was a draft, or can have been one. It acts here only after your yes to exactly what is there now.")).toBeVisible();
  expect(there().percent).toBe(10);
  await card.getByRole("button", { name: "Let my rules act" }).click();
  await expect(card).toHaveCount(0);
  await expect.poll(() => there().percent).toBe(50);

  // It is a draft again, and this time the owner ends it.
  there({ draft: true });
  await page.getByRole("button", { name: "Look again" }).click();
  await expect(rests("It is a draft, and nothing happens at a draft by itself.")).toBeVisible();
  await page.getByRole("button", { name: "Make it ready…" }).first().click();
  const ask = page.getByRole("dialog");
  await expect(ask).toContainText(NAMES);
  expect(there().draft).toBe(true);
  await ask.getByRole("button", { name: "Make it ready", exact: true }).click();
  await expect(ask).toBeHidden();
  expect(there().draft).toBe(false);
  // Its version is the same as before, so the rule has nothing left to do there.
  await expect(rests("It was done or tried for this version already.")).toBeVisible();
  await expect(card).toHaveCount(0);
  const taps = orchard.sent().filter(({ path }) => /\/(act|after-draft)$/.test(path));
  expect(taps).toMatchObject(["after-draft", "act"].map(() => ({ body: { byItself: [{ action: "set_percent" }] } })));
});
