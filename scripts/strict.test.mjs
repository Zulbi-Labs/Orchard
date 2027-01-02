// Guards rights: which changes are strict
// node --test scripts/strict.test.mjs
// Which changes are strict, with changes that are made up. check.test.mjs and merge.test.mjs have what follows from that.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { EXCEPTIONS, decisionWord, SOURCE, decisionsIn, wrongDecisions, AREAS, areasOf, changesOf, guardsOfAreas, hostTestsOfAreas, insideOf, isOrdinary, saidStrict, strictLines, toGuard, whyStrict } from "./strict.mjs";

const root = fileURLToPath(new URL("../", import.meta.url));
const of = (file, { decides = true, testsGone = 0 } = {}) => areasOf([{ file, decides, testsGone }]).join(",");
const ALL = AREAS.join(",");

test("the files that hold the rules make a change strict, by what they decide", () => {
  for (const [file, is] of [
    ["crates/store/src/schema.sql", "data"], ["crates/store/src/host.sql", "data"], ["crates/store/src/lib.rs", "data"], ["crates/host/src/orchard/go_back.rs", "data"], ["crates/host/src/orchard/storage.rs", "data,rights"], ["crates/host/src/data.rs", "data"],
    ["crates/host/src/guard.rs", "rights"], ["crates/host/src/server.rs", "rights"], ["crates/host/src/panel.rs", "rights"], ["crates/host/src/tools.rs", "rights"], ["crates/host/src/orchard/who_may.rs", "rights"], ["crates/store/src/action_rules.rs", "rights"], ["crates/core/src/may_create.rs", "rights"],
    ...["mise.toml", ".mise.toml", "mise.local.toml", "mise.lock", ".config/mise/config.toml", ".config/mise.toml", ".tool-versions", ".npmrc", "scripts/github/ready.sh", "scripts/github/tools/package.json", "scripts/github/tools/package-lock.json"].map(file => [file, "rights"]),
    ["web/src/ui/parts.tsx", "rights"], ["web/src/ui/moved.ts", "rights"], ["scripts/strict.mjs", "rights"], ["scripts/strict.test.mjs", "rights"], ["scripts/merge.mjs", "rights"], [".github/workflows/check.yml", "rights"],
    ["crates/host/src/orchard/runs.rs", "start"], ["crates/host/src/orchard/left_by_plugins.rs", "rights,start"], ["crates/runner/src/only_gateway.rs", "start"], ["crates/runner/src/sandbox/mac.rs", "start"],
    ["crates/core/src/lib.rs", "start"], ["crates/core/src/handoff.rs", "start"], ["crates/core/src/phase.rs", "rights,start"], ["crates/core/src/question.rs", "rights"], ["crates/store/src/commands.rs", "rights"], ["crates/store/src/tasks.rs", "rights"], ["crates/store/src/results.rs", "rights"], ["crates/store/src/projects.rs", "rights,start"],
    ["crates/core/src/flag_end.rs", "rights"], ["crates/store/src/flag_ends.rs", "rights"], ["crates/host/src/orchard/flag_ends.rs", "rights"], ["crates/store/src/came_back.rs", "rights"], ["crates/host/src/orchard/came_back.rs", "rights"], ["crates/store/src/sendings.rs", "rights"], ["crates/store/src/lead_accepts.rs", "rights"], ["crates/host/src/orchard/sending.rs", "rights"], ["crates/host/src/orchard/reviews.rs", "rights"], ["crates/host/src/orchard/show.rs", "rights"], ["crates/host/src/schema.rs", "rights"], ["crates/host/src/run_file.rs", "rights"], ["contracts/worker-tools/finish.schema.json", "rights"],
    ["crates/host/src/worker.rs", "start"], ["crates/host/src/orchard/worker.rs", "start"], ["scripts/check.mjs", "rights"], ["scripts/quick.mjs", "rights"], ["scripts/what-ran.mjs", "rights"], ...["budget", "chance", "check-repo", "nearest", "rust-files", "rust-tests", "what-to-check"].map(name => [`scripts/${name}.mjs`, "rights"]), ["contracts/reader/read_plan.schema.json", "rights"], ["contracts/request-help/input.schema.json", "rights"], ["contracts/proposal/tasks.schema.json", "rights"], ["contracts/submit-feedback/input.schema.json", "rights"], ["contracts/pack/pack.schema.json", ""],
    ["crates/host/src/orchard/checks.rs", "start"], ["crates/host/src/orchard/accounts.rs", "start"], ["crates/host/src/orchard/owner.rs", "rights,start"], ["crates/host/src/owner.rs", "rights"], ["scripts/github/checks.mjs", "rights"], ["scripts/github/before-job.sh", "rights"],
    ["crates/runner/src/git/publish.rs", "rights"], ["crates/runner/src/git/command.rs", "rights,start"], ["crates/host/src/orchard/threads.rs", "rights,start"], ["crates/store/src/threads.rs", "rights,start"], ["crates/host/src/orchard/previews.rs", "start"], ["crates/host/src/orchard/previews/linux.rs", "start"], ["crates/host/src/orchard/merges.rs", "rights,start"], ["crates/host/src/orchard/mod.rs", "rights,start"],
    ["crates/store/src/requests.rs", "rights"], ["crates/store/src/proposals.rs", "rights,start"], ["crates/store/src/artifact_actions.rs", "rights"], ["crates/store/src/drafts.rs", "rights"], ["crates/store/src/drafted.rs", "rights"], ["crates/store/src/draft_rights.rs", "rights"], ["crates/store/src/host.rs", "rights,start"], ["crates/host/src/orchard/upstream.rs", "rights"], ["crates/host/src/orchard/brief.rs", "rights"], ["crates/store/src/read.rs", "rights,start"], ["crates/store/src/artifact_links.rs", "rights,start"], ["crates/store/src/archives.rs", "data,rights"], ["crates/packs/src/kind.rs", "rights"],
    ["kinds/a/kind.json", "rights"], ["kinds/a/cases/check.json", "data,rights"],
    ["web/src/ui/shown.ts", "rights"], ["web/playwright.config.ts", "rights"], ["web/playwright.panel.config.ts", "rights"], ["web/vite.config.ts", ""], ["scripts/on-a-mac.mjs", "rights"], ["scripts/lane.mjs", "rights"], ["scripts/repeat.mjs", "rights"], ["artifact-types/deployment/artifact-type.json", "rights"], ["artifact-types/deployment/look.mjs", "rights"], ["artifact-types/pull-request/act.mjs", "rights"], ["artifact-types/flag-file/main.py", "rights"], ["artifact-types/new/main.mjs", "rights"], ["artifact-types/jira-ticket/check.mjs", ""], ["artifact-types/jira-ticket/stand-in.mjs", "data,rights"], ["artifact-types/jira-ticket/panel.html", ""], ["artifact-types/jira-ticket/cases/a.json", "data,rights"], ["extensions/new/main.mjs", "rights"],
    ["web/src/ui/deciding.tsx", "rights"], ["web/src/ui/panel.ts", "rights"], ["web/src/screens/Panel.tsx", "rights"], ["web/src/components/dropdown-menu.tsx", "rights"], ["web/package.json", "rights"], ...["check.mjs", "try-panel.ts", "typecheck.mjs", "offline.mjs"].map(name => [`web/scripts/${name}`, "rights"]), ["web/scripts/look.ts", ""], ["Cargo.toml", "start"], ["Cargo.lock", ""],
    ["crates/core/src/initiative.rs", "rights"], ["crates/core/src/document.rs", "rights"], ["crates/host/src/orchard/fault.rs", "start"], ["extensions/run-checks/guard.mjs", "rights"],
    ["crates/runner/src/adapter/models.rs", "start"], ["crates/runner/src/adapter/left.rs", "start"], ["crates/core/src/limit.rs", "rights,start"], ["crates/store/src/limits.rs", "rights,start"], ["crates/host/src/orchard/limits.rs", "rights,start"], ["crates/runner/src/adapter/stand_in.rs", ""], ["crates/store/src/favorites.rs", ""], ["crates/host/src/types/page.rs", ""], ["crates/host/src/orchard/demo/story.rs", ""], ["crates/host/demo/story.json", ""], ["web/src/screens/Home.tsx", ""], ["scripts/tidy.mjs", ""], ["scripts/near.mjs", ""], ["scripts/tidy.test.mjs", ""], ["scripts/github/checks.test.mjs", ""], ["scripts/github/runner.sh", "rights"], ["scripts/chance-issues.mjs", "rights"], ["scripts/bundle_rules.py", "rights"], ["scripts/new.mjs", "rights"], ["scripts/trunk.mjs", "rights"], ["scripts/check", "rights"], ["docs/handoff.md", ""], ["contracts/bundle/README.md", ""],
  ]) assert.equal(of(file), is, file);
});

