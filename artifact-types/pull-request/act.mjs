// Changes something at GitHub. Each action looks first, and has GitHub compare what GitHub can compare.
import { graphql, Refused, send } from "./github.mjs";
import { heldBy, LABELS } from "./labels.mjs";
import { isMarked, look, marked, methods, requestOn, unmark } from "./look.mjs";

const NOW = `id number state isDraft headRefOid baseRefName isInMergeQueue isMergeQueueEnabled mergeStateStatus
  repository { nameWithOwner mergeCommitAllowed squashMergeAllowed rebaseMergeAllowed viewerDefaultMergeMethod }`;
const ask = async (host, id, what) => (await graphql(host, `query($id: ID!) { node(id: $id) { ... on PullRequest { ${what} } } }`, { id })).node;

async function checked(host, id, account) {
  const { viewer, node } = await graphql(host, `query($id: ID!) { viewer { id } node(id: $id) { ... on PullRequest { ${NOW} } } }`, { id });
  if (viewer?.id !== account) return null;
  return node;
}

const WHY_NOT = {
  BEHIND: "The repository wants it to take in the newest changes of its target branch first.",
  BLOCKED: "The repository does not allow it yet. A check or an approval is missing, or a conversation is open.",
  DIRTY: "It has conflicts with its target branch. Somebody has to solve them first.",
  DRAFT: "It is still a draft.",
  UNKNOWN: "GitHub is still finding out if it can be merged. Try again in a minute.",
};

let permission;
let stillFree = async () => {};
let written = false;
let prepareMerge;
async function beforeWrite() {
  if (prepareMerge) await permission(true);
  await stillFree();
  await permission();
}

async function write(...request) {
  await beforeWrite();
  written = true;
  return send(...request);
}

async function mutate(...request) {
  await beforeWrite();
  written = true;
  return graphql(...request);
}

function no(why) {
  throw new Refused(why);
}

/** Orchard remembers this one, because the label can be gone before it looks again. */
class Held extends Refused {
  constructor(why, version) {
    super(why);
    this.version = version;
  }
}

/**
 * After Orchard records the action and before it gives permission to send.
 * GitHub has no way to merge only if a label is not there. Nor does it compare the commit for a comment that a bot
 * waits for.
 */
async function notHeld(host, id, version, settings) {
  const { node, hidden } = await graphql(host, `query($id: ID!) { node(id: $id) { ... on PullRequest { headRefOid ${LABELS} } } }`, { id });
  // A hold first: Orchard has to hear of it for the new commit too, because it can be gone before the next look.
  const { on, by } = heldBy(node ?? {}, hidden, settings);
  checkHold({ on, by }, node?.headRefOid);
  if (node?.headRefOid !== version) no("Somebody changed it since you looked. Nothing was merged.");
}

function checkHold({ on, by }, commit) {
  if (on) throw new Held(`It is on hold: ${by}. Nothing was merged.`, commit);
  if (on === null) no("GitHub does not show all of its labels, so nobody can tell whether it is on hold. Nothing was merged.");
}

// A delayed answer belongs to the last visible revision of one conversation on this draft.
// GitHub does not compare it on POST. Check again just before asking Orchard to release the write.
async function conversation(host, proof) {
  const { viewer, node } = await graphql(host, `query($id: ID!) {
    viewer { id databaseId }
    node(id: $id) { ... on PullRequestReviewThread {
      id isResolved isOutdated comments(last: 50) { pageInfo { hasPreviousPage } nodes {
        fullDatabaseId state isMinimized body updatedAt viewerDidAuthor replyTo { fullDatabaseId }
        author { __typename login ... on User { databaseId } }
        pullRequestReview { authorCanPushToRepository author { __typename ... on User { databaseId } } }
        pullRequest { id state isDraft headRefOid baseRefName headRefName repository { nameWithOwner } }
      } }
    } }
  }`, { id: proof.thread });
  if (!node || node.id !== proof.thread || viewer?.id !== proof.account || `${host}/${viewer.databaseId}` !== proof.viewer) no("The conversation or sign-in changed.");
  return { thread: node, viewer, comments: node.comments.nodes.filter(({ state }) => state !== "PENDING") };
}

