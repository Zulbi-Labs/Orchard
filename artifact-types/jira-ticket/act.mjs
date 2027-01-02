// Changes one ticket. Jira compares no version, so each action reads the ticket right before.
import { isCloud, me, personOf, Refused, send } from "./jira.mjs";
import { commentsOf, historyOf, linkTo, movesOf, read, versionOf } from "./look.mjs";
import { same, short, written } from "./words.mjs";

/** Jira keeps this beside a comment but not on its page. It proves later which operation wrote the comment. */
const MARK = "orchard.operation";
/** The same for a step, in the history of the ticket. */
const markOf = (operation) => ({ type: MARK, extraData: { operation } });

let sent = false;
function write(...request) {
  sent = true;
  return send(...request);
}

function no(why) {
  throw new Refused(why);
}

/** Names the version only if nothing else is another one, because then it could be somebody else's work. */
async function after(base, id, settings, expected) {
  try {
    const now = await read(base, id, settings);
    return { now, ...(versionOf(now) === versionOf(expected) && { version: versionOf(now) }) };
  } catch {
    // It happened all the same.
    return {};
  }
}

const named = (version) => version && { version };

const actions = {
  async comment({ base, id, text, operation }) {
    if (!text.trim()) no("The comment has no words.");
    const { id: number } = await write(base, "POST", `/issue/${id}/comment`, {
      body: isCloud(base) ? written(text) : text,
      properties: [{ key: MARK, value: { operation } }],
    });
    if (!number) throw new Error("Jira took the comment, but does not say which one it is.");
    return { says: "The comment is there.", entry: `comment-${number}` };
  },

  async move({ base, id, settings, ticket, to, operation }) {
    if (same(ticket.status.name, to)) return { says: `It is in “${ticket.status.name}” already.`, version: versionOf(ticket) };
    const moves = await movesOf(base, id, ticket);
    // Never by the name of a step alone, because the yes is about a state.
    const exact = moves.filter(({ name }) => same(name, to));
    const other = moves.filter(({ to: state }) => same(state.name, to));
    const [move, ...more] = exact.length ? exact : other;
    const names = (all) => all.map(({ name }) => `“${name}”`).join(", ");
    if (!move) no(`From “${ticket.status.name}” Jira offers no way to “${short(to)}” now${moves.length ? `, only to: ${names(moves)}` : ", and none to anywhere else for this account"}.`);
    if (more.length) no(`More than one step fits “${short(to)}”. ${exact.length ? "Only Jira itself can tell them apart." : `Name one of: ${names([move, ...more])}.`}`);
    if (move.needs.length) no(`Jira wants something more for this step: ${move.needs.join(", ")}. This artifact type cannot fill that in, so do the step in Jira: ${linkTo(base, ticket.key)}`);
    await write(base, "POST", `/issue/${id}/transitions`, { transition: { id: move.id }, historyMetadata: markOf(operation) });
    const { now, version } = await after(base, id, settings, { ...ticket, status: move.to });
    // A workflow can go on by itself, so without a look nobody knows where it is.
    if (!now) return { says: "Jira took the step. The ticket could not be read after it." };
    return { says: now.status.id !== move.to.id ? `Jira took the step, and it is in “${now.status.name}” now.` : `It is in “${move.to.name}” now.`, ...named(version) };
  },

  async assign({ base, id, settings, ticket, who }) {
    const nobody = same(who, "nobody");
    const person = nobody ? null : same(who, "me") ? await me(base) : await personCalled(base, ticket.key, who);
    // Somebody whose account was deleted has no ID, and is still not nobody.
    if (nobody ? !ticket.assignee : ticket.assignee?.id === person.id) return { says: nobody ? "Nobody has it already." : `${person.name} has it already.`, version: versionOf(ticket) };
    await write(base, "PUT", `/issue/${id}/assignee`, person ? person.own : isCloud(base) ? { accountId: null } : { name: null });
    const { version } = await after(base, id, settings, { ...ticket, assignee: person });
    return { says: nobody ? "Nobody has it now." : `${person.name} has it now.`, ...named(version) };
  },
};