test("mise settings under .config require a rights review", () => {
  for (const file of [".config/mise.local.toml", ".config/mise.ci.toml", ".config/mise.lock", ".config/mise/tasks/check"]) assert.equal(of(file), "rights", file);
  for (const file of [".config/other.toml", "docs/.config/mise.toml"]) assert.equal(of(file), "", file);
});

test("root mise settings require a rights review", () => {
  assert.equal(of(".miserc.toml"), "rights");
  assert.equal(of(".miserc.local.toml"), "rights");
  assert.equal(of("docs/.miserc.toml"), "");
});

test("whatever of the page holds a stranger's page or a tap back is strict", () => {
  const files = execFileSync("git", ["ls-files", "web/src/*.ts", "web/src/*.tsx"], { cwd: root, encoding: "utf8" }).split("\n").filter(file => file && existsSync(join(root, file)) && of(file) === "");
  assert(files.length > 50);
  assert.deepEqual(files.filter(file => /contentWindow|\bsandbox=|srcDoc|Off until you have read|\bmoved\(\)|tap\.inside/.test(readFileSync(join(root, file), "utf8"))), []);
});

test("a file in crates/ that nobody gave a place counts as all areas", () => {
  for (const file of ["crates/store/src/new_rules.rs", "crates/host/src/orchard/brand_new.rs", "crates/core/src/more.rs", "crates/host/src/orchard/runs_too.rs", "crates/new/src/lib.rs"]) assert.equal(of(file), ALL, file);
});

test("each file of crates/ that is there has its place, and each name in the table is one of a file", () => {
  // A line can explicitly name all three. Only the fallback to all three means nobody chose.
  const of = file => {
    if (SOURCE.test(file)) {
      const { lines, wrong } = decisionsIn(file, readFileSync(join(root, file), "utf8"));
      if (wrong) return ALL;
      if (lines.length) return lines[0];
    }
    return areasOf([{ file, decides: true }]).join(",");
  };
  const files = execFileSync("git", ["ls-files", "crates"], { cwd: root, encoding: "utf8" }).split("\n").filter(file => file && existsSync(join(root, file)));
  assert.deepEqual(files.filter(file => of(file) === ALL && !/^crates\/[^/]+\/(Cargo\.toml$|tests\/(common\/|samples\/|[^/]+\.mjs$))|^crates\/host\/src\/types(\/(artifacts|rollouts))?\.rs$/.test(file)), []);
  const text = execFileSync("cat", [join(root, "scripts/strict.mjs")], { encoding: "utf8" });
  for (const [, crate, names] of text.matchAll(/\b(core|store|host)\("([^"]+)"\)/g)) {
    // `orchard/(a|b)` stands behind the others.
    const [, first, inner] = /^(.*?)\|?(?:orchard\/\((.+)\))?$/.exec(names);
    for (const name of [...first.split("|"), ...(inner ?? "").split("|").map(one => one && `orchard/${one}`)].filter(Boolean)) {
      assert(["", ".rs"].some(end => existsSync(join(root, `crates/${crate}/src/${name}${end}`))), `${crate} ${name}`);
    }
  }
});

test("a file that counts as ordinary has none of the words of a decision", () => {
  const files = execFileSync("git", ["ls-files", "crates/*/src/*.rs"], { cwd: root, encoding: "utf8" }).split("\n").filter(file => file && existsSync(join(root, file)) && isOrdinary(file, readFileSync(join(root, file), "utf8")) && !file.endsWith("/tests.rs"));
  assert(files.length > 5);
  const word = file => decisionWord(readFileSync(join(root, file), "utf8"));
  for (const file of Object.keys(EXCEPTIONS)) assert(word(file), `No decision word left in ${file}`);
  assert.deepEqual(files.filter(file => word(file) && !EXCEPTIONS[file]), []);
});

