// The repository of the door readers, where nobody merges but a bot. A comment `/merge` starts its job, and what became
// of that stands only in a check of that name. How it goes is written down here, so that each case can be shown.
import { mkdirSync, readFileSync, renameSync, rmdirSync, statSync, writeFileSync } from "node:fs";

const file = new URL("../../bot.json", import.meta.url);
/** Written once the demo chose the rule of 44, because the bot must not be asked before that. */
const chosen = new URL("../../reviewers-count", import.meta.url);
const PLACE = "ridgeline/doors";
const JOB = "doors/merge";
const E2E = "doors/e2e";
/** What a comment starts. */
const ORDERS = [[/^\/merge\b/m, JOB], [/^\/ci run\b/m, E2E]];
/** The usual look a minute after the choice finds the second approval. */
const JO_NEEDS = 45_000;
const PULLS = {
  41: { title: "Open the door ten minutes before a class", head: "5a0c3e81b7d24f96a1c8e0b35d7f42961e8c0a41", ends: ["TIMED_OUT", "SUCCESS"] },
  42: { title: "Let the desk pause a pass", head: "9e41d7a2c05b8f3d6e17a4c9b28f50d3718ac642", ends: ["FAILURE"] },
  // GitHub demands a job here that nobody started.
  43: { title: "Read a pass without a network", head: "3c7f90d15e2ab8846f01d9c37a5be2084d61f7c9", ends: ["SUCCESS"], demands: E2E },
  // Mira approved all four. Here Jo only commented, which is enough for GitHub.
  44: { title: "Write the name of the gym on the reader", head: "c81e5d0f7a3946b2d8f41c60e97ab35d204e8f16", ends: ["SUCCESS"], isReviewed: true },
};

const link = (number) => `https://github.com/${PLACE}/pull/${number}`;
const idOf = (number) => `PR_doors_${number}`;

function read() {
  try {
    return JSON.parse(readFileSync(file, "utf8"));
  } catch (error) {
    if (error.code !== "ENOENT") throw error;
    return Object.fromEntries(Object.keys(PULLS).map((number) => [number, { comments: [], jobs: [] }]));
  }
}
function write(all) {
  const next = new URL("../../bot.json.next", import.meta.url);
  writeFileSync(next, JSON.stringify(all));
  renameSync(next, file);
}

/** Several programs ask at once, and one that read before another wrote would undo that. A folder of a dead one counts for 5 s. */
function alone(what) {
  const taken = new URL("../../bot.json.taken", import.meta.url);
  for (;;) {
    try {
      mkdirSync(taken);
      break;
    } catch (error) {
      if (error.code !== "EEXIST") throw error;
      const since = statSync(taken, { throwIfNoEntry: false })?.mtimeMs;
      if (since && Date.now() - since > 5000) rmdirSync(taken);
      else Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 5);
    }
  }
  try {
    return what();
  } finally {
    rmdirSync(taken);
  }
}

const runsOf = (jobs, name) => jobs.filter((job) => job.name === name);

/** A job runs in the first look after it began, and in the one after that it has ended. So nobody has to wait for a clock. */
function goOn({ jobs }) {
  for (const name of [JOB, E2E]) {
    const runs = runsOf(jobs, name);
    const job = runs.at(-1);
    if (!job || job.conclusion) continue;
    // A page test must be able to hold the merge before the second look ends the job.
    if (name === JOB && statSync(new URL("../../keep-bot-running", import.meta.url), { throwIfNoEntry: false })) continue;
    const ends = name === JOB ? PULLS[job.pull].ends : ["SUCCESS"];
    if (job.seen) job.conclusion = ends[Math.min(runs.length, ends.length) - 1];
    job.seen = true;
  }
}

/** Since when the rule of 44 is there, or nothing before that. */
const chosenAt = () => statSync(chosen, { throwIfNoEntry: false })?.mtimeMs;

/** Nothing merges by itself unless somebody approved it. Where two were asked, a comment takes Jo off GitHub's own list, so only the history still names both. */
function reviewed(url, { head, isReviewed }, like) {
  const since = chosenAt() ?? Date.now();
  const person = (login, databaseId) => ({ __typename: "User", id: `demo-${databaseId}`, login, databaseId });
  const review = (id, author, state, body, at) => ({
    fullDatabaseId: String(id), state, body, url: `${url}#pullrequestreview-${id}`, createdAt: new Date(at).toISOString(), submittedAt: new Date(at).toISOString(),
    authorCanPushToRepository: true, commit: { oid: head }, author,
  });
  const [mira, jo] = [person("mira", 4101), person("jo", 4102)];
  const first = review(7441, mira, "APPROVED", "", since - 20 * 60_000);
  if (!isReviewed) return { reviews: list([first]), opinions: list([first]) };
  const all = [
    first,
    review(7442, jo, "COMMENTED", "Looks good. I still want to try it with gloves on.", since - 10 * 60_000),
    ...(Date.now() - since >= JO_NEEDS ? [review(7443, jo, "APPROVED", "Gloves work too.", since + JO_NEEDS)] : []),
  ];
  return {
    reviewDecision: "APPROVED", reviews: list(all), opinions: list(all.filter(({ state }) => state === "APPROVED")),
    asked: list([mira, jo].map((requestedReviewer) => ({ __typename: "ReviewRequestedEvent", createdAt: like.createdAt, requestedReviewer }))),
  };
}

