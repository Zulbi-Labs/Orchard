// One question on standard input, one JSON line for each answer, and `done` at the end. It only reads.
import { constants, createReadStream, lstatSync, openSync, realpathSync } from "node:fs";
import { homedir } from "node:os";
import { basename } from "node:path";
import { createInterface } from "node:readline";

const LARGEST = 64 * 1024 * 1024;
const BEGINS = /^(\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{1,9})?Z)(?=\s|$)/;

const say = (line) => process.stdout.write(JSON.stringify(line) + "\n");
const { value: line } = await createInterface({ input: process.stdin })[Symbol.asyncIterator]().next();
const asked = JSON.parse(line);

/** Every entry with its time, as the file has them. Lines before the first one belong to nobody's time. */
async function entries(path) {
  if (!lstatSync(path).isFile()) throw new Error("no file");
  const file = openSync(path, constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK);
  let text = "";
  for await (const part of createReadStream("", { fd: file, encoding: "utf8" })) {
    text += part;
    if (text.length > LARGEST) throw new Error("too large");
  }
  const all = [];
  for (const line of text.split("\n").slice(0, -1)) {
    const at = Date.parse(BEGINS.exec(line)?.[1] ?? "");
    if (!Number.isNaN(at)) all.push({ at, lines: [line] });
    else if (all.length > 0) all.at(-1).lines.push(line);
  }
  return all;
}

/** Whether something can be missing between two moments: the log began later, or was quiet for too long. */
function isWhole(all, from, until, quiet) {
  const times = all.map(({ at }) => at).sort((one, other) => one - other);
  const before = times.findLast((at) => at <= from);
  if (before === undefined) return false;
  const inside = [before, ...times.filter((at) => at > from && at <= until), until];
  return inside.every((at, place) => place === 0 || at - inside[place - 1] <= quiet);
}

function between(all, { from, until, most }, quiet) {
  const [begins, ends] = [Date.parse(from), Date.parse(until)];
  const inside = all.filter(({ at }) => at > begins && at <= ends);
  const whole = isWhole(all, begins, ends, quiet);
  if (inside.length === 0 && !whole) return undefined;
  const texts = inside.map(({ lines }) => lines.join("\n") + "\n");
  let first = texts.length, size = 0;
  while (first > 0 && size + Buffer.byteLength(texts[first - 1]) <= most) size += Buffer.byteLength(texts[--first]);
  return { text: texts.slice(first).join(""), whole: whole && first === 0 };
}

async function look({ id, settings, logs }) {
  let all;
  try {
    all = await entries(id);
  } catch (error) {
    if (error.code === "ENOENT") return { id, gone: "The file is absent at this path." };
    return { id, unknown: "Cannot read this file as a log." };
  }
  // Not the last one in the file, because two programs can write into it.
  const last = all.reduce((last, { at }) => Math.max(last, at), -Infinity);
  const at = all.length > 0 ? new Date(last).toISOString() : null;
  const found = logs && between(all, logs, settings.minutes_quiet * 60_000);
  return {
    id,
    reading: {
      title: basename(id).slice(0, 300), version: at ? `${all.length} until ${at}` : "empty", entries: [],
      ...(id.length <= 300 && { place: id }),
      fields: { at },
      ...(found && { logs: found }),
    },
  };
}

function find(text) {
  // An agent can ask too, so this says nothing of what the file holds.
  if (!text.endsWith(".log")) return { not_mine: "A log needs the full path of its file, such as /work/shop/shop.log." };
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
