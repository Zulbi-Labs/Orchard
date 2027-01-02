// Guards rights: which guards of a change no quick check leaves out without a word
// node --test scripts/quick.test.mjs
// Which tests guard what a change touches, against the programs and the files that are really there.
import { PROGRAMS, programIn, programsAt, wrongPrograms } from "./programs.mjs";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { EVERY_AREA, EVERY_TIME, GUARDS, GUARDS_OF_PAGE, guardsOf as guardsAmong, hostTestsThatSay, OTHERS, SLOW, testsOfHost } from "./quick.mjs";

const root = fileURLToPath(new URL("../", import.meta.url));
const { packages } = JSON.parse(execFileSync("cargo", ["metadata", "--format-version=1", "--locked", "--no-deps"], { cwd: root, encoding: "utf8", maxBuffer: 1 << 28 }));
const programs = packages.flatMap(one => one.targets).filter(one => one.kind[0] === "test").map(one => one.name);
const known = () => false, guardsOf = (files, isUnknown) => guardsAmong(files, isUnknown, programs);
const placed = [...EVERY_AREA, ...Object.values(GUARDS).flat(), ...SLOW, ...OTHERS, ...EVERY_TIME];

test("each guard is there, so that a new name does not leave one out without a word", () => {
  for (const name of placed) assert(programs.includes(name), `${name} is no program of tests`);
  for (const name of GUARDS_OF_PAGE) assert(existsSync(`${root}web/tests/browser/${name}.spec.ts`), name);
  for (const file of testsOfHost(["crates/store/src/home.rs"])) assert(existsSync(root + file), file);
});

test("a program of tests that nobody gave a place runs with whatever has guards", () => {
  assert(guardsAmong(["crates/store/src/home.rs"], known, [...programs, "a-new-one"]).includes("a-new-one"));
  assert(!guardsOf(["crates/store/src/home.rs"], known).some(name => [...SLOW, ...OTHERS].includes(name)));
  assert.deepEqual(guardsAmong(["README.md"], known, ["a-new-one"]), []);
});

test("each file of Rust has guards, and one that nobody knows has all of them", () => {
  const all = programs.filter(name => ![...SLOW, ...OTHERS].includes(name)).sort();
  for (const file of ["mise.toml", "crates/host/src/something_new.rs", "crates/new/src/lib.rs", "contracts/new.json"]) assert.deepEqual(guardsOf([file], file => file === "mise.toml"), all, file);
  const files = execFileSync("git", ["ls-files", "crates"], { cwd: root, encoding: "utf8" }).split("\n").filter(file => /\/src\/.*\.rs$/.test(file));
  assert(files.length > 100);
  for (const file of files) assert(guardsOf([file], known).length > 0, file);
  assert.deepEqual(guardsOf(["docs/handoff.md", "crates/host/README.md", "web/src/App.tsx"], known), []);
});

test("owner actions and their samples keep the checks of their parent modules", async () => {
  const { partOf, testsWith } = await import("./rust-files.mjs");
  const { areasOf } = await import("./strict.mjs");
  const { whatToCheck } = await import("./what-to-check.mjs");
  const checks = file => {
    const targets = file.startsWith("journeys/") ? testsWith(root, packages, file)
      : partOf(root, packages, file).map(({ crate, kind, target }) => ({ crate, kind, target }));
    return {
      targets, guards: guardsOf([file], known), areas: areasOf([{ file, decides: true }]),
      need: whatToCheck([file], {}, () => targets),
    };
  };
  for (const folder of ["crates/host/src/orchard/owner", "journeys/host/samples"]) {
    const parent = checks(folder + ".rs");
    assert(parent.targets.length > 0, folder);
    for (const name of readdirSync(join(root, folder)).filter(name => name.endsWith(".rs"))) {
      const file = folder + "/" + name;
      assert.deepEqual(checks(file), parent, file);
    }
  }
});

test("a journey can keep tests in another module beside it without creating a second program", t => {
  const folder = mkdtempSync(join(tmpdir(), "journeys-"));
  t.after(() => rmSync(folder, { recursive: true, force: true }));
  mkdirSync(join(folder, "journeys"));
  const file = name => join(folder, "journeys", name + ".rs");
  const target = name => ({ name, kind: ["test"], src_path: file(name) });
  const body = "#[test]\nfn a_case() {}\n";
  writeFileSync(file("parent"), "// Runs with: rights\n// In Orchard: yes\nmod details;\n");
  writeFileSync(file("details"), body);
  const check = (...names) => wrongPrograms(folder, [{ targets: names.map(target) }], programsAt(folder));
  assert.deepEqual(check("parent"), []);
  assert.match(check("parent", "details").join(), /details.rs needs .*Runs with/);
  writeFileSync(file("alone"), body);
  assert.match(check("parent").join(), /alone.rs is no Cargo test program/);
});

