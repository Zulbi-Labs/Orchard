// Which tests are new or changed, so that `check.mjs` runs them several times. One that fails now and then is found
// where somebody still knows why it is as it is.
//
// A test counts if something in its file that decides how it runs is different: its own lines, a loop or a group around
// it, a function or a value that it names, or what stands there for all tests of the file. Comments and imports between
// the tests do not. Inside of one every line counts, because a program in another language can stand there. One that only
// moved, also to another file, is as it was.
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { hasTest, inside } from "./on-a-mac.mjs";
import { modulesOf, TEST } from "./rust-files.mjs";

const git = (root, ...args) => execFileSync("git", args, { cwd: root, encoding: "utf8", maxBuffer: 1 << 28, stdio: ["ignore", "pipe", "pipe"] });
/** What does not change is asked once, because a joint commit has dozens of heads and hundreds of files. */
const known = new Map();
const once = (key, ask) => known.get(key) ?? known.set(key, ask()).get(key);
/** The ID of what stands in each file of a commit, which has to be its whole ID. */
const treeOf = (root, commit) => once(commit, () => new Map(git(root, "ls-tree", "-r", "-z", commit).split("\0").filter(Boolean).map(line => [line.slice(line.indexOf("\t") + 1), line.split(/[ \t]/)[2]])));
/** What stood in a file at these commits, each text once. */
const textsAt = (root, commits, file) => [...new Set(commits.map(commit => treeOf(root, commit).get(file)).filter(Boolean))].map(id => once(id, () => git(root, "cat-file", "blob", id)));

const PAGE_TEST = /^(\s*)test(\.(only|fixme|fail|slow))?\((?!\))/;
const FUNCTION = /^(\s*)(?:pub(?:\([^)]*\))? )?(?:async )?fn (\w+)/;

const RUST_TEXT = /\/\/.*|\/\*[\s\S]*?\*\/|'(?:\\[^\n]+?|[^'\\])'|(?<!\w)b?r(#*)"[\s\S]*?"\1|"(?:\\[\s\S]|[^"\\])*"/g;
const CODE = /\/\/.*|\/\*[\s\S]*?\*\/|"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*'|(?<=(?:^|[(,=:[!&|?{};>]|\breturn)\s*)\/(?:\\.|\[(?:\\.|[^\]\\\n])*\]|[^/\\\n[])+\/|[`{}]/g;
const TEMPLATE = /\\[\s\S]|`|\$\{/g;

/** Where the texts of a file stand that can go over several lines, from the first quote to the last. */
function* textsIn(file, text) {
  if (file.endsWith(".rs")) {
    for (const { 0: found, index } of text.matchAll(RUST_TEXT)) if (/^b?r?#*"/.test(found)) yield [index, index + found.length];
    return;
  }
  // A template can have code inside, and that another template.
  const open = [];
  for (let at = 0, begin; ;) {
    const next = open.at(-1) === "`" ? TEMPLATE : CODE;
    next.lastIndex = at;
    const [found] = next.exec(text) ?? [];
    if (found === undefined) return;
    at = next.lastIndex;
    if (next === CODE && found === "}") open.pop();
    else if (next === TEMPLATE && found === "`") {
      open.pop();
      if (!open.includes("`")) yield [begin, at];
    } else if (found === "`" || found === "{" || found === "${") {
      if (found === "`" && !open.includes("`")) begin = at;
      open.push(found);
    }
  }
}

const DEEP = " ".repeat(1000) + "text";
/** The lines of a file, where one that begins inside a text stands deeper than all code. It can look like anything, such as the end of the test that it belongs to. */
const linesOf = (file, text) => once(`${file} ${text}`, () => {
  const lines = text.split("\n"), begins = [0];
  for (const line of lines) begins.push(begins.at(-1) + line.length + 1);
  let at = 0;
  for (const [from, to] of textsIn(file, text)) {
    while (begins[at] <= from) at++;
    for (; begins[at] < to; at++) lines[at] = DEEP;
  }
  return lines;
});

const indentOf = line => /^\s*/.exec(line)[0].length;
/** The last line of what begins at this one: all that stands deeper, and the bracket that closes it. */
function endOf(lines, at) {
  const indent = indentOf(lines[at]);
  let to = at;
  while (to < lines.length - 1 && (lines[to + 1].trim() === "" || indentOf(lines[to + 1]) > indent)) to++;
  if (to > at && /^\s*[)\]}]/.test(lines[to + 1] ?? "") && indentOf(lines[to + 1]) === indent) return to + 1;
  while (lines[to].trim() === "") to--;
  return to;
}

