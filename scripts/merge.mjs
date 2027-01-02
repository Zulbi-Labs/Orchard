// Merges finished pull requests into main, each by itself:
//
//   node scripts/merge.mjs status            how main stands, and each open pull request: what it conflicts with, how its check ended, what makes it strict
//   node scripts/merge.mjs status <number>   only that one. Whoever wrote a review sees there if its second line asks for more than the files do
//   node scripts/merge.mjs queue <number> [--repairs "<how>"]    asks for auto-merge only after the queue and its required check are both active
//   node scripts/merge.mjs merge <number>    merges it if its quick check is green on exactly its last commit, a review says that nothing is open,
//                                            and it does not conflict. If main was red for more than an hour, only with --repairs "<how this repairs it>"
//   node scripts/merge.mjs mac <number>      on a Mac: runs the Mac's part of its last commit and writes that down there. `mac main` does it for main,
//                                            and `mac <commit>` for an older state of main, so that a demo need not be the newest one
//   node scripts/merge.mjs mac <number> --at-github   the same on GitHub's Macs, from any computer. It only starts it, and the result counts as well
//   node scripts/merge.mjs chance <commit>   opens or renews the issue of each test that failed by chance there, `chance main` for main
//
// A review is a comment at the pull request, and whoever read it puts these two lines first. The second one answers whether the change
// alters what may start, who may do what or how data is kept:
//
//   Review at <the whole ID of the commit> by <who>: nothing open
//   Strict: no
//
// Of a strict change, see strict.mjs, the first one begins with "Strict review", and the second can add areas and take none away. It has nothing
// but "no" or these areas, and the reasons stand below it, because each area that it names counts, also behind a "no". A review
// still counts if after its commit only main was merged in, without a conflict. Any other last words than "nothing open" stop the merge,
// until the same reader says "nothing open" of that commit or a later one. So does every other comment of somebody who may write here,
// because it may say no in words that no script knows. One that says nothing against the merge begins with "Answer".
// After an explanation, finish a review or answer with a blank line and "Nothing open." on its own line.
//
// The Mac's part goes on counting like a review, unless somebody pushed over the branch. Then it has to be of the last commit. Once a test
// failed there, that commit stays red, whatever a second run says, and the change merges only after a later one passed. A run that broke by itself is no result and may run again.
//
// It judges by the scripts of main, so run it in a copy that stands there. docs/decisions/005-join.md has the reasons.
import { execFileSync, spawn } from "node:child_process";
import { appendFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { CHANCE, openBefore, openOnes, overdue, putDown, readIssues } from "./chance-issues.mjs";
import { keyOf, MOST_BY_CHANCE, ROW_TRIES } from "./chance.mjs";
import { dataOf, wrongNumber } from "./data-number.mjs";
import { GROUPS } from "./places.mjs";
import { hasRoom, MACS, macsVerdict } from "./macs-part.mjs";
import { AREAS, changesOf, saidStrict, strictLines, toGuard, whyStrict } from "./strict.mjs";
import { ORIGINS, TRUNK } from "./trunk.mjs";
import { coveredBy, hidden, HIDDEN, lastLinux, ONLY_BY_CHANCE, PASSED_THE_WHOLE, QUICK, WHOLES, whyFailed } from "./what-ran.mjs";

const root = fileURLToPath(new URL("../", import.meta.url)), cache = join(homedir(), ".cache/orchard");
/** So long others may still merge while main is red. */
const PATIENCE = 60;
/** What somebody reads who would otherwise let it run once more. */
const HELPS = "What helps is a new commit with the repair, and not another run of this one.";
const howToPlay = number => `To play it: node scripts/merge.mjs mac ${number} --at-github, or on a Mac without the last word`;
const short = sha => sha.slice(0, 7);

class Refused extends Error {}
const refuse = (why) => { throw new Refused(why); };

const ask = (command, args) => execFileSync(command, args, { cwd: root, encoding: "utf8", timeout: 60_000, maxBuffer: 1 << 28, stdio: ["ignore", "pipe", "pipe"] }).trim();
const gh = (...args) => ask("gh", args);
const git = (...args) => ask("git", args);
/** Over HTTPS, also in a copy that was made over SSH, which hung on Athena several times (2026-12). */
const HTTPS = ["git@github.com:", "ssh://git@github.com/"].flatMap(ssh => ["-c", `url.https://github.com/.insteadOf=${ssh}`]);
const remote = (...args) => git(...HTTPS, "-c", "credential.helper=", "-c", "credential.helper=!gh auth git-credential", ...args);
/** GitHub does not always answer. Only for what may happen twice. */
function again(what, more = 2) {
  try {
    return what();
  } catch (error) {
    if (more === 0) throw error;
    return again(what, more - 1);
  }
}

/** What a branch is at GitHub now, which its pull request sometimes learns later. Git also names each branch whose name only ends like that, as `a/<the whole name>` does. */
const remoteRef = ref => again(() => remote("ls-remote", "origin", ref)).split("\n").map(line => line.split("\t")).find(([, name]) => name === ref)?.[0] ?? "";
const headOf = branch => remoteRef(`refs/heads/${branch}`);
const fetch = (...shas) => again(() => remote("fetch", "--quiet", "origin", `+refs/heads/${TRUNK}:${ORIGINS}`, ...shas));
/** GitHub gives a hundred at once, and a no may stand behind them. */
function pages(path) {
  for (let all = [], page = 1; ; page++) {
    const some = JSON.parse(again(() => gh("api", `repos/{owner}/{repo}/${path}?per_page=100&page=${page}`)));
    if (!Array.isArray(some)) refuse(`GitHub did not give a list for ${path}.`);
    all.push(...some);
    if (some.length < 100) return all;
  }
}

const statusesOf = commit => pages(`commits/${commit}/statuses`);
/** GitHub lists comments on the code separately from the reviews that carried them. */
function onLines(pull) {
  return pull.inline ??= pages(`pulls/${pull.number}/comments`).map(({ author_association, created_at, body, html_url }) =>
    ({ authorAssociation: author_association, createdAt: created_at, body, url: html_url, onLine: true }));
}

/** The tree of both together, or the files that conflict. */
function joined(one, other) {
  try {
    return { tree: git("merge-tree", "--write-tree", "--name-only", "--no-messages", one, other) };
  } catch (error) {
    if (error.status !== 1) throw error;
    return { files: error.stdout.trim().split("\n").slice(1) };
  }
}
function isBefore(one, other) {
  try {
    git("merge-base", "--is-ancestor", one, other);
    return true;
  } catch (error) {
    // 128: nobody here has such a commit, so it is in no branch that was fetched.
    if (error.status !== 1 && error.status !== 128) throw error;
    return false;
  }
}

/** The last commits of `main`, the newest first, with all that was said of each, and what of that is about the whole. */
function trunkSoFar() {
  const commits = git("rev-list", "--first-parent", "-n", "50", ORIGINS).split("\n"), asked = new Map();
  const all = at => asked.get(at) ?? asked.set(at, statusesOf(at)).get(at);
  return { commits, all, wholesOf: at => all(at).filter(one => one.state !== "success" || one.description.startsWith(PASSED_THE_WHOLE)) };
}
const endsRed = status => status.state === "success" || status.description.startsWith(ONLY_BY_CHANCE);

/**
 * Since when `main` is really red, with the commit that began it, the longest first. Two run the whole of it: a computer of the owner and those
 * of GitHub. Each finds faults that the other does not, so only its own later pass ends what it said. A run that was cut ends nothing.
 */
function redTrunk({ commits, wholesOf } = trunkSoFar()) {
  let isKnown = false;
  const reds = WHOLES.map((context) => {
    let red;
    for (const at of commits) {
      const its = wholesOf(at), status = lastLinux(its, context);
      if (!status) continue;
      isKnown = true;
      if (endsRed(status)) break;
      const first = its.filter(one => one.context === context && one.state === "failure").at(-1);
      red = { at, context, says: status.description, minutes: Math.floor((Date.now() - Date.parse(first.created_at)) / 60_000) };
    }
    return red;
  });
  if (!isKnown) console.log(`Nobody knows whether ${TRUNK} is red: none of its last 50 commits has a result.`);
  return reds.filter(Boolean).toSorted((one, other) => other.minutes - one.minutes);
}
const sayRed = reds => reds.map(red => `${TRUNK} is red for ${red.minutes} minutes, since ${short(red.at)}${red.context === "Linux" ? "" : ", on GitHub's computers"}: ${red.says}`).join("\n");

const FIRST = /^(strict )?review at ([0-9a-f]{40}) by ([^:]+): *(.+?)[ .]*$/i;
/** All that was said at a pull request by those who may write to the repository, the oldest first. Nobody else can say yes. */
const saidAt = pull => [...pull.comments, ...pull.reviews, ...onLines(pull)].filter(one => ["OWNER", "MEMBER", "COLLABORATOR"].includes(one.authorAssociation))
  .map(one => ({ ...one, at: Date.parse(one.createdAt ?? one.submittedAt), body: one.body.replaceAll("\r", "").replace(/^(\s*\n)+/, "").trimEnd() })).toSorted((a, b) => a.at - b.at);
const asReview = (line, body) => {
  const [, kind, commit, by, found] = FIRST.exec(line) ?? [];
  return commit && { isStrict: Boolean(kind), commit: commit.toLowerCase(), by: by.trim(), isGood: found.toLowerCase() === "nothing open", found, body };
};
/** A yes must start in plain sight. Do not strip punctuation, list markers, quotes or indentation to find one.
 * An objection still counts under any of those decorations, or below an answer. Free words need a verdict after them. */
const reviewsIn = pull => saidAt(pull).filter(one => one.state !== "DISMISSED").flatMap(({ body, onLine }) => {
  const own = body.split("\n").filter(line => !/^\s*>/.test(line)), text = own.join("\n"), raw = own.filter(line => line.trim());
  const lines = raw.map(line => line.replaceAll(/[*_`]+/g, "").replace(/^[^\p{L}\p{N}]+/u, "").trim()).filter(Boolean);
  const no = lines.map(line => asReview(line, text)).filter(one => one && !one.isGood);
  if (no.length > 0) return no;
  if (!raw.length) return [];
  const [first, second] = body.split("\n"), begins = asReview(first, text);
  const closed = /\n\nNothing open\.$/i.test(body) && !/<!--|^[ \t]*(```|~~~|<)/m.test(body);
  if (!onLine && begins?.isGood && !/[<>`\\]/.test(first)) {
    const plain = /^Strict: (?:no|(?:data|rights|start)(?:, (?:data|rights|start))*)\.?$/i.test(second);
    if (plain && raw.length === 2 || closed && /^[*_]*Strict[*_]*:[*_ ]*\w/i.test(second)) return [begins];
    return [{ ...begins, isGood: false, found: !plain ? 'give the areas or "no" on the second line' : 'end the explanation with "Nothing open."' }];
  }
  if (/^answer(s|ed)?\b/i.test(lines[0]) && (closed || /^answer$/i.test(text.trim()))) return [];
  if (new RegExp(`^${TRUNK} is red for \\d+ minutes, since [0-9a-f]{7}`).test(first) && body.includes("This merges all the same, because it repairs that, says whoever merges: ")) return [];
  return [{ line: lines[0] || raw[0] }];
});
/** Those with something open that nobody took back: only the same reader does, of the same commit or a later one, and as strictly. */
const openIn = (reviews, head) => reviews.filter((bad, at) => !bad.isGood && !reviews.slice(at + 1).some(one => one.isGood && one.by.toLowerCase() === bad.by.toLowerCase() && (one.isStrict || !bad.isStrict)
  && (isBefore(bad.commit, one.commit) || isBefore(one.commit, head) && !isBefore(bad.commit, head))));

/** This commit, then each one before it after which nothing came but `main`, merged as Git does it by itself. What somebody found at one of them goes on counting. */
function* onlyMerged(head) {
  let base, result;
  for (let at = head; ;) {
    yield at;
    const [tree, ...parents] = git("show", "--no-patch", "--format=%T %P", at).split(" ");
    if (parents.length !== 2) return;
    base ??= git("rev-parse", ORIGINS);
    if (!isBefore(parents[1], base) || joined(...parents).tree !== tree) return;
    // A clean join can lose a reviewed line when the trunk has since reverted that line.
    result ??= joined(base, head).tree;
    if (!result || joined(base, parents[0]).tree !== result) return;
    [at] = parents;
  }
}
const isOnlyMerged = (commit, head) => onlyMerged(head).some(at => at === commit);
const TAKEN_OUT = "query($owner:String!,$name:String!,$number:Int!){repository(owner:$owner,name:$name){pullRequest(number:$number){timelineItems(first:100,itemTypes:[HEAD_REF_FORCE_PUSHED_EVENT,HEAD_REF_DELETED_EVENT]){pageInfo{hasNextPage} nodes{... on HeadRefForcePushedEvent{beforeCommit{oid}}}}}}}";
/** The commits that somebody pushed over, each the last one of the branch until then. `isAll` is false if GitHub does not say so of every one. */
function takenOut(number) {
  try {
    const { nodes, pageInfo } = JSON.parse(gh("api", "graphql", "-F", "owner={owner}", "-F", "name={repo}", "-F", `number=${number}`, "-f", `query=${TAKEN_OUT}`)).data.repository.pullRequest.timelineItems;
    const tips = [...new Set(nodes.map(one => one.beforeCommit?.oid).filter(Boolean))];
    if (tips.length > 0) fetch(...tips);
    return { tips, isAll: !pageInfo.hasNextPage && nodes.every(one => one.beforeCommit?.oid), isUntouched: nodes.length === 0 };
  } catch {
    return { tips: [], isAll: false, isUntouched: false };
  }
}
const FLOW = ".github/workflows/mac.yml", JOINS = "Result";
/** What mac.yml calls its run of a commit. */
const nameOfRun = commit => `The Mac's part of ${commit}`;
/**
 * Whether a Mac's yes comes from whoever may say it: somebody signed in as themselves, as on the owner's Mac, or mac.yml. The workflow of a
 * branch can write any status in GitHub's name. So one of those counts only if GitHub says that the run it names was that file as `main` had
 * it, was about this commit and ended well. The job that joins has to have run, because all are left out if a tag has the name of `main`.
 * Whatever GitHub does not say is a no.
 */
function isProven({ creator, target_url }, commit) {
  if (creator?.type === "User") return true;
  const id = /\/actions\/runs\/(\d+)$/.exec(target_url ?? "")?.[1], run = id ? told(`actions/runs/${id}`) : {};
  if (run.path === ".github/workflows/queue.yml" && run.event === "merge_group" && run.head_sha === commit) {
    const jobs = told(`actions/runs/${id}/jobs?per_page=100`).jobs ?? [];
    return run.status === "completed" && git("rev-list", "--first-parent", ORIGINS).split("\n").includes(commit) && jobs.some(one => one.name === GATE && one.conclusion === "success")
      && jobs.some(one => /^Group on Mac( again)? \/ Result$/.test(one.name) && one.conclusion === "success");
  }
  return run.path === FLOW && run.event === "workflow_dispatch" && run.head_branch === TRUNK && run.display_title === nameOfRun(commit) && run.conclusion === "success"
    && told(`actions/runs/${id}/jobs?per_page=100`).jobs?.some(one => one.name === JOINS && one.conclusion === "success") === true && git("rev-list", "--first-parent", ORIGINS).split("\n").includes(run.head_sha);
}
/** What a Mac says of this commit, by all its statuses. One red counts more than any green, before it or after it, or a second try would hide it. */
function macOf(statuses, commit) {
  const its = statuses.filter(one => one.context === "Mac" && one.state !== "pending"), said = its.find(one => one.state === "failure") ?? its[0];
  if (said?.state !== "success" || isProven(said, commit)) return said;
  return { ...said, state: "error", description: `No result: GitHub does not show that ${FLOW} of ${TRUNK} said "${said.description}", or its run has not ended yet` };
}
/**
 * What a Mac last said of the change, and at which commit. A red one at any commit of its own counts until a later one passed, whatever came
 * between them, or whoever repairs a remark of a review would lose it. The same holds for one that somebody pushed over, and there only a yes
 * at the last commit is surely later. `canMiss` says that a red one may stand where GitHub shows nothing. A yes from before `main` was
 * merged in counts only if nobody ever pushed over the branch. `seen` is what GitHub already said of the last commit: nobody can take a
 * status back, so a red one in there counts also if a later answer lacks it.
 */
function macsLast(number, head, seen) {
  const asked = new Map(), all = at => [...statusesOf(at), ...at === head ? seen : []], saidOf = at => asked.get(at) ?? asked.set(at, macOf(all(at), at) ?? {}).get(at), passed = [];
  const redIn = (...which) => git("rev-list", "--topo-order", ...which, `^${ORIGINS}`).split("\n").filter(Boolean).find((at) => {
    if (passed.some(later => isBefore(at, later))) return false;
    if (saidOf(at).state === "success") passed.push(at);
    return saidOf(at).state === "failure";
  });
  const red = redIn(head);
  if (red) return { ...saidOf(red), at: red };
  if (saidOf(head).state === "success") return { ...saidOf(head), at: head };
  const { tips, isAll, isUntouched } = takenOut(number), gone = tips.length > 0 && redIn(...tips, `^${head}`);
  if (gone) return { ...saidOf(gone), at: gone };
  const at = onlyMerged(head).find(at => saidOf(at).state);
  return { ...at && (saidOf(at).state !== "success" || isUntouched) && { ...saidOf(at), at }, canMiss: !isAll };
}

const FIELDS = "number,title,state,isDraft,baseRefName,headRefName,headRefOid,body,comments,reviews";
/**
 * The areas that make a pull request strict, by its files, its text or what somebody said there, those of them whose guards have to run, and
 * the lines that ask for more than the files do. For scripts alone no guard runs, so a line asks for more there as well.
 */
function strictnessOf(pull) {
  const why = whyStrict(changesOf(root, git("merge-base", ORIGINS, pull.headRefOid), pull.headRefOid));
  const texts = [{ body: pull.body, where: "its text" }, ...saidAt(pull).map(({ body, url }) => ({ body, where: url ?? "a review at GitHub" }))], asked = saidStrict(...texts.map(one => one.body));
  const byFiles = toGuard(why, []), said = texts.flatMap(({ body, where }) => strictLines(body).map(one => ({ ...one, where, more: one.areas.filter(area => !byFiles.includes(area)) }))).filter(one => one.more.length > 0);
  return { areas: AREAS.filter(one => why[one].length > 0 || asked.includes(one)), guarded: toGuard(why, asked), said };
}
/** Without a character that steers a terminal or turns the direction of a text. Anybody can open a pull request of a public repository, and give it any words. */
const harmless = said => said.replaceAll(/[\p{C}\p{Zl}\p{Zp}]/gu, one => `\\u{${one.codePointAt(0).toString(16)}}`);
/** How a line was read. */
const sayRead = ({ line, areas, where }) => `"${harmless(line.length > 200 ? `${line.slice(0, 200)}…` : line)}" in ${where} counts as ${and(areas)}.`;
/** Each line once, and of many only the first ones. */
function sayAllRead(said) {
  const all = [...new Set(said.map(sayRead))];
  return [...all.slice(0, 5), ...all.length > 5 ? [`There are ${all.length - 5} more such lines.`] : []];
}
const PLAIN = 'Each area that such a line names counts, also behind a "no", and after anything else a word that no script knows counts as all three. If that was not meant, whoever wrote it leaves nothing but "no" or the areas that the change alters in this line, and puts the reasons below it.';
/** The same for a refusal: only what may not have been meant. */
const sayUnclear = said => said.some(one => !one.isPlain) ? ` ${[...sayAllRead(said.filter(one => !one.isPlain)), PLAIN].join(" ")}` : "";
/** What GitHub says about something here, or nothing if it does not answer that. */
function told(what) {
  try {
    return JSON.parse(gh("api", `repos/{owner}/{repo}/${what}`)) ?? {};
  } catch {
    return {};
  }
}
/**
 * The last commit of an open pull request that comes from this repository and from somebody who may write to it. `mac` runs that code on
 * somebody's own computer, and of a public repository everybody can open one. Whatever GitHub does not say is a no. Ask before anything is fetched.
 */
function commitFromHere(number) {
  const { state, user, head, base } = told(`pulls/${number}`), here = base?.repo?.id, by = user?.login;
  if (state !== "open") refuse(`#${number} is ${state ? "not open" : "not known: GitHub does not say what it is"}.`);
  if (!Number.isInteger(here) || head?.repo?.id !== here) refuse(`#${number} comes from ${head?.repo?.full_name ?? "a repository that GitHub does not name"}, so its code neither runs nor merges here. Somebody who may write here can read it and bring it on a branch of their own.`);
  if (!mayWrite(by)) refuse(`#${number} was opened by ${by ?? "somebody whom GitHub does not name"}, and GitHub does not say that they may write here, so its code neither runs nor merges here.`);
  if (!/^[0-9a-f]{40}$/.test(head.sha ?? "")) refuse(`GitHub does not say which commit #${number} is at.`);
  return head.sha;
}
const and = some => some.length < 2 ? some.join("") : `${some.slice(0, -1).join(", ")} and ${some.at(-1)}`;

const mayWrite = login => login && ["admin", "write"].includes(told(`collaborators/${encodeURIComponent(login)}/permission`).permission);
const repairOf = (head, reds) => `Answer: ${head} repairs ${TRUNK} at ${reds.map(red => red.at).sort().join(", ")}. `;

/** The same rules before a queue build and immediately before the decision. Only the old path consumes a quick check. */
function reviewed(number, how, queued) {
  const look = () => JSON.parse(gh("pr", "view", number, "--json", FIELDS)), pull = look(), { state, isDraft, baseRefName, headRefName, headRefOid: head } = pull;
  if (state !== "OPEN" || isDraft) refuse(`#${number} is ${state !== "OPEN" ? state.toLowerCase() : "a draft"}.`);
  const from = commitFromHere(number);
  if (baseRefName !== TRUNK) refuse(`#${number} goes into ${baseRefName}, and this only merges into ${TRUNK}.`);
  if (from !== head || headOf(headRefName) !== head) refuse(`${headRefName} has moved on from ${short(head)}. If somebody just pushed, try again in a minute.`);
  fetch(head);
  if (git("diff", "--name-only", ORIGINS, "--", "scripts")) refuse(`The scripts of this copy are not those of ${TRUNK}. Run this in a copy that stands at origin/${TRUNK}.`);
  // One from another repository never merges here, so it must not hold up the branch on which somebody brought its work, or any other.
  const pulls = JSON.parse(gh("pr", "list", "--state", "open", "--limit", "200", "--json", "number,headRefOid,isCrossRepository,autoMergeRequest"));
  if (pulls.length >= 200) refuse("GitHub may have more open pull requests than this reads.");
  if (!queued && pulls.some(one => one.autoMergeRequest)) refuse("Somebody asked for auto-merge before the queue. Check the open pull requests first.");
  const others = pulls.filter(one => one.isCrossRepository !== true && one.number !== Number(number) && isBefore(one.headRefOid, head) && !isBefore(one.headRefOid, ORIGINS));
  if (others.length > 0) refuse(`#${number} has all of ${and(others.map(one => `#${one.number}`))} in it, which would merge with it unasked. That has to merge first, or be closed.`);
  const { files, tree } = joined(ORIGINS, head);
  if (files) refuse(`#${number} conflicts with ${TRUNK} in ${files.join(", ")}. Only then its branch has to take in ${TRUNK}.`);

  const { areas, guarded, said } = strictnessOf(pull);
  const statuses = statusesOf(head);
  let check;
  if (!queued) {
    check = lastLinux(statuses);
    if (!check) refuse(`Nobody has checked #${number} at ${short(head)}. This asks for it: gh pr edit ${number} --add-label check`);
    if (check.state !== "success" || !check.description.startsWith(`Passed ${QUICK}`) && !check.description.startsWith(PASSED_THE_WHOLE)) refuse(`The quick check of #${number} at ${short(head)} is not green: ${check.description}`);
    const missing = guarded.filter(one => !coveredBy(check).includes(one));
    if (missing.length > 0) refuse(`#${number} is strict, and its check did not run all that guards ${and(missing)}. Put the line "Strict: ${guarded.join(", ")}" into its text, then take the label "check" off and put it on again. A branch that is older than this rule takes in ${TRUNK} first.${sayUnclear(said)}`);
  }
  const reviews = reviewsIn(pull), unread = reviews.find(one => !one.commit), known = reviews.filter(one => one.commit), [open] = openIn(known, head);
  if (unread) refuse(`#${number} has a comment that is no review a script can read, so it may say no: "${unread.line.slice(0, 100)}". Whoever wrote it writes it as the top of merge.mjs says, or begins it with "Answer" and ends it with a blank line and "Nothing open." if it says nothing against the merge.`);
  const no = [...new Map(pull.reviews.filter(one => ["APPROVED", "CHANGES_REQUESTED"].includes(one.state)).toSorted((a, b) => Date.parse(a.submittedAt) - Date.parse(b.submittedAt)).map(one => [one.author?.login, one])).values()].find(one => one.state === "CHANGES_REQUESTED");
  if (no) refuse(`${no.author?.login} asked for changes of #${number} at GitHub. Only they take that back, or somebody dismisses it there.`);
  if (open) refuse(`A review of #${number} by ${open.by} does not say "nothing open": ${open.found}. The same reader has to say that of ${short(open.commit)} or a later commit.`);
  const wanted = areas.length > 0 ? "strict review" : "review", its = known.filter(one => one.isGood && (one.isStrict || areas.length === 0));
  if (its.length === 0) refuse(`#${number} has no ${wanted}${areas.length > 0 ? `, which a change of ${and(areas)} needs` : ""}. The top of merge.mjs says how one is written.${sayUnclear(said)}`);
  const review = its.findLast(one => isBefore(one.commit, head) && isOnlyMerged(one.commit, head));
  if (!review) refuse(`The last ${wanted} of #${number} read ${short(its.at(-1).commit)}, and more than ${TRUNK} came after that. Somebody has to read ${short(head)}.`);

  // Not every change needs the Mac's part, but none merges with a red one.
  const mac = macsLast(number, head, statuses);
  if (mac.state === "failure") refuse(`#${number} is red on a Mac, because the Mac's part did not pass at ${short(mac.at)}: ${mac.description}. ${mac.at === head ? HELPS : `Only a pass at a later commit takes that back. ${howToPlay(number)}`}`);
  if (!queued) {
    if (areas.includes("start") && !(mac.state === "success" && mac.description.startsWith(`Passed ${MACS}:`))) refuse(`#${number} can alter how an agent starts, and ${mac.state ? `the Mac's part did not pass at ${short(mac.at)}: ${mac.description}` : `no Mac ran its part at ${short(head)}`}.${sayUnclear(said.filter(one => one.more.includes("start")))} ${howToPlay(number)}`);
    if (mac.canMiss) refuse(`Somebody took commits out of #${number}, or GitHub does not answer whether they did, so the Mac's part may be red at one that nobody sees here. If trying again does not help, a pass at ${short(head)} does. ${howToPlay(number)}`);
  }
  const reds = redTrunk(), isRed = reds.length > 0, isLate = isRed && reds[0].minutes > PATIENCE;
  if (queued && isRed && !how) {
    const prefix = repairOf(head, reds);
    how = saidAt(pull).find(one => one.body.startsWith(prefix) && one.body.slice(prefix.length).replace(/\n\nNothing open\.$/, "").trim() && mayWrite(one.author?.login))?.body;
  }
  if (isLate && !how) refuse(`${sayRed(reds)}. After ${PATIENCE} only a repair merges. If this is one: ${queued ? "queue" : "merge"} ${number} --repairs "<how>"`);
  const without = how && reds.find(red => !isBefore(red.at, head));
  if (without) refuse(`#${number} does not contain ${short(without.at)}, where ${TRUNK} became red, so its check says nothing about that. Take in ${TRUNK}.`);

  return { look, pull, head, tree, areas, guarded, check, mac, review, reds, isRed };
}

function merge(number, flag, how) {
  if (!/^\d+$/.test(number ?? "") || flag !== undefined && !(flag === "--repairs" && how?.trim())) refuse(`Name the number of a pull request, and after it at most --repairs "<how this repairs ${TRUNK}>".`);
  if (rulesOf().some(one => one.type === "merge_queue")) refuse(`Use queue ${number}${how ? ' --repairs "<how>"' : ""} while the merge queue is active.`);
  const { look, head, areas, check, mac, review, reds, isRed } = reviewed(number, how, false);
  const since = git("rev-list", "--count", "--no-merges", `${head}..${ORIGINS}`);
  console.log(`${check.description}\nReview by ${review.by} at ${short(review.commit)}${areas.length > 0 ? `, strict for ${and(areas)}` : ""}.${mac.state === "success" && mac.at !== head ? ` The Mac's part passed at ${short(mac.at)}, and only ${TRUNK} came after that.` : ""}${since === "0" ? "" : ` ${TRUNK} got ${since} commits meanwhile, which nobody tested together with this.`}${mac.state ? `\nThe Mac's part: ${mac.description}` : ""}${isRed ? `\n${sayRed(reds)}` : ""}`);
  if (isRed && how) gh("pr", "comment", number, "--body", `${sayRed(reds)}. This merges all the same, because it repairs that, says whoever merges: ${how}`);
  gh("pr", "merge", number, "--merge", "--match-head-commit", head);
  if (look().state !== "MERGED") refuse(`GitHub took the order, but #${number} is not merged yet. Look there.`);
  console.log(`#${number} is merged at ${short(head)}. GitHub now checks the whole of ${TRUNK}.`);
}

const GATE = "Orchard queue";
const QUEUE = `query($owner:String!,$name:String!){repository(owner:$owner,name:$name){mergeQueue(branch:"${TRUNK}"){entries(first:100){pageInfo{hasNextPage} nodes{id position state baseCommit{oid} headCommit{oid} pullRequest{number headRefOid}}}}}}`;
function queueOf() {
  return JSON.parse(gh("api", "graphql", "-F", "owner={owner}", "-F", "name={repo}", "-f", `query=${QUEUE}`)).data.repository.mergeQueue?.entries;
}
const rulesOf = () => JSON.parse(gh("api", `repos/{owner}/{repo}/rules/branches/${TRUNK}`));
function queue(number, flag, how, ...more) {
  if (!/^[1-9]\d*$/.test(number ?? "") || more.length || flag !== undefined && !(flag === "--repairs" && how?.trim())) refuse('Name one pull request to queue, optionally with --repairs "<how>".');
  const rules = rulesOf();
  if (!rules.some(one => one.type === "merge_queue") || !rules.some(one => one.type === "required_status_checks" && one.parameters.required_status_checks.some(check => check.context === GATE && check.integration_id === 15368))) refuse(`${TRUNK} needs both the merge queue and the required ${GATE} check before auto-merge.`);
  const { head, reds, tree } = reviewed(number, how, true);
  // GitHub may keep a test merge from before the queue existed. A label then starts the old workflows.
  const sha = remoteRef(`refs/pull/${number}/merge`);
  if (!sha) refuse(`GitHub has no test merge for #${number} yet. Try again after it updates.`);
  again(() => remote("fetch", "--quiet", "--no-tags", "origin", sha));
  const folder = ".github/workflows";
  if (git("show", "-s", "--format=%P", sha).split(" ")[1] !== head || !git("ls-tree", sha, folder + "/queue.yml") || git("ls-tree", sha, folder) !== git("ls-tree", tree, folder))
    refuse(`GitHub's test merge for #${number} lacks the workflows of this change joined with current ${TRUNK}. Update the branch with ${TRUNK} and wait for GitHub to refresh the test merge before queuing.`);
  if (how && reds.length) gh("pr", "comment", number, "--body", repairOf(head, reds) + how.trim() + "\n\nNothing open.");
  if (JSON.parse(gh("pr", "view", number, "--json", "labels")).labels?.some(one => one.name === "check")) gh("pr", "edit", number, "--remove-label", "check");
  gh("pr", "edit", number, "--add-label", "check");
  gh("pr", "merge", number, "--auto", "--match-head-commit", head);
}

/** GitHub's queue is ordered. A ref only identifies which entry to look up. */
function prefixOf(number) {
  const queue = queueOf(), at = queue?.nodes.findIndex(one => one.pullRequest.number === number) ?? -1;
  if (at < 0) refuse("GitHub does not show this pull request in the queue.");
  if (at >= GROUPS) refuse("The group has too many predecessors.");
  return queue.nodes.slice(0, at + 1).map((one, index) => {
    const { id, state, position, headCommit, baseCommit, pullRequest } = one;
    if (!id || position !== index + 1 || !["QUEUED", "AWAITING_CHECKS", "MERGEABLE", "LOCKED"].includes(state)
      || ![headCommit?.oid, baseCommit?.oid, pullRequest.headRefOid].every(sha => /^[0-9a-f]{40}$/.test(sha ?? "")))
      refuse("GitHub did not confirm a live, ordered queue entry.");
    return { id, number: pullRequest.number, head: pullRequest.headRefOid, commit: headCommit.oid, base: baseCommit.oid };
  });
}

/** An earlier group may have landed since review. Only that exact prefix may disappear. */
function remaining({ judge, links }, trunk) {
  const at = [judge, ...links.slice(0, -1).map(one => one.commit)].indexOf(trunk);
  if (at < 0) refuse(`${TRUNK} moved outside the reviewed queue.`);
  return links.slice(at);
}
function confirm(chain) {
  // The ref and the queue can learn about a landing a moment apart. Neither alone proves it.
  let settling = false;
  return again(() => {
    if (settling) execFileSync("sleep", ["2"]);
    const live = prefixOf(chain.links.at(-1).number), trunk = headOf(TRUNK), rest = remaining(chain, trunk);
    settling = live.length !== rest.length;
    if (settling || live.some(({ id, number, head, commit, base }, i) => {
      const link = rest[i], parent = rest[i - 1]?.commit ?? trunk;
      return id !== link.id || number !== link.number || head !== link.head || commit !== link.commit || ![chain.judge, parent].includes(base);
    })) refuse("The queue changed. This result belongs to the old group.");
    return rest;
  });
}

function entry({ base_ref, base_sha, head_sha, head_ref }, previous) {
  if (base_ref !== `refs/heads/${TRUNK}` || head_sha !== process.env.GITHUB_SHA || ![base_sha, head_sha].every(one => /^[0-9a-f]{40}$/.test(one))) refuse("The merge group names the wrong branch or commit.");
  const prefix = `refs/heads/gh-readonly-queue/${TRUNK}/pr-`, number = head_ref?.startsWith(prefix) && Number(/^(\d+)-/.exec(head_ref.slice(prefix.length))?.[1]);
  if (!number) refuse("The merge group names no pull request.");
  fetch(head_sha);
  const trunk = git("rev-parse", ORIGINS);
  const chain = previous ?? { judge: trunk, links: prefixOf(number) }, { judge, links } = chain;
  const last = links.at(-1), parent = links.at(-2)?.commit ?? judge;
  if (last.number !== number || last.commit !== head_sha || ![parent, judge].includes(base_sha)) refuse(`${TRUNK} moved or the event names another group.`);
  const active = previous ? confirm(chain) : remaining(chain, trunk);
  if (links.length > 1) {
    const rule = rulesOf().find(one => one.type === "merge_queue")?.parameters;
    if (rule?.grouping_strategy !== "ALLGREEN" || rule.merge_method !== "MERGE" || rule.max_entries_to_merge !== 1)
      refuse("Two builds need every group green, merge commits and one landing at a time.");
    // The later workflow comes from the combined tree. Never let an unlanded change supply new judges or settings.
    const paths = ["scripts", ".github", ".config", ".mise*", "mise*", ".tool-versions", ".npmrc"];
    if (git("diff", "--name-only", judge, parent, "--", ...paths)) refuse("An earlier group changes how checks run. Wait for it to land.");
  }
  const data = [], scope = new Set(), guards = new Set();
  let base = judge, change;
  for (const link of links) {
    if (![base, judge].includes(link.base)) refuse(`${TRUNK} moved or a queue link is missing.`);
    if (active.includes(link)) {
      change = reviewed(String(link.number), undefined, true);
      for (const area of change.areas) scope.add(area);
      for (const area of change.guarded) guards.add(area);
      if (change.mac.canMiss) scope.add("mac");
      if (change.head !== link.head) refuse("The queued head moved.");
    }
    const expected = joined(base, link.head).tree;
    if (!expected || git("show", "--no-patch", "--format=%T %P", link.commit) !== `${expected} ${base} ${link.head}`)
      refuse(`The group is not exactly #${link.number} joined with its base.`);
    if (links.length > 1) {
      const version = at => ({ at, ...dataOf(file => git("show", `${at}:${file}`)) });
      if (!data.length) data.push(version(judge));
      const now = version(link.commit), wrong = wrongNumber(now, ...data);
      if (wrong) refuse(wrong);
      data.push(now);
    }
    base = link.commit;
  }
  return { ...change, chain, parent, scope: [...scope], guards: [...guards] };
}

const sayStatus = (sha, context, state, description) => gh("api", `repos/{owner}/{repo}/statuses/${sha}`, "--silent", "-f", `context=${context}`, "-f", `state=${state}`, "-f", `description=${description.slice(0, 139)}`, "-f", `target_url=${runUrl()}`);
const runUrl = () => `${process.env.GITHUB_SERVER_URL}/${process.env.GITHUB_REPOSITORY}/actions/runs/${process.env.GITHUB_RUN_ID}`;
function failuresAt(commit) {
  // Both that run the whole of `main` leave one with this name at the same commit, and of those GitHub may name only the newest unless asked for all.
  const { check_runs } = JSON.parse(again(() => gh("api", `repos/{owner}/{repo}/commits/${commit}/check-runs?check_name=${encodeURIComponent(CHANCE)}&filter=all&per_page=100`)));
  return check_runs.flatMap(({ output }) => JSON.parse(HIDDEN("again").exec(output?.text ?? "")?.[1] ?? "[]"));
}

/** Only the keeper opens issues. Leave the first failure with its repeats, also when an open issue holds the change. */
function recordChance(commit, failures, chain) {
  const earlier = chain.links.slice(0, -1).flatMap(one => failuresAt(one.commit));
  if (!failures.length && !earlier.length) return;
  if (failures.length > MOST_BY_CHANCE || failures.some(one => one.commit !== commit || one.is !== "held" || one.tries?.of !== ROW_TRIES || one.tries.passed !== ROW_TRIES || one.tries.isFileWrong)) refuse("The failures did not each pass twenty times.");
  const issues = readIssues(gh), open = openOnes(issues);
  if (failures.length) gh("api", "repos/{owner}/{repo}/check-runs", "--silent", "-f", `name=${CHANCE}`, "-f", `head_sha=${commit}`, "-f", "conclusion=neutral", "-f", `output[title]=${failures.length} failed and passed twenty times`, "-f", `output[summary]=node scripts/merge.mjs chance ${commit}`, "-f", `output[text]=What it reads:\n\n${hidden(failures, "again")}`);
  for (const one of earlier) {
    const before = openBefore(issues, one);
    if (before) refuse(`${keyOf(one)} failed again. See #${before.number}.`);
    if (failures.some(next => keyOf(next) === keyOf(one))) refuse(`${keyOf(one)} failed in both groups.`);
  }
  for (const one of failures) {
    const before = open.find(known => known.key === keyOf(one));
    if (before) refuse(`${keyOf(one)} failed again. See #${before.number}.`);
    console.log(`Test ${harmless(keyOf(one))} passed twenty times. Run node scripts/merge.mjs chance ${commit}`);
  }
}

/** Runs only in a copy of the base. The last job must see affirmative results even when GitHub skipped a job. */
async function gate(when) {
  const { pull_request: pull, merge_group: group } = JSON.parse(readFileSync(process.env.GITHUB_EVENT_PATH, "utf8"));
  if (pull && when === "admit") {
    if (!rulesOf().some(one => one.type === "merge_queue")) return;
    const { head } = reviewed(String(pull.number), undefined, true);
    if (head !== pull.head.sha) refuse("The pull request moved.");
    return;
  }
  if (!group || !["before", "after"].includes(when)) refuse("Expected a merge group.");
  const jobs = when === "after" && JSON.parse(process.env.JOBS);
  if (jobs && (jobs.review.result !== "success" || !jobs.review.outputs.chain)) refuse("The review did not pass.");
  const { head, areas, guarded, mac, chain, parent, scope, guards } = entry(group, jobs ? JSON.parse(jobs.review.outputs.chain) : undefined), commit = group.head_sha;
  const mode = process.env.MODE;
  let profile, needsMac = areas.includes("start") || mac.canMiss;
  if (mode) {
    // A link that landed during the run still contributed its guards and inputs.
    if (jobs) {
      scope.push(...JSON.parse(jobs.review.outputs.scope));
      if (!Array.isArray(chain.guards) || chain.guards.some(area => !AREAS.includes(area))) refuse("The review did not name its guards.");
      guarded.push(...chain.guards);
    } else chain.guards = guards;
    const { selection } = await import("./github/affected.mjs");
    const plan = selection(chain, scope);
    profile = mode === "affected" ? plan.profile : "all";
    needsMac ||= plan.mac;
    guarded.push(...guards, ...plan.guards);
    appendFileSync(process.env.GITHUB_OUTPUT, `scope=${JSON.stringify(plan.scope)}\nselection=${profile}\n`);
    console.log(JSON.stringify({ commit, profile, run: plan.run, skip: plan.skip, mac: plan.mac, reason: plan.full, mode }));
  }
  const statuses = statusesOf(commit), red = statuses.find(one => one.context === "Mac" && one.state === "failure");
  if (red) {
    if (when === "after" && (parent === chain.judge || parent === headOf(TRUNK))) sayStatus(head, "Mac", "failure", red.description);
    refuse(red.description);
  }
  if (when === "before") {
    confirm(chain);
    return appendFileSync(process.env.GITHUB_OUTPUT, `mac=${needsMac ? "yes" : "no"}\ndivision=group\njudge=${chain.judge}\nparent=${parent}\nchain=${JSON.stringify(chain)}\n`);
  }
  const played = (first, next) => {
    const last = !first.outputs.state || first.outputs.state === "error" ? next : first;
    if (last.outputs.state === "failure") refuse(last.outputs.reason ? Buffer.from(last.outputs.reason, "base64").toString() : "A test failed. See the result of its part.");
    if (last.result !== "success" || last.outputs.state !== "success") refuse("No pass after two attempts.");
    return last.outputs;
  };
  const linux = played(jobs.linux, jobs.retry);
  if (linux.selection !== profile || jobs.review.outputs.selection !== profile) refuse("The selection changed or was not confirmed.");
  if (linux.commit !== commit || !/^[1-9]\d*$/.test(linux.passed) || guarded.some(area => !linux.guarded.split(",").includes(area))) refuse("The whole suite did not cover this commit and every required guard.");
  if (needsMac || jobs.review.outputs.mac === "yes") {
    const answer = played(jobs.mac, jobs.second);
    if (answer.commit !== commit || !statuses.some(one => one.context === "Mac" && one.state === "success" && one.target_url === runUrl() && one.description.startsWith(`Passed ${MACS}:`))) refuse("The Mac's part did not pass on the joined commit.");
  }
  const failures = JSON.parse(Buffer.from(linux.failures, "base64").toString());
  recordChance(commit, failures, chain);
  confirm(chain);
}

/** How `main` stands. */
function sayTrunk() {
  const { commits, all, wholesOf } = trunkSoFar();
  const played = commits.find(at => ["success", "failure"].includes(macOf(all(at), at)?.state)), itsMac = played && macOf(all(played), played);
  if (itsMac?.state === "failure") console.log(`${TRUNK} IS RED ON A MAC since ${short(played)} or before: ${itsMac.description}\nThat stops no merge by itself. If one of these tests guards something, let nothing merge but its repair.\n`);
  const reds = redTrunk({ commits, wholesOf });
  const good = commits.find((at, nth) => {
    // One of both is enough, but not beside a red of the other. That can be from an earlier commit, if the other has not passed since.
    const has = WHOLES.some(context => lastLinux(wholesOf(at), context)?.state === "success"), isRed = (context) => {
      const from = commits.slice(nth).find(one => lastLinux(wholesOf(one), context));
      return from && !(from === at ? lastLinux(wholesOf(at), context).state === "success" : endsRed(lastLinux(wholesOf(from), context)));
    };
    return has && !WHOLES.some(isRed) && macOf(all(at), at)?.state === "success";
  });
  console.log(reds.length > 0 ? sayRed(reds) : `${TRUNK} is not red.`);
  console.log(good ? `The newest commit of ${TRUNK} that passed everything, also the Mac's part: ${good}` : `None of the last 50 commits of ${TRUNK} has passed everything, with the Mac's part.`);
}

function status(number) {
  if (number !== undefined && !/^\d+$/.test(number)) refuse("Name the number of a pull request, or none for all.");
  const pulls = JSON.parse(gh("pr", "list", "--state", "open", "--base", TRUNK, "--limit", "200", "--json", FIELDS)).filter(one => number === undefined || one.number === Number(number));
  if (number !== undefined && pulls.length === 0) refuse(`#${number} is no open pull request into ${TRUNK}.`);
  fetch(...pulls.map(one => one.headRefOid));
  if (number === undefined) {
    sayTrunk();
    const queue = queueOf();
    if (queue) console.log(`Queue: ${queue.nodes.map(one => `#${one.pullRequest.number} (${one.state})`).join(", ") || "empty"}${queue.pageInfo.hasNextPage ? ", …" : ""}`);
  }
  for (const pull of pulls) {
    const { files } = joined(ORIGINS, pull.headRefOid), { areas, said } = strictnessOf(pull), statuses = statusesOf(pull.headRefOid);
    // For all of them only the last commit, or this would ask GitHub hundreds of times.
    const mac = number === undefined ? { ...macOf(statuses, pull.headRefOid), at: pull.headRefOid } : macsLast(number, pull.headRefOid, statuses);
    console.log(`\n#${pull.number} ${harmless(pull.title)}${pull.isDraft ? " (draft)" : ""}\n  ${short(pull.headRefOid)}: ${lastLinux(statuses)?.description ?? "not checked"}${mac.state ? `\n  ${mac.state === "failure" ? "red on a Mac" : "on a Mac"} at ${short(mac.at)}: ${mac.description}` : ""}`
      + `${areas.length > 0 ? `\n  strict: ${areas.join(", ")}` : ""}${[...sayAllRead(said), ...said.some(one => !one.isPlain) ? [PLAIN] : []].map(one => `\n    ${one}`).join("")}${files ? `\n  conflicts with ${TRUNK} in ${files.join(", ")}` : ""}`);
  }
}

/**
 * All that a check gets of the environment of whoever starts it, beside what `mac` sets itself: who and where they are, and where the tools keep their things.
 * A list of what it does not get would miss the next token, or the socket of an agent that holds keys.
 */
const HANDED_ON = ["HOME", "USER", "LOGNAME", "SHELL", "PATH", "TMPDIR", "LANG", "LC_ALL", "LC_CTYPE", "TZ", "DEVELOPER_DIR", "SDKROOT", "CARGO_HOME", "RUSTUP_HOME",
  "MISE_CACHE_DIR", "MISE_CONFIG_DIR", "MISE_DATA_DIR", "MISE_STATE_DIR", "XDG_CACHE_HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "CARGO_BUILD_JOBS", "RUST_TEST_THREADS"];
/** No step of a check ends with this. */
const CHANGED = 78, MOVED = 79;
/**
 * A commit that `main` itself once was at. One that only came in with a branch is none: nobody checked it as `main`, and nobody has to have
 * read it, because a review reads the end of a branch. Whatever GitHub never had there is not even fetched.
 */
function commitOfTrunk(commit) {
  fetch();
  if (!git("rev-list", "--first-parent", ORIGINS).split("\n").includes(commit)) refuse(`${TRUNK} was never at ${short(commit)}, so a Mac does not run it. Only a pull request, by its number, or a state of ${TRUNK} itself runs here.`);
  return commit;
}
/** Lets GitHub's Macs play it. They only get the ID of the commit, and mac.yml writes the result there. Whoever starts it needs no Mac and waits for nothing. */
function atGitHub(commit) {
  const FLOWS = "repos/{owner}/{repo}/actions/workflows/mac.yml", open = JSON.parse(gh("api", `${FLOWS}/runs?event=workflow_dispatch&per_page=100`)).workflow_runs.find(one => one.status !== "completed" && one.display_title === nameOfRun(commit));
  if (open) refuse(`GitHub's Macs already play ${short(commit)}: ${open.html_url}`);
  const { workflow_run_id: id, html_url: url } = JSON.parse(gh("api", `${FLOWS}/dispatches`, "--method", "POST", "-f", `ref=${TRUNK}`, "-F", "return_run_details=true", "-f", `inputs[commit]=${commit}`));
  gh("api", `repos/{owner}/{repo}/statuses/${commit}`, "--silent", "-f", "context=Mac", "-f", "state=pending", "-f", "description=The Mac's part runs on GitHub's Macs, or waits for one", "-f", `target_url=${url}`);
  console.log(`GitHub's Macs play ${short(commit)}: ${url}\nThis tells you once it ended: node scripts/wait.mjs run ${id}`);
}
/** macOS can return EPERM until the parent collects an exited child. A live group or a failed look is no such case. */
function groupEnded(pid) {
  try {
    const rows = ask("ps", ["-A", "-o", "pgid=,stat="]).split("\n");
    return rows.every(line => {
      const row = /^\s*(\d+)\s+(\S+)\s*$/.exec(line);
      return row && (Number(row[1]) !== pid || row[2].startsWith("Z"));
    });
  } catch {
    return false;
  }
}

/** The Mac's part of a commit, in a copy of its own that stays, so that Cargo need not build everything each time. */
async function mac(given, where, ...more) {
  if (where !== undefined && where !== "--at-github" || more.length > 0) refuse(`After the number, ${TRUNK} or the commit only --at-github can stand.`);
  if (!where && process.platform !== "darwin") refuse("Only a Mac can run the Mac's part. With --at-github one of GitHub's does.");
  const isCommit = /^[0-9a-f]{40}$/.test(given ?? "");
  if (given !== TRUNK && !isCommit && !/^\d+$/.test(given ?? "")) refuse(`Name the number of a pull request, ${TRUNK}, or the whole ID of a commit of ${TRUNK}.`);
  const commit = given === TRUNK ? headOf(TRUNK) : isCommit ? commitOfTrunk(given) : commitFromHere(given), before = macOf(statusesOf(commit), commit);
  if (before?.state === "failure") refuse(`The Mac's part of ${short(commit)} is red. ${before.description}\n${HELPS}`);
  if (where) return atGitHub(commit);
  fetch(commit);
  const folder = join(cache, "mac"), log = join(cache, `mac-${short(commit)}-${process.pid}.log`);
  mkdirSync(cache, { recursive: true });
  if (!existsSync(folder)) git("worktree", "add", "--quiet", "--detach", folder, commit);
  const say = (state, description) => again(() => gh("api", `repos/{owner}/{repo}/statuses/${commit}`, "--silent", "-f", "context=Mac", "-f", `state=${state}`, "-f", `description=${description.slice(0, 139)}`));
  console.log(`${isCommit ? `${TRUNK} was` : `${given === TRUNK ? TRUNK : `#${given}`} is`} at ${short(commit)}. This waits for the lock for heavy jobs, then takes minutes. The log: ${log}`);
  writeFileSync(log, "");
  const ends = ({ state, says, bad = [], more }) => {
    say(state, says);
    if (state === "success") return console.log(says);
    for (const one of bad) console.log(`== ${one.name}\n${whyFailed(one.said).text}\n`);
    refuse(state === "error" ? `${says}. It may run again at the same commit.${more ? `\n${more}` : ""}` : `${says}\n${HELPS}`);
  };
  let child, stopped, code, denied;
  const stop = name => {
    // What the signal itself breaks is no failure.
    stopped ??= readFileSync(log, "utf8");
    if (!child?.pid || child.exitCode !== null || child.signalCode !== null) return;
    try {
      process.kill(-child.pid, name);
    } catch (error) {
      if (error.code === "ESRCH" || error.code === "EPERM" && groupEnded(child.pid)) return;
      // Keep waiting for the part and publish a result even when we could not stop it.
      denied = true;
      console.error(`Could not stop the Mac's part: ${error.message}`);
    }
  };
  const signals = ["SIGINT", "SIGTERM", "SIGHUP"];
  for (const name of signals) process.on(name, stop);
  try {
    say("pending", "The Mac's part runs, or waits for its turn");
    // Cross a poll phase so a stop during the synchronous call can prevent even the launcher from starting.
    await new Promise(done => setImmediate(() => setImmediate(done)));
    if (stopped !== undefined) return ends({ state: "error", says: "No result: somebody stopped it" });
    try {
      child = spawn("lockf", ["-k", join(cache, "heavy.lock"), "sh", "-c", `{ [ -z "$(git status --porcelain)" ] || exit ${CHANGED}; git checkout --quiet --detach ${commit} && mise exec -- pnpm --dir web install --frozen-lockfile && mise exec -- node scripts/check.mjs --mac --verbose; } >> "$ORCHARD_MAC_LOG" 2>&1; code=$?
        [ "$(git rev-parse HEAD)" = ${commit} ] || exit ${MOVED}; [ -z "$(git status --porcelain)" ] || exit ${CHANGED}; exit $code`], {
        cwd: folder, detached: true, stdio: ["ignore", "inherit", "inherit"],
        env: { ...Object.fromEntries(HANDED_ON.filter(name => name in process.env).map(name => [name, process.env[name]])), CARGO_TARGET_DIR: join(folder, "target"), ORCHARD_MAC_LOG: log, PLAYWRIGHT_BROWSERS_PATH: process.env.PLAYWRIGHT_BROWSERS_PATH ?? join(homedir(), "Library/Caches/ms-playwright") },
      });
      code = await new Promise((done, failed) => child.on("error", failed).on("close", done));
    } catch (error) {
      say("error", "No result: the Mac's part could not start");
      throw error;
    } finally {
      child = undefined;
    }
    // What ran there can be of another commit.
    if (code === MOVED) return ends({ state: "error", says: `No result: somebody took ${folder.replace(homedir(), "~")} to another commit` });
    const cut = denied ? "the Mac's part could not be stopped" : stopped !== undefined ? "somebody stopped it" : code === CHANGED ? `somebody changed files in ${folder.replace(homedir(), "~")}` : code > 128 ? `a signal ended it with ${code}` : undefined;
    const said = stopped !== undefined && !denied ? stopped : readFileSync(log, "utf8");
    ends(macsVerdict(said, { code, cut, isFull: !hasRoom(folder) }));
  } finally {
    // A terminal interrupt can also kill gh during the final write. Stay alive for its retries.
    for (const name of signals) process.off(name, stop);
  }
}

/** What failed by chance on a commit, as GitHub's check of `main` left it there. */
function chance(given) {
  const commit = given === TRUNK ? headOf(TRUNK) : given;
  if (!/^[0-9a-f]{40}$/.test(commit ?? "")) refuse(`Name the whole ID of a commit, or ${TRUNK}.`);
  const failures = failuresAt(commit), issues = readIssues(gh);
  for (const { key, url } of putDown(gh, issues, failures)) console.log(`${key}: ${url}`);
  if (failures.length === 0) console.log(`No test failed by chance at ${short(commit)}.`);
  const late = overdue(issues);
  if (late.length > 0) console.log(`Nobody repaired in time:\n${late.map(one => `  ${one}`).join("\n")}`);
}

const [what, ...given] = process.argv.slice(2), command = new Map(Object.entries({ status, merge, mac, chance, queue, gate })).get(what);
try {
  if (!command) refuse(`Usage: node scripts/merge.mjs status [<number>] | queue <number> [--repairs "<how>"] | merge <number> [--repairs "<how>"] | mac <number, ${TRUNK} or commit of ${TRUNK}> [--at-github] | chance <commit or ${TRUNK}>`);
  await command(...given);
} catch (error) {
  console.error([what === "gate" ? `Refused: ${harmless(error.message)}` : error.message, error.code === "ETIMEDOUT" && "It took longer than a minute."].filter(Boolean).join("\n"));
  process.exitCode = 1;
}
