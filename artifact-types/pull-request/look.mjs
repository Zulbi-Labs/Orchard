// Reads one pull request, with everything that is so now.
import { apart, checksOf, countedOn, notPassed, ORDER, outcome, partsOf, requirementsOf, whyFailed } from "./checks.mjs";
import { accountsOf, comparison, evidence, mayApprove, requests, withinBudget } from "./evidence.mjs";
import { graphql } from "./github.mjs";
import { heldBy, LABELS } from "./labels.mjs";

const WHO = "__typename login ... on User { databaseId } ... on Bot { databaseId } ... on Mannequin { databaseId }";
const PAGE = "pageInfo { hasNextPage endCursor }";
const REVIEW = `fullDatabaseId state url submittedAt authorCanPushToRepository commit { oid } author { ${WHO} ... on Node { id } }`;

const ASKED = "__typename ... on Node { id } ... on Actor { login } ... on User { databaseId } ... on Team { combinedSlug databaseId }";

// Of the commit itself. The rollup has them too, but there is none while every workflow waits for somebody's yes.
const SUITES = "checkSuites(first: 100) { pageInfo { hasNextPage } nodes { conclusion updatedAt workflowRun { runNumber event workflow { databaseId name } } } }";
const contexts = (after) => `statusCheckRollup {
    contexts(first: 100${after}) { ${PAGE} nodes {
      ... on CheckRun { name status conclusion isRequired(pullRequestId: $id) detailsUrl url startedAt completedAt
        checkSuite { app { databaseId name } workflowRun { runNumber event workflow { databaseId name } } } }
      ... on StatusContext { context state isRequired(pullRequestId: $id) targetUrl description createdAt } } } }`;

/** Lists that have to be complete, because a field says something about all of them. */
const LISTS = {
  checks: contexts,
  // The commit that GitHub makes to try the merge. Some services check that one.
  testChecks: (after) => `potentialMergeCommit { oid ${after ? "" : SUITES} ${contexts(after)} }`,
  threads: (after) => `threads: reviewThreads(first: 100${after}) { ${PAGE} nodes {
    id isResolved isOutdated path line originalLine originalStartLine diffSide
    comments(last: 50) { pageInfo { hasPreviousPage } nodes {
      fullDatabaseId state isMinimized body url createdAt publishedAt updatedAt
      pullRequestReview { authorCanPushToRepository author { ${WHO} } }
      originalCommit { oid } replyTo { fullDatabaseId } author { ${WHO} } } } } }`,
  opinions: (after) => `opinions: latestOpinionatedReviews(first: 100${after}) { ${PAGE} nodes { ${REVIEW} } }`,
  // Everybody who was ever asked. GitHub's own list loses a person with any review, also one that only comments.
  asked: (after) => `asked: timelineItems(itemTypes: [REVIEW_REQUESTED_EVENT, REVIEW_REQUEST_REMOVED_EVENT], first: 100${after}) { ${PAGE} nodes {
    ... on ReviewRequestedEvent { __typename id actor { ${WHO} } createdAt requestedReviewer { ${ASKED} } }
    ... on ReviewRequestRemovedEvent { __typename createdAt requestedReviewer { ${ASKED} } } } }`,
  files: (after) => `files(first: 100${after}) { ${PAGE} nodes { path changeType additions deletions } }`,
};
const MOST_FILES = 300;

