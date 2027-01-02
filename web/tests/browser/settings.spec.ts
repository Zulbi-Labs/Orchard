// Guards nothing
import { audit, expect, test } from "./orchard.ts";

const LIGHT = "rgb(255, 255, 255)", DARK = "rgb(20, 32, 27)";
const phone = () => test.info().project.name === "phone";

for (const colorScheme of ["light", "dark"] as const) {
  test(`the settings sections can be read, named and touched, ${colorScheme}`, async ({ page, orchard }) => {
    await page.emulateMedia({ colorScheme });
    await orchard.open("settings");
    const nav = page.getByRole("navigation", { name: "Settings" });
    await expect(nav.getByRole("link")).toHaveText([
      "Appearance", "Notifications", "Agents and plans", "Connected tools", "Workflows", "Artifact types", "Always needs a person", "Projects", "Storage",
    ]);
    await audit(page);

    for (const address of ["settings/appearance", "settings/notifications", "accounts", "connected-tools", "packs", "artifact-types", "settings/person", "settings/projects", "settings/storage"]) {
      await page.goto(`${orchard.url}#/${address}`);
      await expect(page.locator("#main h1").filter({ visible: true })).toBeVisible();
      // The list stays beside each of them. A phone has room for one of the two.
      if (!phone()) await expect(nav.locator("[aria-current=page]")).toHaveAttribute("href", `#/${address}`);
      await audit(page);
    }

    await page.goto(`${orchard.url}#/kinds`);
    await expect(page.getByRole("heading", { level: 1, name: "Artifact types", exact: true })).toBeVisible();
    if (!phone()) await expect(nav.locator("[aria-current=page]")).toHaveAttribute("href", "#/artifact-types");
    await audit(page);
  });
}

test("light or dark is chosen by keyboard, and stays after signing out", async ({ page, orchard }) => {
  await orchard.open("settings/appearance");
  const look = page.getByRole("radiogroup", { name: "Light or dark" });
  await expect(look.getByRole("radio", { name: "System" })).toBeChecked();
  const paper = () => page.evaluate(() => getComputedStyle(document.querySelector("[data-slot=segmented] label:has(:checked)")!).backgroundColor);
  expect(await paper()).toBe(LIGHT);
  await page.emulateMedia({ colorScheme: "dark" });
  await expect.poll(paper).toBe(DARK);

  await look.getByRole("radio", { name: "System" }).focus();
  await page.keyboard.press("ArrowRight");
  await expect(look.getByRole("radio", { name: "Light", exact: true })).toBeChecked();
  await expect.poll(paper).toBe(LIGHT);
  await page.keyboard.press("ArrowRight");
  await page.emulateMedia({ colorScheme: "light" });
  await expect.poll(paper).toBe(DARK);

  await page.reload();
  await expect(look.getByRole("radio", { name: "Dark" })).toBeChecked();
  expect(await paper()).toBe(DARK);
  if (phone()) await page.getByRole("link", { name: "Settings" }).click();
  await page.getByRole("button", { name: "Sign out" }).click();
  await expect(page.locator("h1")).toHaveText("Sign in with your one-time code");
  await expect(page.locator("html")).toHaveCSS("color-scheme", "dark");
});

const OTHER_THEMES = ["Lake", "Stone", "Paper", "Ink", "Dusk", "Plum"] as const;

test("a preview has room for its task and its button, however wide the page is", async ({ page, orchard }) => {
  await orchard.open("settings/appearance");
  for (const width of [390, 896, 1024, 1440]) {
    await page.setViewportSize({ width, height: 900 });
    const pane = page.getByRole("radiogroup", { name: "Theme" }).locator("[data-scheme]").first();
    const title = (await pane.getByText("Write the first-run guide").boundingBox())!, open = (await pane.getByText("Open", { exact: true }).boundingBox())!, all = (await pane.boundingBox())!;
    expect(title.width, `${width}`).toBeGreaterThan(100);
    expect(open.x + open.width, `${width}`).toBeLessThan(all.x + all.width);
  }
});

