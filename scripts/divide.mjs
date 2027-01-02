// Divides a check into parts that run on several computers at once, see github/parts.mjs. Every part makes the same choice as
// the whole check and then runs only its own share, so that no list of tests exists twice.
import { readFileSync } from "node:fs";

/** Which part a step belongs to. `build` has what others need first, `rust`, `host` and `pages` can be divided further. */
const KINDS = [
  ["build", /^(Rust: build .+|Web: build the page)$/],
  ["rust", /^Rust: (the tests|the Mac's part|the nearest tests and the guards|new and changed tests, \d+ times)$/],
  // On a computer of its own, because only this one gets a systemd that runs for the tests.
  ["service", /^Rust: Orchard as a service$/],
  ["host", /^Browser: test:host\b/],
  ["pages", /^Browser: test:(browser|panel)\b/],
  ["lint", /^(Format|Rust: lint\b.*|Rust: in the documentation|Rust: what reads the page)$/],
  // These have limits of time against a played server, and beside the other small ones two processors were too few for them.
  ["plugins", /^Contracts$/],
  ["small", /^(Repository|Skill pack|Web|(Kind|Script): .+)$/],
];
export const PARTS = KINDS.map(([kind]) => kind);

/** A step that nobody placed would run nowhere, so it stops the check. */
export function kindOf(name) {
  const [kind] = KINDS.find(([, pattern]) => pattern.test(name)) ?? [];
  if (!kind) throw new Error(`Nobody said which part of a divided check the step "${name}" belongs to. Name it in scripts/divide.mjs.`);
  return kind;
}

/** Whether each part of a kind runs some of a step's tests. Any other step runs whole in the first one. */
export const isDivided = name => kindOf(name) === "rust" || /^Browser: test:(browser|host)\b(?! --grep)/.test(name);

/** `rust:2/5` is the second of five. A kind alone is the only one. */
export function readPart(text) {
  const [, kind, at = 1, of = 1] = /^([a-z]+)(?::(\d+)\/(\d+))?$/.exec(text) ?? [];
  const part = { kind, at: Number(at), of: Number(of) };
  if (!PARTS.includes(kind) || part.at < 1 || part.at > part.of) throw new Error(`There is no part ${text}. The kinds are ${PARTS.join(", ")}, and rust:2/5 is the second of five.`);
  return part;
}
export const sayPart = ({ kind, at, of }) => of === 1 ? kind : `${kind}:${at}/${of}`;

/** The share of one part, with about as many seconds as the others have. The order in which they come changes nothing. What `groupOf` calls the same goes to one part, because it proves something only together. */
export function share(items, { at, of }, { keyOf, secondsOf, groupOf = keyOf, alone = () => false }) {
  const parts = Array.from({ length: of }, () => ({ seconds: 0, items: new Set() }));
  const all = [...Map.groupBy(items, groupOf)].map(([key, items]) => ({ items, key, alone: items.some(alone), seconds: items.reduce((sum, item) => sum + secondsOf(item), 0) }));
  for (const { items, seconds } of all.sort((a, b) => b.alone - a.alone || b.seconds - a.seconds || (a.key < b.key ? -1 : a.key > b.key ? 1 : 0))) {
    const least = parts.reduce((least, one) => one.seconds < least.seconds ? one : least);
    least.seconds += seconds;
    for (const item of items) least.items.add(item);
  }
  return items.filter(item => parts[at - 1].items.has(item));
}

/** The seconds of long tests, of whole programs, and of whole steps of the page. They only make the shares even: a wrong one costs time and leaves nothing out. */
export const WEIGHTS = JSON.parse(readFileSync(new URL("weights.json", import.meta.url), "utf8"));
/** What a test of Rust takes that is not among the long ones. */
export const SHORT = 2;
export const secondsOfRust = name => WEIGHTS.tests[name] ?? SHORT;
/** What a step that is not Rust takes. The repeats of new tests are weighed like the tests themselves, because nobody knows more of them. */
export const secondsOfStep = name => WEIGHTS.steps[name.replace(/, \d+ times$/, "")] ?? 0;

/** Deal the twenty copies of each case in turn. Even a renamed test with no timing gets at most one extra copy on any machine.
 * Start with the longest so the extra copies of similarly expensive tests go to different machines. */
export function rustRepeats(tests, { at, of }) {
  const ordered = tests.toSorted((a, b) => secondsOfRust(b.is) - secondsOfRust(a.is) || (a.key < b.key ? -1 : a.key > b.key ? 1 : 0));
  const mine = [];
  let next = 1;
  for (const test of ordered) {
    for (let copy = 0; copy < 20; copy++) {
      if (next === at) mine.push({ ...test });
      next = next % of + 1;
    }
  }
  return mine;
}
