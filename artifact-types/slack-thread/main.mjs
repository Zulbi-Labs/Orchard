// One question on standard input, one JSON line for each answer, and `done` at the end.
import { readFileSync } from "node:fs";
import { act, didIt } from "./act.mjs";
import { find, look } from "./look.mjs";

// Half of a character, such as from a text that was cut, is no JSON for others.
const say = (line) => process.stdout.write(JSON.stringify(line, (_, value) => (typeof value === "string" ? value.toWellFormed() : value)) + "\n");
const asked = JSON.parse(readFileSync(0, "utf8"));

/** The team, the channel and the time of the first message, which is its number in Slack. */
const place = ({ id }) => id.split("/");

switch (asked.question) {
  case "find":
    say(await find(asked.text));
    break;
  case "look":
    // One after the other, because Slack counts the questions of each minute.
    for (const artifact of asked.artifacts) {
      // Orchard takes 4 MiB for all of them together.
      try {
        say({ id: artifact.id, reading: await look(...place(artifact), 4_000_000 / asked.artifacts.length) });
      } catch (error) {
        // Never `gone`: Slack has the same word for a thread that was deleted and for a wrong number.
        const { message, notBefore } = error;
        say({ id: artifact.id, unknown: message, ...(notBefore && { notBefore }) });
      }
    }
    break;
  case "act":
    say(await act(...place(asked.artifact), asked));
    break;
  case "did_it":
    say(await didIt(...place(asked.artifact), asked));
    break;
}
say({ done: true });