/** Each test with its first and last line. One ends at the next line that stands no deeper, as both formatters write it. */
function testsIn(file, text) {
  const lines = linesOf(file, text), found = [];
  lines.forEach((line, at) => {
    const [, indent, name] = (file.endsWith(".rs") ? FUNCTION : PAGE_TEST).exec(line) ?? [];
    if (indent === undefined) return;
    let from = at;
    if (file.endsWith(".rs")) {
      while (/^\s*(#\[|\/\/)/.test(lines[from - 1] ?? "")) from--;
      if (!TEST.test(lines.slice(from, at).join("\n"))) return;
    }
    found.push({ from, to: endOf(lines, at), line: at + 1, name });
  });
  return found;
}

/** Only tests compile what stands behind this, also if it asks for a system too. */
const OF_TESTS = String.raw`cfg\((?:test|all\((?![^\]]*not\(test)[^\]]*\btest\b[^\]]*\))\)`;
const FOR_TESTS = new RegExp(String.raw`^#\[${OF_TESTS}\]$`);
const TEST_GATE = new RegExp(OF_TESTS);
const TEST_MODULE = new RegExp(String.raw`^#\[${OF_TESTS}\]\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))? )?mod \w+ \{`, "m");

const NAMED = { rs: /^(\s*)(?:pub(?:\([^)]*\))? )?(?:(?:const )?(?:async )?fn|const|static) (\w+)/, ts: /^()(?:export )?(?:(?:async )?function\*?|const|let) (\w+)/ };
/** Whether a declaration of the page has more than its first name: a comma that stands in no text and no bracket. */
function hasMore(file, said) {
  let code = said;
  for (const [from, to] of [...textsIn(file, said)].reverse()) code = code.slice(0, from) + code.slice(to);
  code = code.replace(CODE, found => found.length > 1 ? " " : found);
  for (let before; before !== code;) [before, code] = [code, code.replace(/\([^()]*\)|\[[^[\]]*\]|\{[^{}]*\}|(?<=\w)<[^<>]*>/g, " ")];
  return code.includes(",");
}

/** The lines around this one that open a block it stands in, such as a loop or a group of tests. */
function above(lines, at) {
  const found = [];
  for (let depth = indentOf(lines[at]), up = at - 1; up >= 0 && depth > 0; up--) {
    if (lines[up].trim() === "" || indentOf(lines[up]) >= depth) continue;
    depth = indentOf(lines[up]);
    found.push(up);
  }
  return found;
}

/** The functions and values of a file that its tests can name. One with a second name is none, because each of them would need the rest. What stands in a type or a block of Rust is none, because it can be used without its name. */
function namesIn(file, lines, written) {
  const isRust = file.endsWith(".rs"), found = [];
  lines.forEach((line, at) => {
    const [, , name] = NAMED[isRust ? "rs" : "ts"].exec(line) ?? [];
    if (name === undefined || above(lines, at).some(up => !/^\s*(pub(\([^)]*\))? )?mod \w+ \{$/.test(lines[up]))) return;
    const to = endOf(lines, at);
    if (isRust || !hasMore(file, written.slice(at, to + 1).join("\n"))) found.push({ from: at, to, name });
  });
  return found;
}

/** The lines between the tests that say nothing about how one runs. An import of the page stands above all else, because further down it can be text. */
function quietIn(file, lines) {
  const quiet = new Set(), IMPORT = file.endsWith(".rs") ? /^\s*(pub(\([^)]*\))? )?use [\w:{]/ : /^import\b[^(]/;
  let isImport = false, isAbove = true;
  lines.forEach((line, at) => {
    isImport ||= isAbove && IMPORT.test(line);
    if (isImport || /^\s*(\/\/.*)?$/.test(line)) quiet.add(at);
    else if (!file.endsWith(".rs")) isAbove = false;
    if (/;\s*(\/\/.*)?$/.test(line)) isImport = false;
  });
  return quiet;
}

/**
 * Each test with all in its file that decides how it runs: its own lines, the loops and groups around it, the functions
 * and values that it names, also through another one, and what stands there for all of them, such as a `beforeEach`.
 * `from` is where the tests of the file begin. Above it only a function or value counts that is marked as theirs.
 */
function bodiesIn(file, text, from) {
  const lines = linesOf(file, text), written = text.split("\n"), quiet = quietIn(file, lines), start = from(text), covered = new Set();
  const tests = testsIn(file, text), named = namesIn(file, lines, written).filter(one => (one.from >= start || FOR_TESTS.test(lines[one.from - 1])) && !tests.some(test => test.from <= one.from && one.from <= test.to));
  const cover = (from, to) => { for (let at = from; at <= to; at++) covered.add(at); };
  // How deep a line stands counts too, from the first one on, because it is what a program of Python does. In a text all does.
  const said = (from, to) => written.slice(from, to + 1).flatMap((line, at) => lines[from + at] === DEEP ? [line] : line.trim() === "" ? [] : [`${indentOf(line) - indentOf(written[from])} ${line.trimStart()}`]).join("\n");
  for (const { from, to } of [...tests, ...named]) cover(from, to);
  const around = tests.map(one => above(lines, one.line - 1));
  for (const at of around.flat()) cover(at, at);
  const forAll = written.filter((_, at) => !(at < start || covered.has(at) || quiet.has(at) || /^\s*[)\]}]+[;,]?$/.test(lines[at]))).join("\n");
  return tests.map((one, at) => {
    const parts = [said(one.from, one.to), ...around[at].map(line => said(line, line)), forAll], used = new Set();
    // The list grows on the way, so it also has what those name.
    for (const part of parts) {
      for (const other of named) {
        if (used.has(other) || !new RegExp(`(?<![\\w$])${other.name.replaceAll("$", "\\$")}(?![\\w$])`).test(part)) continue;
        used.add(other);
        parts.push(said(other.from, other.to));
      }
    }
    return { ...one, call: written[one.line - 1].trim(), own: parts[0], body: parts.join("\n\n") };
  });
}

