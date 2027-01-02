// Reads one ticket, with everything that is so now.
import { createHash } from "node:crypto";
import { isCloud, me, MOVED, ODD, personOf, send } from "./jira.mjs";
import { plain, same, short } from "./words.mjs";

/** Jira's three categories. Every state of every workflow is in one of them, whatever it is called. */
const STATES = { new: "to_do", indeterminate: "in_progress", done: "done" };
/** The type of the field, because its name and number are others in each Jira. */
const SPRINT = "com.pyxis.greenhopper.jira:gh-sprint";
const MOST = 200;

const stateOf = (status) => STATES[status?.statusCategory?.key] ?? null;

/** The Cloud says a sprint as an object, a server of one's own as the text of one. */
function sprintNames(all) {
  const part = (text, name) => text.match(new RegExp(`[[,]${name}=(.*?)(?:,\\w+=|\\]$)`, "s"))?.[1];
  return all.map((one) => (typeof one === "string" ? { name: part(one, "name"), state: part(one, "state") } : one))
    .filter(({ state }) => state?.toLowerCase() !== "closed").map(({ name }) => name).filter(Boolean).sort();
}

function blockersOf(base, links, words) {
  return links.flatMap(({ type, inwardIssue, outwardIssue }) => {
    const [says, other] = inwardIssue ? [type?.inward, inwardIssue] : [type?.outward, outwardIssue];
    if (!other || !words.some((one) => same(one, says ?? ""))) return [];
    return [{ key: other.key, title: other.fields?.summary ?? "", status: other.fields?.status?.name ?? "", state: stateOf(other.fields?.status), link: linkTo(base, other.key) }];
    // Jira promises no order, and another one is no change.
  }).sort((one, other) => (one.key < other.key ? -1 : 1));
}

export const linkTo = (base, key) => new URL(`https://${base}/browse/${encodeURIComponent(key)}`).href;

/** The ticket itself. Its history comes along only at a server of one's own, which has no other way to it. */
export async function read(base, id, settings, { history } = {}) {
  const expand = history && !isCloud(base) ? "schema,changelog" : "schema";
  const issue = await send(base, "GET", `/issue/${id}?fields=*all,-comment,-worklog,-attachment&expand=${expand}`);
  const { key, fields, schema = {} } = issue;
  if (!key || !fields?.project?.key || !fields.status?.id) throw new Error(ODD);
  const sprint = Object.keys(schema).find((name) => schema[name]?.custom === SPRINT);
  return {
    issue, key, title: fields.summary ?? "", project: fields.project, status: fields.status,
    description: plain(fields.description),
    assignee: personOf(base, fields.assignee), creator: personOf(base, fields.creator),
    type: fields.issuetype?.name, priority: fields.priority?.name ?? "none",
    sprint: sprint && (sprintNames(fields[sprint] ?? []).join(", ") || "none"),
    release: fields.fixVersions && (fields.fixVersions.map(({ name }) => name).sort().join(", ") || "none"),
    blockers: blockersOf(base, fields.issuelinks ?? [], settings.blocked_by.split(",")),
  };
}

/** The order of keys means nothing in JSON, and something between here and Jira can change it. */
const sorted = (_, value) => (value && typeof value === "object" && !Array.isArray(value) ? Object.fromEntries(Object.entries(value).sort(([one], [other]) => (one < other ? -1 : 1))) : value);

/** What a yes is about. Jira has no such number, and its time of the last change moves with each comment and vote. */
export function versionOf({ issue, key, title, status, assignee, type, priority, sprint, release, blockers }) {
  // The description as Jira keeps it, because its plain text leaves something out. A deleted account has no ID, and still has the ticket.
  const all = [key, title, issue.fields.description ?? null, status.id, Boolean(assignee), assignee?.id ?? null, type, priority, sprint, release, blockers.map(({ key, state }) => [key, state])];
  return createHash("sha256").update(JSON.stringify(all, sorted)).digest("hex").slice(0, 40);
}

const isEmpty = (value) => value === undefined || value === null || value === "" || (Array.isArray(value) && !value.length);