test("each test program says once when it runs and what a worker can run", () => {
  assert.deepEqual(wrongPrograms(root, packages, PROGRAMS), []);
  const file = "journeys/mine.rs", target = { name: "mine", kind: ["test"], src_path: root + file };
  const runs = "// Runs with: rights, room\n", inside = "// In Orchard: yes\n", body = "#[test]\nfn mine() {}\n";
  const wrong = (text, targets = [target]) => wrongPrograms(root, [{ targets }], [{ name: "mine", file, ...programIn(text) }]);
  const good = runs + inside + body;
  assert.deepEqual(wrong(good), []);
  assert.deepEqual(programIn(good).areas, ["rights", "start"]);
  for (const text of [inside, runs, runs + good, inside + good,
    "// In  Orchard: no, Needs a port\n" + good, "// Runs\twith: room\n" + good,
    body + good, "// Runs with room\n" + good, runs + "// In Orchard: no", runs + "// In Orchard: maybe",
    ...["rights, rights", "unknown", "none, rights", "slow", "slow room", "slow start, start"].map(value => `// Runs with: ${value}\n` + inside)]) {
    assert.match(wrong(text).join(), /mine.rs.*(Runs with|In Orchard):/, text);
    assert.deepEqual(programIn(text).areas, ["data", "rights", "start"]);
  }
  for (const targets of [[], [target, target], [{ ...target, name: "another" }]]) assert(wrong(good, targets).length);
  assert(wrongPrograms(root, [{ targets: [target] }], []).length);
});

test("a worker starts only eligible programs and names every omission with its reason", () => {
  const lines = execFileSync(process.execPath, ["scripts/worker-tests.mjs", "--list"], { cwd: root, encoding: "utf8" }).trim().split("\n");
  const command = lines.pop().split(" --test ");
  assert.equal(command.shift(), "cargo test --no-fail-fast --locked --workspace --all-features --lib");
  assert.equal(lines.shift(), `Rust tests inside Orchard, ${lines.length} files left out`);
  assert.deepEqual(lines, PROGRAMS.filter(one => one.left).map(one => `  ${one.name}: ${one.left}`));
  assert.deepEqual([...command, ...lines.map(line => line.trim().split(":")[0])].sort(), programs.toSorted());
  assert(command.includes("wait-for-others") && command.includes("answer-once"));
  assert(!command.includes("killed-host") && !command.includes("as-a-service"));
});

test("a page that programs of tests read has these", () => {
  assert.deepEqual(guardsOf(["docs/decisions/005-join.md"], known), ["sign-in"]);
  assert.deepEqual(guardsOf(["docs/orchard.service"], known), GUARDS.data.toSorted());
});

test("what touches the room, a right or somebody outside has the guards of that, and of each file its own", () => {
  const has = (file, ...names) => { for (const name of names) assert(guardsOf([file], known).includes(name), `${file} needs ${name}`); };
  has("crates/runner/src/lib.rs", "paid-by-use", "sandbox", "only_gateway");
  has("crates/runner/src/git/mod.rs", "right-repository", "act-only-once");
  has("crates/core/src/lib.rs", "sign-in", "who-accepts", "one-tap", "ask-to-open");
  has("crates/store/src/requests_outside.rs", "act-without-asking", "who-accepts");
  has("crates/host/src/door.rs", "sign-in", "way_in");
  has("crates/host/src/orchard/runs.rs", "only_gateway", "sandbox", "paid-by-use", "killed-host", "sign-in");
  has("crates/host/src/orchard/left_by_plugins.rs", "left-by-a-plugin", "sign-in");
  has("crates/host/src/bridge/mod.rs", "connected-tool");
  for (const name of ["lead", "beforehand", "first", "threads"]) has(`crates/host/src/orchard/${name}.rs`, "paid-by-use");
  for (const name of ["host/src/orchard/trials", "host/src/orchard/checks", "host/src/orchard/previews", "core/src/room"]) has(`crates/${name}.rs`, "room-on-the-disk");
  for (const name of ["core/src/artifact", "host/src/orchard/show", "store/src/artifacts", "packs/src/program"]) has(`crates/${name}.rs`, "merged-is-live");
  for (const name of ["program", "group"]) has(`crates/packs/src/${name}.rs`, "act-on-an-artifact");
  const both = guardsOf(["crates/runner/src/git/mod.rs", "crates/store/src/home.rs"], known);
  assert(both.includes("right-repository") && both.includes("sign-in"));
});