test("a theme previews itself in light and dark, tints the whole page, and keeps amber unchanged", async ({ page, orchard }) => {
  await orchard.open("settings/appearance");
  const themes = page.getByRole("radiogroup", { name: "Theme" });
  await expect(themes.getByRole("radio", { name: "Orchard" })).toBeChecked();
  // Every theme card previews sidebar, needs-you row, filled button and conversation in both light and dark.
  const cards = themes.locator("[data-theme]");
  await expect(cards).toHaveCount(OTHER_THEMES.length + 1);
  for (let i = 0; i < OTHER_THEMES.length + 1; i++) {
    const card = cards.nth(i);
    for (const scheme of ["light", "dark"] as const) {
      const pane = card.locator(`[data-scheme="${scheme}"]`);
      await expect(pane).toContainText("Home");
      await expect(pane).toContainText("Write the first-run guide");
      await expect(pane).toContainText("Open");
      await expect(pane).toContainText("Ready to ship?");
    }
  }
  // No repeated browser-storage notes.
  await expect(page.getByText("Kept in this browser")).toHaveCount(0);

  const look = () => page.evaluate(() => {
    const probe = document.createElement("i");
    document.body.append(probe);
    const color = (value: string) => { probe.style.color = value; return getComputedStyle(probe).color; };
    const all = ["--background", "--muted", "--popover", "--border", "--primary"].map((name) => color(`var(${name})`));
    const [old, needs] = [["--ground", "--line", "--green"].map((name) => color(`var(${name})`)), ["--color-needs", "--color-needs-fill", "--red"].map((name) => color(`var(${name})`))];
    probe.remove();
    const samples = (scheme: "light" | "dark") =>
      [...document.querySelectorAll(`[role=radiogroup] [data-theme] [data-scheme="${scheme}"]`)].map((one) => getComputedStyle(one).backgroundColor);
    return {
      page: getComputedStyle(document.body).backgroundColor,
      all,
      old,
      needs,
      light: samples("light"),
      dark: samples("dark"),
    };
  });
  for (const colorScheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme });
    await themes.getByRole("radio", { name: "Orchard" }).check();
    const before = await look();
    // Every theme keeps its own light and dark backgrounds whichever theme or scheme is active.
    expect(new Set(before.light).size).toBe(OTHER_THEMES.length + 1);
    expect(new Set(before.dark).size).toBe(OTHER_THEMES.length + 1);
    for (let i = 0; i < OTHER_THEMES.length + 1; i++) expect(before.light[i]).not.toBe(before.dark[i]);
    for (const [offset, name] of OTHER_THEMES.entries()) {
      const place = offset + 1;
      await themes.getByRole("radio", { name }).check();
      const now = await look();
      expect(now.page).not.toBe(before.page);
      expect(now.page).toBe(now[colorScheme][place]);
      for (const part of ["all", "old"] as const) now[part].forEach((color, i) => expect(color === "rgb(255, 255, 255)" || color !== before[part][i]).toBe(true));
      expect(now.needs).toEqual(before.needs);
      expect(now.light).toEqual(before.light);
      expect(now.dark).toEqual(before.dark);
    }
  }
  // Keyboard selection applies immediately too.
  await themes.getByRole("radio", { name: "Orchard" }).focus();
  await page.keyboard.press("ArrowDown");
  await expect(themes.getByRole("radio", { name: "Lake" })).toBeChecked();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "lake");

  await themes.getByRole("radio", { name: "Plum" }).check();
  await page.reload();
  await expect(themes.getByRole("radio", { name: "Plum" })).toBeChecked();
  if (phone()) await page.getByRole("link", { name: "Settings" }).click();
  await page.getByRole("button", { name: "Sign out" }).click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "plum");
});

