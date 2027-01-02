// The few commands that say soonest whether a change is right. `what-to-check.mjs` has all that it can break.
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { join, relative } from "node:path";
import { EVERY_KIND, hostSource, pageSource } from "./what-to-check.mjs";
import { filesOf, partOf, TEST } from "./rust-files.mjs";

/** All of the workspace, so that each command takes the same builds of what they depend on. */
const lint = (...what) => ["cargo", "clippy", "--locked", "--workspace", "--all-features", ...what, "--", "-D", "warnings", "-F", "unsafe-code"];

const called = (target, module) => [target, module].filter(Boolean).join(" ");
const testing = (which, module) => ["cargo", "test", "--locked", ...which, "--all-features", ...(module ? [module + "::"] : [])];

/** The functions that stand around the lines which changed since `since`. */
export function touched(root, since, file) {
  if (!existsSync(join(root, file))) return [];
  const lines = readFileSync(join(root, file), "utf8").split("\n"), names = new Set();
  const diff = execFileSync("git", ["diff", "--unified=0", since, "--", file], { cwd: root, encoding: "utf8", maxBuffer: 1 << 28 });
  for (const [, from, count = "1"] of diff.matchAll(/^@@ -\S+ \+(\d+)(?:,(\d+))? @@/gm)) {
    for (let at = Number(from) + Number(count) - 1, inside = false; at >= 1 && !inside; at--) {
      const name = /^\s*(?:pub(?:\([^)]*\))? )?(?:const )?(?:async )?fn (\w+)/.exec(lines[at - 1])?.[1];
      if (name) names.add(name);
      inside = name !== undefined && at <= Number(from);
    }
  }
  return [...names];
}

/** `untested` has the files for which no test runs, at most their types. `namesIn` gives the functions that changed in one. */
export function nearest(root, packages, files, namesIn = () => []) {
  const steps = new Map(), tested = new Set();
  let file;
  /** `only` is what rust-tests.mjs calls these tests. */
  const add = (name, command, only) => {
    steps.set(name, { name, command, ...(only && { only }) });
    if (!name.startsWith("Types: ")) tested.add(file);
  };
  const node = (...args) => [process.execPath, ...args];
  const text = file => existsSync(join(root, file)) ? readFileSync(join(root, file), "utf8") : "";
  const chosen = (kind, name, module) => {
    const { src_path } = packages.flatMap(one => one.targets).find(one => one.kind[0] === kind && one.name === name);
    return `${relative(root, src_path)}${module ? ` ${module}::*` : ""}`;
  };
  const libraries = new Set(), programs = new Set();

  /** The file of tests that calls these most often. More of them take minutes. Those of the Host only speak HTTP to it. */
  const callers = calls => packages.flatMap(one => one.targets).filter(one => one.kind[0] === "test")
    .flatMap(({ name, src_path }) => [...filesOf(root, src_path)].map(([file, module]) => ({ target: name, module, said: text(file) })))
    .filter(one => TEST.test(one.said)).map(one => ({ ...one, count: one.said.match(calls)?.length ?? 0 }))
    .filter(one => one.count > 0).sort((a, b) => b.count - a.count).slice(0, 1);

  for (file of files) {
    if (hostSource(file)) {
      const name = "review_requests::repair::tests::every_use_of_a_repair_names_its_authority";
      add("Tests: " + name, ["cargo", "test", "--locked", "-p", "orchard-store", "--lib", name, "--", "--exact"], "crates/store/src/lib.rs " + name);
    }
    if (pageSource(file)) add("Types: the page", node("web/scripts/typecheck.mjs"));
    const parts = /^(crates|journeys)\/.*\.rs$/.test(file) ? partOf(root, packages, file) : [];
    const tests = parts.filter(one => one.kind === "test");
    if (parts.length > 0) {
      if (tests.length < parts.length) libraries.add(file);
      for (const { target } of tests) programs.add(target);
      if (!TEST.test(text(file))) {
        const names = tests.length === parts.length ? [] : namesIn(file);
        const calls = names.length > 0 && new RegExp(`\\b(${names.join("|")})\\(`, "g");
        for (const { target, module, count } of calls ? callers(calls) : []) {
          add(`Tests: ${called(target, module)}, which calls ${names.join(" or ")} ${count} times`, testing(["--workspace", "--test", target], module), chosen("test", target, module));
        }
        continue;
      }
      for (const { crate, kind, target, module } of parts) {
        const which = kind === "test" ? ["--workspace", "--test", target] : ["-p", crate, ...(kind === "lib" ? ["--lib"] : ["--bin", target])];
        add(`Tests: ${called(target, module)}`, testing(which, module), chosen(kind, target, module));
      }
    } else if (/^crates\/.*\.(sql|toml|json)$/.test(file)) {
      libraries.add(file);
    } else if (/^web\/tests\/unit\/.*\.test\.ts$/.test(file) && text(file)) {
      add("Types: the page", node("web/scripts/typecheck.mjs"));
      add(`Tests: ${file}`, node("--import", "./web/scripts/contract.ts", "--test", "--test-reporter", "dot", file));
    } else if (/^web\/(src|components|mock|tests|scripts)\/|^web\/[^/]+\.ts$/.test(file)) {
      add("Types: the page", node("web/scripts/typecheck.mjs"));
      if (/^web\/(src|mock|scripts)\//.test(file)) add("Tests: the page's unit tests", node("--import", "./web/scripts/contract.ts", "--test", "--test-reporter", "dot", "web/tests/unit/*.test.ts"));
    } else if (/^artifact-types\/([^/]+)\//.test(file) && EVERY_KIND.includes(file.split("/")[1])) {
      add(`Tests: the artifact type ${file.split("/")[1]}`, node(`artifact-types/${file.split("/")[1]}/check.mjs`));
    } else if (/^scripts\/[\w-]+?(\.test)?\.mjs$/.test(file) && text(file.replace(/(\.test)?\.mjs$/, ".test.mjs"))) {
      const test = file.replace(/(\.test)?\.mjs$/, ".test.mjs");
      add(`Tests: ${test}`, node("--test", test));
    } else if (file.endsWith(".md") || file === "scripts/what-to-check.mjs") {
      add("Repository", node("scripts/check-repo.mjs"));
    }
  }
  const types = [
    // Also those that use them, because that is where a changed type is missed.
    ...(libraries.size > 0 ? [{ name: "Types: libraries and programs", command: lint("--lib", "--bins") }] : []),
    ...(programs.size > 0 ? [{ name: `Types: ${[...programs].join(", ")}`, command: lint(...[...programs].flatMap(name => ["--test", name])) }] : []),
  ];
  return { steps: [...types, ...steps.values()], untested: files.filter(file => !tested.has(file)) };
}