// Rules of the owner rest on whether it ever was a draft. filteredCount is about the whole history, whatever
// part of it is asked for. totalCount would be wrong: it counts entries of every type.
const ALL = `query($id: ID!) {
  viewer { login id ... on User { databaseId } }
  node(id: $id) { ... on PullRequest {
    number title url body state isDraft createdAt updatedAt headRefOid baseRefOid headRefName baseRefName isCrossRepository
    additions deletions changedFiles mergeable mergeStateStatus reviewDecision isInMergeQueue
    author { ${WHO} }
    headRepositoryOwner { login }
    repository { nameWithOwner defaultBranchRef { name } mergeCommitAllowed squashMergeAllowed rebaseMergeAllowed }
    baseRef {
      branchProtectionRule { requiredStatusChecks { context app { databaseId } } }
      refUpdateRule { requiredStatusCheckContexts }
      rules(first: 100) { pageInfo { hasNextPage } nodes { type parameters { ... on RequiredStatusChecksParameters { requiredStatusChecks { context integrationId } } } } }
    }
    tip: commits(last: 1) { nodes { commit { oid ${SUITES} } } }
    autoMergeRequest { enabledAt }
    mergeQueueEntry { position state }
    ${LABELS}
    reopens: timelineItems(itemTypes: REOPENED_EVENT, last: 1) { filteredCount }
    readied: timelineItems(itemTypes: READY_FOR_REVIEW_EVENT, last: 1) { filteredCount }
    redrafted: timelineItems(itemTypes: CONVERT_TO_DRAFT_EVENT, last: 1) { filteredCount }
    reviewRequests(first: 100) { totalCount nodes { asCodeOwner requestedReviewer { ${ASKED} } } }
    comments(last: 100) { pageInfo { hasPreviousPage } nodes { fullDatabaseId isMinimized body url createdAt author { ${WHO} } } }
    reviews(last: 100) { pageInfo { hasPreviousPage } nodes { ${REVIEW} body createdAt } }
    ${Object.values(LISTS).map((list) => list("")).join("\n")}
  } }
}`;

const listIn = (pr, name) => ({ checks: pr.statusCheckRollup, testChecks: pr.potentialMergeCommit?.statusCheckRollup }[name]?.contexts ?? pr[name]);
const isSame = (pr, now) => now.headRefOid === pr.headRefOid && (!now.potentialMergeCommit || now.potentialMergeCommit.oid === pr.potentialMergeCommit.oid);

async function whole(host, id, pr, hidden, name, most = Infinity) {
  let page = listIn(pr, name);
  const nodes = [...(page?.nodes ?? [])];
  while (page?.pageInfo.hasNextPage && nodes.length < most) {
    const { node, hidden: also } = await graphql(host, `query($id: ID!, $after: String!) { node(id: $id) { ... on PullRequest { headRefOid ${LISTS[name](", after: $after")} } } }`, {
      id,
      after: page.pageInfo.endCursor,
    });
    also.forEach((name) => hidden.add(name));
    page = listIn(node, name);
    if (!isSame(pr, node) || !page) throw new Error("It changed while this program read it.");
    nodes.push(...page.nodes);
  }
  return nodes.filter(Boolean);
}

/** The word of each account that counts, or else its last one. Those who want changes come first, then the newest. */
function reviewsOf(pr, opinions) {
  const words = new Map();
  for (const review of [...pr.reviews.nodes, ...opinions]) {
    if (review.state !== "PENDING") words.set(review.author ? `${review.author.__typename}/${review.author.login}` : review.fullDatabaseId, review);
  }
  return [...words.values()].map((review) => ({
    id: `review-${review.fullDatabaseId}`, by: review.author?.login ?? "ghost", app: review.author?.__typename === "Bot", state: review.state.toLowerCase(),
    may_approve: mayApprove(review), current: review.commit?.oid === pr.headRefOid, at: review.submittedAt, link: review.url,
  })).sort((one, other) => (other.state === "changes_requested") - (one.state === "changes_requested") || (one.at < other.at ? 1 : -1));
}