/** The ways that Jira offers for this ticket, this account and this moment, each by the state that it leads to. If two lead to the same one, the name says the step too. */
export async function movesOf(base, id, { issue }) {
  const { transitions } = await send(base, "GET", `/issue/${id}/transitions?expand=transitions.fields`) ?? {};
  if (!Array.isArray(transitions)) throw new Error(ODD);
  const all = transitions.filter(({ isAvailable, to }) => isAvailable !== false && to?.id);
  return all.map((one) => ({
    id: one.id, step: one.name, to: one.to,
    name: all.filter(({ to }) => same(to.name, one.to.name)).length > 1 ? `${one.to.name} (${one.name})` : one.to.name,
    // A field that has a value already keeps it.
    needs: Object.entries(one.fields ?? {}).filter(([name, field]) => field.required && !field.hasDefaultValue && isEmpty(issue.fields[name])).map(([name, field]) => field.name ?? name),
  }));
}

/** The newest ones, the newest first. */
export async function commentsOf(base, id, most = MOST) {
  const all = new Map();
  for (let total = most, before = -1; all.size < Math.min(total, most) && all.size > before;) {
    before = all.size;
    const page = await send(base, "GET", `/issue/${id}/comment?startAt=${all.size}&maxResults=100&orderBy=-created`);
    if (!Array.isArray(page.comments)) throw new Error(ODD);
    // Behind one that was taken away meanwhile, another one would be missing.
    if (before && page.total !== total) throw new Error(MOVED);
    total = page.total;
    all.total = total;
    for (const comment of page.comments) all.set(comment.id, comment);
  }
  const comments = [...all.values()];
  const more = all.total > comments.length;
  if (more && Date.parse(comments[0]?.created) < Date.parse(comments.at(-1)?.created)) throw new Error("Jira gave the oldest comments first, so nobody can tell which ones are the newest.");
  return { comments, more };
}

/** The newest changes. The Cloud gives the oldest first, a page at a time. */
export async function historyOf(base, id, issue) {
  if (!isCloud(base)) {
    const { histories, total } = issue.changelog ?? {};
    if (!Array.isArray(histories)) throw new Error(ODD);
    return { changes: histories, more: total > histories.length };
  }
  const ask = async (from) => {
    const page = await send(base, "GET", `/issue/${id}/changelog?startAt=${from}&maxResults=100`);
    if (!Array.isArray(page.values) || typeof page.total !== "number") throw new Error(ODD);
    return page;
  };
  let page = await ask(0);
  let changes = page.values;
  let next = changes.length;
  const start = page.total - MOST > next ? page.total - MOST : 0;
  if (start) [changes, next] = [[], start];
  while (next < page.total) {
    page = await ask(next);
    if (!page.values.length) throw new Error(MOVED);
    changes = [...changes, ...page.values];
    next += page.values.length;
  }
  return { changes, more: start > 0 };
}

const cut = (text) => (text.length > 16_000 ? `${text.slice(0, 15_999)}…` : text);
const iso = (time) => new Date(time).toISOString();
const size = (value) => Buffer.byteLength(JSON.stringify(value));
/** Without an ID nobody knows who it was. */
const by = (person) => ({ by: { name: person?.name ?? "somebody who is not shown", ...(person?.id && { id: person.id }) } });

/** Each object of JavaScript has a `toString` that is no text. */
const value = (item, name, id) => (typeof item[name] === "string" && item[name]) || item[id] || "nothing";
function changed(item) {
  const [was, is] = [value(item, "fromString", "from"), value(item, "toString", "to")].map(String);
  const name = short(item.field ?? "Something");
  const field = name[0].toUpperCase() + name.slice(1);
  return Math.max(was.length, is.length) > 200 || /\n/.test(was + is) ? `${field} was edited` : `${field}: ${short(was, 200)} → ${short(is, 200)}`;
}