/** Exactly one person who may have this ticket. Both searches also find those whose name only begins like that. */
async function personCalled(base, key, who) {
  const byHand = `Do it in Jira: ${linkTo(base, key)}`;
  const isIt = ({ displayName, emailAddress, name }) => [displayName, emailAddress, name].some((one) => one && same(one, who));
  const { found, whole } = await (isCloud(base) ? searchCloud : searchServer)(base, key, who.trim());
  const fits = [];
  for (const user of found.filter(isIt)) {
    if (fits.length < 2 && await mayHaveIt(base, key, user)) fits.push(user);
  }
  if (fits.length > 1) no(`More than one person is called “${short(who)}”. Name the e-mail address of the right one. If Jira hides it, only Jira can tell them apart. ${byHand}`);
  if (!whole) no(`Jira knows too many people whose name begins like “${short(who)}”, and does not give all of them. So nobody can tell whether it is only one. ${byHand}`);
  const person = personOf(base, fits[0]);
  if (person?.id) return person;
  const others = found.slice(0, 5).map(({ displayName }) => displayName).filter(Boolean).join(", ");
  const hidden = who.includes("@") ? " The e-mail address can be hidden there, so try the full name." : "";
  return no(`Jira shows nobody who is called exactly “${short(who)}” and may have this ticket.${hidden} ${byHand}${others ? ` Similar: ${others}` : ""}`);
}

const people = (found) => (Array.isArray(found) ? found : no("Jira gave no list of people."));

/** The search for those who may have the ticket looks at the first users and leaves some out, so its end shows nowhere. This one leaves out first and then counts, up to the thousandth. */
async function searchCloud(base, _, query) {
  const found = [];
  while (found.length < 1000) {
    const page = people(await send(base, "GET", `/user/search?${new URLSearchParams({ query, startAt: found.length, maxResults: 100 })}`));
    if (!page.length) return { found, whole: true };
    found.push(...page);
  }
  return { found, whole: false };
}

/** A server has no further pages, and gives 100 at most. */
async function searchServer(base, issueKey, username) {
  const found = people(await send(base, "GET", `/user/assignable/search?${new URLSearchParams({ username, issueKey, maxResults: 100 })}`));
  return { found, whole: found.length < 100 };
}

async function mayHaveIt(base, issueKey, { accountId }) {
  if (!isCloud(base)) return true;
  return people(await send(base, "GET", `/user/assignable/search?${new URLSearchParams({ accountId, issueKey })}`)).some((one) => one.accountId === accountId);
}

export async function act(base, id, { artifact: { version }, action, input, operation, settings, account }) {
  try {
    // Without it, somebody whose sign-in ended would hear that the ticket is gone.
    const mine = await me(base);
    if (account && account !== mine.id) no("The signed-in account changed. Check again.");
    const ticket = await read(base, id, settings);
    if (versionOf(ticket) !== version) no(`Somebody changed it since you looked. It is in “${ticket.status.name}” now.`);
    return { did: await actions[action]({ ...input, base, id, settings, ticket, operation }) };
  } catch (error) {
    return sent && !(error instanceof Refused) ? { unsure: error.message } : { refused: error.message };
  }
}

/** Each comment of this account has to be asked for its mark alone. */
const MOST_ASKED = 20;

const traces = {
  async comment(base, id, operation, mine) {
    const { comments } = await commentsOf(base, id, 100);
    for (const comment of comments.filter(({ author }) => personOf(base, author)?.id === mine.id).slice(0, MOST_ASKED)) {
      const mark = await send(base, "GET", `/comment/${comment.id}/properties/${MARK}`).catch((error) => {
        if (error instanceof Refused && !error.notBefore) return null;
        throw error;
      });
      if (mark?.value?.operation === operation) return { says: "The comment is there.", entry: `comment-${comment.id}` };
    }
  },

  async move(base, id, operation, mine, settings) {
    const { issue } = await read(base, id, settings, { history: true });
    const { changes } = await historyOf(base, id, issue);
    const step = changes.find(({ author, historyMetadata }) => personOf(base, author)?.id === mine.id && historyMetadata?.type === MARK && historyMetadata.extraData?.operation === operation);
    const moved = step?.items?.find(({ field, fieldId }) => (fieldId ?? field) === "status");
    return step && { says: moved ? `It went to “${moved.toString}”.` : "It took the step." };
  },
};

export async function didIt(base, id, { action, operation, settings }) {
  try {
    const trace = await traces[action](base, id, operation, await me(base), settings);
    if (trace) return { did: trace };
    return { unsure: "Jira shows no sign of it. It can still have happened, so look there before you try again." };
  } catch (error) {
    return { unsure: error.message };
  }
}
