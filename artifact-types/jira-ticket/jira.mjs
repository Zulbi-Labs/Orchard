// Talks to one Jira: a site of Atlassian's Cloud, or somebody's own server (Data Center).
const outside = process.env.ORCHARD_OUTSIDE;

/** Jira itself said no, so nothing happened there. Any other error leaves that open. */
export class Refused extends Error {}

const at = (text) => {
  const { host, pathname } = new URL(`https://${text.replace(/^https:\/\//, "")}`);
  return host + pathname.replace(/\/+$/, "");
};

/** What `orchard-jira-sign-in` printed: `<token>,<address>,<e-mail>,<cloud ID>`, and `;` before the next one. A server of one's own has no e-mail. */
const signIns = new Map((process.env.ORCHARD_TOKEN ?? "").split(";").map((one) => one.split(","))
  .filter(([token, address]) => token && address && URL.canParse(`https://${address}`))
  .map(([token, address, email, cloud]) => [at(address), {
    cloud: Boolean(email),
    api: !email ? `https://${at(address)}/rest/api/2` : cloud ? `https://api.atlassian.com/ex/jira/${cloud}/rest/api/3` : `https://${at(address)}/rest/api/3`,
    secrets: [token, Buffer.from(`${email}:${token}`).toString("base64")],
    says: email ? `Basic ${Buffer.from(`${email}:${token}`).toString("base64")}` : `Bearer ${token}`,
  }]));

/** The addresses that have a sign-in. Nothing is ever sent to another one. */
export const known = [...signIns.keys()];
export const isCloud = (base) => signIns.get(base)?.cloud;

const NO_SIGN_IN = "This program has no sign-in for that Jira. The program orchard-jira-sign-in has to print one. The page README.md of this artifact type says how.";
const OVER = "Jira does not accept the sign-in any more. Make a new token there, and put it where orchard-jira-sign-in reads it. At Atlassian's Cloud each token ends after a year at the latest.";
const LOCKED = "Jira wants a person to sign in first, because too many sign-ins failed. Do that once in a browser.";
const HIDDEN = "Jira does not show it. It was deleted, or this account may not see it, and Jira does not say which.";
const AWAY = "Jira pointed to another address, and this program does not go there. Perhaps a page to sign in stands before it.";
const NO_JSON = "This is no answer of Jira's. Perhaps a page to sign in or to repair something stands before it.";
export const ODD = "Jira's answer lacks what its documentation promises.";
export const MOVED = "It changed while this program read it.";

/** Whoever goes on asking after a limit is held up longer. So the first one ends all requests of this run to that Jira. */
const stopped = new Map();
function limit(base, headers, Kind) {
  const from = Date.parse(headers.get("date") ?? "") || Date.now();
  const wait = headers.get("retry-after");
  // Both headers are optional, and then a minute is a guess.
  const end = wait && Number(wait) >= 0 ? from + Math.max(1, Number(wait)) * 1000 : Date.parse(headers.get("x-ratelimit-reset") ?? "") || from + 60_000;
  const why = new Kind("Jira answers this account no more questions for a while, because there were too many.");
  why.notBefore = new Date(Math.min(end, from + 86_400_000)).toISOString();
  stopped.set(base, why);
  return why;
}

function parse(text) {
  try {
    return JSON.parse(text);
  } catch {
    return undefined;
  }
}

export async function send(base, method, path, body) {
  if (stopped.has(base)) throw stopped.get(base);
  const signIn = signIns.get(base);
  if (!signIn) throw new Refused(NO_SIGN_IN);
  const url = `${signIn.api}${path}`;
  const [answer, text] = await fetch(outside ? `${outside}/${url}` : url, {
    method,
    headers: { accept: "application/json", authorization: signIn.says, "content-type": "application/json" },
    body: body && JSON.stringify(body),
    // Another address may be another server, and a change that is sent on can arrive as a mere question.
    redirect: "manual",
    signal: AbortSignal.timeout(25_000),
  }).then(async (answer) => [answer, await answer.text()]).catch(() => {
    throw new Error("Jira could not be reached, or gave no whole answer in time.");
  });
  const { status, headers, ok } = answer;
  // A server can repeat in its words what it was sent.
  const said = parse(signIn.secrets.reduce((all, secret) => all.replaceAll(secret, "…"), text));
  const words = [...(said?.errorMessages ?? []), ...Object.entries(said?.errors ?? {}).map(([field, why]) => `${field}: ${why}`)].join(" ");
  if (status === 429) throw limit(base, headers, Refused);
  if (status === 503 && headers.has("retry-after")) throw limit(base, headers, Error);
  // A change can have happened before the trouble, or behind the address that somebody pointed away from.
  if (body && status >= 500) throw new Error(`Jira has a problem of its own (${status}).`);
  if (body && status >= 300 && status < 400) throw new Error(AWAY);
  // Jira answers somebody with a wrong sign-in like a stranger, also with 200, and says it only here.
  const login = headers.get("x-seraph-loginreason") ?? "";
  if (login.includes("AUTHENTICATION_DENIED") && !(ok && body)) throw new Refused(LOCKED);
  if (login.includes("AUTHENTICATED_FAILED") && !(ok && body)) throw new Refused(OVER);
  // A server of one's own says 401 too if this account may not give a ticket to somebody.
  if (status === 401) throw new Refused(body ? "Jira says that this account may not do that, or that its sign-in ended just now." : OVER);
  if (status >= 300 && status < 400) throw new Refused(AWAY);
  if (status === 403) throw new Refused(`Jira does not let this account do that. ${words}`.trim());
  if (status === 404) throw new Refused(HIDDEN);
  if (status >= 400 && status < 500 && status !== 408) throw new Refused(`Jira refused it: ${words || `it says no more than ${status}.`}`);
  if (!ok) throw new Error(`Jira has a problem of its own (${status}).`);
  if (status !== 204 && !said) throw new Error(NO_JSON);
  return said;
}

const accounts = new Map();
/** Whose sign-in it is. It comes first in each run, because without a sign-in that counts a ticket looks like a deleted one. */
export async function me(base) {
  if (!accounts.has(base)) accounts.set(base, personOf(base, await send(base, "GET", "/myself")));
  const mine = accounts.get(base);
  if (!mine?.id) throw new Error(ODD);
  return mine;
}

/** The Cloud calls every deleted account "unknown", so that is nobody's ID. */
export function personOf(base, user) {
  if (!user) return null;
  const id = isCloud(base) ? user.accountId : user.key ?? user.name;
  return { name: user.displayName || user.name || "somebody who is not shown", ...(id && id !== "unknown" && { id: `${base}/${id}`, own: isCloud(base) ? { accountId: id } : { name: user.name } }) };
}
