// Talks to one GitHub: github.com, a *.ghe.com or somebody's own server.
import { execFileSync } from "node:child_process";

const outside = process.env.ORCHARD_OUTSIDE;
const tokens = new Map([["github.com", process.env.ORCHARD_TOKEN]]);
let stopped;

/** GitHub itself said no, so nothing happened there. Any other error leaves that open. */
export class Refused extends Error {}

const denied = (message, invalidSignIn = false) => Object.assign(new Refused(message), { denied: true, invalidSignIn });
function checkSignIn(host, answer) {
  if (answer.status !== 401) return;
  const refusal = denied(`GitHub does not accept the sign-in any more. Run this once in a terminal: gh auth login --hostname ${host}`, true);
  if (stopped) stopped = Object.assign(refusal, { notBefore: stopped.notBefore });
  throw refusal;
}

/** gh keeps a token in the keyring of the system if there is one, and a program that Orchard starts may not reach that. */
export const signIn = (host) => `This program finds no sign-in for ${host}. If it is a GitHub of yours, run this once in a terminal: gh auth login --hostname ${host} --insecure-storage. That keeps the sign-in in a file that this program can read, and not in the keyring of your computer.`;

/** gh takes each name below one of these for the server itself, and would give out its token. */
const BELOW = /\.github\.com$|\.github\.localhost$|\.[^.]+\.ghe\.com$/;

/** A link can name any host, so none gets the token of another one. gh prints one only where it is signed in. */
export function signedIn(host) {
  if (BELOW.test(host)) return false;
  try {
    if (!tokens.get(host)) tokens.set(host, execFileSync("gh", ["auth", "token", `--hostname=${host}`], { stdio: ["ignore", "pipe", "ignore"] }).toString().trim());
  } catch {
    // gh ends with an error if it knows no such host.
  }
  return Boolean(tokens.get(host));
}

function address(host, path) {
  if (host === "github.com" || host.endsWith(".ghe.com")) return `https://api.${host}${path}`;
  return `https://${host}/api${path === "/graphql" ? "" : "/v3"}${path}`;
}

/** GitHub blocks who goes on asking after a limit. So the first one ends all requests of this run. */
function limit(headers, message, explicit = false) {
  const wait = Number(headers.get("retry-after"));
  const until = headers.get("x-ratelimit-remaining") === "0" && Number(headers.get("x-ratelimit-reset"));
  if (!explicit && !wait && !until && !/rate limit/i.test(message)) return;
  // GitHub wants a minute if it names no time.
  const end = until || Date.parse(headers.get("date") ?? new Date()) / 1000 + (wait || 60);
  stopped = new Refused("GitHub answers this account no more questions for a while, because there were too many.");
  stopped.notBefore = new Date(end * 1000).toISOString();
}

/** For one more request to this server. */
function tokenOf(host) {
  if (stopped) throw stopped;
  if (!signedIn(host)) throw denied(signIn(host), true);
  return tokens.get(host);
}

/** Another address may be another server, and a change that is sent on can arrive as a mere question. So nothing follows it by itself. */
const reach = (url, options) => fetch(outside ? `${outside}/${url}` : url, { ...options, redirect: "manual", signal: AbortSignal.timeout(25_000) });

/** A server can repeat in its words what it was sent. */
const without = (token, text) => text.replaceAll(token, "…");

const reads = (query) => /^\s*query\b/.test(query);

