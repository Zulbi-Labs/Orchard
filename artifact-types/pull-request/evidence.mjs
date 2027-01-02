// A request is a dated event. The pending list can change without another event.
import { graphql, send } from "./github.mjs";

function subject(host, who) {
  if (!who?.databaseId) return;
  const type = { User: "person", Team: "team" }[who.__typename];
  if (type) return { type, id: `${host}/${who.databaseId}` };
}

function voterOf(host, who) {
  if (who?.databaseId && who.__typename === "Bot") return { type: "app", id: `${host}/${who.databaseId}` };
  return subject(host, who);
}

export function requests(host, asked, by) {
  return asked.filter((event) => event.__typename === "ReviewRequestedEvent" && event.id).map((event) => ({
    id: `request-${event.id}`, type: "request", text: "Review requested", at: event.createdAt,
    ...(event.actor && by(event.actor)), for: subject(host, event.requestedReviewer),
  }));
}

const line = (text) => text && text.trim() === text && !/[\p{C}\p{Zl}\p{Zp}\p{Default_Ignorable_Code_Point}]/u.test(text) && [...text].length <= 200;
const section = (items, partial, newest = false) => ({ status: partial || items.length > 200 ? "partial" : "complete", items: newest ? items.slice(-200) : items.slice(0, 200) });
const answer = (value) => value === true ? "yes" : value === false ? "no" : "unknown";

export const mayApprove = ({ author, authorCanPushToRepository }) => authorCanPushToRepository && author?.__typename === "User";

export function evidence(host, pr, hidden, reading, checks, complete, opinions) {
  const pending = pr.reviewRequests;
  const reviewers = (pending?.nodes ?? []).flatMap((one) => {
    const who = subject(host, one?.requestedReviewer);
    return who ? [{ subject: who, requested: true }] : [];
  });
  const reviews = new Map([...pr.reviews.nodes, ...opinions].filter((one) => one.state !== "PENDING").map((one) => [one.fullDatabaseId, one]));
  // Only the source can identify the current opinion. Array order, names and a cut history cannot.
  const current = new Set(opinions.map((one) => one.fullDatabaseId));
  function counts(review) {
    if (!["APPROVED", "CHANGES_REQUESTED"].includes(review.state)) return "no";
    if (hidden.has("opinions") || !review.fullDatabaseId || !review.author?.databaseId) return "unknown";
    if (!current.has(review.fullDatabaseId)) return "no";
    if (typeof review.authorCanPushToRepository !== "boolean") return "unknown";
    if (review.state === "CHANGES_REQUESTED") return answer(review.authorCanPushToRepository);
    if (!review.commit?.oid) return "unknown";
    return answer(mayApprove(review) && review.commit.oid === pr.headRefOid);
  }
  const votes = [...reviews.values()].map((review) => ({
    counts: counts(review),
    voterType: voterOf(host, review.author)?.type,
    voter: review.author?.databaseId ? `${host}/${review.author.databaseId}` : undefined,
    vote: { APPROVED: "approved", CHANGES_REQUESTED: "opposed", COMMENTED: "commented", DISMISSED: "withdrawn" }[review.state] ?? "unknown",
    version: review.commit?.oid,
  }));
  const trial = pr.potentialMergeCommit?.oid && pr.baseRefOid && !hidden.has("baseRefOid") && !hidden.has("potentialMergeCommit");
  const uncertain = !trial && checks.some((check) => check.on === "test_merge");
  const runs = checks.filter((check) => line(check.name)).map((check) => ({
    title: check.name,
    version: check.on === "head" ? pr.headRefOid : pr.potentialMergeCommit?.oid,
    ...(check.on === "test_merge" && trial && { testMerge: true }),
    result: check.state === "missing" ? "waiting" : check.state,
    required: answer(check.required),
  }));
  const discussion = reading.entries.filter(({ type }) => type !== "request").map(({ id }) => ({ entry: id }));
  return {
    reviewers: !pending || hidden.has("reviewRequests") ? { status: "unknown" } : section(reviewers, reviewers.length !== pending.totalCount),
    votes: section(votes, pr.reviews.pageInfo.hasPreviousPage || hidden.has("reviews") || hidden.has("opinions"), true),
    checks: section(runs, uncertain || runs.length !== checks.length || !complete || hidden.has("statusCheckRollup") || hidden.has("potentialMergeCommit")),
    discussion: section(discussion, reading.more || hidden.has("threads") || hidden.has("comments") || hidden.has("reviews"), true),
  };
}