const list = (nodes) => ({ totalCount: nodes.length, pageInfo: { hasNextPage: false, hasPreviousPage: false, endCursor: null }, nodes });
const byGitHub = { databaseId: 15368, name: "GitHub Actions" };

/** Only a test or somebody who shows a hold writes labels into the file. */
const labels = (names = [], like) => ({
  labels: list(names.map((name) => ({ name }))),
  labeled: list(names.map((name) => ({ createdAt: like.createdAt, label: { name }, actor: { login: "mira" } }))),
});

/** `like` is another pull request, for everything that is the same here. */
function shown(number, all, like) {
  const { comments, jobs } = all;
  const { title, head, demands, isReviewed } = PULLS[number];
  const url = link(number);
  const newest = [E2E, JOB].flatMap((name) => runsOf(jobs, name).slice(-1));
  const passed = (name) => newest.some((job) => job.name === name && job.conclusion === "SUCCESS");
  const merged = passed(JOB);
  const tests = all.checking || (isReviewed && !chosenAt()) ? null : "SUCCESS";
  const merges = merged ? "UNKNOWN" : demands && !passed(demands) ? "BLOCKED" : !tests || newest.some(({ conclusion }) => conclusion !== "SUCCESS") ? "UNSTABLE" : "CLEAN";
  const check = ({ name, conclusion, at, id }) => ({
    name, status: conclusion ? "COMPLETED" : "IN_PROGRESS", conclusion, isRequired: name === demands, detailsUrl: `${url}/checks?check_run_id=${id}`, url: `${url}/checks`, startedAt: at, completedAt: conclusion && at,
    checkSuite: { app: byGitHub, workflowRun: { runNumber: id, event: "pull_request", workflow: { databaseId: id, name } } },
  });
  const began = like.createdAt;
  return {
    ...like, id: idOf(number), number, title, url, body: "In this repository only the bot merges, once somebody writes `/merge`.", headRefOid: head, headRefName: `doors/${number}`, isDraft: false,
    // The bot has no Git repository. The target and files of the web project are unrelated.
    baseRefOid: null, changedFiles: null, additions: null, deletions: null, files: list([]),
    state: merged ? "MERGED" : "OPEN", isInMergeQueue: !!all.queued, mergeStateStatus: merges, reviewDecision: null,
    headRepositoryOwner: { login: "ridgeline" }, repository: { ...like.repository, nameWithOwner: PLACE },
    baseRef: { ...like.baseRef, branchProtectionRule: demands ? { requiredStatusChecks: [{ context: demands, app: null }] } : null }, ...labels(all.labels, like),
    reviewRequests: list([]), asked: list([]), threads: list([]), ...(all.unreviewed ? { reviews: list([]), opinions: list([]) } : reviewed(url, PULLS[number], like)),
    comments: list(comments.map((one) => ({ ...one, isMinimized: false, url: `${url}#issuecomment-${one.fullDatabaseId}`, author: { __typename: "User", login: "you", databaseId: 4100 }, viewerDidAuthor: true }))),
    tip: list([{ commit: { oid: head, checkSuites: list([]) } }]),
    statusCheckRollup: { contexts: list([
      ...all.unchecked ? [] : [check({ name: "Tests", conclusion: tests, at: began, id: 1 })],
      ...newest.map(check),
    ]) },
  };
}

export const knows = ({ id, owner, name }) => (id ? id.startsWith("PR_doors_") : `${owner}/${name}` === PLACE);

export function graphql(query, { id, number = Number(id?.split("_").at(-1)) }, like) {
  if (!PULLS[number]) return { repository: { pullRequest: null } };
  const all = alone(() => {
    const all = read();
    if (query.includes("statusCheckRollup")) {
      goOn(all[number]);
      write(all);
    }
    return all;
  });
  const node = shown(number, all[number], like);
  return { viewer: { login: "you", id: "demo-you" }, repository: { pullRequest: node }, node: { ...node, reviewThreads: node.threads } };
}

/** What a program asks for at this repository, or nothing if it is about another one. */
export function send(method, path, body) {
  const [, rest] = path.match(new RegExp(`^/repos/${PLACE}/(.+)$`)) ?? [];
  return rest && alone(() => answer(method, rest, body));
}

function answer(method, rest, body) {
  const all = read();
  const [, head, what] = rest.match(/^commits\/(\w+)\/([a-z-]+)\?/) ?? [];
  if (what) {
    const { jobs } = Object.entries(PULLS).filter(([, pull]) => pull.head === head).map(([number]) => all[number])[0];
    const runs = jobs.map(({ id, name, at, conclusion, pull }) => ({
      id, name, status: conclusion ? "completed" : "in_progress", conclusion: conclusion?.toLowerCase() ?? null, started_at: at, details_url: `${link(pull)}/checks?check_run_id=${id}`,
    }));
    return what === "statuses" ? [] : { check_runs: runs.filter(({ name }) => rest.includes(`check_name=${encodeURIComponent(name)}&`)) };
  }
  const [, number] = rest.match(/^issues\/(\d+)\/comments$/) ?? [];
  if (method !== "POST" || !PULLS[number]) throw new Error("In this demo one can only comment there.");
  const { comments, jobs } = all[number];
  const [id, at] = [Number(`${number}${100 + comments.length}`), new Date().toISOString()];
  comments.push({ fullDatabaseId: String(id), body: body.body, createdAt: at });
  for (const [order, name] of ORDERS) if (order.test(body.body)) jobs.push({ id, name, at, pull: number, conclusion: null });
  write(all);
  return { id };
}
