// Guards rights: the code to sign in is gone from the address
import { beside, expect, needsYou, part, sidebar, step, test } from "./orchard.ts";

// An address is a promise. Each of these has to open the same page for ever. `place` is the marked row of the sidebar.
// A panel has the place of the page on a phone, and then its heading stands there.
type Address = [address: string, heading: string | RegExp, place: string | undefined, panel?: string];
const PAYS = "Show who pays before every start";
const THREAD = "Why do people leave the first run?";
/** In the sidebar it is a sign without a word. */
const NEW_THREAD = "$";
const ADDRESSES: Record<string, Address[]> = {
  "from when a new initiative became a prompt": [
    ["#/new-initiative", "New initiative", undefined],
  ],
  "from when a new task could begin a new project": [
    ["#/new", "New task", undefined],
    ["#/drafts/1", "This draft is not here any more", undefined],
  ],
  "from when the panel got tabs": [
    ["#/tasks/t-pays?panel=artifact.t-pays.art-pull", PAYS, PAYS, "Pull request #482"],
    ["#/tasks/t-pays?panel=design.t-pays", PAYS, PAYS, "Brief"],
    ["#/tasks/t-pays?panel=design.t-pays.1", PAYS, PAYS, "Brief"],
  ],
  "from when an artifact stood beside its task or was a page of its own": [
    ["#/tasks/t-pays?artifact=art-pull", PAYS, PAYS, "Pull request #482"],
  ],
  "from when a page got a panel": [
    ["#/projects/prj-orchard/write", "New task", undefined],
    ["#/projects/prj-orchard/proposal?message=3", "No new tasks from the Lead", "Orchard"],
  ],
  "from when artifacts came": [
    ["#/kinds", "Artifact types", "Settings"],
    ["#/kinds/orchard%2Fpull-request", "Pull request", "Settings"],
    ["#/artifact-types", "Artifact types", "Settings"],
    ["#/settings/kinds", "Artifact types", "Settings"],
    ["#/artifact-types/orchard%2Fpull-request", "Pull request", "Settings"],
    ["#/packs/flow-build", "Build and review", "Settings"],
    ["#/packs/example-tools-incidents%2Flook-back", "Look back at an incident", "Settings"],
  ],
  "from when a thread could become a task": [
    ["#/threads/h2/task", THREAD, THREAD, "Turn into a task"],
    ["#/threads/h2/task?project=prj-orchard", THREAD, THREAD, "Turn into a task"],
    ["#/projects/new?thread=h2", THREAD, THREAD, "Turn into a task"],
    ["#/projects/prj-orchard/new?thread=h2", THREAD, THREAD, "Turn into a task"],
  ],
  "from when threads came": [
    ["#/threads", "New thread", NEW_THREAD],
    ["#/threads/new", "New thread", NEW_THREAD],
    ["#/threads/h2", THREAD, THREAD],
  ],
  "from when a pull request of others could be reviewed": [
    ["#/projects/prj-orchard/review", "Review a pull request", "Orchard"],
    ["#/projects/prj-orchard/review?link=https%3A%2F%2Fgithub.com%2Ftide%2Ftimer%2Fpull%2F12", "Review a pull request", "Orchard"],
  ],
  "from the new frame": [
    ["#/settings", "Settings", "Settings"],
    ["#/settings/appearance", "Appearance", "Settings"],
    ["#/settings/notifications", "Notifications", "Settings"],
    ["#/settings/connected-tools", "Connected tools", "Settings"],
    ["#/settings/projects", "Projects", "Settings"],
    ["#/work", "All work", "All work"],
    // What was narrowed to a project is a page of its own now.
    ["#/work?state=waiting&project=prj-orchard", "Orchard", "Orchard"],
  ],
  "from when one could see what takes room": [
    ["#/settings/storage", "Storage", "Settings"],
  ],
  "from when a tool could read": [
    ["#/connected-tools", "Connected tools", "Settings"],
  ],
  "from when initiatives got a page": [
    ["#/initiatives/i-handoff", "Nothing is lost when a worker stops", "Nothing is lost when a worker stops"],
    ["#/initiatives/i-handoff/change", "Change Nothing is lost when a worker stops", "Nothing is lost when a worker stops"],
    ["#/projects/prj-orchard/new-initiative", "New initiative", "Orchard"],
  ],
  "from when the settings of a project got groups": [
    ["#/projects/prj-orchard/settings/lead", "Settings of Orchard", "Orchard"],
    ["#/projects/prj-orchard/settings/work", "Settings of Orchard", "Orchard"],
    ["#/projects/prj-orchard/settings/work?at=checks", "Settings of Orchard", "Orchard"],
    ["#/projects/prj-orchard/settings/connections", "Settings of Orchard", "Orchard"],
  ],
  "from when the Lead could propose tasks": [
    ["#/projects/prj-orchard/proposal", "No new tasks from the Lead", "Orchard"],
  ],
  "from when the Lead could accept results": [
    ["#/projects/prj-orchard/accepts", "Who accepts results", "Orchard"],
    ["#/projects/prj-orchard/accepts?workflow=flow-build", "Who accepts results", "Orchard"],
  ],
  "from when a project got settings": [
    // It opens beside its project, and in its place where there is no room.
    ["#/projects/prj-orchard/lead", /^(The Lead of )?Orchard$/, "Orchard"],
    ["#/projects/prj-orchard/settings", "Settings of Orchard", "Orchard"],
  ],
  "with a name for what needs you": [
    ["#/needs-you", "Home", "Home"],
    ["#/projects/prj-orchard", "Orchard", "Orchard"],
    ["#/tasks/t-late", "Refuse late saves from a stopped worker", "Refuse late saves"],
    ["#/nowhere", "There is nothing at this address", undefined],
    ["#/tasks", "There is nothing at this address", undefined],
  ],
  "from before the changes stood beside the task": [
    // Where there is no room they stand in its place.
    ["#/tasks/t-late?phase=t-late-build&show=changes", /^(Refuse late saves from a stopped worker|Changes of Build)$/, "Refuse late saves"],
  ],
  "from before the page had a router": [
    ["", "Home", "Home"],
    ["#/", "Home", "Home"],
    ["#/inbox", "Home", "Home"],
    ["#projects", "Projects", "Settings"],
    ["#/projects/", "Projects", "Settings"],
    ["#/projects/new", "New project", undefined],
    ["#/projects/prj-orchard/new", "New task", undefined],
    ["#/accounts", "Agents and plans", "Settings"],
    ["#/packs", "Workflows", "Settings"],
  ],
};