test("every change of the Host and of the store has the small tests that found something again and again", () => {
  for (const file of ["crates/host/src/orchard/feed.rs", "crates/host/src/panel.rs", "crates/store/src/home.rs"]) for (const name of EVERY_TIME) assert(guardsOf([file], known).includes(name), `${file} needs ${name}`);
  assert(!guardsOf(["crates/packs/src/lib.rs"], known).includes("right-repository"));
});

test("a change of the Host or the store asks a real Host what a stranger can do, and to answer in a thread", () => {
  assert.deepEqual(testsOfHost(["crates/host/src/door.rs", "web/tests/host/ask.spec.ts", "web/tests/host/orchard.ts"]), ["web/tests/host/ask.spec.ts", "web/tests/host/stranger.spec.ts", "web/tests/host/thread.spec.ts"]);
  assert.deepEqual(testsOfHost(["crates/store/src/home.rs"]), ["web/tests/host/stranger.spec.ts", "web/tests/host/thread.spec.ts"]);
  assert.deepEqual(testsOfHost(["crates/host/README.md"]), []);
  assert.deepEqual(testsOfHost(["crates/core/src/lib.rs"]), []);
});

test("a test against a real Host plays if it expects a text of a line that a change took away or altered", () => {
  const tests = { ask: `await expect(lead.getByRole("group", { name: "You" }).last()).toContainText("About Task: Cache the export");`, menu: "const tap = () => page.getByRole('button', { name: /^Start fresh\\b/ }).click();", part: `getByText("Goes on by itself at the reset")`,
    other: `getByText("Aboutness"); getByText("LeBout told us"); getByLabel("Name"); getByLabel("Ask"); const kind = "about", key = "ApiKey"; getByText("Which one (of two)?")` };
  const said = (...lines) => hostTestsThatSay(["--- a/web/src/x.tsx", "+++ b/web/src/x.tsx", ...lines].join("\n"), tests);
  // The change that turned main red on 2026-12-28, in the page and in its own test.
  assert.deepEqual(said(`-        <p className="text-sm">About <a href={x}><Inert text={message.about.title} /></a></p>`), ["ask"]);
  assert.deepEqual(said("-  await expect(last).toContainText(`About ${LATE}`);"), ["ask"]);
  assert.deepEqual(said(`-  <p>About <a href={x}>{title}</a></p>`, `+  <p>About <Chip of={x} /></p>`), ["ask"], "the word stayed, and what follows did not");
  // Wherever a text can stand in the page.
  for (const line of [`<Button title="Start fresh">`, `<Button><Icon /> Start fresh</Button>`, `<X a={b} /> <b title="Start fresh" />`, "{count} Start fresh</p>", "Start fresh", `if (a > 1) say({ is: 1 }, "Start fresh");`, `const say = () => "Start fresh";`]) assert.deepEqual(said(`-  ${line}`), ["menu"], line);
  assert.deepEqual(said("-  <p>Goes on by itself at the reset, with the same agent if that is possible.</p>"), ["part"], "a test may look for a part");
  assert.deepEqual(said("-  <p>Which one (of two)?</p>"), ["other"], "no sign is an order");
  // It only moved, is new, is no text of the page, is too short to say anything, or is a piece of a word.
  for (const lines of [["-<p>About <a>", "+  <p>About <a>"], ["+<p>About <a>"], [`-import { About } from "About";`], ["-  const about = 1;"], [`-  <p>Bout</p>`], ["-  <p>Abou</p>"], ["-  <p>Ask</p>"], [`-  const key = "ApiKey";`], [`-  <p>Name of the thing</p>`]]) assert.deepEqual(said(...lines), [], lines.join());
  assert.deepEqual(said(`-  <p>${"About (".repeat(20_000)}</p>`), [], "a text without an end");
});

test("several questions still runs wherever any guards run", () => {
  assert(EVERY_AREA.includes("several-questions"));
  for (const file of ["crates/runner/src/git/mod.rs", "crates/store/src/favorites.rs", "packs/shop/pack.json", "crates/core/src/room.rs"]) {
    assert(guardsOf([file], known).includes("several-questions"), file);
  }
});

test("A strict change of the trunk name runs the scripts that use it", async () => {
  const { whatToCheck } = await import("./what-to-check.mjs");
  const need = whatToCheck(["scripts/trunk.mjs"], {});
  assert.deepEqual([need.unknown, need.join, need.tidy, need.web], [[], true, true, false]);
});
