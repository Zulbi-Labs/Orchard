// Guards rights: which test counts as a safety test
// node --test scripts/guards.test.mjs
// Which marks count, and what is said about one that nobody would heed.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { MAY_BE_CHANCE } from "./chance.mjs";
import { AREA_OF, filesOf, guardsIn, hasTests, whatGuards, WORDS, wrongGuards } from "./guards.mjs";
import { AREAS } from "./strict.mjs";

const root = fileURLToPath(new URL("../", import.meta.url)), rust = "journeys/a.rs", page = "web/tests/browser/a.spec.ts", python = "scripts/trial/a.py";
const mark = "Guards"; // So that no line here begins like a mark.
const TESTS = { [rust]: "#[test]\nfn a_tap() {}\n", [page]: 'test("a tap", async () => {});\n', [python]: "class A:\n    def test_a_tap(self):\n        pass\n" };

test("a mark at the top counts for the file, whatever comments stand around it", () => {
  for (const [file, body] of Object.entries(TESTS)) {
    const sign = file === python ? "#" : "//", of = text => guardsIn(file, text);
    for (const top of [`${sign} ${mark} room, tap: what it is\n`, `${sign} Why\n\n${sign} ${mark} room, tap: what it is\n${sign} More\n`, ...(file === rust ? [`//! Why\n#![cfg(unix)]\n// ${mark} room, tap: what it is\n`] : [])]) {
      assert.deepEqual(of(top + body), { all: { words: ["room", "tap"], why: "what it is" }, tests: [], wrong: [] }, top);
    }
    assert.deepEqual(of(`${sign} ${mark} nothing\n${body}`).all, { words: [], why: undefined });
    assert.equal(of(body).all, undefined);
  }
});

test("a mark above one test counts for that one, and only adds something", () => {
  for (const [file, body] of Object.entries(TESTS)) {
    const [sign, indent] = file === python ? ["#", "    "] : ["//", ""], first = `${sign} ${mark} nothing\n${file === python ? "class B:\n" : "const A: u8 = 1;\n"}`;
    const text = first + (file === python ? body.replace("    def", `${indent}${sign} ${mark} data: once\n    def`) : `${sign} ${mark} data: once\n${sign} Why\n${body}`), name = file === page ? "a tap" : file === python ? "test_a_tap" : "a_tap";
    assert.deepEqual(guardsIn(file, text).tests, [{ name, words: ["data"], why: "once" }], file);
    assert.deepEqual(whatGuards(file, text, `x ${name}`), { words: ["data"], why: "once" });
    assert.equal(whatGuards(file, text, "another"), undefined);
    assert.deepEqual(whatGuards(file, text).words, ["data"], "without a name it is all of the file");
    assert.deepEqual(whatGuards(file, text.replace("nothing", "tap: x"), name), { words: ["tap", "data"], why: "x; once" });
  }
  // Nobody can tell which names a loop makes.
  assert.deepEqual(guardsIn(page, `// ${mark} nothing\nconst a = 1;\n// ${mark} tap: x\nfor (const b of a) test(\`a \${b}\`, () => {});\n`).tests, [{ name: "a ${b}", words: ["tap"], why: "x" }]);
  assert.deepEqual(whatGuards(page, `// ${mark} nothing\nconst a = 1;\n// ${mark} tap: x\ntest(\`a \${b}\`, async () => {});\n`, "anything").words, ["tap"]);
});

test("a file that says nothing counts as all, so nobody can forget it", () => {
  assert.deepEqual(["", "a();\n"].map(text => hasTests("artifact-types/a/check.mjs", text)), [false, true], "one that was not there had no tests");
  assert.deepEqual(whatGuards(rust, TESTS[rust], "a_tap"), { words: WORDS, why: "nobody has said yet what it guards" });
  assert.equal(whatGuards(rust, `// ${mark} nothing\n${TESTS[rust]}`, "a_tap"), undefined);
});