test("the colors for states follow the choice at once, in every preview and on the pages, and stay", async ({ page, orchard }) => {
  await orchard.open("settings/appearance");
  const choice = page.getByRole("radiogroup", { name: "Colors for states" });
  const themes = page.getByRole("radiogroup", { name: "Theme" });
  await expect(choice.getByRole("radio", { name: "Standard" })).toBeChecked();
  const panes = themes.locator("[data-scheme]");
  /** The color of one state in each preview. */
  const inPanes = (word: string) => panes.evaluateAll((all, word) => all.map((pane) => {
    const words = [...pane.querySelectorAll("*")].filter((one) => one.textContent!.trim() === word);
    return getComputedStyle(words.at(-1)!).color;
  }), word);
  const rows = { Merged: await inPanes("Merged"), Failed: await inPanes("Failed"), Working: await inPanes("Working"), "+15": await inPanes("+15"), "−2": await inPanes("−2") };
  const needs = await inPanes("Needs you");
  expect(needs).toHaveLength(2 * (OTHER_THEMES.length + 1));

  await choice.getByRole("radio", { name: "Standard" }).focus();
  await page.keyboard.press("ArrowRight");
  await expect(choice.getByRole("radio", { name: "Red–green alternative" })).toBeChecked();
  for (const [word, before] of Object.entries(rows)) {
    await expect.poll(async () => (await inPanes(word)).some((color, i) => color === before[i]), word).toBe(false);
  }
  expect(await inPanes("Needs you")).toEqual(needs);
  // The old look takes them from the same place.
  expect(await page.evaluate(() => {
    const bad = document.body.appendChild(Object.assign(document.createElement("p"), { className: "note bad" }));
    const color = getComputedStyle(bad).borderTopColor;
    bad.remove();
    return color;
  })).toBe("rgb(125, 12, 28)");
  await audit(page);

  // A preview is what the page then has.
  const merged = (await inPanes("Merged"))[0]!;
  expect(merged).toBe("rgb(15, 104, 192)");
  await page.goto(`${orchard.url}#/work`);
  await page.reload();
  const done = page.locator("#main svg.text-done").filter({ visible: true }).first();
  await expect(done).toHaveCSS("color", merged);

  await page.goto(`${orchard.url}#/settings/appearance`);
  await choice.getByRole("radio", { name: "Standard" }).check();
  await expect.poll(() => inPanes("Merged")).toEqual(rows.Merged);
  await expect(page.locator("html")).not.toHaveAttribute("data-states");
});

for (const colorScheme of ["light", "dark"] as const) {
  test(`the pages can be read with the red–green alternative, ${colorScheme}`, async ({ page, orchard }) => {
    await page.emulateMedia({ colorScheme });
    await orchard.open("settings/appearance");
    await page.getByRole("radio", { name: "Red–green alternative" }).check();
    await page.reload();
    await expect(page.getByRole("radio", { name: "Red–green alternative" })).toBeChecked();
    await expect(page.locator("html")).toHaveAttribute("data-states", "blue-orange");
    const examples = page.getByRole("group", { name: "State and change colors" });
    const color = (word: string) => examples.getByText(word, { exact: true }).evaluate((el) => getComputedStyle(el).color);
    const added = await color("+ Added"), removed = await color("− Removed");
    const failed = await color("Failed"), needs = await color("Needs you"), working = await color("Working");
    for (const address of ["settings/appearance", "work", "needs-you", "artifact-types", "kinds", "tasks/t-late?show=changes", "tasks/t-late?show=checks", "tasks/t-aside", "tasks/t-replay?show=design"]) {
      await page.goto(`${orchard.url}#/${address}`);
      await expect(page.locator("#main [aria-busy=true]").filter({ visible: true })).toHaveCount(0);
      await expect(page.locator("#main h1").filter({ visible: true })).toBeVisible();
      if (address === "work") {
        await expect(page.locator("#main svg.text-needs").first()).toHaveCSS("color", needs);
        await expect(page.locator("#main svg.text-working").first()).toHaveCSS("color", working);
      }
      const panel = page.getByRole("tabpanel");
      if (address.endsWith("=changes")) {
        await expect(panel.getByText("6 added", { exact: true })).toHaveCSS("color", added);
        await expect(panel.getByText("2 removed", { exact: true })).toHaveCSS("color", removed);
      }
      if (address.endsWith("=checks")) await expect(panel.getByText("Failed", { exact: true }).first()).toHaveCSS("color", failed);
      await audit(page);
    }
  });
}