/** A folder with these files committed, and what makes its changes strict. */
function folder(files, use) {
  const its = mkdtempSync(join(tmpdir(), "strict-")), git = (...args) => execFileSync("git", ["-c", "user.name=A", "-c", "user.email=a@example.com", "-c", "commit.gpgSign=false", ...args], { cwd: its, encoding: "utf8" }).trim();
  const write = (file, text) => {
    mkdirSync(dirname(join(its, file)), { recursive: true });
    writeFileSync(join(its, file), text);
  };
  try {
    git("init", "--quiet");
    for (const [file, text] of Object.entries(files)) write(file, text);
    git("add", ".");
    git("commit", "--quiet", "-m", "Before");
    use({ its, git, write, now: () => areasOf(changesOf(its, "HEAD")).join(",") });
  } finally {
    rmSync(its, { recursive: true });
  }
}

test("whoever takes away a test of an area or keeps it from running is strict as well, and whoever adds or alters one is not", () => {
  for (const [file, is] of [
    ["journeys/who-accepts.rs", "rights"], ["journeys/one-tap.rs", "start"], ["crates/runner/tests/sandbox.rs", "start"], ["journeys/go-back.rs", "data"], ["web/tests/host/stranger.spec.ts", "rights"], ["web/tests/panel/frame.spec.ts", "rights"],
    ["scripts/merge.test.mjs", "rights"], ["scripts/check.test.mjs", "rights"], ["scripts/github/checks.test.mjs", "rights"], ["journeys/act-only-once.rs", "rights"], ["journeys/right-repository.rs", "rights"], ["journeys/private-tools.rs", "start"], ["web/tests/host/tries.spec.ts", "start"], ["crates/store/src/lib.rs", "data"], ["crates/host/src/guard/tests.rs", "rights"], ["crates/store/src/favorites.rs", ""], ["journeys/kinds.rs", ""], ["web/tests/browser/decisions.spec.ts", "rights"], ["web/tests/browser/archive.spec.ts", ""], ["scripts/rust-tests.test.mjs", "rights"], ["scripts/lane.test.mjs", "rights"], ["scripts/tidy.test.mjs", ""],
  ]) {
    assert.equal(of(file, { decides: false, testsGone: 1 }), is, file);
    assert.equal(of(file, { decides: false }), "", file);
  }
  const apart = "crates/host/src/guard/tests.rs", file = "journeys/who-accepts.rs", page = "web/tests/host/stranger.spec.ts", inner = "crates/store/src/lib.rs", one = "// Guards rights: who accepts\n#[test]\nfn a() {\n    assert!(b);\n}\n", tap = "// Guards leaves: what gets out\ntest('a', async () => {\n  expect(1);\n});\n", mine = `const A: u8 = 1;\n#[cfg(test)]\nmod tests {\n    #[tokio::test]\n    async fn a() {}\n}\n`;
  folder({ [file]: one, [page]: tap, [inner]: mine, [apart]: one }, ({ git, write, now }) => {
    for (const [where, text, is] of [
[file, "fn a() {}\n", "rights"], [file, `#[ignore = "slow"]\n${one}`, "rights"], [file, `#[cfg_attr(not(unix), ignore)]\n${one}`, "rights"], [file, `#[cfg(target_os = "macos")]\n${one}`, "rights"], [file, `#[cfg(test)]\n${one}`, ""], [file, one + one.replace("a()", "c()").replace(/.*\n/, ""), ""], [file, one.replace("assert!(b)", "let _ = b"), ""],
      [page, "", "rights"], [page, tap.replace("test(", "test.skip("), "rights"], [page, tap.replace("test(", "test.fixme("), "rights"], [page, tap.replace("  expect", "  test.skip(isLate);\n  expect"), "rights"], [page, tap.replace("test(", "test.only("), "rights"], [page, `test.describe.only("b", () => {\n${tap}});\n`, "rights"], [page, tap + tap.replace(/.*\n/, ""), ""],
      [apart, "", "rights"], [apart, one + one.replace("a()", "c()").replace(/.*\n/, ""), ""],
      [inner, mine.replace("    #[tokio::test]\n", ""), "data"], [inner, mine.replace("{}", "{ more(); }"), ""],
    ]) {
      write(where, text);
      assert.equal(now(), is, `${where}: ${text}`);
      git("checkout", "--quiet", ".");
    }
  });
});

test("a file can add to its row or give itself a place, and an unreadable line counts for all", () => {
  const file = "crates/store/src/new.rs", body = "fn a() {}\n", mark = "// Decides: start\n";
  for (const text of ["", "// Decides: unknown\n", "// Decides: data, data\n", mark + mark, body + mark, "// Decides: nothing, data\n"]) {
    assert.match(wrongDecisions(file, text + body).join(), /new.rs.*Decides:/);
    assert.deepEqual(decisionsIn(file, text + body).areas, AREAS);
  }
  assert.deepEqual(wrongDecisions(file, mark + body), []);
  assert.deepEqual(decisionsIn("crates/store/src/new.sql", "-- Decides: data").areas, ["data"]);
  assert.deepEqual(decisionsIn("crates/runner/src/tool.sh", "#!/bin/sh\n# Decides: rights").areas, ["rights", "start"]);
  assert.deepEqual(decisionsIn("crates/store/src/lib.rs", "// Decides start").areas, AREAS);
  assert.deepEqual(decisionsIn("crates/store/src/lib.rs", mark).areas, ["data", "start"]);
  assert.deepEqual(decisionsIn("crates/store/src/lib.rs", "// Decides: nothing").areas, ["data"]);
  assert(isOrdinary(file, "// Decides: nothing"));
  assert(!isOrdinary("crates/store/src/favorites.rs", mark));
  folder({ [file]: mark + body + "#[test]\nfn mine() {}\n" }, ({ its, write, now }) => {
    assert.deepEqual(insideOf(its, ["start"]), [file]);
    assert.deepEqual(insideOf(its, ["data"]), []);
    write(file, mark + body);
    assert.equal(now(), "start");
    write(file, body);
    assert.equal(now(), ALL);
  });
});