/** Which people and teams were asked and have not approved this commit since. Nobody knows if GitHub does not show one of them. */
async function withoutApproval(host, id, asked, opinions, version) {
  const last = new Map();
  for (const { __typename, createdAt, requestedReviewer: one } of asked) {
    if (!one) return null;
    if (one.__typename !== "Bot") {
      if (!one.id) return null;
      last.set(one.id, { ...one, at: createdAt, waits: __typename === "ReviewRequestedEvent" });
    }
  }
  const waits = [...last.values()].filter((one) => one.waits);
  const since = ({ at }) => opinions.filter(({ state, commit, submittedAt }) => state === "APPROVED" && commit?.oid === version && submittedAt > at);
  const people = waits.filter((one) => one.__typename !== "Team");
  const teams = waits.filter((one) => one.__typename === "Team");
  if (waits.some((one) => since(one).some(({ author }) => !author?.id))) return null;
  const left = people.filter((one) => !since(one).some(({ author }) => author.id === one.id));
  const remaining = (all) => [...left, ...all];
  if (!teams.some((team) => since(team).length)) return remaining(teams);
  // Only this needs a right to see teams.
  const { node, hidden } = await graphql(host, `query($id: ID!) { node(id: $id) { ... on PullRequest { headRefOid
    behalf: latestOpinionatedReviews(first: 100) { pageInfo { hasNextPage } nodes { fullDatabaseId onBehalfOf(first: 100) { pageInfo { hasNextPage } nodes { id } } } } } } }`, { id });
  const { pageInfo, nodes } = node.behalf ?? {};
  if (hidden.size || node.headRefOid !== version || !nodes || pageInfo?.hasNextPage !== false) return null;
  const of = new Map();
  for (const review of nodes) {
    const named = review?.onBehalfOf;
    if (!review?.fullDatabaseId || named?.pageInfo?.hasNextPage !== false || !named.nodes || named.nodes.some((one) => !one?.id)) return null;
    of.set(review.fullDatabaseId, named.nodes);
  }
  if (teams.some((team) => since(team).some(({ fullDatabaseId }) => !of.has(fullDatabaseId)))) return null;
  return remaining(teams.filter((team) => !since(team).some(({ fullDatabaseId }) => of.get(fullDatabaseId).some((one) => one.id === team.id))));
}

export function methods({ squashMergeAllowed, mergeCommitAllowed, rebaseMergeAllowed }) {
  return [squashMergeAllowed && "squash", mergeCommitAllowed && "merge", rebaseMergeAllowed && "rebase"].filter(Boolean);
}

/** Stands after each comment, because a bot can want its command first. GitHub shows it to nobody, and it proves later which operation wrote the comment. */
export const marked = (text, operation) => `${text}\n\n<!-- orchard:${operation} -->`;
/** Until version 1.1.0 it stood before the comment. */
export const isMarked = (body, operation) => body.startsWith(`<!-- orchard:${operation} -->\n`) || body.trimEnd().endsWith(`\n<!-- orchard:${operation} -->`);
export const unmark = (body) => body.replace(/^<!-- orchard:[\w.-]+ -->\n/, "").replace(/(?:\r?\n){2}<!-- orchard:[\w.-]+ -->\s*$/, "");

const REVIEWS = { APPROVED: "Approved", CHANGES_REQUESTED: "Changes requested", COMMENTED: "Reviewed", DISMISSED: "This review was dismissed" };

/** A name of a file can hold what Orchard refuses in a place, and then the whole reading would be refused. */
function place(path, line) {
  const name = path.replace(/[\p{C}\p{Zl}\p{Zp}\p{Default_Ignorable_Code_Point}]/gu, "?").trim();
  return `${name.length > 250 ? `…${name.slice(-249)}` : name || "?"}${line}`;
}