/** Everything that people wrote and did, oldest first. */
function entriesOf(base, { key, description, creator, issue }, { comments, more: older }, { changes, more: longer }, room) {
  const url = linkTo(base, key);
  const edits = changes.filter(({ items }) => items?.some(({ field, fieldId }) => (fieldId ?? field) === "description"));
  const last = edits.sort((one, other) => Date.parse(one.created) - Date.parse(other.created)).at(-1);
  // Whoever wrote these words, and not who the ticket is from.
  const writer = last ? personOf(base, last.author) : longer ? null : creator;
  const only = ({ visibility, jsdPublic }) => (visibility?.value ? `only for ${short(visibility.value)}` : jsdPublic === false && "only for the team");
  const entries = [
    ...(description ? [{ id: "description", type: "description", ...by(writer), text: cut(description), at: iso(last?.created ?? issue.fields.created), link: url }] : []),
    ...comments.map((comment) => {
      const [author, editor] = [comment.author, comment.updateAuthor].map((user) => personOf(base, user));
      // Somebody else can edit a comment, and then the words are theirs.
      const other = editor && editor.id !== author?.id;
      const where = only(comment);
      return {
        id: `comment-${comment.id}`, type: "comment", ...by(other ? { ...editor, name: `${editor.name}, who edited a comment of ${author?.name ?? "somebody"}` } : author),
        text: cut(plain(comment.body)), at: iso(comment.created), link: `${url}?focusedCommentId=${comment.id}`, ...(where && { where }),
      };
    }),
    ...changes.filter(({ items }) => items?.length).map((change) => (
      { id: `change-${change.id}`, type: "change", ...by(personOf(base, change.author)), text: cut(change.items.map(changed).join("\n")), at: iso(change.created), link: url })),
  ].sort((one, other) => (one.at < other.at ? -1 : 1));

  // Older than the start of a list that goes on, something is missing between the others.
  const start = (goesOn, list) => (goesOn ? list.map(({ created }) => iso(created)).sort()[0] ?? "" : "");
  const from = [start(older, comments), start(longer, changes)].sort().at(-1);
  const newest = entries.filter(({ at }) => at >= from).slice(-MOST).reverse();
  const end = newest.findIndex((entry) => (room -= size(entry)) < 0);
  const kept = newest.slice(0, end < 0 ? undefined : end).reverse();
  return { entries: kept, ...((older || longer || kept.length < entries.length) && { more: true }) };
}

/** `room` is how many bytes Orchard takes for this one. */
export async function look(base, id, settings, room) {
  const mine = await me(base);
  const ticket = await read(base, id, settings, { history: true });
  const moves = await movesOf(base, id, ticket);
  const comments = await commentsOf(base, id);
  const history = await historyOf(base, id, ticket.issue);

  const { key, title, project, status, assignee, type, priority, sprint, release, blockers } = ticket;
  const list = (all) => all.join(", ").slice(0, 2000) || "none";
  const open = blockers.filter(({ state }) => state !== "done");
  const data = {
    account: mine.id,
    postingName: mine.name === "somebody who is not shown" ? null : mine.name.slice(0, 200),
    moves: moves.map(({ name, step, to, needs }) => ({ name, step, state: stateOf(to), needs })).slice(0, 100),
    blockers: blockers.slice(0, 100),
    // In a long ticket it is older than the oldest entry that is still here.
    description: cut(ticket.description),
  };
  return {
    title: `${key}: ${title}`,
    link: linkTo(base, key),
    place: `${base}/${project.key}`,
    version: versionOf(ticket),
    actsAs: mine.name.slice(0, 200),
    fields: {
      state: stateOf(status),
      status: status.name,
      assigned: Boolean(assignee),
      mine: assignee?.id === mine.id,
      assignee: assignee?.name ?? "nobody",
      priority,
      type: type ?? null,
      sprint: sprint?.slice(0, 2000) ?? null,
      release: release?.slice(0, 2000) ?? null,
      // Nobody knows the state of a ticket that Jira does not show whole.
      open_blockers: blockers.some(({ state }) => !state) ? null : open.length,
      blocked_by: list(open.map((one) => one.key)),
      moves: list(moves.filter(({ needs }) => !needs.length).map(({ name }) => name)),
      project: project.name ?? project.key,
      key,
    },
    ...entriesOf(base, ticket, comments, history, room - size(data) - 20_000),
    data,
  };
}