for (const [which, addresses] of Object.entries(ADDRESSES)) {
  test(`every address ${which} opens its page, also after loading it again`, async ({ page, orchard }) => {
    orchard.mock.artifacts.fill();
    await orchard.open();
    for (const [address, heading, place, panel] of addresses) {
      await test.step(address || "no address", async () => {
        const opens = async () => {
          await expect(page.locator("h1").filter({ visible: true })).toHaveText(test.info().project.name === "phone" ? panel ?? heading : heading);
          if (panel && test.info().project.name !== "phone") await expect(page.getByRole("complementary").getByRole("heading", { name: panel }).first()).toBeVisible();
          // Whoever hears the page knows the panel by its name.
          if (panel === "Brief" && test.info().project.name !== "phone") await expect(page.getByRole("complementary", { name: panel, exact: true })).toBeVisible();
          await expect((await sidebar(page)).locator("[aria-current]:not([href*='panel='])")).toHaveText(place ? [new RegExp(`^${place}`)] : []);
        };
        await page.goto(orchard.url + address);
        if (address.includes("show=changes")) await expect(beside(page, "Changes")).toContainText("crates/store/src/saves.rs");
        await opens();
        await page.reload();
        await opens();
      });
    }
  });
}

test("back and forward go through a project, a task and what needs you", async ({ page, orchard }) => {
  await orchard.open("home");
  const title = page.getByRole("heading", { level: 1 });
  const way: [address: string, heading: string][] = [["#/home", "Home"]];
  const opens = async (address: string, heading: string) => {
    way.push([address, heading]);
    await expect(title).toHaveText(heading);
    await expect(title).toBeFocused();
    expect(page.url()).toBe(orchard.url + address);
  };
  await (await sidebar(page)).getByRole("link", { name: "Settings" }).click();
  await opens("#/settings", "Settings");
  await page.getByRole("navigation", { name: "Settings" }).getByRole("link", { name: "Projects" }).click();
  await opens("#/settings/projects", "Projects");
  await page.getByRole("main").getByRole("link", { name: /^Orchard/ }).click();
  await opens("#/projects/prj-orchard/settings", "Settings of Orchard");
  await (await sidebar(page)).getByRole("link", { name: "Orchard", exact: true }).last().click();
  await opens("#/projects/prj-orchard", "Orchard");
  await page.getByRole("main").getByRole("link", { name: "Refuse late saves from a stopped worker" }).click();
  await opens("#/tasks/t-late", "Refuse late saves from a stopped worker");
  await (await sidebar(page)).getByRole("link", { name: /^Home/ }).click();
  await opens("#/home", "Home");

  for (const [address, heading] of way.slice(0, -1).reverse()) {
    await page.goBack();
    await expect(title).toHaveText(heading);
    expect(page.url()).toBe(orchard.url + address);
  }
  for (const [address, heading] of way.slice(1)) {
    await page.goForward();
    await expect(title).toHaveText(heading);
    expect(page.url()).toBe(orchard.url + address);
  }
});