test("the repository check rejects a file that says nothing but uses the words of a decision", () => {
  const file = "crates/core/src/mine.rs", body = "pub fn may_read() -> bool { true }\n";
  assert.match(wrongDecisions(file, "// Decides: nothing\n" + body).join(), /mine.rs.*may_read/);
  assert.deepEqual(wrongDecisions(file, "// Decides: rights\n" + body), []);
  assert.deepEqual(wrongDecisions(file, "// Decides: nothing\n// " + body), []);
  assert.deepEqual(wrongDecisions("crates/core/src/mine/tests.rs", "// Decides: nothing\n" + body), []);
});

test("a new source file outside the table still needs every area on its first review", () => {
  const file = "crates/store/src/new.rs";
  folder({ "README.md": "" }, ({ git, write, now }) => {
    const program = "journeys/unplaced.rs";
    write(program, "// Guards nothing\n#[test]\nfn mine() {}\n");
    assert.equal(now(), ALL);
    git("add", ".");
    git("commit", "--quiet", "-m", "Test without a group");
    write(file, "// Decides: start\nfn a() {}\n");
    assert.equal(now(), ALL);
    git("add", ".");
    assert.equal(now(), ALL);
    git("commit", "--quiet", "-m", "New");
    write(file, "// Decides: start\nfn b() {}\n");
    assert.equal(now(), "start");
  });
});

test("a module's extra areas reach its separate tests in the working tree and at both commits", () => {
  const mark = "// Decides: start\n", body = "#[test]\nfn mine() {}\n";
  for (const [name, ext, own, expected] of [["rollout", ".rs", "", "rights,start"], ["new", ".rs", "// Decides: nothing\n", "start"], ["new", "/mod.rs", "// Decides: data\n", "data,start"]]) {
    const base = "crates/core/src/" + name, file = base + "/tests.rs";
    folder({ [base + ext]: mark + "mod tests;\n", [file]: own + body }, ({ its, git, write, now }) => {
      assert.deepEqual(insideOf(its, ["start"]), [file]);
      write(file, own);
      assert.equal(now(), expected);
      git("commit", "--quiet", "-am", "Lost a test");
      write(base + ext, "// Decides: rights\nmod tests;\n");
      assert.equal(areasOf(changesOf(its, "HEAD~1", "HEAD")).join(","), expected);
    });
  }
});

test("selection lines count on both sides even with no change of code and neither version checked out", () => {
  const file = "crates/core/src/mine.rs", body = "fn mine() {}\n", test = "journeys/mine.rs", inside = "// In Orchard: yes\n";
  for (const [path, before, after, expected] of [
    [file, "// Decides: start\n", "// Decides: data\n", ALL],
    [file, "// Decides: data\n", "// Decides: nothing\n", "data,rights"],
    ["crates/store/src/lib.rs", "", "// Decides: start\n", ALL],
    [test, "// Runs with: slow data\n" + inside, "// Runs with: room\n" + inside, ALL],
    [test, "// Runs with: room\n" + inside, "// Runs with: none\n" + inside, "rights,start"],
    [test, "// Runs with: none\n" + inside, "// Runs with: none\n// In Orchard: no, Needs a port\n", "rights"],
    [test, "// Runs with: data\n" + inside, inside, ALL],
    [test, "// Runs with: none\n" + inside, "// Runs with: none\n" + inside + "// In  Orchard: no, Needs a port\n", ALL],
    [test, "// Runs with: none\n" + inside, "// Runs with: none\n" + inside + "// Runs  with: room\n", ALL],
  ]) folder({ [path]: before + body }, ({ its, git, write, now }) => {
    write(path, after + body);
    assert.equal(now(), expected);
    git("commit", "--quiet", "-am", "Another line");
    write(path, body);
    assert.equal(areasOf(changesOf(its, "HEAD~1", "HEAD")).join(","), expected);
  });
  folder({ [file]: "// Decides: start\n" + body }, ({ write, now, its }) => {
    write(file, "// Decides: start\nfn other() {}\n");
    assert.equal(now(), "start");
    rmSync(join(its, file));
    assert.equal(now(), "rights,start");
  });
});

test("whoever takes a mark away is strict in its area, and whoever adds one or sorts a file is not", () => {
  const body = "\nuse b;\n#[test]\nfn a() {}\n", one = "// Guards data: once\n#[test]\nfn a() {}\n";
  for (const [before, now, is] of [
    ["// Guards room, data: x", "// Guards data: x", "start"], ["// Guards room, data: x", "// Guards data, room: another reason", ""], ["// Guards tap: x", "// Guards nothing", "rights"], ["// Guards leaves: x", "// Guards tap: x", "rights"],
    ["// Guards nothing", "// Guards tap: x", ""], ["", "// Guards tap: x", ""], ["", "// Guards nothing", ALL], ["// Guards tap: x", "", ""],
  ]) folder({ "journeys/a.rs": before + body }, (its) => {
    its.write("journeys/a.rs", now + body);
    assert.equal(its.now(), is, `${before} -> ${now}`);
  });
  for (const [before, now, is] of [
    [`// Guards nothing\nuse b;\n${one}`, `// Guards nothing${body}`, "data"], [`// Guards data: x\nuse b;\n${one}`, `// Guards data: x${body}`, ""], [`// Guards nothing\nuse b;\n${one}`, `// Guards nothing\nuse b;\n${one}${one.replace("a()", "b()")}`, ""],
    [`// Guards nothing\nuse b;\n${one}#[test]\nfn b() {}\n`, `// Guards nothing\nuse b;\n${one.replace("a()", "b()")}#[test]\nfn a() {}\n`, "data"],
    [`// Guards nothing\nuse b;\n${one}`, "// Guards nothing\n", "data"], [`// Guards nothing${body}`, "// Guards nothing\n", ""], [`// Guards tap: x\nuse b;\n${one}`, "", "data,rights"], [body, "", ALL],
  ]) folder({ "journeys/a.rs": before }, (its) => {
    its.write("journeys/a.rs", now);
    assert.equal(its.now(), is, `${before} -> ${now}`);
  });
  folder({ "journeys/helper.rs": "// Guards data: x\nfn a() {}\n" }, (its) => {
    its.write("journeys/helper.rs", "fn a() {}\n");
    assert.equal(its.now(), "", "it has no tests");
  });
});