/** Everything that people wrote, oldest first. `where` is the line of the first comment, and not where that line is now. */
function entriesOf(host, pr, threads, asked, room) {
  // Another GitHub has accounts with the same numbers.
  const by = (actor) => ({ by: { name: actor?.login ?? "ghost", ...(actor?.databaseId && { id: `${host}/${actor.databaseId}` }) } });
  const about = (commit) => commit && { about: commit.oid };
  let shortened = false;
  const cut = (text) => {
    if (text.length <= 16_000) return text;
    shortened = true;
    return `${text.slice(0, 15_999)}…`;
  };
  const lists = [pr.comments, pr.reviews, ...threads.map(({ comments }) => comments)];
  const time = (node) => node.submittedAt ?? node.publishedAt ?? node.createdAt;

  const entries = [
    ...requests(host, asked, by),
    ...(pr.body ? [{ id: "description", type: "description", ...by(pr.author), text: cut(pr.body), at: pr.createdAt, link: pr.url }] : []),
    ...pr.comments.nodes.filter(({ isMinimized }) => !isMinimized).map((comment) => (
      { id: `comment-${comment.fullDatabaseId}`, type: "comment", ...by(comment.author), text: cut(unmark(comment.body)), at: time(comment), link: comment.url })),
    // Only its author sees a review that is not sent yet, and one with nothing but comments on lines says nothing by itself.
    ...pr.reviews.nodes.filter(({ state, body }) => state !== "PENDING" && (state !== "COMMENTED" || body)).map((review) => (
      { id: `review-${review.fullDatabaseId}`, type: "review", ...by(review.author), text: cut([REVIEWS[review.state], review.body].filter(Boolean).join("\n")), at: time(review), link: review.url, ...about(review.commit) })),
    ...threads.flatMap((thread) => {
      const lines = [thread.originalStartLine, thread.originalLine].filter(Boolean).join("-");
      const where = place(thread.path, `${lines && `:${lines}`}${thread.diffSide === "LEFT" ? " (before the change)" : ""}`);
      return thread.comments.nodes.filter(({ state, isMinimized }) => state !== "PENDING" && !isMinimized).map((comment) => (
        // An answer today in an old conversation is about today.
        { id: `line-${comment.fullDatabaseId}`, type: "line_comment", ...by(comment.author), text: cut(unmark(comment.body)), at: time(comment), link: comment.url, where,
          ...(comment.replyTo ? { replyTo: `line-${comment.replyTo.fullDatabaseId}` } : about(comment.originalCommit)) }));
    }),
  ].sort((one, other) => (one.at < other.at ? -1 : one.at > other.at ? 1 : 0));

  // Older than the start of a list that goes on, something is missing between the others.
  const from = lists.filter(({ pageInfo }) => pageInfo.hasPreviousPage).map(({ nodes }) => time(nodes[0])).sort().at(-1) ?? "";
  const newest = [];
  for (const entry of entries.reverse()) {
    if (entry.at < from || newest.length === 200 || (room -= size(entry)) <= 0) break;
    newest.unshift(entry);
  }
  return { shortened, entries: newest, ...((from || newest.length < entries.length) && { more: true }) };
}

const size = (value) => Buffer.byteLength(JSON.stringify(value));

const quoted = (name) => JSON.stringify(name);
const NEAR = "nodes { number title url isDraft headRefName baseRefName isCrossRepository }";

/** How far it is behind, and the open pull requests that it builds on or that build on it, the lowest first. */
async function around(host, id, pr) {
  // Everything goes into the default branch, so it links no two pull requests.
  const root = pr.repository.defaultBranchRef?.name;
  const inside = (name) => (name === root ? undefined : name);
  const link = (one) => ({ number: one.number, title: one.title, link: one.url, head: one.headRefName, base: one.baseRefName, draft: one.isDraft, here: one.number === pr.number });
  const chain = [link(pr)];
  if (pr.state !== "OPEN") return { chain, behind: null, stacked: null };

  const branch = pr.isCrossRepository ? `${pr.headRepositoryOwner?.login}:${pr.headRefName}` : pr.headRefName;
  let behind;
  let below = inside(pr.baseRefName);
  const up = pr.isCrossRepository ? [] : [inside(pr.headRefName)];
  do {
    const above = up.shift();
    const { node } = await graphql(host, `query($id: ID!) { node(id: $id) { ... on PullRequest {
      ${behind === undefined ? `baseRef { compare(headRef: ${quoted(branch)}) { behindBy } }` : ""}
      ${below ? `repository { below: pullRequests(headRefName: ${quoted(below)}, states: OPEN, first: 20) { ${NEAR} } }` : ""}
      ${above ? `repository { above: pullRequests(baseRefName: ${quoted(above)}, states: OPEN, first: 20) { ${NEAR} } }` : ""}
      number
    } } }`, { id });
    behind ??= node.baseRef?.compare?.behindBy ?? null;
    const fresh = (list) => (list?.nodes ?? []).filter(({ number }) => !chain.some((one) => one.number === number));
    // A branch of a fork can have the same name.
    const next = fresh(node.repository?.below).find(({ isCrossRepository }) => !isCrossRepository);
    below = inside(next?.baseRefName);
    if (next) chain.unshift(link(next));
    for (const one of fresh(node.repository?.above)) {
      chain.push(link(one));
      if (!one.isCrossRepository && inside(one.headRefName)) up.push(one.headRefName);
    }
  } while ((below || up.length) && chain.length < 20);
  return { chain, behind, stacked: !chain[0].here };
}