test("text size and reduced motion apply live and survive reload", async ({ page, orchard }) => {
  await orchard.open("settings/appearance");
  const size = page.getByRole("radiogroup", { name: "Text size" });
  const motion = page.getByRole("radiogroup", { name: "Reduced motion" });
  const rootFont = () => page.evaluate(() => parseFloat(getComputedStyle(document.documentElement).fontSize));

  const normal = await rootFont();
  await size.getByRole("radio", { name: "Large" }).check();
  await expect(page.locator("html")).toHaveAttribute("data-text", "large");
  expect(await rootFont()).toBeGreaterThan(normal);
  // Also the pages that still have the old look.
  expect(await page.evaluate(() => {
    const old = document.body.appendChild(Object.assign(document.createElement("p"), { className: "quiet" }));
    const size = parseFloat(getComputedStyle(old).fontSize);
    old.remove();
    return size;
  })).toBeGreaterThan(14);
  await audit(page);

  await size.getByRole("radio", { name: "Small" }).check();
  await expect(page.locator("html")).toHaveAttribute("data-text", "small");
  expect(await rootFont()).toBeLessThan(normal);
  await audit(page);

  await motion.getByRole("radio", { name: "Reduce" }).check();
  await expect(page.locator("html")).toHaveAttribute("data-motion", "reduce");
  const duration = await page.evaluate(() => getComputedStyle(document.body).transitionDuration);
  expect(duration).toBe("0s");

  await page.reload();
  await expect(size.getByRole("radio", { name: "Small" })).toBeChecked();
  await expect(motion.getByRole("radio", { name: "Reduce" })).toBeChecked();
});

for (const theme of OTHER_THEMES) {
  for (const colorScheme of ["light", "dark"] as const) {
    test(`the pages can be read in ${theme}, ${colorScheme}`, async ({ page, orchard }) => {
      await page.emulateMedia({ colorScheme });
      await orchard.open("settings/appearance");
      await page.getByRole("radio", { name: theme }).check();
      for (const address of ["settings", "settings/notifications", "connected-tools", "needs-you", "projects/new", "projects/prj-orchard", "tasks/t-late?show=changes", "tasks/t-aside", "tasks/t-replay?show=design"]) {
        await page.goto(`${orchard.url}#/${address}`);
        await expect(page.locator("#main [aria-busy=true]").filter({ visible: true })).toHaveCount(0);
        await expect(page.locator("#main h1").filter({ visible: true })).toBeVisible();
        await audit(page);
      }
    });
  }
}

test("projects in settings leads straight to each project's settings", async ({ page, orchard }) => {
  await orchard.open("settings");
  await page.getByRole("navigation", { name: "Settings" }).getByRole("link", { name: "Projects" }).click();
  await expect(page.locator("h1")).toHaveText("Projects");
  // The new page takes the focus, so a screen reader says where the owner is.
  await expect(page.locator("h1")).toBeFocused();
  if (!phone()) {
    await page.getByRole("navigation", { name: "Settings" }).getByRole("link", { name: "Notifications" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "Notifications" })).toBeFocused();
    await page.goBack();
  }
  await page.getByRole("main").getByRole("link", { name: /Orchard/ }).click();
  await expect(page.locator("h1")).toHaveText("Settings of Orchard");
});

test("12 or 24 hours counts for every time, also in another tab", async ({ page, orchard }) => {
  await orchard.open("tasks/t-pays");
  const times = page.locator("time");
  const all = async () => {
    await expect(times.first()).toBeVisible(); 
    // The sidebar shows only the day of what is older, and all of it in the tooltip.
    return times.evaluateAll((all) => all.map((one) => (one.closest("nav") ? (one as HTMLElement).title : one.textContent!)));
  };
  for (const time of await all()) expect(time).toMatch(/\d\d:\d\d$/);
  const other = await page.context().newPage();
  await other.goto(`${orchard.url}#/settings/appearance`);
  await expect(other.getByRole("radio", { name: "14:37" })).toBeChecked();
  await other.getByRole("radio", { name: "2:37 pm" }).click();

  await expect(times.first()).toHaveText(/ [ap]m$/);
  for (const time of await all()) expect(time).toMatch(/\d?\d:\d\d [ap]m$/);
  await page.goto(`${orchard.url}#/tasks/t-late?show=log`);
  for (const time of await all()) expect(time).toMatch(/\d?\d:\d\d [ap]m$/);
  orchard.mock.stop();
  await expect(page.getByText(/This is how things were at \d?\d:\d\d [ap]m\./)).toBeVisible();
});

