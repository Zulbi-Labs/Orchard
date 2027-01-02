// Talks to slack.com, and to nothing else.
const outside = process.env.ORCHARD_OUTSIDE;

/** Slack itself said no, so nothing happened there. Any other error leaves that open. */
export class Refused extends Error {}

/** What `orchard-slack-sign-in` printed: a token, and `;` before the next one. */
const tokens = (process.env.ORCHARD_TOKEN ?? "").split(";").map((one) => one.trim()).filter(Boolean);

const NO_SIGN_IN = "This program has no token for Slack. The program orchard-slack-sign-in has to print one. The page README.md of this artifact type says how.";
const OVER = "Slack does not accept the token any more. Take a new one from the page of your app, and put it where orchard-slack-sign-in reads it.";
const HIDDEN = "Slack does not show this channel. It is private and the app is not in it, or it is gone, and Slack does not say which.";
const NOT_IN = "The app is not in this channel. Invite it there: write /invite and @ with its name.";
const CLOSED = "Slack lets nobody write there, or not this account.";
const DENIED = "Slack does not allow this account to do that.";
export const ODD = "Slack's answer lacks what its documentation promises.";

/** Slack's words for a no. After any other one, such as `internal_error`, it can have happened all the same. */
const SAYS = {
  invalid_auth: OVER, not_authed: OVER, token_expired: OVER, token_revoked: OVER, account_inactive: OVER,
  channel_not_found: HIDDEN, not_in_channel: NOT_IN,
  thread_not_found: "Slack does not find this thread. It was deleted, or Slack does not show it any more, and it does not say which.",
  message_not_found: "Slack does not find this message any more.",
  is_archived: "The channel is archived, so nobody can write there.",
  restricted_action: CLOSED, restricted_action_read_only_channel: CLOSED, restricted_action_thread_only_channel: CLOSED, restricted_action_non_threadable_channel: CLOSED, posting_to_channel_denied: CLOSED,
  restricted_action_thread_locked: "The thread is locked.", thread_locked: "The thread is locked.",
  cannot_reply_to_message: "Nobody can answer this kind of message.", not_reactable: "Nobody can react to this kind of message.",
  invalid_name: "Slack knows no emoji of that name.",
  too_many_emoji: "This message has as many different reactions as Slack allows.", too_many_reactions: "This account has as many reactions there as Slack allows.",
  message_limit_exceeded: "The workspace has written as many messages as Slack allows it.",
  access_denied: DENIED, no_permission: DENIED, no_access: DENIED, ekm_access_denied: DENIED, enterprise_is_restricted: DENIED, team_access_not_granted: DENIED, app_access_restricted: DENIED,
  method_not_supported_for_channel_type: "This is no channel with threads that this artifact type reads.",
};

/** These are a no as well, but only somebody who changes this program understands them. */
const PLAIN = ["user_not_found", "user_not_visible", "bot_not_found", "already_reacted", "no_text", "bad_timestamp", "invalid_arguments", "invalid_metadata_format", "invalid_metadata_schema", "metadata_too_large", "metadata_must_be_sent_from_app", "not_allowed_token_type", "org_login_required", "two_factor_setup_required"];

/** Whoever goes on asking after a limit is held up longer. So the first one ends all requests of this run with that token. */
const stopped = new Map();
function limit(token, headers) {
  const from = Date.parse(headers.get("date") ?? "") || Date.now();
  const wait = Number(headers.get("retry-after") ?? "") || 60;
  const why = new Refused("Slack answers this app no more questions for a while, because there were too many.");
  why.notBefore = new Date(from + Math.min(Math.max(1, wait), 86_400) * 1000).toISOString();
  stopped.set(token, why);
  return why;
}

function parse(text) {
  try {
    return JSON.parse(text);
  } catch {
    return undefined;
  }
}

async function send(token, method, name, args) {
  if (stopped.has(token)) throw stopped.get(token);
  const post = method === "POST";
  const url = `https://slack.com/api/${name}${post ? "" : `?${new URLSearchParams(args)}`}`;
  const [answer, text] = await fetch(outside ? `${outside}/${url}` : url, {
    method,
    headers: { accept: "application/json", authorization: `Bearer ${token}`, ...(post && { "content-type": "application/json; charset=utf-8" }) },
    body: post ? JSON.stringify(args) : undefined,
    // Another address may be another server.
    redirect: "manual",
    signal: AbortSignal.timeout(25_000),
  }).then(async (answer) => [answer, await answer.text()]).catch(() => {
    throw new Error("Slack could not be reached, or gave no whole answer in time.");
  });
  if (answer.status === 429) throw limit(token, answer.headers);
  // Slack says each no of its own with 200. So nobody knows what any other number means for a message.
  if (answer.status !== 200) throw new Error(`Slack did not answer as it should (${answer.status}).`);
  const said = parse(tokens.reduce((all, secret) => all.replaceAll(secret, "…"), text));
  if (typeof said?.ok !== "boolean") throw new Error("This is no answer of Slack's. Perhaps a page to sign in or to repair something stands before it.");
  if (said.ok) return said;
  const { error, needed } = said;
  if (error === "ratelimited" || error === "rate_limited") throw limit(token, answer.headers);
  const why = error === "missing_scope" ? `The token may not do that. Give the app the scope ${needed ?? "that README.md names"} on its page, install it again, and take the new token.` : SAYS[error];
  const Kind = why || PLAIN.includes(error) ? Refused : Error;
  throw Object.assign(new Kind(why ?? `Slack said “${error}”.`), { code: error });
}

/** Whose token it is and for which workspace. Slack says it for each token, so nobody has to write it down. */
async function account(token) {
  const { url, team_id: team, team: workspace, user_id: user, user: name, bot_id: bot, enterprise_id: org } = await send(token, "POST", "auth.test", {});
  if (!URL.canParse(url) || !team || !user) throw new Error(ODD);
  return {
    // What people are called there, for the whole run.
    names: new Map(),
    host: new URL(url).host, team, workspace, user, name, bot, org,
    get: (method, args) => send(token, "GET", method, args),
    post: (method, args) => send(token, "POST", method, args),
  };
}

let accounts;
/** Whose each token is, in their order, or why Slack does not say it. */
const allAccounts = () => accounts ??= Promise.all(tokens.map((token, at) => account(token).catch((error) => {
  if (tokens.length > 1) error.message += ` That is token ${at + 1} of ${tokens.length}.`;
  return { error };
})));

/** The first one that `fits`. One that says nothing could be it, and the next one could write under another name. So it ends the search. */
export async function accountFor(fits, none) {
  if (!tokens.length) throw new Refused(NO_SIGN_IN);
  const all = await allAccounts();
  for (const one of all) {
    if (one.error) throw one.error;
    if (await fits(one)) return one;
  }
  throw new Refused(none([...new Set(all.map(({ host }) => host))].join(", ")));
}

/** Whether this account wrote it. An app has a number as a user and another one as an app. */
export const isOwn = ({ user, bot }, message) => (message.user ? message.user === user : Boolean(bot) && message.bot_id === bot);