test("a mark that nobody would heed is refused", () => {
  const first = `// ${mark} tap: x\nconst A: u8 = 1;\n`;
  for (const [text, why] of [
    [`// ${mark} right: x\n`, /line 1 is no mark/], [`// ${mark} rights\n`, /line 1 is no mark/], [`// ${mark} rights:\n`, /line 1 is no mark/], [`// ${mark} rights and data: x\n`, /line 1 is no mark/], [`// guards rights: x\n`, /line 1 is no mark/],
    [`// Guard rights: x\n`, /line 1 is no mark/], [`/// ${mark} rights: x\n`, /line 1 is no mark/], [`// ${mark} tap, tap: x\n`, /line 1 is no mark/], [`// ${mark} nothing, tap: x\n`, /line 1 is no mark/], [`// ${mark} nothing much\n`, /line 1 is no mark/],
    [`// ${mark} tap: x\n// ${mark} data: x\n`, /line 2 is a second mark/], [`${first}// ${mark} data: x\nfn helper() {}\n`, /line 3 has a mark for one test and stands above none/], [`${first}// ${mark} data: x\nconst B: u8 = 1;\n`, /line 3 has a mark for one test and stands above none/],
    [`${first}// ${mark} nothing\n`, /line 3 says that one test guards nothing/],
  ]) assert.match(guardsIn(rust, text + TESTS[rust]).wrong.join("\n"), why, text);
  for (const [file, sign] of [[page, "//"], [python, "#"]]) assert.match(guardsIn(file, `${sign} ${mark} tap: x\nimport a\n${sign} ${mark} data: x\nb = 1\n${TESTS[file]}`).wrong.join("\n"), /^line 3 has a mark for one test and stands above none$/, file);
  const folder = mkdtempSync(join(tmpdir(), "guards-"));
  try {
    const files = { [rust]: `// ${mark} rigths: x\n${TESTS[rust]}`, [page]: TESTS[page], "journeys/helper.rs": "fn a() {}\n", "crates/core/src/a.rs": `// ${mark} data: x\n${TESTS[rust]}`, "crates/core/src/b.rs": TESTS[rust], "web/tests/unit/a.test.ts": `// ${mark} nothing\n${TESTS[page]}`,
      "crates/runner/tests/room/way.rs": TESTS[rust], "web/tests/unit/b.test.ts": "for (const one of all) test(`a ${one}`, () => {});\n", "extensions/a/tests/a.rs": TESTS[rust], "web/src/a.test.ts": TESTS[page], "extensions/a/b.py": TESTS[python],
      "artifact-types/a/check.mjs": "assert(a);\n", "artifact-types/b/check.py": `# ${mark} data: x\nassert a\n`, "artifact-types/a/main.mjs": "a();\n", "web/src/b.test.js": TESTS[page], "crates/host/demo/a/tests/a.test.js": TESTS[page], "web/src/c.test.mts": TESTS[page] };
    for (const [file, text] of Object.entries(files)) {
      mkdirSync(dirname(join(folder, file)), { recursive: true });
      writeFileSync(join(folder, file), text);
    }
    const wrong = wrongGuards(folder, Object.keys(files));
    assert.equal(wrong.length, 12, wrong.join("\n"));
    for (const why of [/^journeys\/a\.rs, line 1 is no mark/, /^journeys\/a\.rs does not say what it guards/, /^web\/tests\/browser\/a\.spec\.ts does not say what it guards\. At its top: \/\/ /, /^crates\/core\/src\/a\.rs has a mark that nobody reads there/,
      /^crates\/runner\/tests\/room\/way\.rs does not say/, /^web\/tests\/unit\/b\.test\.ts does not say/, /^extensions\/a\/tests\/a\.rs has tests, and scripts\/guards\.mjs does not know its place/, /^web\/src\/a\.test\.ts has tests, and/, /^extensions\/a\/b\.py has tests, and/, /^artifact-types\/a\/check\.mjs does not say/, /^web\/src\/b\.test\.js has tests, and/, /^web\/src\/c\.test\.mts has tests, and/]) assert(wrong.some(one => why.test(one)), `${why}`);
  } finally {
    rmSync(folder, { recursive: true });
  }
});

