// A ticket in a file: {title, board, column, ready, agreed, version, comments}. With `makes`, which is {id, place}, a comment makes another ticket. Each question is a line in `asked.jsonl`.
import { appendFileSync, readFileSync, realpathSync, renameSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";

const say = (line) => process.stdout.write(JSON.stringify(line) + "\n");
const asked = JSON.parse(readFileSync(0, "utf8"));
const read = (id) => JSON.parse(readFileSync(id, "utf8"));
const id = asked.artifact?.id ?? asked.artifacts?.[0].id;
if (id) appendFileSync(`${dirname(id)}/asked.jsonl`, JSON.stringify(asked) + "\n");

function look({ id, settings }) {
  const ticket = read(id);
  const { title, board, column, ready = null, agreed = null, version, comments } = ticket;
  if ("nextBoard" in ticket) {
    ticket.board = ticket.nextBoard;
    delete ticket.nextBoard;
    writeFileSync(id, JSON.stringify(ticket));
  }
  const state = { [settings.column_in_review]: "in_review", [settings.column_done]: "done", Open: "open" }[column] ?? null;
  return { id, reading: { title, version: String(version), fields: { state, ready, agreed }, entries: comments, data: {}, ...(board && { place: board }) } };
}

function act({ artifact, action, input, operation, settings }) {
  const ticket = read(artifact.id);
  if (ticket.refuse) return { refused: "Try later." };
  if (String(ticket.version) !== artifact.version) return { refused: "It changed." };
  if (action === "comment") ticket.comments.unshift({ id: operation, type: "comment", by: { name: "Me" }, text: input.text });
  if (action === "move") ticket.column = input.to === "open" ? "Open" : settings[`column_${input.to}`];
  if (action === "finish") ticket.column = settings.column_done;
  // The test reads this file while it waits, and one that is written in place is empty for a moment.
  writeFileSync(`${artifact.id}.new`, JSON.stringify(ticket));
  renameSync(`${artifact.id}.new`, artifact.id);
  if (ticket.lost) return { unsure: "The answer was lost." };
  const made = action === "comment" && ticket.makes;
  return { did: { says: "It is done.", version: artifact.version, ...(made && { made: { title: "The next one", ...made } }) } };
}

if (asked.question === "find") {
  const id = realpathSync(asked.text);
  // `found` stands for a board that gets another name between this question and the first look.
  const { title, board, found = board } = read(id);
  say({ found: { id, title, ...(found && { place: found }) } });
} else if (asked.question === "look") for (const one of asked.artifacts) say(look(one));
else if (asked.question === "act") say(act(asked));
else if (asked.question === "did_it") {
  const ticket = read(id);
  say(ticket.makes ? { did: { says: "Found it.", made: { title: "The next one", ...ticket.makes } } }
    : { did_not: "Nothing happened." });
}
else if (asked.question === "moment")
  say({ proposals: [{ action: "delete", input: {}, why: "It is over." }, { action: "finish", input: {}, why: "It is accepted." }, { action: "comment", input: { text: "Thanks" }, why: "It is polite." }] });
say({ done: true });
