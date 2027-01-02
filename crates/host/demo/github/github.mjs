// The demo's GitHub: pull requests in a file, branches in real repositories beside it, and nobody is asked over the network.
// It takes the place of the github.mjs of artifact-types/pull-request, and everything else of that kind is the real one.
// Orchard's own questions to `gh` come here too, from gh.mjs beside the scripts.
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, renameSync, rmdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import * as bot from "./bot.mjs";

// Not beside this one: a new file of a kind would ask for the owner's yes again.
const file = new URL("../../github.json", import.meta.url);
const HOST = "github.com";
const [WEB, PAYMENTS] = ["ridgeline/web", "ridgeline/payments"];
const upstreams = fileURLToPath(new URL(`../../scripts/upstreams/${HOST}/`, import.meta.url));
const isHere = (repository) => existsSync(`${upstreams}${repository}.git`);

export class Refused extends Error {}
export const signedIn = (host) => host === HOST;
export const signIn = () => `This demo knows only the pull requests of ${WEB} and ${PAYMENTS} at https://${HOST}.`;
// The demo has check results but no job logs.
export const textOf = async () => null;

const people = { mira: 4101, jo: 4102, "ridgeline-preview": 4103, sam: 4104, you: 4100 };
const actor = (login) => ({ __typename: login === "ridgeline-preview" ? "Bot" : "User", id: login === "you" ? "demo-you" : `demo-${people[login]}`, login, databaseId: people[login] });
const minutes = (n, from = Date.now()) => new Date(from - n * 60_000).toISOString();
const link = ({ repository, number }) => `https://${HOST}/${repository}/pull/${number}`;
const line = (id, by, ago, body, more = {}) => ({ fullDatabaseId: String(id), by, body, at: minutes(ago), ...more });

/** The checks go on by themselves, so there is something to see happen. */
const opened = { state: "OPEN", isDraft: false, asked: [], labels: [], reviews: [], comments: [], threads: [], checks: [{ name: "Tests", runs: 5_000 }] };

/** What others do once a pull request with this title is open. Everything else gets only the checks. */
const HAPPENS = {
  "Keep a place for ten minutes while somebody pays": () => ({ number: 198, checks: [{ name: "Tests", runs: 0 }], reviews: [{ id: 6001, by: "mira", state: "APPROVED", body: "", at: minutes(0) }] }),
  "Give each refund a number of its own": () => ({ number: 84, checks: [{ name: "Tests", runs: 0 }], reviews: [{ id: 6002, by: "jo", state: "APPROVED", body: "Read one to my mother over the phone. She got it right the first time.", at: minutes(0) }] }),
  "Charge once when somebody taps Pay twice": () => ({ number: 88, checks: [{ name: "Tests", runs: 0, isRequired: true }, { name: "Bank test system", runs: 8 * 60_000, isRequired: true }], reviews: [{ id: 6003, by: "jo", state: "APPROVED", body: "That was a call a week. Thank you!", at: minutes(0) }] }),
  "Send a reminder the evening before a class": () => ({
    number: 212,
    asked: ["jo"], labels: ["booking"], needsReview: true, checks: [{ name: "Preview", fails: true, runs: 0 }, { name: "Tests", runs: 0, isRequired: true }],
    reviews: [{ id: 7001, by: "mira", state: "CHANGES_REQUESTED", body: "Nearly there. One question about early classes.", at: minutes(0) }],
    comments: [
      line(8001, "ridgeline-preview", 0, "**No preview for this one.** The setting `MAIL_FROM` is missing on the preview server, so no mail can go out from there.\n\nSomebody with access to its settings can add it, and the next push tries again."),
      line(8002, "jo", 0, "The desk at North Quay asks when this is live. They call people by hand on Thursdays."),
    ],
    threads: [
      { id: "T1", path: "src/reminders.js", line: 2, isResolved: false, comments: [line(9001, "mira", 0, "Yoga at Harbor Street begins at 7:30. Do those members hear of it early enough to cancel?")] },
      { id: "T2", path: "src/reminders.js", line: 20, isResolved: true, comments: [line(9002, "jo", 0, "“Can't come?” reads better than what I had. Keep it."), line(9003, "you", 0, "It stays.", { replyTo: "9002" })] },
    ],
  }),
};

