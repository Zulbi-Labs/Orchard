// One question on standard input, one JSON line for each answer, and `done` at the end.
import { readFileSync } from "node:fs";
import { act, didIt } from "./act.mjs";
import { known, me, send } from "./jira.mjs";
import { linkTo, look } from "./look.mjs";

// Half of a character, such as from a text that was cut, is no JSON for others.
const say = (line) => process.stdout.write(JSON.stringify(line, (_, value) => (typeof value === "string" ? value.toWellFormed() : value)) + "\n");
const asked = JSON.parse(readFileSync(0, "utf8"));

const KEY = "([a-z][a-z0-9_]*-[0-9]+)(?![a-z0-9_-])";
const PLACES = [`^browse/${KEY}`, `[?&]selectedIssue=${KEY}`, `(?:^|/)issues/${KEY}`].map((one) => new RegExp(one, "i"));

async function find(text) {
  const { host = "", pathname = "", search = "" } = URL.canParse(text) ? new URL(text) : {};
  const all = host + pathname + search;
  // The longest one, because a server can have a Jira in a folder of its own.
  const base = known.filter((one) => all.startsWith(`${one}/`)).sort((one, other) => other.length - one.length)[0];
  const path = all.slice(base ? base.length + 1 : host.length + 1);
  const key = PLACES.map((place) => path.match(place)?.[1]).find(Boolean);
  if (!base) {
    if (!/\/browse\/[a-z][a-z0-9_]*-\d/i.test(pathname) && !host.endsWith(".atlassian.net")) return { not_mine: "This is no link to a ticket in Jira." };
    return { not_mine: `If ${host} is a Jira, this program has no sign-in for it. The program orchard-jira-sign-in has to print one. The page README.md of this artifact type says how.` };
  }
  if (!key) return { not_mine: `This link to ${base} names no ticket. The link of a ticket looks like https://${base}/browse/SHOP-12` };
  try {
    await me(base);
    // Jira also finds a ticket by a key that it had before.
    const { id, key: now, fields } = await send(base, "GET", `/issue/${key.toUpperCase()}?fields=summary,project`);
    return { found: { id: `${base}/${id}`, title: `${now}: ${fields.summary}`, link: linkTo(base, now), place: `${base}/${fields.project.key}` } };
  } catch (error) {
    return { failed: error.message };
  }
}

const place = ({ id }) => [id.slice(0, id.lastIndexOf("/")), id.slice(id.lastIndexOf("/") + 1)];

switch (asked.question) {
  case "find":
    say(await find(asked.text));
    break;
  case "look":
    // One after the other. Atlassian warns against many at once.
    for (const artifact of asked.artifacts) {
      // Orchard takes 4 MiB for all of them together.
      try {
        say({ id: artifact.id, reading: await look(...place(artifact), artifact.settings, 4_000_000 / asked.artifacts.length) });
      } catch (error) {
        // Never `gone`: to Jira a deleted ticket and one that this account may not see are the same.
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