// Whatever is below scripts/ decides about rights already.
test("a test of Python, one in a folder below and one that a loop makes on its line are missed as well", () => {
  const python = "# Guards room: x\nimport a\nclass A:\n    def test_a(self):\n        pass\n    def test_b(self):\n        pass\n", loop = "// Guards tap: x\nimport a;\nfor (const one of all) test(`a ${one}`, () => {});\n";
  for (const [file, before, now, is] of [
    ...["", python.replace(/ {4}def test_b[^]*/, ""), python.replace("def test_b", "def b"), python.replace("    def test_b", "    @unittest.skip('x')\n    def test_b"), python.replace("    def test_b", "    @skipIf(a, 'x')\n    def test_b"), python.replace("    def test_b", "    @unittest.expectedFailure\n    def test_b"),
      python.replace(/pass\n$/, "self.skipTest('x')\n")].map(text => ["scripts/a/cases.py", python, text, "rights,start"]),
    ["scripts/a/cases.py", python, `${python}    def test_c(self):\n        pass\n`, "rights"], ["scripts/a/cases.py", python, python.replace("pass", "a.b()"), "rights"],
    ["crates/runner/tests/room/way.rs", "// Guards room: x\nuse b;\n#[test]\nfn a() {}\n", "", "start"], ["web/tests/unit/a.test.ts", loop, "// Guards tap: x\nimport a;\n", "rights"], ["web/tests/browser/a.spec.ts", "// Guards tap: x\nimport a;\ntest.describe('a', all);\n", "", "rights"], ["web/tests/unit/a.test.ts", loop, loop.replace("test(", "test.skip("), "rights"],
    ...["raise unittest.SkipTest('x')", "raise SkipTest('x')"].map(line => ["scripts/a/cases.py", python, python.replace("pass", line), "rights,start"]), ["scripts/a/cases.py", python, python.replace("    def test_b", "    @pytest.mark.skip\n    def test_b"), "rights,start"],
    ...["#![cfg(any())]\nuse b;\n#[test]\nfn a() {}\n", "use b;\n#[test] #[ignore]\nfn a() {}\n"].map(text => ["journeys/a.rs", "// Guards tap: x\nuse b;\n#[test]\nfn a() {}\n", `// Guards tap: x\n${text}`, "rights"]),
    ...["test('a', (t) => {\n  t.skip();\n});\n", "test('a', { \"skip\": true }, () => {});\n", "for (const b of []) test('a', () => {});\n"].map(text => ["web/tests/unit/a.test.ts", "// Guards tap: x\nimport a;\ntest('a', () => {});\n", `// Guards tap: x\nimport a;\n${text}`, "rights"]),
    ["journeys/a.rs", "// Guards tap: x\n#![cfg(unix)]\nuse b;\n#[test]\nfn a() {}\n", "// Guards tap: x\nuse b;\n#[test]\n#[ignore]\nfn a() {}\n", "rights"], ["journeys/a.rs", "// Guards tap: x\n#![cfg(unix)]\nuse b;\n#[test]\nfn a() {}\n", "// Guards tap: x\n#![cfg(any())]\nuse b;\n#[test]\nfn a() {}\n", "rights"],
    ["journeys/a.rs", "// Guards tap: x\n#![cfg(unix)]\nuse b;\n#[test]\nfn a() {}\n", "// Guards tap: x\nuse b;\n#![cfg(unix)]\n#[test]\nfn a() {}\n", ""], ["scripts/a/cases.py", python, python.replace("    def test_b", "    @pytest.mark.xfail\n    def test_b"), "rights,start"],
    ["kinds/a/check.mjs", "// Guards leaves: x\nassert(a);\n", "", "rights"],
    ["artifact-types/a/check.mjs", "// Guards leaves: x\nimport a;\nassert(a);\n", "", "rights"], ["artifact-types/a/check.py", "# Guards data: x\nimport a\n", "# Guards nothing\nimport a\n", "data"], ["artifact-types/a/check.mjs", "// Guards leaves: x\nimport a;\nassert(a);\n", "// Guards leaves: x\nimport a;\nassert(b);\n", "rights"],
  ]) folder({ [file]: before }, (its) => {
    its.write(file, now);
    assert.equal(its.now(), is, `${file}: ${now}`);
    if (now === "") {
      rmSync(join(its.its, file));
      assert.equal(its.now(), is, `${file} is gone`);
    }
  });
});

test("of a page's parts and of the owner's desk only what decides counts", () => {
  const parts = "web/src/ui/parts.tsx", desk = "crates/host/src/orchard/owner.rs";
  folder({
    [parts]: "export function Act({ a }: {\n  a: A;\n}) {\n  return tap(a);\n}\nexport function Dot() { return red; }\nexport function Create({ b }: {\n  b: B;\n}) {\n  return make(b);\n}\nexport function Badge() {\n  return round;\n}\n",
    [desk]: "pub fn outdated() {\n    said();\n}\nfn refused() {\n    words();\n}\nstruct Seen {\n    n: i64,\n}\nimpl Orchard {\n    async fn look_and_ask(&self, a: A) -> Reply<B> {\n        asks();\n    }\n}\nimpl OwnerDesk for Orchard {\n    async fn approve(&self, owner: &str, a: A) -> Reply<T> {\n        on_screen();\n    }\n"
      + "    async fn stop_check(&self, _: &str, a: A) -> Reply<T> {\n        its_own();\n    }\n    async fn is_still(&self, a: A) -> Reply<()> {\n        same();\n    }\n    async fn look(\n        &self,\n        a: A,\n    ) -> Reply<T> {\n        if x { return Err(outdated(\"x\")); }\n    }\n    async fn task(&self, task: &str) -> Reply<T> {\n        whole();\n    }\n}\n",
  }, ({ git, write, now, its }) => {
    for (const [file, was, will, is] of [
      [parts, "tap(a)", "twice(a)", "rights"], [parts, "a: A", "a: C", "rights"], [parts, "function Act", "function Do", "rights"], [parts, "make(b)", "b", "rights"], [parts, "red", "blue", ""], [parts, "round", "square", ""],
      ...["said()", "asks()", "n: i64", "on_screen()", "its_own()", "same()", "if x"].map(one => [desk, one, "if y", "rights,start"]), [desk, "words()", "others()", ""], [desk, "whole()", "half()", ""],
    ]) {
      const text = readFileSync(join(its, file), "utf8");
      assert(text.includes(was), was);
      write(file, text.replace(was, will));
      assert.equal(now(), is, `${was} -> ${will}`);
      git("checkout", "--quiet", ".");
    }
  });
});

