// A name stays readable while a group planned by an earlier main can still be running.
import { kindOf } from "../divide.mjs";
import { GROUP } from "../places.mjs";

/** Ordinary checks leave room for another pull request. */
export const DIVIDED = { rust: { seconds: 1500, most: 5 }, pages: { seconds: 700, most: 3 }, host: { seconds: 1000, most: 2 } };

// When the repeats alone fill an ordinary Rust check, use the wider layout the queue judge already knows.
export function divisionFor(selected, repeatSeconds = 0) {
  return selected || (repeatSeconds >= DIVIDED.rust.seconds * DIVIDED.rust.most ? "group" : "ordinary");
}

export function layout(division) {
  switch (division) {
    case "ordinary": return { kindOf };
    case "group": return { kindOf, counts: GROUP };
    case "pages-10": return {
      kindOf: name => name === "Contracts" ? "small" : kindOf(name),
      counts: { ...GROUP, pages: 10 },
    };
    default: throw new Error("Unknown division of the check.");
  }
}
