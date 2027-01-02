// Which file of Rust belongs to which program of tests, and what cargo calls the tests in it.
import { existsSync, readFileSync } from "node:fs";
import { basename, dirname, join, relative } from "node:path";

/** `mod name;` with the attributes above it. Those with a body stand in the same file. */
const MOD = /^[ \t]*((?:#\[(?:"(?:[^"\\\n]|\\.)*"|[^"\]])*\]\s*|\/\/[^\n]*\n\s*|\/\*(?:[^*]|\*(?!\/))*\*\/\s*)*)(?:pub(?:\([^)]*\))? )?mod (?:r#)?(\w+);/gm;

/** What stands at the top about whether the whole file is compiled. */
export const topOf = (text) => text.match(/^#!\[\s*cfg\([^\]]*\]/gm)?.join("\n") ?? "";

/**
 * Each file that a program or library is made of, by its path from `root`. `module` is its place, such as
 * `orchard::brief`, `chain` has the files from the first one down to it, and `gates` the attributes on that way.
 */
export function modulesOf(root, start, { exists = existsSync, read = readFileSync } = {}) {
  const files = new Map();
  const add = (path, module, folder, chain, gates) => {
    const name = relative(root, path);
    if (files.has(name) || !exists(path)) return;
    chain = [...chain, name];
    files.set(name, { module, chain, gates });
    const text = read(path, "utf8"), top = topOf(text);
    for (const [, all, child] of text.matchAll(MOD)) {
      const above = all.replaceAll(/("(?:[^"\\]|\\[^])*")|\/\/.*|\/\*(?:[^*]|\*(?!\/))*\*\//g, "$1");
      const given = /#\[path = "([^"]+)"\]/.exec(above)?.[1];
      const places = given ? [join(dirname(path), given)] : [join(folder, child + ".rs"), join(folder, child, "mod.rs")];
      const found = places.find(place => exists(place));
      // Inside a module with a body, a path counts from another folder. Unseen, a test of it would be left out.
      if (!found && given) throw new Error(`${name} has a module at ${given}, and scripts/rust-files.mjs finds no such file.`);
      if (!found) continue;
      // Only a crate's first file and `mod.rs` have their modules beside them.
      const own = given || basename(found) === "mod.rs" ? dirname(found) : join(folder, child);
      add(found, module ? `${module}::${child}` : child, own, chain, `${gates}${top && top + "\n"}${above}`);
    }
  };
  add(start, "", dirname(start), [], "");
  return files;
}

/** The same files, each only with its module. */
export const filesOf = (root, start) => new Map([...modulesOf(root, start)].map(([name, { module }]) => [name, module]));

/** The programs of a crate that a changed file is part of, each with its module there. */
export const partOf = (root, packages, file) => packages.flatMap(({ name, targets }) => targets.flatMap((target) => {
  const module = filesOf(root, target.src_path).get(file);
  return module === undefined ? [] : [{ crate: name, kind: target.kind[0], target: target.name, module }];
}));

export const TEST = /^\s*#\[(tokio::)?test\b/m;

/** The programs of tests that a changed file is part of, by name. None if it is also in a library, whose tests use it then. */
export function testsWith(root, packages, file) {
  const parts = partOf(root, packages, file);
  return parts.every(one => one.kind === "test") ? parts.map(({ crate, target }) => ({ crate, target })) : [];
}