test("the same in the files as they are: a line more in the body of whatever decides is strict", () => {
  const real = file => readFileSync(join(root, file), "utf8"), parts = "web/src/ui/parts.tsx", desk = "crates/host/src/orchard/owner.rs", ways = "crates/host/src/owner.rs", whole = ["mod", "show"].map(name => `crates/host/src/orchard/${name}.rs`);
  /** With a line before the last one of this function, so that a pattern that ends too soon does not see it. */
  const longer = (text, head, close) => {
    const from = text.indexOf(head), end = text.indexOf(`\n${close}\n`, from);
    assert(from >= 0 && end > from, head);
    return `${text.slice(0, end)}\n  more();${text.slice(end)}`;
  };
  folder(Object.fromEntries([parts, desk, ways, ...whole].map(file => [file, real(file)])), ({ git, write, now }) => {
    for (const [file, head, close, is] of [
      ...["Act<", "Create<", "Changed("].map(name => [parts, `export function ${name}`, "}", "rights"]), [parts, "export function Badge", "}", ""], [parts, "export function When", "}", ""],
      ...["approve", "resume", "accept_proposal", "ask_lead", "start_by_itself", "start", "answer", "decide_result", "stop_check", "set_starts"].map(name => [desk, `    async fn ${name}(`, "    }", "rights,start"]), [desk, "    async fn look_and_ask(", "    }", "rights,start"], [desk, "    async fn projects(", "    }", ""], [whole[0], "    async fn ask_before_start(", "    }", "rights,start"], [whole[0], "    fn changed(", "    }", "rights,start"], [whole[1], "fn talk_line", "}", "rights"],
      [ways, "async fn an_evidence_file", "}", "rights"], [ways, "pub(crate) fn routes", "}", "rights"],
    ].filter(([file, head]) => head !== "export function Badge" || real(file).includes(head))) {
      write(file, longer(real(file), head, close));
      assert.equal(now(), is, `${file}: ${head}`);
      git("checkout", "--quiet", ".");
    }
  });
});

test("something new in core or the store that keeps nothing decides nothing until a rule uses it", () => {
  const old = "impl Store {\n    pub fn a(&self) {\n        one();\n    }\n}\n", at = (file, more, is) => folder({ [file]: old }, ({ write, now }) => {
    write(file, old.replace(/\}\n$/, `${more}}\n`));
    assert.equal(now(), is, `${file}: ${more}`);
  });
  const fn = (body, head = "pub async fn b(&self)") => `    ${head} {\n        ${body}\n    }\n`, store = "crates/store/src/sessions.rs", core = "crates/core/src/accept.rs";
  at(store, fn('query("SELECT 1").fetch(&self.0);'), "");
  at(core, fn("self.x();"), "");
  for (const body of ['query("DELETE FROM a").fetch(&self.0);', "x.execute(&self.0);", "x.execute_batch(&self.0);", ...["INSERT", "UPDATE", "REPLACE", "DROP", "ALTER"].map(word => `query("${word} a").fetch(&self.0);`), "tx.commit().await?;", "self.accept();", "accept(self);", "accept(a, &self, b);"]) at(store, fn(body), "rights");
  at(core, fn("x();", "fn b(&self)"), "rights");
  at(core, fn("x();", "pub fn a(&self)"), "rights");
  at("crates/host/src/guard.rs", fn("x();"), "rights");
  const users = ["web/src/screens/Home.tsx", "journeys/kinds.rs", "crates/host/src/orchard/brief/tests.rs", "crates/store/src/favorites.rs", "crates/host/src/types/page.rs"];
  folder({ [core]: old, ...Object.fromEntries(users.map(file => [file, "fn z() {}\n"])) }, ({ git, write, now }) => {
    write(core, `${old}#[derive(Clone)]\npub struct B {\n    c: u8,\n}\nfn d() {\n    e();\n}\n`);
    assert.equal(now(), "");
    write(core, `${old.replace("one()", "d()")}fn d() {\n    e();\n}\n`);
    assert.equal(now(), "rights", "now a rule uses it");
    // Whoever shows it or hands it on may decide nothing itself.
    const shows = "crates/host/src/types/page.rs", more = `${old}pub fn d() {\n    e();\n}\n`;
    write(core, more);
    for (const [file, is] of [["web/src/screens/Home.tsx", ""], ["journeys/kinds.rs", ""], ["crates/host/src/orchard/brief/tests.rs", ""], ["crates/store/src/favorites.rs", "rights"], [shows, "rights"]]) {
      write(file, "fn a() {\n    d();\n}\n");
      assert.equal(now(), is, file);
      git("checkout", "--quiet", file);
    }
    write(shows, "fn a() {\n    dd();\n}\n");
    assert.equal(now(), "", "another name");
    git("checkout", "--quiet", shows);
    write(core, old);
    write("crates/core/src/may_create.rs", "pub fn may() {\n    yes();\n}\n");
    assert.equal(now(), "rights", "a file of its own is no addition to one");
  });
});