test("a file of page tests that no check would find is refused, whatever it says", () => {
  const folder = mkdtempSync(join(tmpdir(), "guards-")), text = `// ${mark} tap: x\n${TESTS[page]}`;
  try {
    const wrongOf = (file, says = text) => {
      mkdirSync(dirname(join(folder, file)), { recursive: true });
      writeFileSync(join(folder, file), says);
      return wrongGuards(folder, [file]);
    };
    for (const at of ["browser", "host", "panel"]) {
      for (const name of ["below/a.spec.ts", "below/again/a.spec.ts", "a.test.ts", "a.spec.tsx", ".a.spec.ts", "a(2).spec.ts", "--list.spec.ts", "-a.spec.ts", "a b.spec.ts", "a:3.spec.ts", "a.b.spec.ts", "A.spec.ts", "a.Spec.ts", "a_b.spec.ts", "é.spec.ts", "below/a.test.mjs"]) {
        for (const says of [text, "all();\n"]) assert.match(wrongOf(`web/tests/${at}/${name}`, says).join("\n"), /^web\/tests\/.+ would be left out without a word\./, name);
      }
      for (const name of ["a.spec.ts", "a-2.spec.ts", "2.spec.ts"]) assert.deepEqual(wrongOf(`web/tests/${at}/${name}`), [], name);
      assert.deepEqual(wrongOf(`web/tests/${at}/below/helper.ts`, "export const a = 1;\n"), []);
    }
    for (const file of ["unit/below/a.test.ts", "unit/a.test.tsx", "unit/a.spec.ts", "unit/.a.test.ts", "unit/a(2).test.ts", "unit/-a.test.ts", "unit/a.b.test.ts", "a.spec.ts", "another/a.spec.ts"]) assert.match(wrongOf(`web/tests/${file}`).join("\n"), /would be left out/, file);
    assert.deepEqual(wrongOf("web/tests/unit/a.test.ts"), []);
  } finally {
    rmSync(folder, { recursive: true });
  }
});

test("a file is seen whatever its name, and one with a line break in it is refused", () => {
  const folder = mkdtempSync(join(tmpdir(), "guards-")), names = ["web/tests/unit/below/café.test.ts", "web/tests/unit/below/a \"b\".test.ts", "web/tests/unit/two\nlines.test.ts", "web/tests/unit/below/two\u2028lines.test.ts", "not yet added.txt", "web/tests/unit/a.test.ts"];
  try {
    execFileSync("git", ["init", "--quiet"], { cwd: folder });
    for (const name of names) {
      mkdirSync(dirname(join(folder, name)), { recursive: true });
      writeFileSync(join(folder, name), `// ${mark} nothing\n${TESTS[page]}`);
      if (name !== "not yet added.txt") execFileSync("git", ["add", "--", name], { cwd: folder });
    }
    assert.deepEqual(filesOf(folder).sort(), names.toSorted());
    const wrong = wrongGuards(folder, filesOf(folder)).sort();
    assert.equal(wrong.length, 4, wrong.join("\n"));
    for (const why of [/^"web\/tests\/unit\/two\\nlines\.test\.ts" has a line break/, /^"web\/tests\/unit\/below\/two.lines\.test\.ts" has a line break/us, /^web\/tests\/unit\/below\/café\.test\.ts would be left out/, /^web\/tests\/unit\/below\/a "b"\.test\.ts would be left out/]) assert(wrong.some(one => why.test(one)), `${why}\n${wrong.join("\n")}`);
    rmSync(join(folder, names[0]));
    assert(!filesOf(folder).includes(names[0]), "one that is gone has nothing to read");
    // A Mac takes only names of letters.
    if (process.platform === "linux") {
      writeFileSync(Buffer.from([...Buffer.from(join(folder, "a")), 0xff, ...Buffer.from(".test.ts")]), TESTS[page]);
      assert.deepEqual(wrongGuards(folder, filesOf(folder).filter(file => file.startsWith("a"))), ['"a\ufffd.test.ts" has a line break or another sign in its name that the scripts here cannot read']);
    }
  } finally {
    rmSync(folder, { recursive: true });
  }
  // The other scripts ask Git themselves, each for its own files.
  for (const name of readdirSync(join(root, "scripts"), { recursive: true }).filter(name => name.endsWith(".mjs") && !name.endsWith(".test.mjs"))) {
    assert.doesNotMatch(readFileSync(join(root, "scripts", name), "utf8"), /"ls-files",(?![^\]]*"-z")/, name);
  }
});

test("every file of tests here has its mark, and what may fail by chance guards nothing", () => {
  const files = filesOf(root);
  assert.deepEqual(wrongGuards(root, files), []);
  const read = file => readFileSync(join(root, file), "utf8");
  assert(files.filter(file => /\.(rs|ts|mjs|py)$/.test(file) && hasTests(file, read(file))).length > 230);
  for (const file of MAY_BE_CHANCE) assert.equal(whatGuards(file, read(file)), undefined, file);
  for (const file of ["web/tests/panel/closed-frame.spec.ts", "journeys/who-accepts.rs", "crates/runner/tests/sandbox.rs", "journeys/go-back.rs", "web/tests/unit/moved.test.ts"]) assert(whatGuards(file, read(file)), file);
  for (const word of WORDS) assert(AREAS.includes(AREA_OF[word]), word);
});
