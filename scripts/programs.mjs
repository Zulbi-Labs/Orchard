// The two lines beside a program's Guards mark choose when it runs. The Guards mark itself
// still decides what was lost if a test goes away, even in a program that runs with none.
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { modulesOf, TEST } from "./rust-files.mjs";

export const GROUPS = ["rights", "room", "accounts", "start", "data", "outside", "artifact-types"];
export const GROUPS_OF = { data: ["data"], rights: ["rights", "outside"], start: ["start", "room", "accounts"] };
const areas = Object.keys(GROUPS_OF);

/** Read even a second or misplaced line, so that a change to it is strict too. */
export function header(text, label, sign = "//") {
  const lines = text.split(/\r?\n/), first = lines.findIndex(line => line.trim() && !line.trimStart().startsWith(sign));
  const words = label.split(" ").join("\\s+");
  const looks = new RegExp(`^\\s*${sign}(?:\\s*${words}\\b|[/!]+\\s*${words}\\s*:)`, "i");
  const found = lines.filter(line => looks.test(line)), line = found[0], prefix = `${sign} ${label}: `;
  const valid = found.length === 1 && line.startsWith(prefix) && (first < 0 || lines.indexOf(line) < first);
  return { lines: found, value: valid ? line.slice(prefix.length) : undefined };
}

export function namesIn(value, allowed) {
  const names = value?.split(", ") ?? [];
  if (names.length && names.every(name => allowed.includes(name)) && new Set(names).size === names.length) return names;
}

export function programIn(text) {
  const runs = header(text, "Runs with"), inside = header(text, "In Orchard");
  const groups = namesIn(runs.value, GROUPS), slow = runs.value?.startsWith("slow ") && namesIn(runs.value.slice(5), areas);
  const wrong = [];
  if (!groups && !slow && !["any", "none"].includes(runs.value)) wrong.push(`// Runs with: <${GROUPS.join(", ")}> or any, none or slow <${areas.join(", ")}>`);
  if (inside.value !== "yes" && !/^no, \S.*$/.test(inside.value ?? "")) wrong.push("// In Orchard: yes or // In Orchard: no, <why>");
  return {
    lines: [...runs.lines, ...inside.lines], wrong,
    groups: groups ?? [], slow: slow || [], any: runs.value === "any", none: runs.value === "none",
    left: inside.value === "yes" ? undefined : inside.value?.slice(4),
    areas: wrong.length || runs.value === "any" ? areas : slow || areas.filter(area => groups?.some(group => GROUPS_OF[area].includes(group))),
  };
}

// The job that joins GitHub's results reads the same files without needing Cargo.
// Both the repository check and the worker compare this list with Cargo's actual targets.
const entries = path => existsSync(path) ? readdirSync(path) : [];
export function programsAt(root) {
  const folders = ["journeys", ...entries(join(root, "crates")).map(name => `crates/${name}/tests`)];
  const candidates = folders.flatMap(folder => entries(join(root, folder)).filter(name => name.endsWith(".rs")).flatMap(base => {
    const file = `${folder}/${base}`, text = readFileSync(join(root, file), "utf8"), program = programIn(text);
    return program.lines.length || TEST.test(text) ? [{ file, name: base.slice(0, -3), ...program }] : [];
  })).sort((a, b) => a.name < b.name ? -1 : a.name > b.name ? 1 : 0);
  const maybe = new Set(candidates.filter(one => !one.lines.length).map(one => one.file));
  if (!maybe.size) return candidates;
  // A module beside its parent can have tests too. Cargo still checks every target for both headers.
  const children = new Set();
  for (const { file } of candidates) {
    for (const path of modulesOf(root, join(root, file)).keys()) {
      if (path !== file && maybe.has(path)) children.add(path);
    }
  }
  return candidates.filter(one => !children.has(one.file));
}

export const PROGRAMS = programsAt(fileURLToPath(new URL("../", import.meta.url)));

export function wrongPrograms(root, packages, programs) {
  const targets = packages.flatMap(pkg => pkg.targets.filter(target => target.kind.includes("test")));
  const wrong = [], names = new Set();
  for (const { name, src_path } of targets) {
    const file = relative(root, src_path), one = programs.find(program => program.file === file);
    if (names.has(name)) wrong.push(`Cargo names two test programs ${name}`);
    names.add(name);
    if (!one) wrong.push(`${file} needs // Runs with: <groups> and // In Orchard: yes or // In Orchard: no, <why> in its first lines`);
    else if (one.name !== name) wrong.push(`${file} must have the same name as its Cargo test ${name}`);
  }
  for (const { file, wrong: errors } of programs) {
    if (!targets.some(target => relative(root, target.src_path) === file)) wrong.push(`${file} is no Cargo test program`);
    for (const line of errors) wrong.push(`${file} needs exactly one of these lines before its code: ${line}`);
  }
  return wrong;
}