/** The other files of the same kind that are not at one of these commits as they are here, with what stood there. A test can come from there. */
const othersAt = (root, commits, file, at) => once(`${at} ${commits} ${file}`, () => {
  const here = treeOf(root, at ?? git(root, "rev-parse", "HEAD").trim()), end = /\.(rs|spec\.ts)$/.exec(file)?.[0];
  return end ? [...new Set(commits.flatMap(commit => [...treeOf(root, commit)].filter(([name, id]) => name !== file && name.endsWith(end) && here.get(name) !== id).map(([name, id]) => `${id} ${name}`)))]
    .map(one => ({ name: one.slice(one.indexOf(" ") + 1), text: once(one.split(" ")[0], () => git(root, "cat-file", "blob", one.split(" ")[0])) })) : [];
});

/**
 * What a test uses from other files, as it is written there. In a page test each name with the file it comes from. In
 * Rust the whole of each `use` that has one of its names, or can have it. A trait works without being named. Nothing if another place would change what it means.
 */
function importsOf(file, text, body) {
  const isRust = file.endsWith(".rs"), uses = name => new RegExp(`(?<![\\w$])${name.replaceAll("$", "\\$")}(?![\\w$])`).test(body);
  if (!isRust) {
    return [...text.replaceAll(/\/\/.*|\/\*[\s\S]*?\*\//g, "").matchAll(/^import\b(?:([^"';]*?)\bfrom)?\s*(["'][^"']+["'])/gm)].flatMap(([, names, from]) => names === undefined ? [from]
      : names.replaceAll(/[{}]/g, ",").split(",").map(name => name.trim().replaceAll(/\s+/g, " ")).filter(name => name && uses(name.split(" ").at(-1))).map(name => `${name} ${from}`)).sort();
  }
  const all = [...text.matchAll(/^\s*(?:pub(?:\([^)]*\))? )?(use [^;]+;)/gm)].map(([, one]) => one.replaceAll(/\s+/g, " ")).filter(one => one.includes("*") || one.match(/\w+/g).slice(1).some(name => uses(name) || /^[A-Z_]/.test(name)));
  return [body, ...all].some(one => /\b(self|super|crate)::/.test(one)) ? undefined : [...new Set(all)].sort();
}

/** Why a test counts as changed, in the order in which they are worth a repeat: it is new, its own lines differ, or only what it uses in its file. */
const HOWS = ["new", "own", "around"];
/**
 * The tests of a file that stand there in another way than at each of these commits, and whether these are all of it.
 * One that is as it was at one of them ran there, also if it stood in another file.
 */
