// One question on standard input, one JSON line for each answer, and `done` at the end. It only reads.
import { constants, createReadStream, lstatSync, openSync, realpathSync } from "node:fs";
import { homedir } from "node:os";
import { basename } from "node:path";
import { createInterface } from "node:readline";

/** Two months with a line for each minute are about 6 MB. */
const LARGEST = 64 * 1024 * 1024;
const TIME = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d{1,9})?Z$/;

const say = (line) => process.stdout.write(JSON.stringify(line) + "\n");
const { value: line } = await createInterface({ input: process.stdin })[Symbol.asyncIterator]().next();
const asked = JSON.parse(line);

const isNumber = (value) => typeof value === "number" && Number.isFinite(value);

/** One line, or an error. Whoever skips a line that they cannot read hides what it said. */
function read(line) {
  const { time, value, count } = JSON.parse(line);
  const at = typeof time === "string" && TIME.test(time) ? Date.parse(time) : NaN;
  const nothing = value === null && count === 0;
  if (Number.isNaN(at) || !(nothing || isNumber(value)) || !(isNumber(count) && count >= 0)) throw new Error("no measurement");
  return { at, value, count };
}

/** Every line in the order of its time. The last one can be half written, and then it is not there yet. */
async function measured(path) {
  if (!lstatSync(path).isFile()) throw new Error("no file");
  const file = openSync(path, constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK);
  let text = "";
  for await (const part of createReadStream("", { fd: file, encoding: "utf8" })) {
    text += part;
    if (text.length > LARGEST) throw new Error("too large");
  }
  const lines = text.split("\n").slice(0, -1).filter((line) => line.trim());
  return lines.map(read).sort((one, other) => one.at - other.at);
}

/** How it was between two moments. A line is about the time since the one before it. */
function between(all, from, until, apart) {
  const inside = all.filter(({ at }) => at > from && at <= until);
  const values = inside.filter(({ value }) => value !== null).map(({ value }) => value);
  if (!inside.length) return undefined;
  if (!values.length) return { emptyUntil: new Date(inside.at(-1).at).toISOString() };
  let begins = inside.length - 1;
  while (begins > 0 && inside[begins].at - inside[begins - 1].at <= apart) begins--;
  const first = all.indexOf(inside[0]);
  const before = all[first + begins - 1];
  // The line before tells since when the first one here is about.
  const known = before && inside[begins].at - before.at <= apart ? Math.max(before.at, from) : inside[begins].at;
  let [highest, lowest, samples] = [-Infinity, Infinity, 0];
  for (const value of values) [highest, lowest] = [Math.max(highest, value), Math.min(lowest, value)];
  // A line that straddles the start can still turn the flag off. Only a whole interval
  // can supply traffic or show that the step went well.
  let start = 0;
  if (all[first - 1]?.at !== from) {
    while (inside[start]?.at === inside[0].at) start++;
  }
  let hasValue = false;
  for (let i = start; i < inside.length; i++) {
    samples += inside[i].count;
    if (inside[i].value !== null) hasValue = true;
  }
  const since = hasValue ? known : inside.at(-1).at;
  return { highest, lowest, samples, from: new Date(since).toISOString(), until: new Date(inside.at(-1).at).toISOString() };
}

async function look({ id, settings, measure }) {
  let all;
  try {
    all = await measured(id);
  } catch (error) {
    if (error.code === "ENOENT") return { id, gone: "The file is absent at this path." };
    return { id, unknown: "Cannot read this file as measurements." };
  }
  const last = all.at(-1);
  const found = measure && between(all, Date.parse(measure.from), Date.parse(measure.until), settings.seconds_apart * 1000);
  return {
    id,
    reading: {
      title: basename(id).slice(0, 300), version: last ? `${all.length} until ${new Date(last.at).toISOString()}` : "empty", entries: [],
      ...(id.length <= 300 && { place: id }),
      fields: { value: last?.value ?? null, count: last?.count ?? null, at: last ? new Date(last.at).toISOString() : null },
      ...(found && { measured: found }),
    },
  };
}

function find(text) {
  // An agent can ask too, so this says nothing of what the file holds.
  if (!text.endsWith(".jsonl")) return { not_mine: "A number needs the full path of its file, such as /home/kim/shop/errors.jsonl." };
  try {
    const id = realpathSync(text.startsWith("~/") ? homedir() + text.slice(1) : text);
    if (!lstatSync(id).isFile() || id.length > 500) throw new Error("no file");
    return { found: { id, title: basename(id).slice(0, 300), ...(id.length <= 300 && { place: id }) } };
  } catch {
    return { failed: "Cannot find a file at this path." };
  }
}

if (asked.question === "find") say(find(asked.text));
for (const one of asked.artifacts ?? []) say(await look(one));
say({ done: true });
