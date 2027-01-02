// Reads one place of one repository: what runs there now, and whether that contains a change.
import { isDeepStrictEqual } from "node:util";
import { graphql, Refused, send } from "./github.mjs";
import { whatRuns } from "./runs.mjs";

const PAGE = 100;
/** Older ones than so many are not looked at. */
const MOST = 300;
const SHOWN = 30;

const ALL = `query($id: ID!, $place: String!, $places: [String!]!, $after: String) {
  viewer { login }
  node(id: $id) { ... on Repository {
    nameWithOwner name url
    environment(name: $place) { name latestCompletedDeployment { databaseId } }
    deployments(environments: $places, first: ${PAGE}, after: $after, orderBy: { field: CREATED_AT, direction: DESC }) {
      totalCount pageInfo { hasNextPage endCursor }
      nodes { databaseId commitOid createdAt task latestEnvironment description
        creator { __typename login ... on User { databaseId } ... on Bot { databaseId } }
        statuses(first: 20) { totalCount nodes { state createdAt environmentUrl } } }
    }
  } }
}`;

async function page(host, repository, place, after) {
  const { node, hidden } = await graphql(host, ALL, { id: repository, place, places: [place], after });
  if (hidden.has("deployments") || !node.deployments) throw new Error("GitHub does not show the deployments of this repository. This account may not read them.");
  if (!node.environment) throw new Error("GitHub does not show this place any more. It was deleted, or this account may not see it.");
  if (node.deployments.nodes.some((one) => !one?.statuses)) throw new Error("GitHub showed only a part of the deployments.");
  return node;
}

/**
 * Two pages are of two moments, and together they can tell what was never so. A status only ever comes on top, so if
 * each page but the last one is the same afterwards, all of them were so while the last one was read.
 */
async function read(host, repository, place) {
  for (let tries = 0; tries < 3; tries++) {
    const pages = [];
    const cursors = [null];
    let count = 0;
    for (const after of cursors) {
      pages.push(await page(host, repository, place, after));
      const { nodes, pageInfo: { hasNextPage, endCursor } } = pages.at(-1).deployments;
      count += nodes.length;
      if (hasNextPage && count < MOST) cursors.push(endCursor);
    }
    const again = await Promise.all(cursors.slice(0, -1).map((after) => page(host, repository, place, after)));
    if (!isDeepStrictEqual(again, pages.slice(0, -1))) continue;
    const all = pages.flatMap(({ deployments }) => deployments.nodes);
    return { repository: pages[0], all, isCut: pages.at(-1).deployments.pageInfo.hasNextPage };
  }
  throw new Error("The deployments changed each time while they were read. The next look tries again.");
}

const COMMIT = /^(?:[0-9a-f]{40}|[0-9a-f]{64})$/;
const short = (commit) => commit.slice(0, 7);

/** How `commit` stands to `base` in the history: `ahead` and `identical` contain it. Undefined if GitHub cannot say. */
function comparer(host, { nameWithOwner }) {
  const known = new Map();
  return async (base, commit) => {
    if (base === commit) return "identical";
    const which = `${base}...${commit}`;
    if (!known.has(which)) {
      // The first page has every changed file, and the second one says the same without them.
      const asked = send(host, "GET", `/repos/${nameWithOwner}/compare/${which}?per_page=1&page=2`);
      known.set(which, asked.then(({ status }) => status, (error) => {
        if (error instanceof Refused && !error.notBefore) return undefined;
        throw error;
      }));
    }
    return known.get(which);
  };
}

const CONTAINS = { identical: true, ahead: true, behind: false, diverged: false };
const named = ({ id, commit }) => `deployment ${id} with commit ${short(commit)}`;
const WHY = {
  open: (one) => `${named(one)} is under way, and nobody knows yet what is there`,
  silent: (one) => `nobody said what became of ${named(one)}`,
  failed: (one) => `${named(one)} did not end well, and a part of it can be there`,
  unclear: (one) => `GitHub does not say clearly what became of ${named(one)}`,
};
const sentence = (text) => `${text[0].toUpperCase()}${text.slice(1)}.`;

/**
 * Yes needs somebody who says what is there, and everything that can be there has to contain the change. No needs that
 * nothing of it does.
 */