function begin() {
  // Until somebody writes the file, each program reads this anew and has to read the same.
  const ago = statSync(`${upstreams}${WEB}.git/HEAD`).mtimeMs - 26 * 60 * 60_000;
  const prices = {
    ...opened, repository: WEB, number: 205, by: "sam", fork: "sam/ridgeline-web", title: "Show prices beside the classes", head: "prices", base: "main", began: ago, pushed: ago,
    body: "My friends always ask me what a class costs before they come along.\n\n- A class for 1550 cents shows as `€15.50`",
  };
  return { next: 9100, pulls: [prices] };
}

function read() {
  try {
    return JSON.parse(readFileSync(file, "utf8"));
  } catch (error) {
    if (error.code !== "ENOENT") throw error;
    return begin();
  }
}
function write(all) {
  const next = new URL("../../github.json.next", import.meta.url);
  writeFileSync(next, JSON.stringify(all));
  renameSync(next, file);
}

/** Each question is a program of its own, and several ask at once. None may write over what another one wrote. */
function alone(work) {
  const lock = new URL("../../github.lock", import.meta.url);
  for (;; Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 20)) {
    try {
      mkdirSync(lock);
      break;
    } catch (error) {
      if (error.code !== "EEXIST") throw error;
      // Whoever holds it that long was killed.
      if (Date.now() - (statSync(lock, { throwIfNoEntry: false })?.mtimeMs ?? Infinity) > 20_000) rmSync(lock, { recursive: true, force: true });
    }
  }
  try {
    return work();
  } finally {
    rmdirSync(lock);
  }
}