export async function comparison(host, id, pr, viewer, version) {
  if (pr.headRefOid !== version || !pr.baseRefOid) throw new Error("The comparison changed.");
  const items = [];
  let partial = pr.changedFiles > 200;
  for (let page = 1; page <= Math.min(2, Math.ceil(pr.changedFiles / 100)); page++) {
    const path = `/repos/${pr.repository.nameWithOwner}/pulls/${pr.number}/files?per_page=100&page=${page}`;
    let files;
    try {
      files = await send(host, "GET", path);
    } catch (error) {
      if (error.invalidSignIn) throw error;
      return { status: error.denied ? "denied" : "unknown" };
    }
    for (const file of files) {
      if (!file.patch || !line(file.filename)) {
        partial = true;
        continue;
      }
      const lines = file.patch.split("\n");
      if (lines.filter((s) => s.startsWith("+")).length !== file.additions || lines.filter((s) => s.startsWith("-")).length !== file.deletions) partial = true;
      const patch = [...file.patch].slice(0, 16_000).join("");
      if (patch !== file.patch) partial = true;
      items.push({ path: file.filename, patch });
    }
  }
  const now = await graphql(host, "query($id: ID!) { viewer { id } node(id: $id) { ... on PullRequest { headRefOid baseRefOid url } } }", { id });
  if (now.viewer.id !== viewer.id || now.node.url !== pr.url || now.node.headRefOid !== version || now.node.baseRefOid !== pr.baseRefOid) throw new Error("The comparison changed.");
  return section(items, partial || items.length !== pr.changedFiles || new Set(items.map((one) => one.path)).size !== items.length);
}

// Keep the latest contiguous entry window. Every shortened section says so.
export function withinBudget(id, reading, room) {
  const size = (value) => Buffer.byteLength(JSON.stringify(value));
  const parts = reading.details.parts;
  const limit = Math.min(room, 256 * 1024) - 1;
  while (size({ id, reading }) > limit) {
    const biggest = Object.values(parts).filter((part) => part.items?.length).sort((a, b) => size(b) - size(a))[0];
    if (biggest) {
      const cut = Math.ceil(biggest.items.length / 4);
      if (biggest === parts.votes || biggest === parts.discussion) biggest.items.splice(0, cut);
      else biggest.items.length -= cut;
      biggest.status = "partial";
    } else if (reading.entries?.length) {
      reading.entries.splice(0, Math.ceil(reading.entries.length / 4));
      reading.more = true;
      parts.discussion.status = "partial";
    } else throw new Error("The reading was too large.");
  }
  // A short reading can leave older entries in the store. Never bring back a hidden comment from one of them.
  const shown = new Set((reading.entries ?? []).map(({ id }) => id));
  for (const talk of reading.data?.conversations ?? []) {
    const comments = talk.comments.filter((id) => shown.has(id));
    if (comments.length !== talk.comments.length) {
      talk.partial = true;
      delete talk.request;
      delete talk.earlierRequest;
      talk.comments = comments;
    }
  }
  return reading;
}

// For display only. A name can change or be shared. Every comparison uses the source ID.
export function accountsOf(host, pr, asked, opinions, unapproved) {
  const names = new Map();
  const waiting = new Map();
  function add(who, voter = false) {
    const of = voter ? voterOf(host, who) : subject(host, who);
    const name = who?.login ?? who?.combinedSlug;
    if (!of || !name) return;
    const key = `${of.type}/${of.id}`;
    names.set(key, names.has(key) && names.get(key) !== name ? null : name);
  }
  for (const review of [...pr.reviews.nodes, ...opinions]) if (review.state !== "PENDING") add(review.author, true);
  for (const event of asked) if (event.__typename === "ReviewRequestedEvent") add(event.requestedReviewer);
  for (const request of pr.reviewRequests?.nodes ?? []) add(request?.requestedReviewer);
  // A comment can remove a pending request without satisfying the existing approval rule.
  if (unapproved) {
    const pending = new Set(unapproved.map(({ id }) => id));
    for (const { requestedReviewer: recipient } of asked) {
      const who = subject(host, recipient);
      if (who) waiting.set(`${who.type}/${who.id}`, pending.has(recipient.id));
    }
  }
  return [...names].flatMap(([id, name]) => name ? [{ id, name, waiting: waiting.get(id) }] : []);
}