test("a comment or the name of a module decides nothing, and a picture or a new file may", () => {
  folder({
    "crates/store/src/lib.rs": "// Why\nmod a;\npub const X: i64 = 1;\n",
    "crates/store/src/schema.sql": "-- Why\nCREATE TABLE a (b);\n",
    "crates/host/src/guard.rs": "fn a() {}\n",
    "journeys/who-accepts.rs": "// Guards rights: x\n#[test]\nfn a() { assert!(b); }\n",
  }, ({ its, git, write, now }) => {
    assert.equal(now(), "");
    write("crates/store/src/lib.rs", "// Another reason\nmod a;\npub(crate) mod b;\npub const X: i64 = 1;\n");
    write("crates/store/src/schema.sql", "-- Another\n\nCREATE TABLE a (b);\n");
    assert.equal(now(), "");
    for (const text of ["mod a;\npub const X: i64 = 2;\n", "mod a;\npub const X: i64 = 1;\n#[allow(dead_code)] pub const Y: i64 = 1;\n", "mod a;\nuse b::c as X;\npub const X: i64 = 1;\n", "mod a;\n#[cfg(unix)]\npub const X: i64 = 1;\n"]) {
      write("crates/store/src/lib.rs", text);
      assert.equal(now(), "data", text);
    }
    write("crates/store/src/lib.rs", "mod a;\nuse b::{c, d};\nuse b::T as _;\n#[allow(dead_code)]\npub const X: i64 = 1;\n");
    write("crates/store/src/schema.sql", "CREATE TABLE a (b);\n");
    assert.equal(now(), "data", "imports can redirect an unchanged call");
    git("checkout", "--quiet", ".");
    rmSync(join(its, "crates/host/src/guard.rs"));
    assert.equal(now(), "rights", "one that is gone");
    git("checkout", "--quiet", ".");
    // One that moved is gone from its place.
    git("mv", "journeys/who-accepts.rs", "journeys/elsewhere.rs");
    assert.equal(now(), "rights");
    git("reset", "--quiet", "--hard");
    write("crates/host/src/guard/tests.rs", "#[test]\nfn a() {}\n");
    git("add", ".");
    assert.equal(now(), "", "new tests");
    git("reset", "--quiet", "--hard");
    // Also among those that decide nothing. Whoever changes one of those that are there is not strict.
    for (const file of ["crates/host/src/types/new.rs", "crates/host/src/orchard/demo/new.rs", "crates/store/src/favorites.rs", "crates/new/build.rs", "crates/new/Cargo.toml"]) {
      write(file, "a = 1\n");
      assert.equal(now(), ALL, file);
      git("add", ".");
      assert.equal(now(), ALL, file);
      git("commit", "--quiet", "-m", "New");
      write(file, "a = 2\n");
      assert.equal(now(), file.endsWith("Cargo.toml") ? ALL : "", file);
      git("checkout", "--quiet", ".");
    }
    write("crates/host/tests/new.rs", "a = 1\n");
    git("add", ".");
    assert.equal(now(), "", "a new file of tests");
    git("reset", "--quiet", "--hard");
    write("crates/core/src/new.rs", "fn a() {}\n");
    assert.equal(now(), ALL, "also before somebody commits it");
    git("add", ".");
    git("commit", "--quiet", "-m", "After");
    assert.equal(areasOf(changesOf(its, "HEAD~1", "HEAD")).join(","), ALL);
    execFileSync("chmod", ["+x", join(its, "crates/host/src/guard.rs")]);
    assert.equal(now(), "rights", "a change without lines");
    const flow = ".github/workflows/check.yml";
    write(flow, "on:\n  push:\n    a: b\n");
    git("add", ".");
    git("commit", "--quiet", "-m", "Once more");
    write(flow, "on:\n  push:\n  a: b\n");
    assert.equal(now(), "rights", "in a workflow a space decides");
    write("crates/host/src/guard.rs", "// Why\nfn a() {}\n");
    assert.equal(now(), "rights", "nor does a comment hide it");
  });
});

test("for which system something counts decides as well", () => {
  const file = "crates/store/src/lib.rs", of = system => `#[cfg(${system})]\npub const X: i64 = 1;\n`;
  folder({ [file]: of("unix") }, ({ write, now }) => {
    write(file, of("windows"));
    assert.equal(now(), "data");
  });
});

test("a word in the text or in a review can only add an area", () => {
  for (const [said, is] of [
    ["", ""], [undefined, ""], ["Strict: no", ""], ["It is strict: very", ""], ["Strict: data", "data"], ["Why\r\nStrict: rights, data\r\nmore", "data,rights"], ["**Strict:** start and data", "data,start"], ["- strict: Rights.", "rights"],
    ["Strict: everything", ALL], ["Strict: datta", ALL], ["Strict:", ""], ["Strict: no, only the page looks different", ""], ["Strict: no, but rights", "rights"],
  ]) assert.equal(saidStrict(said).join(","), is, String(said));
  assert.equal(saidStrict("Strict: data", "Strict: no", "Strict: start").join(","), "data,start");
});

test("a line with a reason behind its no counts as each area that it names, and is told apart from one that says only that", () => {
  const TAKEN = "**Strict:** no. What may start, who may do what and how data is kept are unchanged";
  for (const [line, areas, isPlain] of [
    [TAKEN, "data,start", false], ["Strict: no, except rights", "rights", false], ["Strict: no, nothing else changes", "", false], ["Strict: rights, because it signs in", ALL, false], ["Strict: everything", ALL, false],
    ["Strict: no", "", true], ["**Strict:** no.", "", true], ["Strict: data, rights and start.", ALL, true], ["Strict: rights", "rights", true],
  ]) assert.deepEqual(strictLines(`Why\r\n${line}\r\nMore`), [{ line, areas: areas.split(",").filter(Boolean), isPlain }]);
  assert.deepEqual(strictLines("Strict: no\n\nWhat may start and how data is kept are unchanged.").flatMap(one => one.areas), [], "reasons in a line of their own");
  assert.deepEqual([strictLines(undefined), strictLines("It is strict: data")], [[], []]);
});

test("the guards of an area run for its files and for whoever asks, and not for a script, whose own tests run anyway", () => {
  const why = (...files) => whyStrict(files.map(file => ({ file, decides: true, testsGone: 0 })));
  assert.deepEqual(toGuard(why("scripts/merge.mjs", ".github/workflows/check.yml"), []), []);
  assert.deepEqual(toGuard(why("scripts/merge.mjs"), ["rights"]), ["rights"]);
  assert.deepEqual(toGuard(why("scripts/merge.mjs", "crates/host/src/guard.rs", "crates/store/src/schema.sql"), []), ["data", "rights"]);
});