export async function send(host, method, path, body) {
  const token = tokenOf(host);
  const answer = await reach(address(host, path), {
    method,
    headers: {
      accept: "application/vnd.github+json",
      authorization: `Bearer ${token}`,
      "content-type": "application/json",
      // Without it an older pull request has an ID of the old sort, until GitHub changes that some day.
      "x-github-next-global-id": "1",
    },
    body: body && JSON.stringify(body),
  }).catch(() => {
    throw new Error("GitHub could not be reached, or gave no answer in time.");
  });
  const said = await answer.text().then((text) => JSON.parse(without(token, text))).catch(() => null);
  const message = [said?.message, ...(said?.errors ?? []).map((error) => error.message ?? error)].filter(Boolean).join(" ");
  const limited = path === "/graphql" && reads(body.query) && said?.errors?.some(({ type }) => type === "RATE_LIMITED");
  if (limited || !answer.ok || (said?.errors && !said.data)) limit(answer.headers, message, limited);
  // A gateway can ask us to wait after forwarding a write. Keep the delay for
  // further reads, but only a definite refusal lets the Host repeat the write.
  if (answer.status === 408 || answer.status >= 500) {
    const error = new Error(`GitHub has a problem of its own (${answer.status}).`);
    if (stopped) error.notBefore = stopped.notBefore;
    throw error;
  }
  checkSignIn(host, answer);
  if (stopped) throw stopped;
  if (answer.ok && said) return said;
  if (answer.status >= 300 && answer.status < 400) throw new Refused("GitHub pointed to another address, and this program does not go there. If the repository just got another name, try again in a minute.");
  if (answer.status === 404) throw denied(HIDDEN);
  if (answer.status === 403) throw denied(`GitHub refused it: ${message}`);
  if (answer.status >= 400 && answer.status < 500 && answer.status !== 408) throw new Refused(`GitHub refused it: ${message}`);
  throw new Error(`GitHub has a problem of its own (${answer.status}).`);
}

/** Of a longer text only the end is of use here, and nothing of it is kept but that. */
const MOST_TEXT = 16 * 1024 * 1024;

/** A text that GitHub keeps at another address, such as a log. Whoever has that address may read it, so no token goes there. */
export async function textOf(host, path) {
  const token = tokenOf(host);
  const answer = await reach(address(host, path), { headers: { accept: "application/vnd.github+json", authorization: `Bearer ${token}` } });
  if (!answer.ok && answer.status !== 302) limit(answer.headers, "");
  checkSignIn(host, answer);
  const there = answer.status === 302 ? answer.headers.get("location") : null;
  if (!there?.startsWith("https://")) throw new Error("GitHub gave no text.");
  const text = await reach(there);
  if (!text.ok || Number(text.headers.get("content-length")) > MOST_TEXT) throw new Error("GitHub gave no text.");
  let end = "";
  const decoder = new TextDecoder();
  let read = 0;
  for await (const chunk of text.body) {
    read += chunk.length;
    if (read > MOST_TEXT) throw new Error("GitHub gave too much text.");
    end = (end + decoder.decode(chunk, { stream: true })).slice(-256 * 1024);
  }
  return without(token, end);
}

const HIDDEN = "GitHub does not show it. It was deleted, or this account may not see it.";
const NO = ["NOT_FOUND", "FORBIDDEN", "UNPROCESSABLE", "INSUFFICIENT_SCOPES"];

/** GraphQL can answer in part. `hidden` has the names on the way to everything that it did not say. */
export async function graphql(host, query, variables) {
  const { data, errors = [] } = await send(host, "POST", "/graphql", { query, variables });
  if (!data || Object.values(data).includes(null)) {
    const words = errors.map(({ message }) => message).join(" ");
    const missing = errors.some(({ type }) => type === "NOT_FOUND");
    // A failed mutation can have no node even when GitHub has accepted the write.
    if (reads(query)) {
      if (data?.viewer === null) throw denied(signIn(host), true);
      if (!data?.node && (missing || errors.some(({ type }) => ["FORBIDDEN", "INSUFFICIENT_SCOPES"].includes(type)))) {
        throw denied(missing ? HIDDEN : `GitHub refused it: ${words}`);
      }
    }
    if (missing) throw new Refused(HIDDEN);
    throw errors.length && errors.every(({ type }) => NO.includes(type)) ? new Refused(`GitHub refused it: ${words}`) : new Error(`GitHub gave no clear answer. ${words}`.trim());
  }
  return { ...data, hidden: new Set(errors.flatMap(({ path = [] }) => path)) };
}