test("an odd name in an address reaches the Host as it is", async ({ page, orchard }) => {
  await orchard.open();
  const asked: string[] = [];
  page.on("request", (request) => asked.push(request.url().slice(orchard.url.length - 1)));
  for (const [address, path] of [
    ["#/tasks/a%2Fb%3Fc%23d%25", "/api/tasks/a%2Fb%3Fc%23d%25"], ["#/tasks/%", "/api/tasks/%25"], ["#/tasks/12", "/api/tasks/12"], ["#/tasks/$x", "/api/tasks/%24x"],
  ] as const) {
    await page.goto(orchard.url + address);
    await expect.poll(() => asked, address).toContain(path);
  }
  // A commit can look like a number. It stays the text it was.
  await page.goto(`${orchard.url}#/tasks/t-late?show=changes&of=1234e56`);
  await expect.poll(() => asked).toContain("/api/phases/t-late-build/changes?of=1234e56");
});

test("a code opened later is gone from the address before the page is drawn for it", async ({ page, orchard }) => {
  await orchard.open("tasks/t-late");
  await expect(page.locator("h1")).toHaveText("Refuse late saves from a stopped worker");
  await page.evaluate(() => {
    const seen: string[] = [];
    Object.assign(window, { seen });
    new MutationObserver(() => seen.push(document.querySelector("h1")?.textContent ?? "")).observe(document.body, { subtree: true, childList: true });
  });
  await page.goto(`${orchard.url}#code=a-code-that-is-over`);
  await needsYou(page, 8);
  expect(page.url()).toBe(orchard.url);
  expect(await page.evaluate(() => (window as unknown as { seen: string[] }).seen)).not.toContain("There is nothing at this address");
  await page.goBack();
  await expect(page.locator("h1")).toHaveText("Refuse late saves from a stopped worker");
  await page.goForward();
  expect(page.url()).toBe(orchard.url);
});

test("after loading the page again, Back still leads from the changes to the result", async ({ page, orchard }) => {
  await orchard.open("tasks/t-late");
  const changes = beside(page, "Changes");
  await page.getByRole("link", { name: /^Changes/ }).click();
  await expect(changes).toBeVisible();
  const steps = await page.evaluate(() => history.length);
  await page.reload();
  await expect(changes).toBeVisible();
  await page.goBack();
  await expect(changes).toHaveCount(0);
  await expect(page.locator("h1")).toHaveText("Refuse late saves from a stopped worker");
  await page.goForward();
  await expect(changes).toBeVisible();
  expect(await page.evaluate(() => history.length)).toBe(steps);
});

test("the changes of a phase lead back to that phase, also from its own address", async ({ page, orchard }) => {
  // It is no step that waits, so without its name in the address it is folded.
  await orchard.open("tasks/t-pays");
  const result = page.getByRole("region", { name: "Result of Build" });
  await expect(step(page, "Build")).toBeVisible();
  await expect(result).toHaveCount(0);
  await page.goto(`${orchard.url}#/tasks/t-pays?phase=t-pays-build`);
  await result.getByRole("link", { name: /^Changes/ }).click();
  await expect(beside(page, "Changes")).toBeVisible();
  expect(page.url()).toContain("changes.t-pays.t-pays-build");
  await page.goBack();
  await expect(beside(page, "Changes")).toHaveCount(0);
  await expect(result).toBeVisible();
});

