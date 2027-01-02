// Guards rights: what the owner allows differently, and takes back
import { expect, test } from "./orchard.ts";

test("the owner says what is different for them, and takes all of it away", async ({ page, orchard }) => {
  await orchard.open("artifact-types");
  await page.getByRole("link", { name: /Local flagd flag/ }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Local flagd flag" })).toBeVisible();
  await page.getByRole("button", { name: "Let Orchard run “Local flagd flag”" }).click();
  const open = () => page.getByText("Show the file").first().click();
  await open();
  await expect(page.getByText("Nothing is. You use this artifact type as it came.")).toBeVisible();
  const text = page.getByLabel("The whole text");
  const look = page.getByRole("button", { name: "See what would change" });
  const mine = (action: string) => JSON.stringify({ format: 1, artifactType: "orchard/flag-file", defaults: { actions: { [action]: { title: "Turn it" } } } });

  await text.fill(mine("jump"));
  await look.click();
  await expect(page.getByRole("alert")).toContainText("The artifact type has no action `jump`");
  await text.fill(mine("switch"));
  await look.click();
  await expect(page.getByRole("region", { name: "What would change" })).toContainText("“Switch the flag” is called “Turn it”.");
  const now = page.getByRole("region", { name: "What is different for you now" });
  await expect(now).toBeHidden();
  await page.getByRole("button", { name: "Use this from now on" }).click();
  await expect(now).toContainText("“Switch the flag” is called “Turn it”.");

  await page.reload();
  await open();
  await expect(text).toHaveValue(mine("switch"));
  await page.getByRole("button", { name: "Take all of it away…" }).click();
  await expect(page.getByRole("region", { name: "What would change" })).toContainText("Then “Local flagd flag” is as it came.");
  await page.getByRole("button", { name: "Take all of it away", exact: true }).click();
  await expect(page.getByText("Nothing is. You use this artifact type as it came.")).toBeVisible();
});