function git(repository, ...args) {
  const nobody = { GIT_CONFIG_GLOBAL: "/dev/null", GIT_CONFIG_NOSYSTEM: "1" };
  const by = Object.fromEntries(["AUTHOR", "COMMITTER"].flatMap((who) => [[`GIT_${who}_NAME`, "you"], [`GIT_${who}_EMAIL`, "you@example.com"]]));
  try {
    return execFileSync("git", ["--git-dir", `${upstreams}${repository}.git`, ...args], { env: { PATH: process.env.PATH, ...nobody, ...by }, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).replace(/\n$/, "");
  } catch {
    throw new Refused(`GitHub refused it: git ${args[0]} did not work.`);
  }
}
const newest = (pull) => git(pull.repository, "rev-parse", pull.fork ? `refs/pull/${pull.number}/head` : `refs/heads/${pull.head}`);
const target = (pull) => (pull.merged ? pull.merged.before : `refs/heads/${pull.base}`);

function filesOf(pull, range) {
  const lines = git(pull.repository, "diff", "--numstat", "--no-renames", range).split("\n").filter(Boolean);
  return lines.map((line) => line.split("\t")).map(([added, removed, path]) => ({ path, additions: Number(added), deletions: Number(removed) }));
}

const whole = (nodes) => ({ totalCount: nodes.length, pageInfo: { hasNextPage: false, hasPreviousPage: false, endCursor: null }, nodes });

/** As the question of the kind names everything. */
function forTheKind(pull) {
  const url = link(pull);
  const oid = newest(pull);
  const baseRefOid = git(pull.repository, "rev-parse", target(pull));
  // One moment for all of the answer. Otherwise a check that ends meanwhile lets it contradict itself.
  const now = Date.now();
  const done = ({ runs }) => now - pull.pushed >= runs;
  const check = (one) => ({
    name: one.name, status: done(one) ? "COMPLETED" : "IN_PROGRESS", conclusion: done(one) ? (one.fails ? "FAILURE" : "SUCCESS") : null, isRequired: Boolean(one.isRequired), detailsUrl: `${url}/checks`, url: `${url}/checks`,
    startedAt: minutes(0, pull.pushed), completedAt: done(one) ? new Date(pull.pushed + one.runs).toISOString() : null,
    checkSuite: { app: { databaseId: 15368, name: "GitHub Actions" }, workflowRun: { runNumber: 31, event: "pull_request", workflow: { databaseId: 1, name: "Checks" } } },
  });
  const said = ({ fullDatabaseId, by, body, at, replyTo }, where) => ({
    fullDatabaseId, state: "SUBMITTED", isMinimized: false, body, url: `${url}#${where}${fullDatabaseId}`, createdAt: at, publishedAt: at, author: actor(by), viewerDidAuthor: by === "you",
    originalCommit: { oid }, replyTo: replyTo ? { fullDatabaseId: replyTo } : null,
  });
  const review = ({ id, by, state, body, at }) => ({ fullDatabaseId: String(id), state, body, url: `${url}#pullrequestreview-${id}`, createdAt: at, submittedAt: at, authorCanPushToRepository: true, commit: { oid }, author: actor(by) });
  const words = [...new Map(pull.reviews.map((review) => [review.by, review])).values()];
  const wanted = words.some(({ state }) => state === "CHANGES_REQUESTED");
  const approved = !wanted && words.some(({ state }) => state === "APPROVED");
  const open = pull.threads.some(({ isResolved }) => !isResolved);
  const waits = pull.checks.some((one) => one.isRequired && (one.fails || !done(one)));
  const blocked = waits || open || wanted || (pull.needsReview && !approved);
  const unstable = pull.checks.some((one) => one.fails || !done(one));
  const merges = pull.state !== "OPEN" ? "UNKNOWN" : pull.isDraft ? "DRAFT" : blocked ? "BLOCKED" : unstable ? "UNSTABLE" : "CLEAN";
  const changed = filesOf(pull, `${baseRefOid}...${oid}`);
  const sum = (what) => changed.reduce((all, one) => all + one[what], 0);
  const required = pull.checks.filter(({ isRequired }) => isRequired).map(({ name }) => ({ context: name, app: null }));
  return {
    id: idOf(pull), number: pull.number, title: pull.title, url, state: pull.state, isDraft: pull.isDraft, readied: { filteredCount: pull.readied ?? 0 }, redrafted: { filteredCount: 0 }, headRefOid: oid, headRefName: pull.head, baseRefName: pull.base, isCrossRepository: Boolean(pull.fork),
    body: pull.body, createdAt: minutes(0, pull.began), additions: sum("additions"), deletions: sum("deletions"), changedFiles: changed.length, mergeable: "MERGEABLE", mergeStateStatus: merges, isInMergeQueue: false, isMergeQueueEnabled: false,
    reviewDecision: wanted ? "CHANGES_REQUESTED" : approved ? "APPROVED" : pull.needsReview ? "REVIEW_REQUIRED" : null,
    author: actor(pull.by), headRepositoryOwner: { login: (pull.fork ?? pull.repository).split("/")[0] },
    repository: { nameWithOwner: pull.repository, defaultBranchRef: { name: "main" }, mergeCommitAllowed: true, squashMergeAllowed: true, rebaseMergeAllowed: false, viewerDefaultMergeMethod: "SQUASH" },
    baseRefOid, baseRef: { branchProtectionRule: { requiredStatusChecks: required }, refUpdateRule: null, rules: whole([]), compare: { behindBy: Number(git(pull.repository, "rev-list", "--count", baseRefOid, `^${oid}`)) } },
    autoMergeRequest: null, mergeQueueEntry: null, labels: whole(pull.labels.map((name) => ({ name }))),
    labeled: whole(pull.labels.map((name) => ({ label: { name }, actor: { login: pull.by } }))),
    asked: whole(pull.asked.map((login) => ({ __typename: "ReviewRequestedEvent", createdAt: minutes(-120, pull.began), requestedReviewer: actor(login) }))),
    reviewRequests: whole(pull.asked.map((login) => ({ asCodeOwner: false, requestedReviewer: { login } }))),
    comments: whole(pull.comments.map((one) => said(one, "issuecomment-"))),
    reviews: whole(pull.reviews.map(review)),
    opinions: whole(words.map(review)),
    threads: whole(pull.threads.map(({ id, path, line, isResolved, comments }) => ({ id, path, line, isResolved, isOutdated: false, originalLine: line, originalStartLine: null, diffSide: "RIGHT", comments: whole(comments.map((one) => said(one, "discussion_r"))) }))),
    files: whole(changed.map((one) => ({ ...one, changeType: "MODIFIED" }))),
    potentialMergeCommit: null,
    tip: whole([{ commit: { oid, checkSuites: whole([]) } }]),
    statusCheckRollup: { contexts: whole(pull.checks.map(check)) },
  };
}
const idOf = ({ repository, number }) => `PR_${repository.replace("/", "_")}_${number}`;

export async function graphql(_host, query, { id, owner, name, number }) {
  if (bot.knows({ id, owner, name })) return { ...bot.graphql(query, { id, number }, forTheKind(begin().pulls[0])), hidden: new Set() };
  const all = read();
  const hidden = new Set();
  const pull = all.pulls.find((one) => (id ? idOf(one) === id : one.repository === `${owner}/${name}` && one.number === number));
  if (!id) return { repository: { pullRequest: pull ? forTheKind(pull) : null }, hidden };
  if (query.startsWith("mutation")) {
    alone(() => {
      const now = read();
      const one = now.pulls.find((one) => idOf(one) === id);
      Object.assign(one, { isDraft: false, readied: (one.readied ?? 0) + 1 });
      write(now);
    });
    return { hidden };
  }
  const node = forTheKind(pull);
  // The kind reads the same comments under this name when it looks for its own.
  return { viewer: { login: "you", id: "demo-you" }, node: { ...node, reviewThreads: node.threads }, hidden };
}

/** As one commit on top of the target branch, whatever way was asked for. */
function merge(pull) {
  const run = (...args) => git(pull.repository, ...args);
  const before = run("rev-parse", target(pull));
  const [tree] = run("merge-tree", "--write-tree", before, newest(pull)).split("\n");
  const sha = run("commit-tree", tree, "-p", before, "-m", `${pull.title} (#${pull.number})`);
  run("update-ref", `refs/heads/${pull.base}`, sha, before);
  return { before, sha };
}

function begun(repository, { title, body, head, base, draft }) {
  const all = read();
  const numbers = all.pulls.filter((one) => one.repository === repository).map(({ number }) => number);
  const now = { began: Date.now(), pushed: Date.now() };
  const pull = { ...opened, ...now, number: Math.max(88, ...numbers) + 1, ...HAPPENS[title]?.(), repository, by: "you", title, body, head, base, isDraft: Boolean(draft) };
  const shown = forOrchard(pull);
  all.pulls.push(pull);
  write(all);
  return shown;
}

export async function send(_host, method, path, body) {
  const [, to] = path.match(/^\/repos\/([^/]+\/[^/]+)\/pulls$/) ?? [];
  if (method === "POST" && to && isHere(to)) return alone(() => begun(to, body));
  const atDoors = bot.send(method, path, body);
  if (atDoors) return atDoors;
  return alone(() => change(method, path, body));
}

function change(method, path, body) {
  const all = read();
  const [, repository, place, id, part] = path.match(/^\/repos\/([^/]+\/[^/]+)\/(issues|pulls)\/(comments|\d+)(?:\/(.+))?$/) ?? [];
  const pulls = all.pulls.filter((one) => one.repository === repository);
  if (method === "GET" && place && id === "comments") {
    const about = (pull) => pull.threads.flatMap(({ comments }) => comments).find(({ fullDatabaseId }) => fullDatabaseId === part);
    const pull = pulls.find(about);
    if (!pull) throw new Refused("GitHub does not show it.");
    const { replyTo } = about(pull);
    return { id: Number(part), pull_request_url: link(pull).replace("/pull/", "/pulls/"), ...(replyTo && { in_reply_to_id: Number(replyTo) }) };
  }
  const pull = pulls.find(({ number }) => String(number) === id);
  if (!pull) throw new Refused("GitHub does not show it.");
  const page = part?.match(/^files\?per_page=100&page=([1-9]\d*)$/);
  if (method === "GET" && place === "pulls" && page) {
    const range = `${git(repository, "rev-parse", target(pull))}...${newest(pull)}`;
    const start = (Number(page[1]) - 1) * 100;
    return filesOf(pull, range).slice(start, start + 100).map(({ path, additions, deletions }) => {
      const patch = git(repository, "diff", "--no-renames", range, "--", path).match(/^@@ [\s\S]*/m)?.[0];
      return { filename: path, additions, deletions, patch };
    });
  }
  const said = { fullDatabaseId: String(all.next++), by: "you", body: body.body, at: minutes(0) };
  const done = () => { write(all); return { id: Number(said.fullDatabaseId) }; };
  if (part === "comments") return pull.comments.push(said), done();
  const [, first] = part?.match(/^comments\/(\d+)\/replies$/) ?? [];
  if (first) {
    const thread = pull.threads.find(({ comments }) => comments.some(({ fullDatabaseId }) => fullDatabaseId === first));
    thread.comments.push({ ...said, replyTo: first });
    // Mira is quick, so the owner sees what an answer sets off.
    thread.isResolved = true;
    pull.reviews.push({ id: all.next++, by: "mira", state: "APPROVED", body: "Early enough, then. Thank you!", at: minutes(0) });
    return done();
  }
  if (part === "requested_reviewers") {
    const who = body.reviewers?.[0];
    if (!Object.hasOwn(people, who)) throw new Refused("GitHub refused it: Reviews may only be requested from collaborators.");
    pull.asked = [...new Set([...pull.asked, who])];
    write(all);
    return { requested_reviewers: pull.asked.map((login) => ({ login })), requested_teams: [] };
  }
  if (part === "merge") {
    if (body.sha !== newest(pull)) throw new Refused("GitHub refused it: Head branch was modified.");
    pull.merged = { at: minutes(0), ...merge(pull) };
    pull.state = "MERGED";
    write(all);
    return { sha: pull.merged.sha };
  }
  if (method === "PATCH") {
    pull.state = "CLOSED";
    write(all);
  }
  return {};
}

const forOrchard = (pull) => ({
  number: pull.number, node_id: idOf(pull), html_url: link(pull), draft: pull.isDraft, state: pull.state === "OPEN" ? "open" : "closed", title: pull.title, body: pull.body, user: { login: pull.by },
  merged_at: pull.merged?.at ?? null, merge_commit_sha: pull.merged?.sha ?? null,
  head: { sha: newest(pull), ref: pull.head, repo: { full_name: pull.fork ?? pull.repository } },
  base: { ref: pull.base, repo: { full_name: pull.repository } },
});

/** What `gh api` answers to Orchard itself. */
export function rest(method, path, query, body) {
  if (path === "user") return { login: "you", id: people.you };
  const [, repository, place] = path.match(/^repos\/([^/]+\/[^/]+)(?:\/(.+))?$/) ?? [];
  if (!repository || !isHere(repository)) throw new Refused("Not Found (HTTP 404)");
  if (!place) return { full_name: repository, private: true, visibility: "private", archived: false, permissions: { push: true } };
  const [, number, commits] = place.match(/^pulls(?:\/(\d+)(\/commits)?)?$/) ?? [];
  const pulls = read().pulls.filter((one) => one.repository === repository);
  if (place === "pulls" && method === "GET") {
    return pulls.filter((pull) => `${(pull.fork ?? pull.repository).split("/")[0]}:${pull.head}` === query.head).map(forOrchard);
  }
  if (place === "pulls" && method === "POST") return alone(() => begun(repository, body));
  const pull = pulls.find((one) => String(one.number) === number);
  if (!pull) throw new Refused("Not Found (HTTP 404)");
  if (commits) return git(repository, "rev-list", "--reverse", `${target(pull)}..${newest(pull)}`).split("\n").map((sha) => ({ sha }));
  return forOrchard(pull);
}
