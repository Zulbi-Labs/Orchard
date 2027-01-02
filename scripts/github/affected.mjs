// Select entire jobs. Keep the same full-suite commands, test discovery and sharding inside each one.
import { execFileSync } from "node:child_process";
import { needsAMac } from "../on-a-mac.mjs";
import { GROUP } from "../places.mjs";
import { AREAS, changesOf, toGuard, whyStrict } from "../strict.mjs";
import { whatToCheck } from "../what-to-check.mjs";

const matrix = Object.entries(GROUP).flatMap(([kind, n]) => Array.from({ length: n }, (_, i) => kind + ":" + (i + 1) + "/" + n));
export const linux = ["Build", "lint", "small", "service", "plugins", ...matrix];
const kindOfJob = name => name.split(":")[0].toLowerCase();
const known = /^(?:docs\/[\w./-]+\.md|(?:README|CONTRIBUTING|SECURITY)\.md|web\/(?:src\/[\w/-]+\.(?:tsx?|css)|tests\/(?:browser|panel|host|unit)\/[\w/-]+\.(?:spec|test)\.tsx?)|(?:crates\/[\w-]+\/(?:src|tests)|journeys)\/[\w/-]+\.rs)$/;

export function affected(files, scope, unsafe = false) {
  const need = whatToCheck(files, {});
  const mac = unsafe || need.unknown.length > 0 || scope.includes("start") || scope.includes("mac") || files.some(file => /^web\/playwright.*config\.ts$/.test(file));
  const full = unsafe ? "deleted or changed mode" : scope.some(area => area !== "mac") ? "strict"
    : !files.length || need.unknown.length || files.some(file => !known.test(file)) ? "uncertain coverage" : null;
  // Keep whole jobs. In particular one Rust crate brings all consumers and all real Host tests.
  const kinds = new Set(["lint", "small"]);
  if (need.contracts) kinds.add("plugins");
  if (need.rust.length || need.page) for (const kind of ["Build", "rust", "service", "host"]) kinds.add(kind);
  if (need.browser.includes("host")) for (const kind of ["Build", "host"]) kinds.add(kind);
  if (need.browser.some(name => name !== "host")) kinds.add("pages");
  const run = linux.filter(name => full || kinds.has(name.split(":")[0]));
  const profile = run.length === linux.length ? "all" : [...kinds].map(kindOfJob).sort().join(",");
  return { profile, full, run, skip: linux.filter(name => !run.includes(name)), mac };
}

const git = (...args) => execFileSync("git", args, { encoding: "utf8", maxBuffer: 1 << 28, stdio: ["ignore", "pipe", "pipe"] });
export function selection({ judge, links }, scope) {
  const files = new Set(), strict = new Set(scope);
  let unsafe = false;
  // Include even the inputs undone by a later link, as well as the combined delta.
  for (const [i, { commit }] of links.entries()) {
    const before = links[i - 1]?.commit ?? judge;
    const changes = git("diff", "--raw", "--no-renames", "-z", before, commit).split("\0");
    for (let at = 0; at < changes.length - 1; at += 2) {
      if (!/^:(000000|100644) 100644 \w+ \w+ [AM]$/.test(changes[at])) unsafe = true;
      const file = changes[at + 1];
      files.add(file);
      if (/\.(?:rs|[cm]?js|tsx?|py|sh)$/.test(file)) {
        const texts = [before, commit].map(rev => {
          try { return git("show", rev + ":" + file); } catch { return ""; }
        });
        if (needsAMac(process.cwd(), [], file, texts)) strict.add("mac");
      }
    }
  }
  const why = whyStrict(changesOf(process.cwd(), judge, links.at(-1).commit));
  for (const area of AREAS) if (why[area].length) strict.add(area);
  const plan = affected([...files], [...strict], unsafe);
  return { ...plan, scope: [...strict], guards: toGuard(why, []) };
}