async function stillWaiting(host, pr, entry, root, proof) {
  const { thread, viewer, comments } = await conversation(host, proof);
  const request = requestOn(host, thread, viewer, proof.repaired === true);
  const current = comments.at(-1)?.pullRequest;
  if (!request || request.entry !== entry || request.writer !== proof.writer || request.updated !== proof.updated
    || current?.id !== pr.id || current.state !== "OPEN" || !current.isDraft || current.headRefOid !== pr.headRefOid
    || current.repository.nameWithOwner !== proof.repository || current.baseRefName !== proof.base || current.headRefName !== proof.branch
    || String(comments[0].fullDatabaseId) !== String(root) || comments.length !== proof.comments.length
    || comments.some((one, i) => one.isMinimized !== false || one.author?.login !== proof.comments[i][0]
      || unmark(one.body) !== proof.comments[i][1])) no("The conversation or draft changed.");
}

// Only an opened change asks for this comparison. Ordinary polling needs
// neither the extra request nor a local copy of the commit.
const oid = (value) => typeof value === "string" && /^[0-9a-f]{40}$/.test(value);

async function target(host, id, account, version, settings) {
  const { viewer, node, hidden } = await graphql(host, `query($id: ID!) {
    viewer { id }
    node(id: $id) { ... on PullRequest {
      ${NOW} baseRefOid reviewDecision autoMergeRequest { enabledAt } ${LABELS}
    } }
  }`, { id });
  if (settings) checkHold(heldBy(node, hidden, settings), node.headRefOid);
  if (!account || viewer.id !== account) no("The signed-in account changed. Check again.");
  if (hidden.size || node.id !== id || node.headRefOid !== version || !oid(version) ||
      !oid(node.baseRefOid) || !node.baseRefName || typeof node.isMergeQueueEnabled !== "boolean" ||
      !Number.isSafeInteger(node.number) || node.number < 1 || !/^[\w.-]+\/[\w.-]+$/.test(node.repository?.nameWithOwner ?? "")) {
    no("GitHub could not confirm the comparison you saw.");
  }
  return node;
}

export async function comparison(host, id, { account, artifact: { version } }) {
  try {
    const pr = await target(host, id, account, version);
    const { nameWithOwner: repository } = pr.repository;
    const { baseRefOid: tip, baseRefName: base, isMergeQueueEnabled: queue, number } = pr;
    const compared = await send(host, "GET", `/repos/${repository}/compare/${tip}...${version}?per_page=1`);
    const from = compared.merge_base_commit?.sha;
    if (compared.base_commit?.sha !== tip || !oid(from)) no("GitHub did not show where the change began.");
    return { comparison: { repository, number, base, tip, from, head: version, queue } };
  } catch (error) {
    return { unknown: error.message };
  }
}

function sameTarget(pr, seen) {
  return pr.repository.nameWithOwner === seen.repository && pr.number === seen.number &&
    pr.baseRefName === seen.base && pr.isMergeQueueEnabled === seen.queue;
}

async function stillReviewed(host, id, account, version, settings, seen, action, input) {
  const now = await target(host, id, account, version, settings ?? {});
  // The tip only pins this reading. A new one can establish the same
  // difference against a newer tip without asking the owner again.
  if (!sameTarget(now, seen) || now.baseRefOid !== seen.tip ||
      now.state !== "OPEN" || now.isInMergeQueue !== false || now.autoMergeRequest !== null) {
    no("The pull request or its target changed. Look again.");
  }
  if (action === "make_ready" && now.isDraft === true) return;
  if (action !== "merge" || now.isDraft !== false || input.base !== seen.base || input.despite ||
      !["CLEAN", "HAS_HOOKS"].includes(now.mergeStateStatus) || ![null, "APPROVED"].includes(now.reviewDecision) ||
      (!seen.queue && !methods(now.repository).includes(input.method))) {
    no("GitHub could not confirm that this change is ready to merge.");
  }
}

