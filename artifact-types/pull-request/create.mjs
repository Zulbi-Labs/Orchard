// Opens a pull request from a branch that Orchard has pushed.
import { Refused, send, signedIn, signIn } from "./github.mjs";

export async function create({ place, commit: { id, branch, base }, input: { title, text, draft } }) {
  const [host, owner, name, ...rest] = place.split("/");
  if (!name || rest.length) return { refused: "This is no repository on a GitHub." };
  if (!signedIn(host)) return { refused: signIn(host) };
  try {
    const made = await send(host, "POST", `/repos/${owner}/${name}/pulls`, { title, body: text, head: branch, base, draft });
    if (made.head.sha !== id) return { unsure: `Pull request ${made.number} is open, but with another commit.` };
    return { did: { says: `Pull request ${made.number} is open${draft ? " as a draft" : ""}.`, made: { id: `${host}/${made.node_id}`, title: made.title, link: made.html_url, place } } };
  } catch (error) {
    return error instanceof Refused ? { refused: error.message } : { unsure: error.message };
  }
}