function changedIn(root, commits, file, from = () => 0, at) {
  const read = name => at ? textsAt(root, [at], name)[0] : existsSync(join(root, name)) ? readFileSync(join(root, name), "utf8") : undefined;
  const text = read(file), old = textsAt(root, commits, file);
  if (old.includes(text)) return { isAll: false, tests: [] };
  const before = old.flatMap(text => bodiesIn(file, text, from)), known = new Set(before.map(one => one.body));
  const has = (text, { call, body }) => text.includes(call) && bodiesIn(file, text, from).some(one => one.body === body);
  // One that still stands at its old place is a copy, and so new. In another folder the same words can name something else.
  const isMoved = one => othersAt(root, commits, file, at).some(other => dirname(other.name) === dirname(file) && has(other.text, one)
    && !has(read(other.name) ?? "", one)
    && importsOf(file, text, one.body) !== undefined && String(importsOf(file, text, one.body)) === String(importsOf(file, other.text, one.body)));
  const all = bodiesIn(file, text, from), tests = all.filter(one => !known.has(one.body)).flatMap((one) => {
    const same = before.filter(({ call }) => call === one.call);
    if (same.length === 0 && isMoved(one)) return [];
    return [{ ...one, how: same.length === 0 ? "new" : same.some(({ own }) => own === one.own) ? "around" : "own" }];
  });
  // All of a program of Rust has the tests of its other files too, so one alone keeps its name there.
  return { isAll: tests.length === all.length && (all.length !== 1 || !file.endsWith(".rs")), tests };
}

const rustStart = (file, isOnlyTests) => text => {
  const at = TEST_MODULE.exec(text)?.index;
  // Without such a module they stand at the end of the file.
  return isOnlyTests ? 0 : at === undefined ? testsIn(file, text)[0]?.from ?? Infinity : text.slice(0, at).split("\n").length - 1;
};

/** The tests of Rust in a file that differ from each of these commits: `place` is what `rust-tests.mjs --only` needs, and all of a module has one of its own without `isEach`. */
function changedInRust(root, packages, commits, file, isEach) {
  if (!file.endsWith(".rs") || !existsSync(join(root, file))) return [];
  const text = readFileSync(join(root, file), "utf8");
  if (!TEST.test(text)) return [];
  return packages.flatMap(one => one.targets).filter(hasTest).flatMap((target) => {
    const place = modulesOf(root, target.src_path).get(file);
    if (!place) return [];
    const isOnlyTests = target.kind[0] === "test" || TEST_GATE.test(place.gates);
    const source = relative(root, target.src_path), module = place.module && place.module + "::";
    const changed = changedIn(root, commits, file, rustStart(file, isOnlyTests));
    if (changed.isAll && !isEach) return [{ place: `${source} ${module}*` }];
    const lines = text.split("\n");
    return changed.tests.map(({ line, name, how }) => ({ how, place: `${source} ${module}${inside(text, lines.slice(0, line - 1).join("\n").length + (line > 1 ? 1 : 0))}${name}` }));
  });
}

/** The same for Playwright, as places in a file of web/tests. */
function changedInPage(root, commits, file, isEach) {
  if (!/^web\/tests\/.*\.spec\.ts$/.test(file) || !existsSync(join(root, file))) return [];
  const changed = changedIn(root, commits, file), place = file.slice("web/".length);
  return changed.isAll && !isEach ? [{ place }] : changed.tests.map(({ line, how }) => ({ how, place: `${place}:${line}` }));
}
const places = some => some.map(one => one.place);
export const changedRustTests = (root, packages, commits, file) => places(changedInRust(root, packages, commits, file));
export const changedPageTests = (root, commits, file) => places(changedInPage(root, commits, file));

/** Each changed test of a file by itself, those first that are likeliest to fail now and then. One of a loop stands for all of it. */
export const eachChanged = (root, packages, commits, file) => [...changedInRust(root, packages, commits, file, true), ...changedInPage(root, commits, file, true)].toSorted(byHow);
/** The place in this order. What stands for a whole file comes last. */
export const worth = ({ how }) => how ? HOWS.indexOf(how) : HOWS.length;
export const byHow = (a, b) => worth(a) - worth(b);

/** So many tests that no pull request ran several times itself does a joint check repeat, which takes it some five minutes. */
export const MOST_REPEATED = 40;
/**
 * What a joint check repeats: each test that only the joining made what it is, and `MOST_REPEATED` of those that a pull
 * request brings without a good check of its own, in the order of `HOWS`. `proven` has the heads that had one. `missed`
 * names the tests of a file that nobody has repeated, and the whole file if that can have more than anybody can read here.
 */
