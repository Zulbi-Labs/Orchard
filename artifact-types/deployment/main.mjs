// One question on standard input, one JSON line for each answer, and `done` at the end. It only reads.
import { graphql, signedIn, signIn } from "./github.mjs";
import { linkOf, look, titleOf } from "./look.mjs";

// Half of a character, such as from a text that was cut, is no JSON for others.
const say = (line) => process.stdout.write(JSON.stringify(line, (_, value) => (typeof value === "string" ? value.toWellFormed() : value)) + "\n");
let input = "";
for await (const part of process.stdin.setEncoding("utf8")) input += part;
const asked = JSON.parse(input);

/** The page of one place, or the older address of its history. */
function addressed(text) {
  const [, name, owner, repository, rest] = text.match(/^(?:https:\/\/)?([a-z0-9][a-z0-9.-]*)\/([^/\s]+)\/([^/\s]+)\/deployments\/(\S+)$/i) ?? [];
  if (!name) return undefined;
  const [path, query = ""] = rest.replace(/#.*$/, "").split("?");
  const asked = new URLSearchParams(query);
  try {
    const own = decodeURIComponent(path.replace(/\/$/, ""));
    const place = own === "activity_log" ? asked.get("environment") ?? asked.get("environments_filter") : own;
    return place ? { host: name.toLowerCase(), owner, repository, place } : undefined;
  } catch {
    // A half escape is no name.
    return undefined;
  }
}

async function find(text) {
  const { host, owner, repository, place } = addressed(text) ?? {};
  if (!host) return { not_mine: "A deployment needs the address of its place, such as https://github.com/cafe/shop/deployments/production." };
  if (!signedIn(host)) return { not_mine: signIn(host) };
  try {
    const { repository: there } = await graphql(
      host,
      "query($owner: String!, $name: String!, $place: String!) { repository(owner: $owner, name: $name) { id name nameWithOwner url environment(name: $place) { name } } }",
      { owner, name: repository, place },
    );
    if (!there.environment) return { failed: "The repository has no such place, or this account may not see it." };
    // GitHub does not tell upper and lower case apart there.
    const id = `${host}/${there.id}/${encodeURIComponent(there.environment.name.toLowerCase())}`;
    if (id.length > 500) return { failed: "The name of this place is too long." };
    return { found: { id, title: titleOf(there.environment.name, there.name), link: linkOf(there.url, there.environment.name), place: `${host}/${there.nameWithOwner}` } };
  } catch (error) {
    return { failed: error.message };
  }
}

if (asked.question === "find") say(await find(asked.text));
// One after the other, as GitHub wants it.
for (const { id, contains } of asked.artifacts ?? []) {
  const [host, repository, place] = id.split("/");
  try {
    say({ id, reading: await look(host, repository, decodeURIComponent(place), contains) });
  } catch ({ message, notBefore }) {
    // Never `gone`: to GitHub a deleted place and one that this account may not see are the same.
    say({ id, unknown: message, ...(notBefore && { notBefore }) });
  }
}
say({ done: true });