async function contains(change, { sure, isHidden, runs, maybe, takenBack }, compare, url) {
  const answer = (is, says, commit) => ({ version: change, is, says: sentence(says), ...(commit && { link: commit === change ? `${url}/commit/${change}` : `${url}/compare/${change}...${commit}` }) });
  if (!COMMIT.test(change)) return answer("cannot_tell", "this is no commit");
  if (isHidden) return answer("cannot_tell", `there are more than ${MOST} newer deployments, and an older one can have ended last`);
  if (!runs.length && !takenBack) return answer("cannot_tell", maybe.length ? `GitHub knows none that succeeded, and ${WHY[maybe[0].is](maybe[0])}` : "GitHub knows no deployment there that succeeded");
  const has = [];
  for (const one of [...runs, ...maybe]) {
    const is = CONTAINS[await compare(change, one.commit)];
    if (is === undefined) return answer("cannot_tell", `GitHub cannot compare this change with ${named(one)}. It does not know one of the commits any more, it is of another repository, or this account may not read the code`);
    has.push({ one, is });
  }
  const without = has.find(({ is }) => !is)?.one;
  const withIt = has.find(({ is }) => is)?.one;
  if (!withIt) {
    if (takenBack) return answer("no", `${named(takenBack)} was taken back${runs.length ? `, and ${named(runs[0])} before it does not have this change in its history` : ""}`, runs[0]?.commit);
    return answer("no", `${named(runs[0])} is there, and its history does not have this change`, runs[0].commit);
  }
  if (!sure && !takenBack && runs.includes(withIt)) return answer("cannot_tell", `GitHub calls ${named(withIt)} inactive, and does not say clearly what took its place`);
  if (!sure && runs.includes(withIt)) return answer("cannot_tell", `${named(takenBack)} was taken back, and nobody says whether ${named(withIt)} is there again`);
  if (!sure) return answer("cannot_tell", WHY[withIt.is](withIt));
  if (!without) return answer("yes", `${named(runs[0])} is there, and its history has this change`, runs[0].commit);
  const other = maybe.find((one) => one === without) ?? maybe.find((one) => one === withIt);
  if (other) return answer("cannot_tell", WHY[other.is](other));
  return answer("cannot_tell", `GitHub calls several deployments active, and ${named(without)} does not have this change in its history`);
}

const SAYS = { active: "Succeeded", withdrawn: "Succeeded, and is not active any more", open: "Under way", silent: "Nobody said what became of it", waits: "Did not begin", failed: "Did not end well", unclear: "GitHub does not say clearly what became of it" };
const NEWEST = { active: "succeeded", withdrawn: "inactive", open: "under_way", silent: "unknown", waits: "waits", failed: "failed", unclear: "unknown" };

/** A stranger can write anything there. */
function address(text) {
  if (!text || text.length > 2000 || !URL.canParse(text)) return null;
  const { protocol, href } = new URL(text);
  return ["http:", "https:"].includes(protocol) && href.length <= 2000 ? href : null;
}

function entriesOf(host, all, sorts, url) {
  return all.slice(0, SHOWN).map((one) => ({
    id: `deployment-${one.databaseId}`, type: "deployment",
    by: { name: one.creator?.login ?? "ghost", ...(one.creator?.databaseId && { id: `${host}/${one.creator.databaseId}` }) },
    text: [`${SAYS[sorts.get(one.databaseId)]}: ${short(one.commitOid)}`, one.description?.slice(0, 1000)].filter(Boolean).join("\n"),
    at: one.createdAt, about: one.commitOid, link: `${url}/commit/${one.commitOid}`,
  }));
}

export const titleOf = (place, name) => `${place} of ${name}`;
export const linkOf = (url, place) => `${url}/deployments/${encodeURIComponent(place)}`;

export async function look(host, id, place, changes = []) {
  const { repository, all, isCut } = await read(host, id, place);
  const { environment, name, nameWithOwner, url } = repository;
  const now = whatRuns(all, environment.name, isCut, environment.latestCompletedDeployment?.databaseId);
  const compare = comparer(host, repository);

  // Without the older commit nobody can say it.
  const step = now.now && now.earlier ? await compare(now.earlier.commit, now.now.commit) : null;
  const wentBack = { behind: true, ahead: false, identical: false }[step] ?? null;
  const answers = [];
  for (const change of changes) answers.push(await contains(change, now, compare, url));

  return {
    title: titleOf(environment.name, name),
    link: linkOf(url, environment.name),
    place: `${host}/${nameWithOwner}`,
    version: now.top?.commit ?? "none",
    fields: {
      state: now.state,
      commit: now.now?.commit ?? null,
      since: now.now?.since ?? null,
      address: address(now.now?.address),
      went_back: now.takenBack ? true : wentBack,
      newest: now.newest ? NEWEST[now.newest.is] : "none",
      environment: environment.name,
      repository: nameWithOwner,
    },
    ...(changes.length && { contains: answers }),
    entries: entriesOf(host, all, now.sorts, url),
    ...((isCut || all.length > SHOWN) && { more: true }),
  };
}