test("the page opens if the browser keeps nothing, or something odd", async ({ page, orchard }) => {
  await orchard.open("settings/appearance");
  const dark = page.getByRole("radio", { name: "Dark" });
  await page.evaluate(() => localStorage.setItem("orchard.settings", '{"scheme":"<b>","hours":"12"'));
  await page.reload();
  await expect(page.getByRole("radiogroup", { name: "Light or dark" }).getByRole("radio", { name: "System" })).toBeChecked();
  await page.addInitScript(() => {
    for (const name of ["getItem", "setItem"] as const) Storage.prototype[name] = () => { throw new DOMException("no", "SecurityError"); };
  });
  await page.reload();
  // It could not read its half of the sign-in either.
  await page.getByLabel("One-time code").fill(orchard.mock.code);
  await page.keyboard.press("Enter");
  await dark.click();
  await expect(dark).toBeChecked();
  await expect(page.locator("html")).toHaveCSS("color-scheme", "dark");
});

test("the chosen look is there before the large script runs", async ({ page, orchard }) => {
  await orchard.open("settings/appearance");
  await page.getByRole("radio", { name: "Dark" }).check();
  await page.getByRole("radio", { name: "Stone" }).check();
  await page.getByRole("radio", { name: "Red–green alternative" }).check();
  await page.getByRole("radio", { name: "Large" }).check();
  await page.getByRole("radio", { name: "Reduce" }).check();
  await page.route("**/assets/*.js", (route) => route.abort());
  await page.reload();
  const html = page.locator("html");
  await expect(page.locator("#root")).toBeEmpty();
  await expect(html).toHaveCSS("color-scheme", "dark");
  await expect(html).toHaveAttribute("data-text", "large");
  await expect(html).toHaveAttribute("data-motion", "reduce");
  await expect(html).toHaveAttribute("data-states", "blue-orange");
  expect(await html.evaluate((el) => getComputedStyle(el).getPropertyValue("--color-done").trim())).toBe("light-dark(#0f68c0, #56a0fa)");
  await expect(page.locator("body")).toHaveCSS("background-color", "rgb(28, 27, 24)");
  // What is not known does nothing.
  await page.evaluate(() => localStorage.setItem("orchard.settings", '{"scheme":"dark","theme":"<b>","text":"huge"}'));
  await page.reload();
  await expect(html).toHaveAttribute("data-scheme", "dark");
  expect(await html.evaluate((el) => el.getAttributeNames())).toEqual(["lang", "data-scheme"]);
  await page.evaluate(() => localStorage.setItem("orchard.settings", "{"));
  await page.reload();
  await expect(page.locator("#root")).toBeEmpty();
  expect(await html.evaluate((el) => el.getAttributeNames())).toEqual(["lang"]);
});

test("what always needs a person is one switch per action, held by the widest place, and an initiative has it too", async ({ page, orchard }) => {
  const of = (title: string) => page.getByRole("radiogroup", { name: `${title}: always needs a person` });
  await orchard.open("projects/prj-orchard/settings/person");
  await expect(page.getByRole("radiogroup")).toHaveCount(8);
  const merge = of("Merge a pull request");
  await merge.getByRole("radio", { name: "On" }).click();
  await expect(merge.getByRole("radio", { name: "On" })).toBeChecked();
  await expect(page.getByText("You turned this on")).toBeVisible();
  await audit(page);

  await page.goto(`${orchard.url}#/initiatives/i-handoff/change`);
  await expect(page.getByText("On for the whole project.")).toBeVisible();
  await expect(merge).toHaveCount(0);
  await expect(page.getByRole("radiogroup", { name: /always needs a person$/ })).toHaveCount(7);
  await audit(page);
  await page.getByRole("link", { name: "Change it there" }).click();
  await expect(page).toHaveURL(/projects\/prj-orchard\/settings\/person\?at=needs-person-merge$/);

  // One tap only asks. The second one names what it loosens.
  await merge.getByRole("radio", { name: "Off" }).click();
  await expect(merge.getByRole("radio", { name: "On" })).toBeChecked();
  await audit(page);
  await page.getByRole("button", { name: /^Turn it off\b.*Merge a pull request$/ }).click();
  await expect(merge.getByRole("radio", { name: "Off" })).toBeChecked();
});