const actions = {
  async comment({ host, pr, path, text, operation }) {
    const { id } = await write(host, "POST", `${path}/issues/${pr.number}/comments`, { body: marked(text, operation) });
    return { says: "The comment is there.", entry: `comment-${id}` };
  },

  async answer({ host, pr, path, comment, text, operation, settings }) {
    const number = comment.match(/^line-(\d+)$/)?.[1] ?? no("Only a comment on a line of a file can be answered here. Its ID begins with line-.");
    const first = await send(host, "GET", `${path}/pulls/comments/${number}`);
    if (!first.pull_request_url.endsWith(`/pulls/${pr.number}`)) no("This comment belongs to another pull request.");
    // GitHub takes no answer to an answer, only one to the first comment.
    const root = first.in_reply_to_id ?? first.id;
    const automatic = operation.startsWith("review-orchard-");
    const proof = automatic && JSON.parse(settings.orchardReview);
    if (automatic) {
      if (!proof?.thread || !Array.isArray(proof.comments)) no("The review is missing.");
      if (String(first.id) !== number) no("The line changed.");
      await stillWaiting(host, pr, comment, root, proof);
      await notHeld(host, pr.id, pr.headRefOid, settings);
    }
    const body = marked(text, operation);
    const { id, in_reply_to_id: reply, user, body: received } = await write(host, "POST", `${path}/pulls/${pr.number}/comments/${root}/replies`, { body });
    if (proof && (!id || String(reply) !== String(root) || received !== body || `${host}/${user?.id}` !== proof.viewer)) throw new Error("GitHub did not confirm this answer.");
    return { says: "The answer is there.", entry: `line-${id}` };
  },

  async ask_review({ host, pr, path, who }) {
    if (pr.state !== "OPEN") no("It is not open any more, so nobody can be asked.");
    const [owner] = pr.repository.nameWithOwner.split("/");
    const [organization, team, ...rest] = who.split("/");
    if (who.includes("/") && (organization.toLowerCase() !== owner.toLowerCase() || !team || rest.length)) no(`${who} is no team of ${owner}, and only its teams can be asked here.`);
    const now = await write(host, "POST", `${path}/pulls/${pr.number}/requested_reviewers`, team ? { team_reviewers: [team] } : { reviewers: [who] });
    const names = [...now.requested_reviewers.map(({ login }) => login), ...now.requested_teams.map(({ slug }) => `${owner}/${slug}`)];
    if (!names.some((name) => name.toLowerCase() === who.toLowerCase())) throw new Error(`GitHub took the request, but does not say that it waits for ${who}.`);
    return { says: `GitHub waits for a review of: ${names.join(", ")}` };
  },

  async merge({ host, pr, path, version, method, base, despite = "", settings }) {
    if (pr.baseRefName !== base) no(`Its target branch is ${pr.baseRefName} now, and not ${base}.`);
    if (pr.state === "MERGED") return { says: `It was merged into ${base} already.`, version };
    if (pr.state === "CLOSED") no("It was closed.");
    if (pr.isDraft) no(WHY_NOT.DRAFT);
    if (pr.isInMergeQueue) return { says: `It waits in line for ${base} already.`, version, asked: true };
    // GitHub would let an administrator merge past the rules without a word.
    if (WHY_NOT[pr.mergeStateStatus]) no(WHY_NOT[pr.mergeStateStatus]);
    if (pr.mergeStateStatus === "UNSTABLE") {
      const { version: seen, fields } = await look(host, pr.id, 1_000_000, [], settings, checkHold);
      if (seen !== version) no("GitHub answered about the checks of another commit. Look at it again.");
      const unnamed = (fields.not_passed ?? "").split("; ").filter((name) => name && !despite.split("; ").includes(name));
      if (unnamed.length) no(`These checks did not pass, and the question did not name them: ${unnamed.join("; ")}`);
    }
    if (!pr.isMergeQueueEnabled && !methods(pr.repository).includes(method)) no(`The repository does not allow this way to merge, only: ${methods(pr.repository).join(", ")}.`);
    if (pr.isMergeQueueEnabled) {
      const { enqueuePullRequest } = await mutate(
        host,
        "mutation($id: ID!, $head: GitObjectID!) { enqueuePullRequest(input: { pullRequestId: $id, expectedHeadOid: $head }) { mergeQueueEntry { position } } }",
        { id: pr.id, head: version },
      );
      return { says: `It is not merged yet. It waits in line for ${base}, at place ${enqueuePullRequest.mergeQueueEntry.position}.`, version, asked: true };
    }
    const { sha } = await write(host, "PUT", `${path}/pulls/${pr.number}/merge`, { sha: version, merge_method: method });
    return { says: `It is merged into ${base}, as commit ${sha.slice(0, 10)}.`, version };
  },

  async close({ host, pr, path, version }) {
    if (pr.state === "MERGED") no("It was merged, so it cannot be closed any more.");
    if (pr.state === "CLOSED") return { says: "It was closed already.", version };
    await write(host, "PATCH", `${path}/pulls/${pr.number}`, { state: "closed" });
    return { says: "It is closed, and nothing was merged.", version };
  },

  async make_ready({ host, pr, version }) {
    if (pr.state !== "OPEN") no("It is not open any more.");
    if (!pr.isDraft) return { says: "It was ready for review already.", version };
    await mutate(host, "mutation($id: ID!) { markPullRequestReadyForReview(input: { pullRequestId: $id }) { pullRequest { isDraft } } }", { id: pr.id });
    return { says: "It is ready for review.", version };
  },
};