/** The longest list gets shorter until all of it fits, and `cut` names each one that is not whole. */
function fit(data, room) {
  while (size(data) > room) {
    const [longest] = Object.keys(data).filter((name) => name !== "cut" && Array.isArray(data[name])).sort((one, other) => size(data[other]) - size(data[one]));
    data[longest] = data[longest].slice(0, Math.floor(data[longest].length * 0.8));
    if (!data.cut.includes(longest)) data.cut.push(longest);
  }
  return data;
}

const isFine = ({ state }) => state === "passed" || state === "skipped";
const DECISIONS = { APPROVED: "approved", CHANGES_REQUESTED: "changes_requested", REVIEW_REQUIRED: "needed" };
const MERGE = { CLEAN: "ready", HAS_HOOKS: "ready", UNSTABLE: "ready_without_all_checks", BLOCKED: "not_allowed_yet", BEHIND: "needs_update", DIRTY: "conflicts", DRAFT: "draft" };

/** What is known about the parts that Orchard follows, or nothing if GitHub does not say it all. */
async function followed(host, repository, follow) {
  const versions = [...new Set(follow.map(({ version }) => version))];
  try {
    const all = [];
    for (const version of versions) all.push(...await partsOf(host, repository, version, follow.filter((one) => one.version === version).map(({ name }) => name)));
    return { parts: all };
  } catch (error) {
    if (error.invalidSignIn) throw error;
    return {};
  }
}

/** Whether it ever was a draft, and how often it was made one again. All of it is unknown if a part is. */
function drafts(pr, known) {
  const [readied, again] = ["readied", "redrafted"].map((name) => known(name, pr[name]?.filteredCount));
  if (![readied, again].every((count) => Number.isInteger(count) && count >= 0)) return { was_draft: null, drafts_again: null };
  return { was_draft: pr.isDraft || readied > 0 || again > 0, drafts_again: again };
}

// The association on a comment can outlive write access. Only the review supplies the current
// permission, and only for its own author. Compare the stable IDs, never a display name.
export function requestOn(host, thread, viewer, afterRepair = false) {
  if (!Number.isSafeInteger(viewer?.databaseId) || viewer.databaseId <= 0) return;
  if (thread.isResolved !== false || thread.comments.pageInfo.hasPreviousPage !== false) return;
  if (thread.isOutdated !== false && !(afterRepair && thread.isOutdated === true)) return;
  const comment = thread.comments.nodes.findLast(({ state }) => state !== "PENDING");
  const review = comment?.pullRequestReview;
  const by = comment?.author;
  if (review?.authorCanPushToRepository !== true || review.author?.__typename !== "User" || by?.__typename !== "User"
    || !Number.isSafeInteger(by.databaseId) || by.databaseId <= 0 || review.author.databaseId !== by.databaseId
    || comment.isMinimized !== false || !comment.updatedAt || !comment.fullDatabaseId
    || comment.body.length > 16_000 || unmark(comment.body) !== comment.body) return;
  return { viewer: `${host}/${viewer.databaseId}`, entry: `line-${comment.fullDatabaseId}`, writer: `${host}/${by.databaseId}`, updated: comment.updatedAt };
}