test("a query before the # changes nothing", async ({ page, orchard }) => {
  await page.goto(`${orchard.url}?show=log#code=${orchard.mock.code}`);
  await needsYou(page, 8);
  expect(page.url()).toBe(orchard.url);

  const asked: string[] = [];
  page.on("request", (request) => { if (/changes|design/.test(request.url())) asked.push(request.url().slice(orchard.url.length - 1)); });
  const changes = "#/tasks/t-late?show=changes&of=a41f09c2be70";
  // An address from before goes on as the one of today.
  const now = "#/tasks/t-late?panel=changes.t-late.t-late-build.a41f09c2be70";
  const rightChanges = async () => {
    await expect(beside(page, "Changes")).toContainText("crates/store/src/saves.rs");
    expect(new Set(asked.splice(0))).toEqual(new Set(["/api/phases/t-late-build/changes?of=a41f09c2be70"]));
    expect(page.url().replace("?via=test", "")).toBe(orchard.url + now);
  };
  await page.goto(`${orchard.url}?via=test${changes}`);
  await rightChanges();
  await page.reload();
  await rightChanges();
  await page.evaluate(() => void (location.hash = "#/accounts"));
  await expect(page.locator("h1")).toHaveText("Agents and plans");
  await page.goBack();
  await rightChanges();

  await page.goto(`${orchard.url}?via=test#/tasks/t-late?show=design`);
  const design = part(page, "Brief").locator("details").first();
  await expect(design).toHaveAttribute("open");
  await page.reload();
  await expect(design).toHaveAttribute("open");
});

for (const [where, address, heading] of [
  ["a project", "#/projects/prj-orchard", "Orchard"], ["the accounts", "#/accounts", "Agents and plans"], ["a new sign-in link", undefined, "Home"],
] as const) {
  test(`signing in again opens ${where} and not the task from before`, async ({ page, orchard }) => {
    // Lists themselves read the tasks that wait for the owner or that an agent works on, and this one is neither.
    await orchard.open("tasks/t-logs");
    const title = page.locator("h1");
    await expect(title).toHaveText("Keep long logs readable");
    const other = await page.context().newPage();
    await other.goto(`${orchard.url}#/settings`);
    await other.getByRole("button", { name: "Sign out" }).click();
    await expect(title).toHaveText("Sign in with your one-time code");
    const asked: string[] = [];
    page.on("request", (request) => asked.push(request.url()));
    await page.goto(orchard.url + (address ?? `#code=${orchard.mock.code}`));
    if (address) {
      await page.getByLabel("One-time code").fill(orchard.mock.code);
      await page.keyboard.press("Enter");
    }
    await expect(title).toHaveText(heading);
    expect(page.url()).toBe(orchard.url + (address ?? ""));
    expect(asked.filter((url) => url.includes("t-logs"))).toEqual([]);

    // The page still changes the address by itself in the new session, and Back works.
    await page.goto(`${orchard.url}#/tasks/t-pays`);
    await page.getByRole("link", { name: /Thread$/ }).first().click();
    await expect(beside(page, "Thread")).toBeVisible();
    expect(page.url()).toContain("panel=talk.");
    await page.goBack();
    await expect(beside(page, "Thread")).toHaveCount(0);
    await expect(step(page, "Review")).toHaveAttribute("aria-current", "step");
    await page.goBack();
    await expect(title).toHaveText(heading);
  });
}

test("what is not there has a heading, a way back, and no form", async ({ page, orchard }) => {
  await orchard.open();
  const title = page.locator("h1");
  const wayBack = page.getByRole("main").getByRole("link", { name: "Go to Home" });
  for (const [address, heading] of [
    ["#/projects/gone/new", "This project does not exist"], ["#/projects/gone", "This project does not exist"],
    ["#/tasks/gone", "This task does not exist"], ["#/gone", "There is nothing at this address"],
  ] as const) {
    await page.goto(orchard.url + address);
    await expect(title, address).toHaveText(heading);
    await expect(title).toBeFocused();
    await expect(page.getByRole("textbox")).toHaveCount(0);
    await wayBack.click();
    await expect(title).toHaveText("Home");
  }
  const asked: string[] = [];
  page.on("request", (request) => asked.push(request.url()));
  for (const address of [`#/tasks/${"x".repeat(30_000)}`, `#/tasks/t-late?show=changes&of=${"x".repeat(30_000)}`]) {
    await page.goto(orchard.url + address);
    await expect(title).toHaveText("There is nothing at this address");
    await wayBack.click();
    await expect(title).toHaveText("Home");
  }
  expect(asked.filter((url) => url.includes("xxx"))).toEqual([]);
});