export async function act(host, id, { artifact: { version }, action, input, operation, account, settings, merges, comparison: seen }, mayI) {
  permission = mayI;
  prepareMerge = merges || action === "merge";
  // A comment can merge too, where a bot does it.
  if (seen) stillFree = () => stillReviewed(host, id, account, version, settings, seen, action, input);
  else if (prepareMerge) stillFree = () => notHeld(host, id, version, settings);
  try {
    const pr = account ? await checked(host, id, account) : await ask(host, id, NOW);
    if (!pr) return { accountChanged: "The signed-in account changed. Check again." };
    if (pr.headRefOid !== version) {
      await stillFree();
      no("Somebody changed it since you looked.");
    }
    if (seen && !sameTarget(pr, seen)) no("The pull request or its target changed. Look again.");
    const path = `/repos/${pr.repository.nameWithOwner}`;
    const did = await actions[action]({ ...input, host, pr, path, version, operation, settings });
    if (!written) await permission();
    return { did };
  } catch (error) {
    if (error instanceof Held) return { held: error.version ? { says: error.message, version: error.version } : error.message };
    return written && !(error instanceof Refused) ? { unsure: error.message } : { refused: error.message };
  }
}

const COMMENTS = "nodes { fullDatabaseId viewerDidAuthor body }";
const TRACES = `${NOW}
  timelineItems(itemTypes: ADDED_TO_MERGE_QUEUE_EVENT, last: 1) { nodes { __typename } }
  reviewRequests(first: 100) { nodes { requestedReviewer { ... on Actor { login } ... on Team { combinedSlug } } } }
  comments(last: 100) { ${COMMENTS} }
  reviewThreads(last: 100) { nodes { comments(last: 30) { ${COMMENTS} } } }`;