/** `room` is how many bytes Orchard takes for this one. `why` is whether somebody wants to read what the failed checks said. */
export async function look(host, id, room, follow = [], settings, checkHold, why = false, diff) {
  const { viewer, node: pr, hidden } = await graphql(host, ALL, { id });
  room = Math.min(room, 256 * 1024);
  const hold = heldBy(pr ?? {}, hidden, settings);
  checkHold?.(hold, pr?.headRefOid);
  if (!viewer?.id) throw new Error("GitHub did not identify the signed-in account.");
  /** What GitHub did not say is unknown, and never none. */
  const known = (name, value) => (hidden.has(name) ? null : value);

  // Nobody else sees the drafts of this account.
  const threads = (await whole(host, id, pr, hidden, "threads")).filter(({ comments }) => comments.nodes.some(({ state }) => state !== "PENDING"));
  const opinions = await whole(host, id, pr, hidden, "opinions");
  const asked = await whole(host, id, pr, hidden, "asked");
  const files = await whole(host, id, pr, hidden, "files", MOST_FILES);
  const tip = pr.tip?.nodes?.[0]?.commit;
  const head = countedOn(tip?.oid === pr.headRefOid ? tip.checkSuites : null, await whole(host, id, pr, hidden, "checks"));
  const test = pr.potentialMergeCommit ? countedOn(pr.potentialMergeCommit.checkSuites, await whole(host, id, pr, hidden, "testChecks")) : { checks: [], stopped: [], running: 0, whole: true };
  const requirements = requirementsOf(pr.baseRef, hidden);
  const { checks, clear } = checksOf(head.checks, test.checks, requirements.required);
  // A job that only reports about a merge says nothing about the content, unless GitHub demands it.
  const own = ({ name, required }) => !required && follow.some((part) => part.own && part.name === name);
  const counted = checks.filter((check) => !own(check));
  const ownAlone = checks.some((check) => own(check) && !isFine(check)) && counted.every(isFine) && head.whole && test.whole;
  const status = pr.mergeStateStatus === "UNSTABLE" && ownAlone ? "CLEAN" : pr.mergeStateStatus;
  // GitHub knows of one that did not pass, or still makes the test merge.
  const unsettled = pr.state === "OPEN" && (status === "UNSTABLE" || pr.mergeable === "UNKNOWN");
  const complete = clear && requirements.whole && head.whole && test.whole;
  const between = head.running + test.running;
  const allChecks = outcome(counted, complete && !unsettled) ?? (between ? "waiting" : null);
  // Unstable is no riddle if one of those that are seen explains it.
  const seen = complete && !(unsettled && (pr.mergeable === "UNKNOWN" || counted.every(isFine)));
  const withoutWord = known("opinions", known("asked", true)) && await withoutApproval(host, id, asked, opinions, pr.headRefOid);
  const checksNow = known("potentialMergeCommit", known("statusCheckRollup", allChecks));
  const { chain, behind, stacked } = await around(host, id, pr);

  const approvals = opinions.filter((review) => review.state === "APPROVED" && mayApprove(review));
  const current = approvals.filter(({ commit }) => commit?.oid === pr.headRefOid).length;
  const open = threads.filter(({ isResolved }) => !isResolved).length;
  const name = (one) => one?.login ?? one?.combinedSlug ?? "somebody who is not shown";

  const data = fit({
    account: viewer.id,
    accounts: accountsOf(host, pr, asked, opinions, withoutWord),
    postingName: viewer.login,
    checks,
    files: files.map((file) => ({ path: file.path, change: file.changeType.toLowerCase(), added: file.additions, removed: file.deletions })),
    reviews: reviewsOf(pr, opinions),
    awaited: (pr.reviewRequests?.nodes ?? []).map(({ asCodeOwner, requestedReviewer }) => ({ name: name(requestedReviewer), code_owner: asCodeOwner })),
    conversations: threads.map((thread) => ({
      id: thread.id, partial: thread.comments.pageInfo.hasPreviousPage,
      request: requestOn(host, thread, viewer),
      // Only a repair already reserved for this exact comment can use the old line.
      earlierRequest: thread.isOutdated === true ? requestOn(host, thread, viewer, true) : undefined,
      file: thread.path, line: thread.line, resolved: thread.isResolved, outdated: thread.isOutdated,
      comments: thread.comments.nodes.filter(({ state }) => state !== "PENDING").map(({ fullDatabaseId }) => `line-${fullDatabaseId}`),
    })).sort((one, other) => one.resolved - other.resolved),
    ...(withoutWord?.length && { unapproved: withoutWord.map(name) }),
    chain,
    queue: pr.mergeQueueEntry && { position: pr.mergeQueueEntry.position, state: pr.mergeQueueEntry.state.toLowerCase() },
    sums: {
      checks: Object.fromEntries(ORDER.map((state) => [state, checks.filter((check) => check.state === state).length])),
      conversations: { open, resolved: threads.length - open },
    },
    cut: [files.length < pr.changedFiles && "files", pr.reviews.pageInfo.hasPreviousPage && "reviews", pr.reviewRequests?.totalCount > pr.reviewRequests?.nodes.length && "awaited"].filter(Boolean),
  }, Math.min(250_000, room / 2));

  const { shortened, ...conversation } = entriesOf(host, pr, threads, asked, room - size(data) - 10_000);
  const reading = {
    title: pr.title,
    link: pr.url,
    place: `${host}/${pr.repository.nameWithOwner}`,
    version: pr.headRefOid,
    // A push moves it too, also one that brings an earlier commit back.
    changedAt: pr.updatedAt,
    actsAs: `${host}/${viewer.id}`,
    ...(follow.length && await followed(host, pr.repository.nameWithOwner, follow)),
    ...(why && { whyFailed: await whyFailed(host, pr.repository.nameWithOwner, counted) }),
    fields: {
      reopens: known("reopens", pr.reopens?.filteredCount ?? null),
      base_revision: known("baseRefOid", pr.baseRefOid ?? null),
      state: pr.state.toLowerCase(),
      draft: pr.isDraft,
      ...drafts(pr, known),
      checks: checksNow,
      checks_ended_well: checksNow && checksNow.startsWith("passed"),
      ...apart(counted, [...head.stopped, ...test.stopped], seen && known("potentialMergeCommit", known("statusCheckRollup", true)) === true, between),
      not_passed: notPassed(counted) || (status === "UNSTABLE" ? "one that GitHub does not show" : null),
      merge: pr.state === "OPEN" ? MERGE[status] ?? null : null,
      review: known("reviewDecision", DECISIONS[pr.reviewDecision] ?? "not_needed"),
      approvals: known("opinions", current),
      older_approvals: known("opinions", approvals.length - current),
      changes_requested: known("opinions", opinions.filter((review) => review.state === "CHANGES_REQUESTED" && review.authorCanPushToRepository).length),
      reviews_awaited: known("reviewRequests", pr.reviewRequests?.totalCount ?? null),
      asked_without_approval: withoutWord && withoutWord.length,
      open_conversations: known("threads", open),
      conflicts: { CONFLICTING: true, MERGEABLE: false }[pr.mergeable] ?? null,
      behind,
      stacked,
      in_queue: pr.isInMergeQueue,
      auto_merge: known("autoMergeRequest", Boolean(pr.autoMergeRequest)),
      from_fork: pr.isCrossRepository,
      files: pr.changedFiles,
      added: pr.additions,
      removed: pr.deletions,
      number: pr.number,
      repository: pr.repository.nameWithOwner,
      base: pr.baseRefName,
      head: pr.isCrossRepository ? `${pr.headRepositoryOwner?.login ?? "ghost"}:${pr.headRefName}` : pr.headRefName,
      author: pr.author?.login ?? "ghost",
      labels: known("labels", (pr.labels?.nodes ?? []).map((label) => label.name).join(", ").slice(0, 2000)),
      on_hold: hold.on,
      held_by: hold.by,
      merge_methods: methods(pr.repository).join(", "),
    },
    // The fields need some room too.
    ...conversation,
    data,
  };
  const parts = evidence(host, pr, hidden, reading, checks, seen, opinions);
  if (shortened) parts.discussion.status = "partial";
  if (diff !== undefined) parts.diff = await comparison(host, id, pr, viewer, diff);
  reading.details = { parts };
  return withinBudget(`${host}/${id}`, reading, room);
}
