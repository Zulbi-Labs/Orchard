// A recorded source for journeys. Copy it with outside-git.json and its manifest.
import { readFileSync } from "node:fs";

import { createInterface } from "node:readline";

const input = createInterface({ input: process.stdin });
const ask = JSON.parse((await input[Symbol.asyncIterator]().next()).value);
input.close();
const { answers: [answer] } = JSON.parse(readFileSync(new URL("outside-git.json", import.meta.url)));
const { id, reading } = answer;
const say = (value) => console.log(JSON.stringify(value));
if (ask.question === "find" && ask.text === "proposal:17") say({ found: { id, title: reading.title } });
else if (ask.question === "look") {
  for (const item of ask.artifacts) {
    if (item.id !== id || (item.diff !== undefined && item.diff !== reading.version)) {
      say({ id: item.id, unknown: "Could not read that version." });
    } else {
      const copy = structuredClone(reading);
      if (!item.diff) delete copy.details.parts.diff;
      say({ id, reading: copy });
    }
  }
} else if (ask.question === "find") say({ not_mine: "Enter the proposal number." });
else throw new Error("Only reads are allowed.");
say({ done: true });