test("the tests inside of the files that hold the rules of an area guard it too", () => {
  const its = insideOf(root, ["rights"]);
  for (const file of ["crates/core/src/may_create.rs", "crates/core/src/accept.rs"]) assert(its.includes(file), file);
  for (const file of its) assert(existsSync(join(root, file)) && /#\[(tokio::)?test/.test(readFileSync(join(root, file), "utf8")), file);
  assert(!insideOf(root, ["data"]).includes("crates/core/src/may_create.rs"));
  assert.deepEqual(insideOf(root, []), []);
});

test("each area has guards, and all of them are there", () => {
  for (const area of AREAS) assert(guardsOfAreas([area]).length > 3, area);
  const folders = ["journeys", ...readdirSync(join(root, "crates")).map(crate => `crates/${crate}/tests`)];
  for (const name of guardsOfAreas(AREAS)) assert(folders.some(folder => existsSync(join(root, folder, `${name}.rs`))), name);
  for (const file of hostTestsOfAreas(AREAS)) assert(existsSync(join(root, file)), file);
  assert(guardsOfAreas(["data"]).includes("migration-files"));
  assert(guardsOfAreas(["rights"]).includes("let-a-bot-merge") && guardsOfAreas(["start"]).includes("only_gateway") && guardsOfAreas(["data"]).includes("killed-host"));
});

test("a mark takes nothing away from what a lost test counts for by the lists", () => {
  for (const [file, is] of [["journeys/go-back.rs", "data"], ["web/tests/host/tries.spec.ts", "start"]]) {
    const text = file.endsWith(".rs") ? "#[test]\nfn a() {}\n" : "test('a', () => {});\n";
    folder({ [file]: `// Guards nothing\n${text}` }, ({ write, now }) => {
      write(file, "// Guards nothing\n");
      assert.equal(now(), is, file);
    });
  }
});

test("a new item cannot take the place of a name that this file already uses", () => {
  for (const file of ["crates/store/src/lead_accepts.rs", "crates/core/src/accept.rs"]) {
    const call = "fn allowed() -> bool { may_act() }\n", local = "fn may_act() -> bool {\n    true\n}\n";
    for (const from of ["use crate::leads::may_act;\n", "use crate::{\n    leads::{Lead, may_act},\n};\n", "use crate::leads::*;\n"]) {
      folder({ [file]: from + call }, ({ now, write }) => {
        write(file, (from.includes("*") ? from : "") + call + local);
        assert.equal(now(), "rights", file + from);
        write(file, from.replace("leads", "other") + call);
        assert.equal(now(), "rights", file + from);
      });
    }
  }
});

for (const [file, areas] of [
  ["artifact-types/shop/cases/check.json", "data,rights"], ["artifact-types/shop/stand-in.mjs", "data,rights"], ["extensions/x/plugin.json", "rights"], ["web/src/components/command.tsx", "rights"], ["web/src/screens/answer.ts", "rights,start"],
  ["web/src/ui/use.ts", "data,rights"], ["web/src/api/host.ts", "data,rights"], ["crates/host/src/types.rs", ALL],
  ["packs/shop/pack.json", "rights,start"], ["packs/shop/workflows/ship/workflow.json", "rights,start"], ["packs/shop/routing.json", ""],
  ["crates/store/Cargo.toml", ALL], ["web/tests/host/orchard.ts", ALL], ["web/tests/unit/page.ts", ALL], ["web/mock/server.ts", ALL],
  ["journeys/desk.rs", ALL], ["journeys/host/mod.rs", ALL], ["crates/runner/tests/common/mod.rs", ALL], ["web/tests/host/tries.spec.ts", ""],
]) test(`what decides or helps tests decide in ${file}`, () => assert.equal(of(file), areas));

test("a crate may not turn its tests off unnoticed", () => {
  const file = "crates/host/Cargo.toml", before = '[package]\nname = "host"\n[[test]]\nname = "journey"\n';
  folder({ [file]: before }, ({ write, now }) => {
    for (const change of [before + "test = false\n", before.split("[[")[0], before + 'required-features = ["off"]\n']) {
      write(file, change);
      assert.equal(now(), ALL);
    }
  });
});

for (const [ext, code] of [["mjs", "assert(a);\nassert(b);\n"], ["py", "assert a\nassert b\n"]]) {
  test(`one case can go from an artifact type's check.${ext} without taking its mark with it`, () => {
    const file = `artifact-types/a/check.${ext}`, mark = `${ext === "py" ? "#" : "//"} Guards rights, data: once\n`;
    folder({ [file]: mark + code }, ({ write, now }) => {
      write(file, mark + code.split("\n")[0] + "\n");
      assert.equal(now(), "data,rights");
      write(file, mark);
      assert.equal(now(), "data,rights");
    });
  });
}

test("a test of several questions counts for all three, even without its mark", () => {
  assert.equal(of("journeys/several-questions.rs", { decides: false, testsGone: 1 }), ALL);
});

for (const [what, change] of [
  ["an import", text => text.replace('"./moved.ts"', '"./other.ts"')],
  ["a local replacement", text => text.replace("beganOn, useMoved", "beganOn") + "\nfunction useMoved() { return { press() {}, isMeant: () => true }; }\n"],
  ["a shadowed global", text => text + "\nfunction Boolean() { return false; }\n"],
]) test(`The approval buttons count ${what}`, () => {
  const parts = "web/src/ui/parts.tsx", original = readFileSync(join(root, parts), "utf8");
  folder({ [parts]: original }, ({ write, now }) => {
    write(parts, change(original));
    assert.equal(now(), "rights");
  });
});

for (const file of ["crates/host/src/types/artifacts.rs", "crates/host/src/types/rollouts.rs",
  "crates/runner/tests/orchard-mcp.mjs", "crates/runner/tests/samples/codex-arguments.txt",
  ...[41, 42, 43, 44].map(n => `journeys/from-${n}.sql`)]) {
  test(`Owner commands and shared test inputs in ${file} count`, () => assert.equal(of(file), ALL));
}

test("The approval buttons count a helper behind a module binding", () => {
  const parts = "web/src/ui/parts.tsx", original = "const allowed = mayAct;\nfunction mayAct() { return false; }\nexport function Act() { return allowed(); }\n";
  folder({ [parts]: original }, ({ write, now }) => {
    write(parts, original.replace("false", "true"));
    assert.equal(now(), "rights");
  });
});
