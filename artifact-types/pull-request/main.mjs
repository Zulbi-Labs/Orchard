// One question on standard input, one JSON line for each answer, and `done` at the end.
import { createInterface } from "node:readline";
import { act, comparison, didIt, propose } from "./act.mjs";
import { create } from "./create.mjs";
import { graphql, signedIn, signIn } from "./github.mjs";
import { look } from "./look.mjs";

// Half of a character, such as from a text that was cut, is no JSON for others.
const say = (line) => process.stdout.write(JSON.stringify(line, (_, value) => (typeof value === "string" ? value.toWellFormed() : value)) + "\n");
const input = createInterface({ input: process.stdin });
const lines = input[Symbol.asyncIterator]();
const asked = JSON.parse((await lines.next()).value);

async function permission(prepare = false) {
  say(prepare ? { prepareMerge: true } : { mayI: true });
  // Orchard can wait over a minute for its busy database. If it ends, the input closes at once.
  const timeout = setTimeout(() => input.close(), 90_000);
  try {
    const line = await lines.next();
    if (line.done) throw new Error("Orchard gave no answer.");
    const answer = JSON.parse(line.value);
    if (answer[prepare ? "ready" : "yes"] !== true || Object.keys(answer).length !== 1) throw new Error(answer.no ?? "Orchard did not say yes.");
  } finally {
    clearTimeout(timeout);
  }
}

async function find(text) {
  const [, name, owner, repository, number] = text.match(/^(?:https:\/\/)?([a-z0-9][a-z0-9.-]*)\/([^/\s]+)\/([^/\s]+)\/pull\/(\d{1,9})(?:[/?#]|$)/i) ?? [];
  if (!name) return { not_mine: "This is no link to a pull request." };
  const host = name.toLowerCase();
  if (!signedIn(host)) return { not_mine: signIn(host) };
  try {
    const found = await graphql(
      host,
      "query($owner: String!, $name: String!, $number: Int!) { repository(owner: $owner, name: $name) { pullRequest(number: $number) { id title url } } }",
      { owner, name: repository, number: Number(number) },
    );
    const { id, title, url } = found.repository.pullRequest ?? {};
    if (!id) return { failed: "The repository has no such pull request." };
    // GitHub's own link has the names of now, and the text can have those from before a renaming.
    const [, ownerNow, nameNow] = new URL(url).pathname.split("/");
    return { found: { id: `${host}/${id}`, title, link: url, place: `${host}/${ownerNow}/${nameNow}` } };
  } catch (error) {
    return { failed: error.message };
  }
}

const place = ({ id }) => [id.slice(0, id.indexOf("/")), id.slice(id.indexOf("/") + 1)];

switch (asked.question) {
  case "find":
    say(await find(asked.text));
    break;
  case "look":
    // One after the other, as GitHub wants it.
    for (const artifact of asked.artifacts) {
      // Orchard takes 4 MiB for all of them together.
      try {
        say({ id: artifact.id, reading: await look(...place(artifact), 4_000_000 / asked.artifacts.length, artifact.follow, artifact.settings, undefined, artifact.whyFailed, artifact.diff) });
      } catch (error) {
        // Never `gone`: to GitHub a deleted repository and one that this account may not see are the same.
        const { message, notBefore } = error;
        say({ id: artifact.id, unknown: message, ...(error.denied && { denied: true }), ...(notBefore && { notBefore }) });
      }
    }
    break;
  case "comparison":
    say(await comparison(...place(asked.artifact), asked));
    break;
  case "act":
    say(await act(...place(asked.artifact), asked, permission));
    break;
  case "did_it":
    say(await didIt(...place(asked.artifact), asked));
    break;
  case "create":
    say(await create(asked));
    break;
  case "moment":
    say({ proposals: await propose(...place(asked.artifact), asked) });
    break;
}
input.close();
say({ done: true });