/** What shows that an action happened, or nothing. */
const traces = {
  comment(pr, { operation }) {
    const mine = pr.comments.nodes.find(({ viewerDidAuthor, body }) => viewerDidAuthor && isMarked(body, operation));
    return mine && { says: "The comment is there.", entry: `comment-${mine.fullDatabaseId}` };
  },
  answer(pr, { operation }) {
    const mine = pr.reviewThreads.nodes.flatMap(({ comments }) => comments.nodes).find(({ viewerDidAuthor, body }) => viewerDidAuthor && isMarked(body, operation));
    return mine && { says: "The answer is there.", entry: `line-${mine.fullDatabaseId}` };
  },
  ask_review(pr, { input: { who } }) {
    const names = pr.reviewRequests.nodes.map(({ requestedReviewer: one }) => (one?.login ?? one?.combinedSlug)?.toLowerCase());
    return names.includes(who.toLowerCase()) && { says: `GitHub waits for a review of ${who}.` };
  },
  merge(pr, { input: { base } }) {
    if (pr.baseRefName !== base) return;
    if (pr.state === "MERGED") return { says: `It is merged into ${base}.`, version: pr.headRefOid };
    return pr.isInMergeQueue && { says: `It waits in line for ${base}.`, version: pr.headRefOid, asked: true };
  },
  close: (pr) => pr.state === "CLOSED" && { says: "It is closed.", version: pr.headRefOid },
  make_ready: (pr) => pr.state === "OPEN" && !pr.isDraft && { says: "It is ready for review.", version: pr.headRefOid },
};

export async function didIt(host, id, asked) {
  try {
    if (asked.action === "answer" && asked.operation.startsWith("review-orchard-")) {
      const proof = JSON.parse(asked.settings.orchardReview);
      const { thread, comments } = await conversation(host, proof);
      const mine = !thread.comments.pageInfo.hasPreviousPage && comments.find((one) => one.viewerDidAuthor
        && one.fullDatabaseId && one.pullRequest.id === id && one.replyTo?.fullDatabaseId === comments[0].fullDatabaseId
        && one.body === marked(asked.input.text, asked.operation));
      return mine ? { did: { says: "The answer is there.", entry: `line-${mine.fullDatabaseId}` } }
        : { unsure: "GitHub did not confirm this answer." };
    }
    const pr = await ask(host, id, TRACES);
    const other = pr.headRefOid !== asked.artifact.version;
    const words = asked.action === "comment" || asked.action === "answer" || asked.action === "ask_review";
    const trace = (words || !other) && traces[asked.action](pr, asked);
    if (trace) return { did: trace };
    // GitHub compares the commit by itself, so a merge that is still on its way fails too. But a merge queue may have taken it before.
    const queued = pr.isMergeQueueEnabled || pr.timelineItems.nodes.length > 0;
    if (asked.action === "merge" && other && pr.state !== "MERGED" && !queued) return { did_not: "Somebody changed it before it was merged, so GitHub does not merge what you saw any more." };
    return { unsure: "GitHub shows no sign of it. It can still have happened, so look there before you try again." };
  } catch (error) {
    return { unsure: error.message };
  }
}

/** The work is accepted, so its merge is next, if nothing at all stands in its way and the accepted commit is its newest one. */
export async function propose(host, id, { moment: { commit }, artifact: { version } }) {
  const pr = await ask(host, id, NOW);
  const { baseRefName: base, repository } = pr;
  const ready = pr.state === "OPEN" && !pr.isDraft && !pr.isInMergeQueue && ["CLEAN", "HAS_HOOKS"].includes(pr.mergeStateStatus);
  if (!ready || pr.headRefOid !== version || commit !== version) return [];
  const usual = repository.viewerDefaultMergeMethod.toLowerCase();
  const method = methods(repository).includes(usual) ? usual : methods(repository)[0];
  return [{ action: "merge", input: { method, base }, why: `The result is accepted, and GitHub says that nothing stands in the way of a merge into ${base}.` }];
}