export function repeatsOfJoining(root, packages, since, proven, files) {
  const heads = joinedHeads(root, since), good = heads.filter(head => proven.includes(head));
  const some = differFrom(root, [since, ...good], files).map((file) => {
    const all = eachChanged(root, packages, [since, ...good], file), joined = new Set(places(eachChanged(root, packages, [since, ...heads], file)));
    return { file, all, joined, more: all.filter(({ place }) => !joined.has(place)) };
  });
  // Of a small file rather all than one of each large one.
  const chosen = new Set(places(some.toSorted((a, b) => a.more.length - b.more.length).flatMap(one => one.more).toSorted(byHow).slice(0, MOST_REPEATED)));
  return some.map(({ file, all, joined, more }) => {
    const missed = places(more).filter(place => !chosen.has(place)), its = places(all).filter(place => joined.has(place) || chosen.has(place));
    const isRust = file.endsWith(".rs");
    // Its shorter name also has the tests that nobody can read here, such as those of a macro.
    const whole = isRust ? changedRustTests(root, packages, [since, ...good], file) : changedPageTests(root, [since, ...good], file), runs = missed.length > 0 ? its : whole;
    if (missed.length > 0) missed.push(...whole.filter(place => !places(all).includes(place)));
    return { file, rust: isRust ? runs : [], page: isRust ? [] : runs, missed };
  }).filter(({ rust, page, missed }) => rust.length + page.length + missed.length > 0);
}

/** The name that the tests of a part of the page have, such as hand-over.spec.ts for HandOver.tsx. */
const nameOfPage = (file) => {
  const name = /^web\/src\/.*?([A-Z]\w*)\.tsx$/.exec(file)?.[1];
  return name && name.replaceAll(/(?<!^)([A-Z])/g, "-$1").toLowerCase() + ".spec.ts";
};
/** The page tests with the name of a changed part of the page. */
export const testsOfPages = (root, files) => [...new Set(files.map(nameOfPage).filter(Boolean).map(name => join("web/tests/browser", name)))]
  .filter(file => existsSync(join(root, file)));

/** Follow the worker's module gates in the proposed tree. Outside known product modules, count helpers from the first line. */
function testOnlyAt(root, commit, file) {
  const src = /^crates\/[^/]+\/src\//.exec(file)?.[0];
  if (!src) return true;
  const tree = treeOf(root, commit);
  const sources = [...tree.keys()].filter(name => name.startsWith(src) && /^(lib|main|bin\/[^/]+(\/main)?)\.rs$/.test(name.slice(src.length)));
  const places = sources.map(source => once(`${commit} modules ${source}`, () => modulesOf(".", source, {
    exists: name => tree.has(name), read: name => textsAt(root, [commit], name)[0],
  })).get(file)).filter(Boolean);
  return !places.length || places.some(place => TEST_GATE.test(place.gates));
}

/** The judge reads blobs at the two pinned commits, without running Cargo or checking out the proposed code. */
export function repeatsAt(root, base, commit) {
  const before = treeOf(root, base), here = treeOf(root, commit), changed = new Set();
  const files = [...new Set([...before.keys(), ...here.keys()])].filter(file => before.get(file) !== here.get(file));
  for (const file of files) {
    if (!here.has(file)) continue;
    const page = /^web\/tests\/(browser|host|panel)\/.*\.spec\.ts$/.exec(file)?.[1];
    if (!page && (!/^(journeys|crates)\/.*\.rs$/.test(file) || !TEST.test(textsAt(root, [commit], file)[0]))) continue;
    const from = page ? undefined : rustStart(file, testOnlyAt(root, commit, file));
    const { tests, isAll } = changedIn(root, [base], file, from, commit);
    if (isAll || tests.length) changed.add(page ?? "rust");
  }
  const nearby = files.map(nameOfPage).some(name => name && here.has("web/tests/browser/" + name));
  return { changed: [...changed].sort(), nearby };
}

/** The merges into this branch since `since`, by the head that each brought: the pull requests of a joint commit. */
const joinedHeads = (root, since) => git(root, "log", "--first-parent", "--merges", "--format=%P", `${since}..HEAD`).split("\n").filter(Boolean).map(line => line.split(" ")[1]);

/** Which of these files is at none of these commits as it is here. The tests of the others ran there. */
function differFrom(root, commits, files) {
  const trees = commits.map(commit => treeOf(root, commit)), here = treeOf(root, git(root, "rev-parse", "HEAD").trim());
  return files.filter(file => !here.has(file) || !trees.some(tree => tree.get(file) === here.get(file)));
}
