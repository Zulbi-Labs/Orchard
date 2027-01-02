// Guards rights: what may merge
// node --test scripts/merge.test.mjs
// What merge.mjs does with a repository of its own, and stand-ins for GitHub, the lock and the checks.
import assert from "node:assert/strict";
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { chmodSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { delimiter, dirname, join } from "node:path";
import { afterEach, beforeEach, test } from "node:test";
import { fileURLToPath } from "node:url";
import { ALSO_ON_A_MAC } from "./on-a-mac.mjs";

let root, repo, home;
const git = (...args) => execFileSync("git", args, { cwd: repo, env: env(), encoding: "utf8", stdio: "pipe" }).trim();
const write = (path, text) => {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, text);
};
const program = (name, text) => {
  write(join(root, "bin", name), text);
  chmodSync(join(root, "bin", name), 0o755);
};
const hub = () => JSON.parse(readFileSync(join(root, "hub.json"), "utf8"));
const change = (how) => {
  const now = hub();
  how(now);
  write(join(root, "hub.json"), JSON.stringify(now));
};

/** GitHub, as far as merge.mjs asks it. */
function gitHub(path) {
  const fs = process.getBuiltinModule("node:fs"), now = JSON.parse(fs.readFileSync(path, "utf8")), args = process.argv.slice(2), [group, what] = args;
  const value = flag => args[args.indexOf(flag) + 1], asked = one => Object.fromEntries(value("--json").split(",").map(name => [name, one[name]])), answer = said => console.log(typeof said === "string" ? said : JSON.stringify(said));
  const fields = Object.fromEntries(args.flatMap((one, at) => args[at - 1] === "-f" ? [[one.slice(0, one.indexOf("=")), one.slice(one.indexOf("=") + 1)]] : []));
  const [, sha] = /(\w{40})/.exec(what) ?? [];
  if (now.stopAtEnd && fields.context === "Mac" && fields.state !== "pending") {
    now.stopAtEnd = false;
    fs.writeFileSync(path, JSON.stringify(now));
    process.kill(process.ppid, "SIGINT");
    process.exit(1);
  }
  if (what.includes("/issues?")) now.issues.forEach(answer);
  else if (what.endsWith("/issues")) {
    const number = 100 + now.issues.length;
    now.issues.push({ number, title: fields.title, body: fields.body, state: "open", html_url: `https://example.test/issues/${number}` });
    answer(now.issues.at(-1));
  } else if (what.includes("/check-runs?")) answer({ check_runs: now.checks.filter(one => one.sha === sha).slice(what.includes("&filter=all") ? 0 : -1) });
  else if (group === "api" && what.includes("/statuses/")) now.statuses.unshift({ sha, created_at: new Date().toISOString(), creator: { login: "somebody", type: "User" }, ...fields });
  else if (what.endsWith("/workflows/mac.yml/dispatches")) {
    const id = 100 + now.runs.length, title = `The Mac's part of ${fields["inputs[commit]"]}`;
    if (!args.includes("POST") || fields.ref !== "trunk") process.exit(1);
    now.runs.push({ id, status: "queued", conclusion: null, path: ".github/workflows/mac.yml", event: "workflow_dispatch", head_branch: "trunk", display_title: title, html_url: `https://example.test/actions/runs/${id}` });
    answer({ workflow_run_id: id, html_url: `https://example.test/actions/runs/${id}` });
  } else if (what.includes("/workflows/mac.yml/runs?")) answer({ workflow_runs: now.runs });
  else if (group === "api" && now.isSilent?.some(one => what.includes(one))) process.exit(1);
  else if (what === "graphql" && fields.query.includes("mergeQueue(") && fields.query.includes("id position state baseCommit{oid} headCommit{oid} pullRequest{number headRefOid}")) answer({ data: { repository: { mergeQueue: now.queue && { entries: { nodes: now.stale?.shift() ?? now.queue, pageInfo: {} } } } } });
  else if (what.endsWith("/rules/branches/trunk")) answer(now.rules ?? []);
  else if (what.endsWith("/check-runs")) now.checks.push({ sha: fields.head_sha, output: { text: fields["output[text]"] } });
  else if (what.includes("/comments?")) {
    const [, number, page] = /\/pulls\/(\d+)\/comments\?per_page=100&page=(\d+)$/.exec(what);
    answer((now.pulls.find(one => one.number === Number(number)).inline ?? []).slice((page - 1) * 100, page * 100));
  }
  else if (what === "graphql") {
    const one = now.pulls.find(one => args.includes(`number=${one.number}`));
    if (!/itemTypes:\[HEAD_REF_FORCE_PUSHED_EVENT,HEAD_REF_DELETED_EVENT\]/.test(fields.query)) process.exit(1);
    // `true`: the branch was deleted once, and GitHub does not say what it was at.
    answer({ data: { repository: { pullRequest: { timelineItems: { pageInfo: { hasNextPage: Boolean(one.hasMore) }, nodes: one.pushedOver === true ? [{}] : (one.pushedOver ?? []).map(oid => ({ beforeCommit: { oid } })) } } } } });
  } else if (group === "api" && what.includes("/pulls/")) {
    const one = now.pulls.find(one => what.endsWith(`/pulls/${one.number}`)), here = { id: 7, full_name: "somebody/some" };
    answer({ state: one.state === "OPEN" ? "open" : "closed", user: { login: "somebody" }, ...one.asked, head: { sha: one.headRefOid, repo: here, ...one.asked?.head }, base: { repo: here, ...one.asked?.base } });
  } else if (/\/actions\/runs\/\d+\/jobs\?/.test(what)) answer({ jobs: now.runs.find(one => what.includes(`/${one.id}/`))?.jobs });
  else if (/\/actions\/runs\/\d+$/.test(what)) answer(now.runs.find(one => what.endsWith(`/${one.id}`)) ?? {});
  else if (what.includes("/collaborators/")) answer({ permission: now.may[/collaborators\/(.+)\/permission$/.exec(what)[1]] ?? "none" });
  else if (group === "api") {
    answer(now.statuses.filter(one => one.sha === sha).slice(100 * (/&page=(\d+)/.exec(what)[1] - 1), 100 * /&page=(\d+)/.exec(what)[1]));
    if (now.forgets) now.statuses = now.statuses.filter(one => one.state !== "failure");
  }
  else if (what === "list") answer(now.pulls.filter(one => one.state === "OPEN" && (!args.includes("--base") || one.baseRefName === value("--base"))).map(asked));
  else if (what === "view") answer(asked(now.pulls.find(one => one.number === Number(args[2]))));
  else if (what === "comment") now.said.push(value("--body"));
  else if (what === "edit") now.edited = args;
  else if (what === "merge" && args.includes("--auto")) now.auto = args;
  else if (what === "merge") {
    const one = now.pulls.find(one => one.number === Number(args[2]));
    if (value("--match-head-commit") !== one.headRefOid || !args.includes("--merge")) process.exit(1);
    if (!now.isBusy) one.state = "MERGED";
  } else process.exit(1);
  fs.writeFileSync(path, JSON.stringify(now));
  if (now.stopAtPending && fields.context === "Mac" && fields.state === "pending") process.kill(process.ppid, "SIGTERM");
}

const ago = minutes => new Date(Date.now() - minutes * 60_000).toISOString();
const says = (sha, state, description, { context = "Linux", minutes = 0, ...more } = {}) => change(now => now.statuses.unshift({ sha, context, state, description, created_at: ago(minutes), creator: { login: "somebody", type: "User" }, ...more }));
const GREEN = "Passed the quick check: 12 tests, 1 skipped, in 9 min. Without the Mac's part";
const review = (commit, { by = "Opus", kind = "Review", found = "nothing open", strict = "Strict: no", more = {} } = {}) => change((now) => {
  const { comments } = now.pulls.find(one => one.number === 1);
  comments.push({ authorAssociation: "OWNER", createdAt: ago(100 - comments.length), body: [`${kind} at ${commit} by ${by}: ${found}`, strict, "", "What I read.", "", "Nothing open."].join("\n"), ...more });
});
const edit = how => change(now => how(now.pulls.find(one => one.number === 1)));
function commit(files, { onto, branch }) {
  git("checkout", "--quiet", "--detach", onto);
  for (const [file, text] of Object.entries(files)) write(join(repo, file), text);
  git("add", ".");
  git("commit", "--quiet", "--allow-empty", "-m", `Change ${Object.keys(files)}`);
  git("push", "--quiet", "--force", "origin", `HEAD:refs/heads/${branch}`);
  const sha = git("rev-parse", "HEAD");
  git("fetch", "--quiet", "origin", "+refs/heads/trunk:refs/remotes/origin/trunk");
  git("checkout", "--quiet", "--detach", "origin/trunk");
  return sha;
}
/** #1 at a new commit, with a green check and a review unless something else is said. */
function pull(files = { "a.txt": "a\n" }, { onto = "origin/trunk", check = GREEN, isRead = true, ...more } = {}) {
  const headRefOid = commit(files, { onto, branch: "part" });
  change((now) => {
    const old = now.pulls.find(one => one.number === 1);
    now.pulls = [{ number: 1, title: "Part", state: "OPEN", isDraft: false, baseRefName: "trunk", headRefName: "part", body: "Why\n", comments: old?.comments ?? [], reviews: [], ...more, headRefOid }];
  });
  if (check) says(headRefOid, "success", check);
  if (isRead) review(headRefOid);
  return headRefOid;
}
const trunk = (files, onto = "origin/trunk") => commit(files, { onto, branch: "trunk" });

beforeEach(() => {
  root = realpathSync(mkdtempSync(join(tmpdir(), "merge-")));
  [repo, home] = [join(root, "repo"), join(root, "home")];
  // Git can keep writing in either repository after the push or fetch has returned.
  write(join(home, ".gitconfig"), "[user]\nname = Somebody\nemail = somebody@example.test\n[maintenance]\nauto = false\n");
  execFileSync("git", ["init", "--quiet", "--bare", join(root, "origin")], { env: env() });
  execFileSync("git", ["init", "--quiet", "-b", "trunk", repo], { env: env() });
  git("remote", "add", "origin", join(root, "origin"));
  write(join(repo, "shared.txt"), "first\n");
  // All of them, because a list lacks what one of them imports later.
  cpSync(fileURLToPath(new URL(".", import.meta.url)), join(repo, "scripts"), { recursive: true, filter: from => statSync(from).isDirectory() || from.endsWith(".mjs") });
  // So that these tests hold whatever the real one is called, and see a name that a script has for itself.
  write(join(repo, "scripts/trunk.mjs"), readFileSync(join(repo, "scripts/trunk.mjs"), "utf8").replace(/TRUNK = "\w+"/, 'TRUNK = "trunk"'));
  git("add", ".");
  git("commit", "--quiet", "-m", "Begin");
  git("push", "--quiet", "origin", "trunk");
  git("fetch", "--quiet", "origin");
  write(join(root, "hub.json"), JSON.stringify({ pulls: [], statuses: [], checks: [], issues: [], said: [], runs: [], may: { somebody: "write" } }));
  program("gh", `#!${process.execPath}\n(${gitHub})(${JSON.stringify(join(root, "hub.json"))});\n`);
});
afterEach(() => rmSync(root, { recursive: true, force: true }));

const env = () => ({ ...process.env, HOME: home, GIT_CONFIG_GLOBAL: join(home, ".gitconfig"), PATH: [join(root, "bin"), process.env.PATH].join(delimiter) });
const AS_A_MAC = ["--import", 'data:text/javascript,Object.defineProperty(process, "platform", { value: "darwin" })'];
function run(...args) {
  const { status, stdout, stderr } = spawnSync(process.execPath, [...AS_A_MAC, "scripts/merge.mjs", ...args], { cwd: repo, env: env(), encoding: "utf8" });
  return { code: status, out: stdout, error: stderr };
}
function works(...args) {
  const { code, out, error } = run(...args);
  assert.equal(code, 0, out + error);
  return out;
}
const isMerged = () => hub().pulls[0].state === "MERGED";
/** It says why in one sentence or two, and nothing was merged. */
function refuses(why, ...args) {
  const { code, out, error } = run(...args.length > 0 ? args : ["merge", "1"]);
  assert.equal(code, 1, out);
  assert.match(error, why);
  assert.equal(error.trim().split("\n").length, 1, error);
  assert(!isMerged());
}

test("a pull request with a green check and a review merges by itself, also if trunk moved, also on a Mac", () => {
  const head = pull();
  trunk({ "b.txt": "b\n" });
  const out = works("merge", "1");
  assert.match(out, /^Passed the quick check: .*\nReview by Opus at \w{7}\. trunk got 1 commits meanwhile, /m);
  assert.match(out, new RegExp(`^#1 is merged at ${head.slice(0, 7)}\\.`, "m"));
  assert(isMerged());
  change(now => now.pulls[0].state = "CLOSED");
  assert.match(run("merge", "1").error, /^#1 is closed\.$/m);
});

test("nothing merges that is a draft, goes elsewhere, moved on or conflicts, also on a Mac", () => {
  pull();
  for (const [how, why] of [[{ isDraft: true }, /^#1 is a draft\.$/m], [{ baseRefName: "main" }, /goes into main, and this only merges into trunk/], [{ headRefOid: git("rev-parse", "origin/trunk") }, /^part has moved on from /]]) {
    const before = hub().pulls[0];
    edit(one => Object.assign(one, how));
    refuses(why);
    edit(one => Object.assign(one, before));
  }
  pull({ "shared.txt": "mine\n" });
  trunk({ "shared.txt": "theirs\n" });
  refuses(/^#1 conflicts with trunk in shared\.txt\./);
  for (const args of [[], ["x"], ["1", "--force"], ["1", "--repairs"], ["1", "--repairs", " "]]) refuses(/^Name the number/, "merge", ...args);
});

test("the quick check has to be green on exactly the last commit", () => {
  const old = pull(), head = pull({ "a.txt": "more\n" }, { onto: old, check: "" });
  refuses(/^Nobody has checked #1 at \w{7}\. This asks for it: gh pr edit 1 --add-label check$/m);
  for (const [state, description, why] of [["pending", "The check runs, or waits in the lane.", /^Nobody has checked/], ["error", "No result: it was stopped", /^Nobody has checked/], ["failure", "Failed: Web", /is not green: Failed: Web$/m], ["failure", GREEN, /is not green: Passed the quick check/],
    ["success", "Not checked, because it is a draft", /is not green: Not checked/], ["success", "Passed only what the changes need: 5 tests", /is not green/]]) {
    says(head, state, description);
    refuses(why);
  }
  says(head, "success", GREEN);
  // A newer one that waits takes no result away, and one that failed does.
  says(head, "pending", "The check runs, or waits in the lane.");
  says(head, "failure", "Failed: Web");
  refuses(/is not green: Failed: Web/);
  says(head, "success", GREEN);
  works("merge", "1");
});

test("a review has to be there, by somebody who may write, with nothing open and an answer about what is strict", () => {
  const head = pull(undefined, { isRead: false });
  refuses(/^#1 has no review\./);
  for (const authorAssociation of ["NONE", "CONTRIBUTOR"]) review(head, { more: { authorAssociation } });
  refuses(/^#1 has no review\./);
  review(head, { strict: "Nothing else" });
  refuses(/give the areas or "no" on the second line/);
  review(head, { found: "Nothing open." });
  works("merge", "1");
});

test("whoever found something says themselves that nothing is open, of that commit or a later one, and as strictly", () => {
  const first = pull(), head = pull({ "a.txt": "more\n" }, { onto: first, isRead: false }), OPEN = /^A review of #1 by Opus does not say "nothing open": two things open\. /;
  review(head, { kind: "Strict review" });
  review(head, { kind: "Strict review", found: "two things open" });
  // Neither somebody else, nor an older commit, nor one of another branch, nor a weaker reading.
  for (const [commit, how] of [[head, { by: "Codex", kind: "Strict review" }], [first, { kind: "Strict review" }], ["0".repeat(40), { kind: "Strict review" }], [head, {}]]) {
    review(commit, how);
    refuses(OPEN);
  }
  review(head, { by: "opus", kind: "Strict review" });
  works("merge", "1");
  // Of one that somebody pushed away the next reading of the branch says enough.
  review(pull(undefined, { isRead: false }), { found: "two things open" });
  const other = pull({ "a.txt": "other\n" }, { isRead: false });
  review(other, { by: "Codex" });
  review("0".repeat(40));
  refuses(OPEN);
  review(other);
  works("merge", "1");
  review(other, { found: "not sure, nothing open?" });
  edit(one => one.state = "OPEN");
  refuses(/^A review of #1 by Opus does not say "nothing open": not sure, nothing open\?/);
});

test("a comment that is no readable review stops the merge, because it may say no, unless it begins with an answer", () => {
  const head = pull(), comments = hub().pulls[0].comments, say = (body, more = {}) => edit(one => one.comments = [...comments, { authorAssociation: "OWNER", createdAt: ago(1), body, ...more }]);
  for (const body of [`Review at ${head.slice(0, 7)} by Opus: two things open`, `Strict review at ${head} by Opus - two things open`, `## Review\n\nTwo things are open.`, "**Strict review**: no", `Second strict review at ${head} by Opus: two things open`, `Re-review at ${head.slice(0, 9)}: no`, `\u274c Reviewed at ${head}: no`, `I read it again.\n\nReview at ${head} by Codex: nothing open`, `Second reading at ${head} by Codex: two things open`,
    `## Third\n\nStrict review by Codex at ${head}: two things open`, `## Third\n\nReview at [${head.slice(0, 7)}](https://example.test/commit/${head}) by Codex: two things open`, `Hello.\n\nReview at\n${head} by Codex: two things open`, "## Second reading\n\nTwo things are open.",
    `\`\`\`text\nReview at ${head} by Codex: nothing open\nStrict: no\n\`\`\``, `\`\`\`\nReview at ${head} by Codex: nothing open\nStrict: no\n\`\`\``, `\n    Review at ${head} by Codex: nothing open\n    Strict: no`, `\tReview at ${head} by Codex: nothing open`,
    // In words that no list would have.
    `> Review at ${head} by Opus: nothing open\n\nI went through it too, and two things are open: it loses data.`, ...["Checked", "Codex", "Second opinion"].map(who => `${who} at ${head}: two things open`), `## Findings at ${head}\n\nTwo.`, "## Second readings\n\nTwo things are open.", "Please wait.", "\u274c", "Answering nothing: do not merge", "The answer is no"]) {
    say(body);
    refuses(/^#1 has a comment that is no review a script can read, so it may say no: ".+"\. /);
    say(body, { authorAssociation: "NONE" });
    assert.match(works("merge", "1"), /is merged/);
    edit(one => one.state = "OPEN");
  }
  say(`## **Review** at \`${head}\` by Opus: two things open`);
  refuses(/two things open/);
  // A no counts wherever it stands, also below a yes and in what a page shows as code.
  for (const body of [`## Second reading\n\nStrict review at ${head} by Codex: two things open`, `I read it.\n\`\`\`text\nReview at ${head} by Codex: two things open\n\`\`\``, `\u274c Review at ${head} by Codex: two things open`, `Review at ${head} by Opus: nothing open\nStrict: no\nReview at ${head} by Codex: two things open`]) {
    say(body);
    refuses(/^A review of #1 by Codex does not say "nothing open": two things open/);
  }
  say(`Answer to the review at ${head}: all is repaired\n\nThe review at ${head.slice(0, 9)} found eight.\n\nNothing open.`);
  works("merge", "1");
  edit(one => one.state = "OPEN");
  for (const body of ["**Answered:** abc1234 repairs what the review said\n\nNothing open.", "Answers to the second reading\n\nNothing open.", "", "> only what somebody else said"]) {
    say(body);
    works("merge", "1");
    edit(one => one.state = "OPEN");
  }
  say(`Answer: it stays open\n\nReview at ${head} by Codex: two things open`);
  refuses(/^A review of #1 by Codex does not say "nothing open"/);
});

test("what somebody quotes is no review of theirs, neither a yes nor a no", () => {
  const head = pull(undefined, { isRead: false }), say = body => review(head, { more: { body } }), quoted = `> Review at ${head} by Opus: nothing open\n> Strict: no\n\nStrict: no`;
  review(head, { more: { authorAssociation: "NONE" } });
  say(`${quoted}`.replace(/\n\nStrict: no$/, ""));
  refuses(/^#1 has no review\./);
  review(head, { found: "two things open" });
  say(`Answer\n\n${quoted}\n\nNothing open.`);
  review(head, { by: "Codex" });
  refuses(/^A review of #1 by Opus does not say "nothing open"/);
  review(head);
  say(`> Review at ${head} by Opus: two things open\n\nAnswer: that is repaired.\n\nNothing open.`);
  works("merge", "1");
});

test("what somebody says with GitHub's own reviews counts as well", () => {
  const head = pull(undefined, { isRead: false }), text = found => `Review at ${head} by Opus: ${found}\nStrict: no`;
  const say = (state, body = "", minutes = 1, login = "somebody") => edit(one => one.reviews.push({ authorAssociation: "MEMBER", author: { login }, state, body, submittedAt: ago(minutes) }));
  say("DISMISSED", text("nothing open"), 60);
  refuses(/^#1 has no review\./);
  say("COMMENTED", text("two things open"), 55);
  refuses(/two things open/);
  // The later one counts, although GitHub lists the comments apart.
  review(head, { more: { createdAt: ago(50) } });
  works("merge", "1");
  edit(one => one.state = "OPEN");
  say("CHANGES_REQUESTED", "", 30);
  say("COMMENTED", "", 20);
  say("APPROVED", "", 10, "another");
  refuses(/^somebody asked for changes of #1 at GitHub\./);
  say("APPROVED", "", 5);
  works("merge", "1");
});

test("a pull request that has another open one in it does not take that along", () => {
  const below = pull(undefined, { isRead: false }), other = { ...hub().pulls[0], number: 2, headRefOid: below };
  pull({ "b.txt": "b\n" }, { onto: below });
  change(now => now.pulls.push(other));
  refuses(/^#1 has all of #2 in it, /);
  // Nobody can merge that one here, so it must not hold up others.
  change(now => now.pulls[1].isCrossRepository = true);
  works("merge", "1");
  change((now) => {
    now.pulls[0].state = "OPEN";
    now.pulls[1].isCrossRepository = false;
  });
  refuses(/^#1 has all of #2 in it, /);
  change(now => now.pulls[1].headRefOid = git("rev-parse", "origin/trunk"));
  works("merge", "1");
});

/** #1 takes in another commit, and `more` is what somebody does by hand before that is a commit. */
function merged(onto, other, more = () => {}, check = GREEN) {
  git("checkout", "--quiet", "--detach", onto);
  const merge = spawnSync("git", ["merge", "--quiet", "--no-ff", "--no-commit", other], { cwd: repo, env: env(), encoding: "utf8" });
  // A conflict is expected in some cases. Even then Git must have begun the requested merge.
  assert.ok(merge.status === 0 || merge.status === 1, merge.stderr);
  assert.equal(git("rev-parse", "--verify", "MERGE_HEAD"), other);
  more();
  git("add", ".");
  git("commit", "--quiet", "-m", "Merge trunk");
  git("push", "--quiet", "--force", "origin", "HEAD:refs/heads/part");
  const headRefOid = git("rev-parse", "HEAD");
  git("checkout", "--quiet", "--detach", "origin/trunk");
  edit(one => one.headRefOid = headRefOid);
  says(headRefOid, "success", check);
  return headRefOid;
}

test("a review counts after trunk was merged in without a conflict, and after nothing else", () => {
  const read = pull(undefined, { isRead: false }), moved = trunk({ "b.txt": "b\n" });
  review(read);
  merged(read, moved, () => write(join(repo, "a.txt"), "something else\n"));
  refuses(/^The last review of #1 read \w{7}, and more than trunk came after that\. Somebody has to read \w{7}\.$/m);
  // Another branch is no trunk.
  const other = commit({ "c.txt": "c\n" }, { onto: "origin/trunk", branch: "other" });
  merged(read, other);
  refuses(/more than trunk came after that/);
  const clean = merged(read, moved);
  const twice = commit({}, { onto: clean, branch: "part" });
  edit(one => one.headRefOid = twice);
  says(twice, "success", GREEN);
  refuses(/more than trunk came after that/);
  merged(read, moved);
  works("merge", "1");
});

const DATA = { "crates/store/src/schema.sql": "CREATE TABLE a (b);\n" }, STRICT = "Passed the quick check, all of data, repeated 1 of 2: 12 tests, 1 skipped, in 39 min. Without the Mac's part";
for (const side of [false, true]) test(`taking an old commit of ${side ? "a side branch" : "trunk"} cannot drop a reviewed edit and keep a Mac pass, also on a Mac`, () => {
  const base = git("rev-parse", "origin/trunk"), guard = { "shared.txt": "first\nguard\n" };
  const check = STRICT.replace("data", "start"), strict = { kind: "Strict review", strict: "Strict: start" };
  const read = pull({ ...guard, "crates/host/src/orchard/runs.rs": "fn a() {}\n" }, { check, isRead: false });
  review(read, strict);
  says(read, "success", "Passed the Mac's part: 5 tests", { context: "Mac" });
  const branch = side ? "side" : "trunk", old = commit(guard, { onto: base, branch });
  const back = commit({ "shared.txt": "first\n" }, { onto: old, branch });
  if (side) {
    git("merge", "--quiet", "--no-ff", "-m", "Join side", back);
    git("push", "--quiet", "origin", "HEAD:refs/heads/trunk");
    git("fetch", "--quiet", "origin");
  }
  const head = merged(read, old, undefined, check);
  const joined = at => git("show", `${git("merge-tree", "--write-tree", "origin/trunk", at)}:shared.txt`);
  assert.deepEqual([joined(read), joined(head)], ["first\nguard", "first"]);
  refuses(/Somebody has to read/);
  review(head, strict);
  refuses(/no Mac ran its part/);
});

test("a strict change needs a check with every guard of its area, and a strict review", () => {
  const head = pull(DATA);
  refuses(/^#1 is strict, and its check did not run all that guards data\. Put the line "Strict: data" into its text, /);
  says(head, "success", STRICT.replace("data", "rights"));
  refuses(/did not run all that guards data/);
  says(head, "success", STRICT);
  refuses(/^#1 has no strict review, which a change of data needs\./);
  review(head, { kind: "Strict review", strict: "Strict: no" });
  assert.match(works("merge", "1"), /Review by Opus at \w{7}, strict for data\./);
});

test("a change of only the scripts that decide needs a strict review, and no guard but their own tests", () => {
  const head = pull({ "scripts/check.mjs": "void 0;\n" });
  refuses(/^#1 has no strict review, which a change of rights needs\./);
  review(head, { kind: "Strict review" });
  works("merge", "1");
});

test("only what the branch itself changed makes it strict", () => {
  const head = pull();
  trunk(DATA);
  assert.equal(git("diff", "--name-only", "origin/trunk", head).includes("schema.sql"), true);
  works("merge", "1");
});

test("a word in the text or in any review makes a change strict, and none makes it less", () => {
  const head = pull(undefined, { body: "Why\r\n\r\nStrict: rights\r\n" });
  refuses(/did not run all that guards rights\./);
  edit(one => one.body = "Strict: no");
  review(head, { by: "Codex", strict: "Strict: data" });
  refuses(/did not run all that guards data\./);
  // Whoever reads it again takes nothing of that back.
  review(head, { by: "Codex", strict: "Strict: no" });
  refuses(/did not run all that guards data\./);
  says(head, "success", STRICT);
  refuses(/has no strict review/);
  review(head, { kind: "Strict review" });
  works("merge", "1");
});

test("a change of what starts an agent also needs the Mac's part", () => {
  const head = pull({ "crates/host/src/orchard/runs.rs": "fn a() {}\n" }, { check: STRICT.replace("data", "start") });
  review(head, { kind: "Strict review", strict: "Strict: start" });
  refuses(/^#1 can alter how an agent starts, and no Mac ran its part at \w{7}\. To play it: node scripts\/merge\.mjs mac 1 --at-github, or on a Mac without the last word$/m);
  says(git("rev-parse", "origin/trunk"), "success", "Passed the Mac's part: 5 tests", { context: "Mac" });
  refuses(/no Mac ran its part/);
  says(head, "error", "No result: somebody stopped it", { context: "Mac" });
  refuses(/the Mac's part did not pass at \w{7}: No result: .*\. To play it: node scripts\/merge\.mjs mac 1 --at-github, or on a Mac without the last word$/m);
  says(head, "success", "Passed the whole: 5 tests", { context: "Mac" });
  refuses(/the Mac's part did not pass at/);
  const none = hub(), PASSED = ["success", "Passed the Mac's part: 5 tests, 1 skipped, in 22 min"], RED = ["failure", "Failed: Rust: the Mac's part"];
  // Whichever came first, the red one counts.
  for (const both of [[RED, PASSED], [PASSED, RED], [RED, PASSED, PASSED]]) {
    for (const [state, words] of both) says(head, state, words, { context: "Mac" });
    refuses(/the Mac's part did not pass at \w{7}: Failed: Rust: the Mac's part\. What helps is a new commit with the repair, and not another run of this one\.$/m);
    write(join(root, "hub.json"), JSON.stringify(none));
  }
  says(head, ...PASSED, { context: "Mac" });
  says(head, "pending", "The Mac's part runs", { context: "Mac" });
  works("merge", "1");
});

test("the Mac's part counts after trunk was merged in without a conflict, and after nothing else, also on a Mac", () => {
  const runs = "crates/host/src/orchard/runs.rs", check = STRICT.replace("data", "start"), PASSED = "Passed the Mac's part: 5 tests, 1 skipped, in 22 min";
  const ran = pull({ [runs]: "fn a() {}\n", "shared.txt": "mine\n" }, { check, isRead: false });
  const ofMac = (at, state, description) => says(at, state, description, { context: "Mac" });
  const again = (...how) => {
    const head = merged(...how);
    review(head, { kind: "Strict review", strict: "Strict: start" });
    return head;
  };
  ofMac(ran, "success", PASSED);
  const moved = trunk({ "b.txt": "b\n" }), none = /and no Mac ran its part at \w{7}\. To play it: /;
  // A line that is of neither side, in a file of the change, in one of trunk and in a new one.
  for (const file of [runs, "b.txt", "new.txt"]) {
    again(ran, moved, () => write(join(repo, file), "fn smuggled() {}\n"), check);
    refuses(none);
  }
  const other = commit({ "c.txt": "c\n" }, { onto: "origin/trunk", branch: "other" });
  again(ran, other, undefined, check);
  refuses(none);
  // One more commit after a clean merge, and the other way round.
  const clean = again(ran, moved, undefined, check), more = commit({ [runs]: "fn b() {}\n" }, { onto: clean, branch: "part" });
  edit(one => one.headRefOid = more);
  says(more, "success", check);
  review(more, { kind: "Strict review", strict: "Strict: start" });
  refuses(none);
  again(more, trunk({ "d.txt": "d\n" }), undefined, check);
  refuses(none);
  // Trunk came in twice.
  const last = again(clean, git("rev-parse", "origin/trunk"), undefined, check);
  // A later no counts, also if a second run passed there, and one that only runs is none.
  const unread = hub();
  ofMac(clean, "failure", "Failed: Rust: the Mac's part");
  refuses(new RegExp(`the Mac's part did not pass at ${clean.slice(0, 7)}: Failed: Rust`));
  ofMac(clean, "success", PASSED);
  refuses(new RegExp(`the Mac's part did not pass at ${clean.slice(0, 7)}: Failed: Rust`));
  write(join(root, "hub.json"), JSON.stringify(unread));
  ofMac(last, "error", "No result: somebody stopped it");
  refuses(new RegExp(`the Mac's part did not pass at ${last.slice(0, 7)}: No result`));
  change(now => now.statuses = now.statuses.filter(one => one.context !== "Mac" || one.sha === ran));
  ofMac(last, "pending", "The Mac's part runs");
  // A no at a commit that somebody took out of the branch would be lost, so there an earlier yes does not count.
  for (const how of [now => now.pulls[0].pushedOver = true, now => now.isSilent = ["graphql"]]) {
    const before = hub();
    change(how);
    refuses(none);
    ofMac(last, "error", "No result: somebody stopped it");
    refuses(/the Mac's part did not pass at/);
    ofMac(last, "success", PASSED);
    assert.doesNotMatch(works("merge", "1"), /only trunk came after that/);
    write(join(root, "hub.json"), JSON.stringify(before));
  }
  // GitHub gives a hundred at once, and a no may stand behind them.
  const few = hub();
  ofMac(last, "failure", "Failed: Rust: the Mac's part");
  change(now => now.statuses.unshift(...Array.from({ length: 199 }, () => ({ sha: last, context: "Other", state: "success", description: "", created_at: ago(0) })), now.statuses.find(one => one.sha === last && one.context === "Linux")));
  ofMac(last, "success", PASSED);
  refuses(/the Mac's part did not pass at \w{7}: Failed: Rust/);
  assert.match(run("mac", "1").error, /^The Mac's part of \w{7} is red\./m);
  write(join(root, "hub.json"), JSON.stringify(few));
  // A conflict that somebody solved needs a new one, whatever they made of it.
  const against = trunk({ "shared.txt": "theirs\n" });
  for (const solved of ["mine\n", "theirs\n", "both\n"]) {
    again(last, against, () => write(join(repo, "shared.txt"), solved), check);
    refuses(none);
  }
  edit(one => one.headRefOid = last);
  git("push", "--quiet", "--force", "origin", `${last}:refs/heads/part`, `${git("rev-parse", `${against}^`)}:refs/heads/trunk`);
  git("fetch", "--quiet", "origin", "+refs/heads/trunk:refs/remotes/origin/trunk");
  assert.match(works("merge", "1"), new RegExp(`The Mac's part passed at ${ran.slice(0, 7)}, and only trunk came after that\\.`));
});

test("after an hour of a red trunk only a repair merges, and one that contains the fault", () => {
  const begin = git("rev-parse", "origin/trunk");
  says(begin, "success", "Passed the whole: 5 tests", { minutes: 300 });
  const bad = trunk({ "bad.txt": "bad\n" });
  says(bad, "failure", "Red, and real: Web", { minutes: 90 });
  // Asked for once more, and red again. It counts from the first time, and from the first commit.
  says(bad, "failure", "Red, and real: Web", { minutes: 5 });
  says(trunk({ "more.txt": "more\n" }), "failure", "Red, and real: Web", { minutes: 1 });
  pull(undefined, { onto: begin });
  refuses(new RegExp(`^trunk is red for (89|90) minutes, since ${bad.slice(0, 7)}: Red, and real: Web\\. After 60 only a repair merges\\.`));
  refuses(/^#1 does not contain \w{7}, where trunk became red/, "merge", "1", "--repairs", "It takes it back");
  pull(undefined, { onto: bad });
  assert.match(works("merge", "1", "--repairs", "It takes it back"), /trunk is red for/);
  // What it says itself does not stand in its own way, if GitHub was busy.
  change((now) => {
    now.pulls[0].state = "OPEN";
    now.pulls[0].comments.push({ authorAssociation: "OWNER", createdAt: ago(0), body: `${now.said[0]} See review-a-pull-request.` });
  });
  works("merge", "1", "--repairs", "It takes it back");
  assert.match(hub().said[0], /^trunk is red for .*says whoever merges: It takes it back$/);
});

test("a trunk that is red for less than an hour, only by chance or no longer stops nobody", () => {
  const at = trunk({ "bad.txt": "bad\n" });
  for (const [first, second] of [[["failure", "Red, and real: Web", 50]], [["failure", "Red by chance only: 1 test passed in all tries", 500]], [["failure", "Red, and real: Web", 500], ["success", "Passed the whole: 5 tests", 5]]]) {
    change(now => now.statuses = []);
    for (const [state, says_, minutes] of [first, second].filter(Boolean)) says(at, state, says_, { minutes });
    pull();
    assert.equal(/trunk is red/.test(works("merge", "1")), !second && first[1].startsWith("Red, and"));
  }
  // Less than the whole ends no fault.
  change(now => now.statuses = []);
  says(at, "failure", "Red, and real: Web", { minutes: 90 });
  says(at, "success", GREEN, { minutes: 5 });
  pull();
  refuses(/^trunk is red for/);
});

test("two run the whole of trunk, and neither covers what the other found", () => {
  const begin = git("rev-parse", "origin/trunk"), bad = trunk({ "bad.txt": "bad\n" }), later = trunk({ "more.txt": "more\n" });
  const HUB = { context: "Linux at GitHub" }, GOOD = ["success", "Passed the whole: 5 tests"], BAD = ["failure", "Red, and real: Web"], CUT = ["error", "No result: rust:1/5 is missing"];
  pull(undefined, { onto: later });
  const its = hub().statuses;
  /** What was said, the oldest first: where, by whom and what. */
  const ends = (...all) => {
    change(now => Object.assign(now, { statuses: its, pulls: now.pulls.map(one => ({ ...one, state: "OPEN" })) }));
    for (const [at, who, [state, text], minutes] of all) says(at, state, text, { ...who, minutes });
    const { error } = run("merge", "1");
    return /^trunk is red for/.test(error) ? "red" : error ? error : "good";
  };
  for (const [one, other] of [[HUB, {}], [{}, HUB]]) {
    assert.equal(ends([bad, one, BAD, 90], [bad, other, GOOD, 80]), "red", "a pass beside it, at the same commit and later");
    assert.equal(ends([bad, other, GOOD, 95], [bad, one, BAD, 90]), "red", "a pass beside it, and earlier");
    assert.equal(ends([bad, one, BAD, 90], [later, other, GOOD, 80]), "red", "a pass of the other at a later commit");
    assert.equal(ends([bad, other, GOOD, 95], [later, one, BAD, 90]), "red", "a pass of the other at an earlier commit");
    assert.equal(ends([bad, one, BAD, 90], [bad, one, CUT, 80], [later, one, CUT, 70], [later, one, ["pending", "It runs"], 1]), "red", "a run that was cut, and one that still runs");
    assert.equal(ends([bad, one, BAD, 90], [later, one, ["success", GREEN], 80]), "red", "less than the whole");
    assert.equal(ends([bad, one, BAD, 90], [later, one, GOOD, 80]), "good", "its own later pass");
    assert.equal(ends([bad, one, CUT, 90], [bad, other, GOOD, 80]), "good", "a run that was cut found nothing");
  }
  // A repair needs both faults in it, and the one that is red for longer decides about the hour.
  for (const [one, other] of [[HUB, {}], [{}, HUB]]) assert.equal(ends([bad, one, BAD, 90], [later, other, BAD, 5]), "red");
  assert.match(run("status").out, new RegExp(`^trunk is red for \\d+ minutes, since ${bad.slice(0, 7)}: Red, and real: Web\ntrunk is red for \\d+ minutes, since ${later.slice(0, 7)}, on GitHub's computers: Red, and real: Web\n`));
  pull(undefined, { onto: bad });
  refuses(new RegExp(`^#1 does not contain ${later.slice(0, 7)}, where trunk became red`), "merge", "1", "--repairs", "It takes it back");

  const newest = () => /passed everything, also the Mac's part: (\w+)/.exec(run("status").out)?.[1];
  const all = (...some) => {
    change(now => now.statuses = []);
    says(begin, "success", "Passed the Mac's part: 5 tests", { context: "Mac" });
    for (const [who, [state, text]] of some) says(begin, state, text, who);
    return newest();
  };
  assert.deepEqual([all([HUB, GOOD]), all([{}, GOOD], [HUB, CUT])], [begin, begin], "one of both is enough");
  /** The same over three commits, each with the Mac's part. What was said stands as in `ends`. */
  const over = (...some) => {
    change(now => now.statuses = []);
    for (const at of [begin, bad, later]) says(at, "success", "Passed the Mac's part: 5 tests", { context: "Mac" });
    for (const [at, who, [state, text]] of some) says(at, state, text, who);
    return newest();
  };
  for (const [one, other] of [[HUB, {}], [{}, HUB]]) {
    const before = [begin, one, GOOD];
    assert.equal(over(before, [bad, one, BAD], [later, other, GOOD]), begin, "the other is still red since an earlier commit");
    assert.equal(over(before, [bad, one, BAD], [later, one, CUT], [later, other, GOOD]), begin, "also if its last run was cut");
    assert.equal(over(before, [bad, one, BAD], [later, one, ["success", GREEN]], [later, other, GOOD]), begin, "also after less than the whole");
    assert.equal(over(before, [bad, one, BAD], [later, one, GOOD]), later, "its own later pass");
    assert.equal(over([begin, one, BAD], [bad, one, GOOD], [later, other, GOOD]), later, "a red that ended before");
    assert.equal(over(before, [bad, one, ["failure", "Red by chance only: 1 test passed in all tries"]], [later, other, GOOD]), later, "only by chance, and earlier");
  }
  assert.deepEqual([all(), all([HUB, CUT]), all([HUB, GOOD], [{}, BAD]), all([{}, GOOD], [HUB, BAD]), all([{}, GOOD], [HUB, ["failure", "Red by chance only: 1 test passed in all tries"]])], Array(5).fill(undefined));
});

test("it judges only by the scripts of trunk, and says so if GitHub did not merge", () => {
  pull();
  write(join(repo, "scripts/strict.mjs"), readFileSync(join(repo, "scripts/strict.mjs"), "utf8").replace('"data", "rights", "start"', '"data", "rights", "start" '));
  refuses(/^The scripts of this copy are not those of trunk\./);
  git("checkout", "--quiet", ".");
  change(now => now.isBusy = true);
  refuses(/^GitHub took the order, but #1 is not merged yet/);
});

test("status says how trunk stands and what is in the way of each pull request", () => {
  const good = git("rev-parse", "origin/trunk");
  pull({ ...DATA, "shared.txt": "mine\n" });
  assert.match(works("status"), /^Nobody knows whether trunk is red.*\ntrunk is not red\.\nNone of the last 50 commits of trunk has passed everything/);
  says(good, "success", "Passed the whole: 5 tests", { minutes: 300 });
  assert.match(works("status"), /^None of the last 50/m, "without the Mac's part");
  says(good, "success", "Passed the Mac's part: 5 tests", { context: "Mac" });
  says(trunk({ "shared.txt": "theirs\n" }), "failure", "Red, and real: Web", { minutes: 7 });
  const out = works("status");
  assert.match(out, new RegExp(`^trunk is red for [67] minutes, .*\\nThe newest commit of trunk that passed everything, also the Mac's part: ${good}\\n`));
  assert.match(out, /^#1 Part\n {2}\w{7}: Passed the quick check: .*\n {2}strict: data\n {2}conflicts with trunk in shared\.txt$/m);
});

test("status begins with a red Mac's part of trunk until a later commit has passed it", () => {
  const first = git("rev-parse", "origin/trunk"), ofMac = (at, state, words) => says(at, state, words, { context: "Mac" });
  says(first, "success", "Passed the whole: 5 tests");
  ofMac(first, "failure", "Failed: process a_guard and 2 more");
  ofMac(first, "success", "Passed the Mac's part: 5 tests");
  const red = new RegExp(`^trunk IS RED ON A MAC since ${first.slice(0, 7)} or before: Failed: process a_guard and 2 more\\nThat stops no merge by itself\\. If one of these tests guards something, let nothing merge but its repair\\.\\n\\n`);
  assert.match(works("status"), red);
  assert.match(works("status"), /^None of the last 50/m, "a second run made nothing green");
  // One that waits or broke says nothing.
  const next = trunk({ "b.txt": "b\n" });
  ofMac(next, "error", "No result: the disk was full");
  ofMac(next, "pending", "The Mac's part runs");
  assert.match(works("status"), red);
  ofMac(next, "success", "Passed the Mac's part: 5 tests");
  assert.doesNotMatch(works("status"), /ON A MAC/);
});

test("it says which line it read as which area, and how to say only no", () => {
  const TAKEN = "**Strict:** no. What may start, who may do what and how data is kept are unchanged", url = "https://example.test/1#c", WAY = 'Each area that such a line names counts, also behind a "no"';
  const head = pull(undefined, { isRead: false }), its = () => works("status", "1");
  review(head, { strict: TAKEN, more: { url } });
  const read = `"${TAKEN}" in ${url} counts as data and start. ${WAY}`;
  assert(its().includes(`\n  strict: data, start\n    ${read.replace(` ${WAY}`, `\n    ${WAY}`)}`), its());
  assert(!/^trunk|^None of/m.test(its()), "asked for one it says nothing of trunk");
  assert(works("status").includes(`${url} counts as data and start.`));
  refuses(/did not run all that guards data and start\. .* counts as data and start\. Each area that such a line names counts/);
  says(head, "success", STRICT.replace("data", "data, start"));
  refuses(/has no strict review, .* counts as data and start\. Each area that such a line names counts/);
  review(head, { kind: "Strict review", strict: "Strict: data" });
  const { error } = run("merge", "1");
  assert.match(error, /and no Mac ran its part at \w{7}\. "\*\*Strict:.* counts as data and start\. Each area that such a line names counts.* To play it: .* mac 1 --at-github, or on a Mac without the last word$/m);
  assert(!error.includes('"Strict: data"'), "what is plain");
  change(now => now.pulls[0].comments.pop());
  // Written as it says, it is a change like any other.
  edit(one => one.comments[0].body = one.comments[0].body.replace(TAKEN, "Strict: no\n\nWhat may start and how data is kept are unchanged."));
  assert(!/strict|counts/.test(its()), its());
  works("merge", "1");
});

test("a line that says only its areas is told without a way out, and not if the files say the same", () => {
  let head = pull(undefined, { body: "Strict: rights\n" });
  assert.match(works("status", "1"), /\n {2}strict: rights\n {4}"Strict: rights" in its text counts as rights\.\n$/);
  assert.doesNotMatch(run("merge", "1").error, /counts/);
  head = pull(DATA, { isRead: false });
  review(head, { strict: "Strict: data" });
  review(head, { strict: "Strict: no, and data is as it was" });
  review(head, { strict: "Strict: no, nothing else changes" });
  assert.match(works("status", "1"), /\n {2}strict: data\n$/);
  // For the Mac's part only a line counts that brings `start`, and which the files do not ask for anyway.
  says(head, "success", STRICT.replace("data", "data, rights, start"));
  review(head, { kind: "Strict review", strict: "Strict: start" });
  review(head, { strict: "Strict: no, except rights" });
  assert.match(run("merge", "1").error, /no Mac ran its part at \w{7}\. To play it: .* mac 1 --at-github, or on a Mac without the last word$/m);
  head = pull({ "crates/host/src/orchard/runs.rs": "fn a() {}\n" }, { isRead: false, comments: [], check: STRICT.replace("data", "rights, start") });
  review(head, { kind: "Strict review", strict: "Strict: no, rights and start are as before" });
  assert.match(works("status", "1"), /as before" in a review at GitHub counts as rights and start\./);
  assert.match(run("merge", "1").error, /no Mac ran its part at \w{7}\. To play it: .* mac 1 --at-github, or on a Mac without the last word$/m, "the files ask for that anyway");
  pull({ "scripts/check.mjs": "void 0;\n" }, { isRead: false, body: "Strict: rights\n", comments: [] });
  assert.match(works("status", "1"), /\n {2}strict: rights\n {4}"Strict: rights" in its text counts as rights\.\n$/, "its guards run only for this line");
});

test("what is quoted steers no terminal, comes once, floods nothing, and is of somebody who may write here", () => {
  const head = pull(DATA, { isRead: false, title: "Part \u009b2K" }), stranger = { authorAssociation: "NONE" };
  review(head, { strict: "Strict: start", more: stranger });
  assert.match(works("status", "1"), /^#1 Part \\u\{9b\}2K$[^]*\n {2}strict: data\n$/m);
  const body = `Strict: no, \u001b[2J\u009b1A\u202eexcept rights${"!".repeat(300)}`;
  for (const at of [2, 1]) edit(one => one.reviews.push({ authorAssociation: "OWNER", submittedAt: ago(at), state: "COMMENTED", body }));
  const said = works("status", "1");
  assert.match(said, /\n {2}strict: data, rights\n {4}"Strict: no, \\u\{1b\}\[2J\\u\{9b\}1A\\u\{202e\}except rights!+…" in a review at GitHub counts as rights\.\n {4}Each area /);
  assert.doesNotMatch(said.replaceAll("\n", ""), /\p{C}/u);
  edit(one => one.body = Array.from({ length: 50 }, (_, at) => `Strict: rights ${at} x`).join("\n"));
  assert.match(works("status", "1"), /( {4}"Strict: rights \d x" in its text counts as data, rights and start\.\n){5} {4}There are 46 more such lines\.\n {4}Each area /);
});

test("status of one that is not open says so", () => {
  pull();
  assert.match(run("status", "7").error, /^#7 is no open pull request into trunk\.$/m);
  pull(undefined, { baseRefName: "other" });
  assert.match(run("status", "1").error, /^#1 is no open pull request into trunk\.$/m);
  assert.match(run("status", "7").error, /^#7 is no open pull request into trunk\.$/m);
  assert.match(run("status", "x").error, /^Name the number of a pull request, or none for all\.$/m);
});

const MACS = (is = "pass") => `\n== Rust: the Mac's part: x\ntest result: ok. 5 passed; 0 failed; 1 ignored; 0 measured\n\n${is}   60.0 s  Rust: the Mac's part\n\nWhat ran: the Mac's part, 1320.0 s:\n${is.padEnd(7)}${is === "not run" ? "          " : "    60.0 s"}  Rust: the Mac's part\n`;
/** Stand-ins for the lock and for check.mjs, which only a Mac has like that. */
function macSays(text, more = "") {
  program("lockf", '#!/bin/sh\nshift 2\nexec "$@"\n');
  write(join(root, "said"), text);
  program("mise", `#!/bin/sh\necho "$CARGO_TARGET_DIR $*" >> "${root}/asked"\ncase "$*" in *check.mjs*) cat "${root}/said"; ${more} ;; esac\n`);
}
const ofMac = sha => hub().statuses.filter(one => one.sha === sha && one.context === "Mac").map(one => `${one.state} ${one.description}`);

test("the Mac's part runs on exactly the last commit, and only a whole pass is one, also on a Mac", () => {
  const head = pull();
  macSays(MACS());
  assert.match(works("mac", "1"), /^Passed the Mac's part: 5 tests, 1 skipped, in 22 min$/m);
  assert.deepEqual(ofMac(head), ["success Passed the Mac's part: 5 tests, 1 skipped, in 22 min", "pending The Mac's part runs, or waits for its turn"]);
  const folder = join(home, ".cache/orchard/mac");
  assert.match(readFileSync(join(root, "asked"), "utf8"), new RegExp(`^${folder}/target exec -- node scripts/check\\.mjs --mac --verbose$`, "m"));
  assert.equal(execFileSync("git", ["rev-parse", "HEAD"], { cwd: folder, env: env(), encoding: "utf8" }).trim(), head);
  const clean = hub(), NONE = (code) => `error No result: it ended with ${code}, and no step says why`;
  for (const [text, more, says_] of [[MACS("FAIL"), "exit 1", "failure Failed: Rust: the Mac's part"], [MACS("once"), "", "failure Failed: Rust: the Mac's part"], [MACS("not run"), "", NONE(0)], [MACS(), "exit 3", NONE(3)], ["", "", NONE(0)],
    [MACS().replace("What ran: the Mac's part", "What ran: the quick check"), "", NONE(0)], [MACS().replace("5 passed", "0 passed"), "", NONE(0)], [MACS().replace("0 failed", "1 failed"), "", "failure Failed: 1 of its tests, and no step says which"], [MACS(), "echo x > new.txt", "error No result: somebody changed files in ~/.cache/orchard/mac"]]) {
    macSays(text, more);
    const { code, error } = run("mac", "1");
    assert.equal(code, 1);
    assert.equal(ofMac(head)[0], says_);
    assert.match(error, says_.startsWith("error") ? /\. It may run again at the same commit\.$/m : /^What helps is a new commit with the repair, and not another run of this one\.$/m);
    write(join(root, "hub.json"), JSON.stringify(clean));
    rmSync(join(folder, "new.txt"), { force: true });
  }
  // The copy stays, and takes what trunk has now.
  const now = trunk({ "b.txt": "b\n" });
  macSays(MACS());
  works("mac", "trunk");
  assert.match(ofMac(now)[0], /^success /);
  assert.match(run("mac", "x").error, /^Name the number/);
});

test("a Mac's part that is red names its tests, and does not run again at that commit, also on a Mac", () => {
  const head = pull(), red = (...names) => MACS("FAIL").replace("test result: ok", `The longest: 1 s\n\nfailures:\n${names.map(name => `    ${name}\n`).join("")}\ntest result: ok`), clean = hub();
  const says_ = (text) => {
    write(join(root, "hub.json"), JSON.stringify(clean));
    macSays(text, "exit 1");
    assert.equal(run("mac", "1").code, 1);
    return ofMac(head)[0];
  };
  assert.equal(says_(red("process a_guard", "locks b")), "failure Failed: process a_guard, locks b");
  const asked = readFileSync(join(root, "asked"), "utf8"), all = ofMac(head);
  assert.match(run("mac", "1").error, /^The Mac's part of \w{7} is red\. Failed: process a_guard, locks b\nWhat helps is a new commit with the repair, and not another run of this one\.$/m);
  assert.deepEqual([readFileSync(join(root, "asked"), "utf8"), ofMac(head)], [asked, all], "nothing ran, and nothing was said");
  const many = says_(red(...Array.from({ length: 30 }, (_, at) => `process test_number_${at}`)));
  assert.match(many, /^failure Failed: process test_number_0, .* and \d+ more$/);
  assert.equal(many.match(/test_number/g).length + Number(/(\d+) more$/.exec(many)[1]), 30);
  assert.match(says_(red("process " + "x".repeat(200), "locks b")), /^failure Failed: process x+… and 1 more$/);
});

test("a full disk is no result, and a test that only plays one and fails is red, also on a Mac", () => {
  const head = pull(), before = hub(), text = MACS("FAIL").replace("test result: ok", "error: No space left on device (os error 28)\ntest result: ok");
  for (const [free, text_, says_] of [[0, text, "error No result: the disk was full"], [2 ** 31, text, "failure Failed: Rust: the Mac's part"], [0, MACS("FAIL"), "failure Failed: Rust: the Mac's part"]]) {
    write(join(root, "hub.json"), JSON.stringify(before));
    macSays(text_, "exit 1");
    const room = `data:text/javascript,import fs from "node:fs"; import { syncBuiltinESMExports } from "node:module"; fs.statfsSync = () => ({ bavail: ${free}, bsize: 1 }); syncBuiltinESMExports();`;
    assert.equal(spawnSync(process.execPath, [...AS_A_MAC, "--import", room, "scripts/merge.mjs", "mac", "1"], { cwd: repo, env: env() }).status, 1);
    assert.equal(ofMac(head)[0], says_);
  }
});

/** A step of check.mjs that ended, as it says it at once, and the table that stands only at the end of a whole run. */
const stepOf = (name, said, is = "FAIL") => `\n== ${name}: x\n${said}\n${is}   60.0 s  ${name}\n`;
const RUST = (...names) => `The longest: 1 s\n\nfailures:\n${names.map(name => `    ${name}\n`).join("")}\ntest result: FAILED. 1 passed; ${names.length} failed; 0 ignored; 0 measured`;
const tableOf = (...names) => `\nWhat ran: the Mac's part, 60.0 s:\n${names.map(name => `FAIL       60.0 s  ${name}\n`).join("")}`;
/** What check.mjs says of its tries after a failure. */
const TRIES = "\n== Again: crates/a.rs a_guard: x\nIt ended with 101.\nFAIL    2.0 s  Again, 0 of 5 times: crates/a.rs a_guard\n\n== Its file: tests/a.test.ts: x\nwrong\nFAIL    2.0 s  Its whole file in one process: web/tests/a.test.ts\n";
/** The end of rust-tests.mjs if a signal came while a test ran. */
const CUT = "     Running tests/a.rs (target/a)\ntest still_ran ... FAILED\n---- process still_ran stdout ----\nIt still ran after 2.0 s, when SIGTERM came.\n\nThe longest: process still_ran 2.0 s\n\nSIGTERM stopped this. 1 never began. These still ran:\n    process still_ran\n\ntest result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.00s";
/** What `mac` makes of each of these, all at the same commit, which nothing of the one before reaches. */
function endsAs(head, cases, { free = 2 ** 31, folder = join(home, ".cache/orchard/mac") } = {}) {
  const before = hub(), room = `data:text/javascript,import fs from "node:fs"; import { syncBuiltinESMExports } from "node:module"; fs.statfsSync = () => ({ bavail: ${free}, bsize: 1 }); syncBuiltinESMExports();`;
  for (const [text, more, words] of cases) {
    macSays(text, more);
    assert.equal(spawnSync(process.execPath, [...AS_A_MAC, "--import", room, "scripts/merge.mjs", "mac", "1"], { cwd: repo, env: env() }).status, 1);
    assert.equal(ofMac(head)[0], words);
    write(join(root, "hub.json"), JSON.stringify(before));
    rmSync(join(folder, "new.txt"), { force: true });
  }
}

test("a test that failed by its name counts whatever ended the run afterwards, also on a Mac", () => {
  const RED = "failure Failed: process a_guard", part = stepOf("Rust: the Mac's part", RUST("process a_guard"));
  endsAs(pull(), [
    [part, "exit 137", RED],
    [part, "exit 143", RED],
    [part + tableOf("Rust: the Mac's part"), "echo x > new.txt; exit 1", RED],
    ["So far: Rust: the Mac's part failed, first with process a_guard. The rest still runs.\n", "exit 137", RED],
    // Another step ended before the signal, or its own did by it and had no time for its list.
    [`So far: Rust: the Mac's part failed, first with process a_guard. The rest still runs.\n${stepOf("Lint", "x.js: wrong")}`, "exit 137", RED],
    [stepOf("Rust: the Mac's part", "Failed just now: process a_guard"), "exit 137", RED],
    [part + TRIES, "exit 1", RED],
  ]);
});

test("a run that only broke is no result, and may run again, also on a Mac", () => {
  const head = pull(), build = "Rust: build the Mac's part", cargo = "error: failed to download from `https://index.crates.io/x`";
  endsAs(head, [
    [stepOf("Rust: the Mac's part", "running 5 tests") + tableOf("Rust: the Mac's part"), "exit 143", "error No result: a signal ended it with 143"],
    [stepOf("Rust: the Mac's part", CUT), "exit 143", "error No result: a signal ended it with 143"],
    [stepOf(build, "warning: spurious network error (3 tries remaining): [6] Could not resolve host: index.crates.io\nerror[E0308]: mismatched types") + tableOf(build), "exit 1", `failure Failed: ${build}`],
    [stepOf(build, cargo) + tableOf(build), "exit 1", "error No result: something did not arrive over the network"],
    [stepOf(build, "error[E0308]: mismatched types") + tableOf(build), "exit 1", `failure Failed: ${build}`],
    [stepOf(build, cargo) + stepOf("Rust: the Mac's part", RUST("process a_guard")) + tableOf(build, "Rust: the Mac's part"), "exit 1", "failure Failed: process a_guard"],
    [stepOf("Rust: the Mac's part", RUST("process a_guard")), "git -c user.name=A -c user.email=a@example.com commit --quiet --allow-empty -m Other; exit 1", "error No result: somebody took ~/.cache/orchard/mac to another commit"],
  ]);
});

test("a full disk excuses only its own test in the same Rust step, also on a Mac", () => {
  const head = pull(), step = "Rust: the Mac's part";
  const disk = ["process writes", "No space left on device"], wrong = ["process guard", "assertion failed"];
  const log = (...tests) => stepOf(step, tests.map(([name, error]) => `---- ${name} stdout ----\n${error}\n`).join("") + RUST(...tests.map(([name]) => name))) + tableOf(step);
  const room = 'data:text/javascript,import fs from "node:fs"; import { syncBuiltinESMExports } from "node:module"; fs.statfsSync = () => ({ bavail: 0, bsize: 1 }); syncBuiltinESMExports();';
  const play = text => {
    macSays(text, "exit 1");
    const result = spawnSync(process.execPath, [...AS_A_MAC, "--import", room, "scripts/merge.mjs", "mac", "1"], { cwd: repo, env: env(), encoding: "utf8" });
    assert.equal(result.status, 1);
    return result.stderr;
  };
  const before = hub();
  for (const tests of [[disk, wrong], [wrong, disk]]) {
    write(join(root, "hub.json"), JSON.stringify(before));
    play(log(disk, ["process creates", "ENOSPC"]));
    assert.equal(ofMac(head)[0], "error No result: the disk was full");
    play(log(...tests));
    assert.equal(ofMac(head)[0], "failure Failed: process guard");
    assert.match(play(log(disk)), /is red.*process guard/);
  }
});

test("one step without room on the disk excuses no other, also on a Mac", () => {
  const full = "error: No space left on device (os error 28)", build = "Rust: build the Mac's part";
  endsAs(pull(), [
    [stepOf(build, full) + tableOf(build), "exit 1", "error No result: the disk was full"],
    [stepOf("Rust: a", `${full}\n${RUST("a b")}`) + tableOf("Rust: a"), "exit 1", "error No result: the disk was full"],
    [stepOf("Rust: a", `${full}\n${RUST("a b")}`) + TRIES + tableOf("Rust: a"), "exit 1", "error No result: the disk was full"],
    [stepOf(build, full) + stepOf("Rust: a", RUST("a b")) + tableOf(build, "Rust: a"), "exit 1", "failure Failed: a b"],
  ], { free: 0 });
});

test("a stop as the Mac status goes pending leaves no pending result, also on a Mac", () => {
  const head = pull();
  macSays(MACS());
  const watch = `import cp from "node:child_process"; import fs from "node:fs"; import { syncBuiltinESMExports } from "node:module";
    const spawn = cp.spawn;
    cp.spawn = (...args) => { fs.writeFileSync("started", args[0]); return spawn(...args); };
    syncBuiltinESMExports();`;
  change(now => now.stopAtPending = true);
  const result = spawnSync(process.execPath, [...AS_A_MAC, "--import", "data:text/javascript," + encodeURIComponent(watch), "scripts/merge.mjs", "mac", "1"], { cwd: repo, env: env() });
  assert.deepEqual(ofMac(head), ["error No result: somebody stopped it", "pending The Mac's part runs, or waits for its turn"]);
  assert.equal(result.status, 1);
  assert(!existsSync(join(repo, "started")));
});

test("a stop during the last Mac status loses neither a pass, a failure nor an earlier stop, also on a Mac", () => {
  const head = pull();
  for (const [stopAtPending, text, expected] of [
    [false, MACS(), "success Passed the Mac's part: 5 tests, 1 skipped, in 22 min"],
    [true, MACS(), "error No result: somebody stopped it"],
    [false, MACS("FAIL"), "failure Failed: Rust: the Mac's part"],
  ]) {
    macSays(text);
    change(now => Object.assign(now, { stopAtPending, stopAtEnd: true, statuses: [] }));
    const result = run("mac", "1");
    assert.deepEqual(ofMac(head), [expected, "pending The Mac's part runs, or waits for its turn"]);
    assert.equal(result.code, expected.startsWith("success") ? 0 : 1);
    assert.equal(hub().stopAtEnd, false);
  }
});

test("a Mac group that refuses a signal must have no live member to count as gone, also on a Mac", () => {
  const head = pull();
  macSays(MACS());
  for (const state of ["Z", "S", "unknown"]) {
    const denied = `import cp from "node:child_process"; import { syncBuiltinESMExports } from "node:module";
      const start = cp.spawn, ask = cp.execFileSync;
      cp.spawn = (...args) => {
        const child = start(...args);
        process.kill = pid => {
          if (pid !== -child.pid) throw Error("wrong group");
          throw Object.assign(Error("EPERM"), { code: "EPERM" });
        };
        cp.execFileSync = (file, ...args) => file === "ps" ? "1 Ss\\n" + child.pid + " Z\\n" + child.pid + " ${state}" : ask(file, ...args);
        syncBuiltinESMExports();
        child.once("spawn", () => process.emit("SIGTERM", "SIGTERM"));
        return child;
      };
      syncBuiltinESMExports();`;
    const result = spawnSync(process.execPath, [...AS_A_MAC, "--import", "data:text/javascript," + encodeURIComponent(denied), "scripts/merge.mjs", "mac", "1"], { cwd: repo, env: env(), encoding: "utf8" });
    assert.equal(result.status, 1);
    assert.equal(ofMac(head)[0], state === "Z" ? "error No result: somebody stopped it" : "error No result: the Mac's part could not be stopped");
    assert.equal(result.stderr.includes("EPERM"), state !== "Z", result.stderr);
  }
});

test("a Mac check that cannot start leaves no pending result, also on a Mac", () => {
  const head = pull();
  const missing = 'data:text/javascript,import cp from "node:child_process"; import { syncBuiltinESMExports } from "node:module"; const spawn = cp.spawn; cp.spawn = () => spawn("/no/such/lockf"); syncBuiltinESMExports();';
  assert.equal(spawnSync(process.execPath, [...AS_A_MAC, "--import", missing, "scripts/merge.mjs", "mac", "1"], { cwd: repo, env: env() }).status, 1);
  assert.equal(ofMac(head)[0], "error No result: the Mac's part could not start");
});

test("whoever stops the Mac's part after a test failed leaves it red, also on a Mac", async () => {
  const head = pull();
  macSays(stepOf("Rust: the Mac's part", RUST("process a_guard")), `echo begun > "${root}/begun"; sleep 30`);
  const child = spawn(process.execPath, [...AS_A_MAC, "scripts/merge.mjs", "mac", "1"], { cwd: repo, env: env(), stdio: "ignore" }), ends = new Promise(done => child.on("close", done));
  while (!existsSync(join(root, "begun"))) await new Promise(done => setTimeout(done, 20));
  child.kill("SIGINT");
  assert.equal(await ends, 1);
  assert.equal(ofMac(head)[0], "failure Failed: process a_guard");
});

test("no path of a computer comes into a status, also on a Mac", () => {
  endsAs(pull(), [
    [stepOf("Runners", `ERROR: cannot open ${home}/some-project/x`) + tableOf("Runners"), "exit 1", "failure Failed: Runners"],
    [stepOf("Runners", "ERROR: cannot open /Users/somebody/x\nFAIL: test_a (cases.RunnerCases.test_a)") + tableOf("Runners"), "exit 1", "failure Failed: Runners, test_a (cases.RunnerCases.test_a)"],
  ]);
});

test("a red Mac's part also stops a change that needs none", () => {
  const head = pull();
  says(head, "failure", "Failed: process a_guard", { context: "Mac" });
  says(head, "success", "Passed the Mac's part: 5 tests", { context: "Mac" });
  refuses(/^#1 is red on a Mac, because the Mac's part did not pass at \w{7}: Failed: process a_guard\. What helps is a new commit/m);
  assert.match(run("merge", "1").error, /red on a Mac/);
  change(now => now.statuses = now.statuses.filter(one => one.context !== "Mac"));
  says(head, "error", "No result: the disk was full", { context: "Mac" });
  works("merge", "1");
});

test("a red Mac's part from before trunk was merged in stops the merge until a later commit passed, whatever else is unknown", () => {
  const red = pull(), head = merged(red, trunk({ "b.txt": "b\n" })), ofMac = (at, state, words) => says(at, state, words, { context: "Mac" });
  ofMac(red, "failure", "Failed: process a_guard");
  const before = hub();
  for (const how of [() => {}, () => ofMac(head, "error", "No result: somebody stopped it"), () => edit(one => one.pushedOver = true), () => change(now => now.isSilent = ["graphql"])]) {
    how();
    refuses(new RegExp(`is red on a Mac, because the Mac's part did not pass at ${red.slice(0, 7)}: Failed: process a_guard`));
    write(join(root, "hub.json"), JSON.stringify(before));
  }
  ofMac(head, "success", "Passed the Mac's part: 5 tests");
  works("merge", "1");
});

test("a red Mac's part at any commit of a change stops the merge until a later one passed, whatever came after it", () => {
  const ofMac = (at, state, words) => says(at, state, words, { context: "Mac" }), PASSED = "Passed the Mac's part: 5 tests", onTrunk = trunk({ "b.txt": "b\n" });
  // One of trunk is none of the change.
  ofMac(onTrunk, "failure", "Failed: process of_trunk");
  pull();
  const fresh = hub();
  works("merge", "1");
  write(join(root, "hub.json"), JSON.stringify(fresh));
  const red = pull(), isRed = new RegExp(`^#1 is red on a Mac, because the Mac's part did not pass at ${red.slice(0, 7)}: Failed: process a_guard\\. Only a pass at a later commit takes that back\\. To play it: node scripts/merge\\.mjs mac 1 --at-github, or on a Mac without the last word$`, "m");
  ofMac(red, "failure", "Failed: process a_guard");
  const later = pull({ "c.txt": "c\n" }, { onto: red }), last = pull({}, { onto: later });
  refuses(isRed);
  assert.match(works("status", "1"), new RegExp(`\\n  red on a Mac at ${red.slice(0, 7)}: Failed: process a_guard`));
  // Trunk as the first parent, and the change as the second. Then the same with a part of the change that passed, which has nothing of the red one.
  const beside = commit({ "d.txt": "d\n" }, { onto: "origin/trunk", branch: "beside" });
  ofMac(beside, "success", PASSED);
  for (const [one, other] of [["origin/trunk", last], [beside, last], [last, beside]]) {
    git("checkout", "--quiet", "--detach", one);
    git("merge", "--quiet", "--no-ff", "-m", "Both", other);
    pull({}, { onto: git("rev-parse", "HEAD") });
    refuses(isRed);
  }
  // A pass before it says nothing of it, and one after it does, also with more commits on top.
  pull({}, { onto: last });
  ofMac(git("rev-parse", `${red}^`), "success", PASSED);
  refuses(isRed);
  ofMac(later, "success", PASSED);
  works("merge", "1");
});

test("a red Mac's part that somebody pushed over stops the merge until the last commit passed, and so does one that GitHub cannot show", () => {
  const ofMac = (at, state, words) => says(at, state, words, { context: "Mac" }), PASSED = "Passed the Mac's part: 5 tests", UNKNOWN = /^Somebody took commits out of #1, or GitHub does not answer whether they did, .* a pass at \w{7} does\. To play it: node scripts\/merge\.mjs mac 1 --at-github, or on a Mac without the last word$/m;
  const red = pull(), gone = pull({ "c.txt": "c\n" }, { onto: red }), head = pull({ "a.txt": "again\n" });
  edit(one => one.pushedOver = [gone]);
  const quiet = hub(), back = () => write(join(root, "hub.json"), JSON.stringify(quiet));
  works("merge", "1");
  for (const at of [red, gone]) {
    back();
    ofMac(at, "failure", "Failed: process a_guard");
    refuses(new RegExp(`^#1 is red on a Mac, because the Mac's part did not pass at ${at.slice(0, 7)}: Failed: process a_guard`));
    ofMac(head, "success", PASSED);
    works("merge", "1");
  }
  back();
  ofMac(red, "failure", "Failed: process a_guard");
  ofMac(gone, "success", PASSED);
  works("merge", "1");
  for (const how of [one => one.pushedOver = true, one => one.hasMore = true, one => one.pushedOver = [gone, "f".repeat(40)]]) {
    back();
    edit(how);
    refuses(UNKNOWN);
    ofMac(head, "success", PASSED);
    works("merge", "1");
  }
  back();
  change(now => now.isSilent = ["graphql"]);
  refuses(UNKNOWN);
});

test("nobody's code runs or merges here who may not write here, and nothing of it is fetched, also on a Mac", () => {
  const head = pull(), before = hub(), fetched = join(repo, ".git/FETCH_HEAD"), OTHER = /^#1 comes from .+, so its code neither runs nor merges here\. /, WHO = /^#1 was opened by .+, and GitHub does not say that they may write here, so its code neither runs nor merges here\.$/m;
  macSays(MACS());
  const asked = (how, more = {}) => now => Object.assign(now, more, { pulls: [{ ...now.pulls[0], asked: how }] });
  for (const [how, why] of [
    [asked({ head: { repo: { id: 8, full_name: "stranger/some" } } }), /^#1 comes from stranger\/some, /],
    // Somebody deleted it, or it has the same name.
    [asked({ head: { repo: null } }), /^#1 comes from a repository that GitHub does not name, /],
    [asked({ head: { repo: { id: 8, full_name: "somebody/some" } } }), OTHER],
    [asked({ head: { repo: {} }, base: { repo: {} } }), OTHER],
    [asked({ base: { repo: null } }), OTHER],
    [asked({ user: { login: "stranger" } }), WHO],
    [asked({ user: { login: "reader" } }, { may: { reader: "read" } }), WHO],
    [asked({ user: null }), /^#1 was opened by somebody whom GitHub does not name, /],
    [now => now.isSilent = ["/collaborators/"], WHO],
    [now => now.isSilent = ["/pulls/"], /^#1 is not known: GitHub does not say what it is\.$/m],
    [asked({ state: null }), /^#1 is not known: /],
    [asked({ head: { sha: null } }), /^GitHub does not say which commit #1 is at\.$/m],
  ]) {
    change(how);
    for (const what of ["mac", "merge"]) {
      rmSync(fetched, { force: true });
      refuses(why, what, "1");
      assert(!existsSync(fetched), `${what} fetched it all the same`);
    }
    write(join(root, "hub.json"), JSON.stringify(before));
  }
  edit(one => one.state = "MERGED");
  assert.match(run("mac", "1").error, /^#1 is not open\.$/m);
  assert.deepEqual([ofMac(head), existsSync(join(root, "asked"))], [[], false], "nothing ran, and nothing says so");
  // Whoever may do more than write may do this too.
  edit(one => one.state = "OPEN");
  change(now => now.may.somebody = "admin");
  works("mac", "1");
  works("merge", "1");
});

test("a Mac also runs an older state of main and says so exactly there, and no commit that main never was at, also on a Mac", () => {
  const old = trunk({ "a.txt": "a\n" }), inner = commit({ "b.txt": "b\n" }, { onto: old, branch: "part" }), end = commit({ "b.txt": "c\n" }, { onto: inner, branch: "part" });
  git("checkout", "--quiet", "--detach", old);
  git("merge", "--quiet", "--no-ff", "-m", "Merge", end);
  git("push", "--quiet", "origin", "HEAD:refs/heads/trunk");
  const merged = git("rev-parse", "HEAD"), head = pull({ "d.txt": "d\n" }, { onto: merged }), fetched = join(repo, ".git/FETCH_HEAD");
  // A copy that does not know yet what came since.
  const forget = () => git("update-ref", "refs/remotes/origin/trunk", old);
  forget();
  macSays(MACS());
  const before = hub().statuses;
  for (const never of [inner, end, head, "0".repeat(40), "1".repeat(40)]) {
    rmSync(fetched, { force: true });
    assert.match(run("mac", never).error, new RegExp(`^trunk was never at ${never.slice(0, 7)}, so a Mac does not run it\\.`, "m"));
    assert.doesNotMatch(existsSync(fetched) ? readFileSync(fetched, "utf8") : "", new RegExp(never), "it is not even fetched");
  }
  assert.match(run("mac", old.slice(0, 39)).error, /^Name the number of a pull request, trunk, or the whole ID of a commit of trunk\.$/m);
  assert.deepEqual([hub().statuses, existsSync(join(root, "asked"))], [before, false], "nothing ran, and nothing says so");
  assert.match(works("mac", old), new RegExp(`^trunk was at ${old.slice(0, 7)}\\. [^]*^Passed the Mac's part: 5 tests`, "m"));
  assert.equal(execFileSync("git", ["rev-parse", "HEAD"], { cwd: join(home, ".cache/orchard/mac"), env: env(), encoding: "utf8" }).trim(), old);
  assert.deepEqual([old, merged, head].map(at => ofMac(at).length), [2, 0, 0], "only this commit says what ran there");
  forget();
  assert.match(works("mac", merged), /^trunk was at /);
  // The same rule as for any other: one that is red stays red.
  says(old, "failure", "Failed: process a_guard", { context: "Mac" });
  assert.match(run("mac", old).error, /^The Mac's part of \w{7} is red\. Failed: process a_guard$/m);
});

test("no tag and no branch can stand in for what GitHub has as trunk, also on a Mac", () => {
  const begin = git("rev-parse", "origin/trunk"), head = pull(DATA), last = trunk({ "b.txt": "b\n" });
  macSays(MACS());
  // Git takes both before the short name of what GitHub has, and brings such a tag along once it has its commit.
  for (const [make, take] of [[["push", "--quiet", "origin", `${head}:refs/tags/origin/trunk`], ["push", "--quiet", "origin", ":refs/tags/origin/trunk"]], [["update-ref", "refs/heads/origin/trunk", head], ["update-ref", "-d", "refs/heads/origin/trunk"]]]) {
    git(...make);
    git("update-ref", "refs/remotes/origin/trunk", begin);
    // With the change itself as trunk nothing of it would be new, so nothing would be strict.
    refuses(/^#1 is strict, and its check did not run all that guards data\./);
    assert.match(run("mac", head).error, /^trunk was never at /m);
    assert.match(works("status"), /^ {2}strict: data$/m);
    assert.equal(git("rev-parse", "refs/remotes/origin/trunk"), last);
    if (make[0] === "push") assert.equal(git("rev-parse", "refs/tags/origin/trunk"), head, "the tag came along");
    git(...take);
    spawnSync("git", ["tag", "-d", "origin/trunk"], { cwd: repo, env: env() });
  }
  assert.equal(existsSync(join(root, "asked")), false, "nothing ran");
  // `ls-remote` also names a branch that only ends like the one it was asked for, and this one comes first.
  git("push", "--quiet", "origin", `${head}:refs/heads/a/refs/heads/trunk`, `${head}:refs/heads/a/refs/heads/gone`);
  assert.match(works("mac", "trunk"), new RegExp(`^trunk is at ${last.slice(0, 7)}\\.`, "m"));
  assert.deepEqual([head, last].map(at => ofMac(at).length), [0, 2]);
  edit(one => one.headRefName = "gone");
  refuses(/^gone has moved on from /);
});

test("the commit that runs or merges is the one that GitHub named with its origin, also on a Mac", () => {
  const head = pull(), other = git("rev-parse", "origin/trunk");
  macSays(MACS());
  edit(one => one.asked = { head: { sha: other } });
  refuses(/^part has moved on from /);
  works("mac", "1");
  assert.deepEqual([ofMac(head).length, ofMac(other).length], [0, 2]);
});

test("a check gets only what it needs of the environment, so nothing with which it could be somebody, also on a Mac", () => {
  pull();
  macSays(MACS(), `/usr/bin/env > "${root}/env"`);
  const secret = Object.fromEntries(["GH_TOKEN", "GITHUB_TOKEN", "GH_ENTERPRISE_TOKEN", "MISE_GITHUB_TOKEN", "NPM_TOKEN", "SSH_AUTH_SOCK", "CLAUDE_CODE_MESSAGING_TOKEN", "ORCHARD_HOST", "SOMETHING_NEW"].map(name => [name, "secret"]));
  const kept = { USER: "somebody", TMPDIR: root, CARGO_HOME: "/its/cargo", RUST_TEST_THREADS: "2" };
  const { status, stderr } = spawnSync(process.execPath, [...AS_A_MAC, "scripts/merge.mjs", "mac", "1"], { cwd: repo, env: { ...env(), ...secret, ...kept }, encoding: "utf8" });
  assert.equal(status, 0, stderr);
  const got = Object.fromEntries(readFileSync(join(root, "env"), "utf8").trim().split("\n").map(line => [line.slice(0, line.indexOf("=")), line.slice(line.indexOf("=") + 1)]));
  assert.deepEqual(Object.keys(secret).filter(name => name in got), []);
  assert(!Object.values(got).includes("secret"));
  assert.deepEqual(Object.fromEntries(Object.keys(kept).map(name => [name, got[name]])), kept);
  assert.deepEqual([got.HOME, got.CARGO_TARGET_DIR], [home, join(home, ".cache/orchard/mac/target")]);
});

test("a Mac's part that somebody stops has no result, also on a Mac", async () => {
  const head = pull();
  macSays(MACS(), `echo begun > "${root}/begun"; sleep 30`);
  const child = spawn(process.execPath, [...AS_A_MAC, "scripts/merge.mjs", "mac", "1"], { cwd: repo, env: env(), stdio: "ignore" }), ends = new Promise(done => child.on("close", done));
  while (!existsSync(join(root, "begun"))) await new Promise(done => setTimeout(done, 20));
  child.kill("SIGTERM");
  assert.equal(await ends, 1);
  assert.equal(ofMac(head)[0], "error No result: somebody stopped it");
});

test("neither temporary repository leaves Git maintenance to race cleanup, also on a Mac", () => {
  for (const folder of [repo, join(root, "origin")]) {
    assert.equal(git("-C", folder, "config", "--bool", "--default", "true", "maintenance.auto"), "false", folder);
  }
});

test("each test here that plays the Mac's part runs on a Mac too", () => {
  const all = readFileSync(fileURLToPath(import.meta.url), "utf8").split(/^(?=test\()/m).slice(1).filter(text => /["]mac["]/.test(text.replace(/^test\(".*?", /, "")));
  const without = all.map(text => /^test\("(.*?)", /.exec(text)[1]).filter(name => !ALSO_ON_A_MAC.test(name));
  assert(all.length > 5);
  assert.deepEqual(without, ["only a Mac runs that part"], "and that one is only for Linux");
});

test("only a Mac runs that part", { skip: process.platform === "darwin" && "This is one" }, () => {
  const { status, stderr } = spawnSync(process.execPath, ["scripts/merge.mjs", "mac", "1"], { cwd: repo, env: env(), encoding: "utf8" });
  assert.deepEqual([status, stderr], [1, "Only a Mac can run the Mac's part. With --at-github one of GitHub's does.\n"]);
});

/** From a computer that is no Mac, unless this is one. */
function atGitHub(...args) {
  const { status, stdout, stderr } = spawnSync(process.execPath, ["scripts/merge.mjs", "mac", ...args, "--at-github"], { cwd: repo, env: env(), encoding: "utf8" });
  return { code: status, out: stdout, error: stderr };
}
test("GitHub's Macs are asked for exactly the last commit, once, and only for what may run here, also on a Mac", () => {
  const head = pull(), titles = () => hub().runs.map(one => one.display_title), clean = hub();
  assert.match(atGitHub("1").out, new RegExp(`^GitHub's Macs play ${head.slice(0, 7)}: https://example\\.test/actions/runs/100\\n.*node scripts/wait\\.mjs run 100$`, "m"));
  assert.deepEqual([titles(), ofMac(head)], [[`The Mac's part of ${head}`], ["pending The Mac's part runs on GitHub's Macs, or waits for one"]]);
  assert.equal(existsSync(join(home, ".cache/orchard/mac")), false, "nothing of it is brought here");
  assert.match(atGitHub("1").error, /^GitHub's Macs already play \w{7}: https:\/\/example\.test\/actions\/runs\/100$/m);
  // One that ended is no reason to wait, and neither is one of another commit.
  change(now => now.runs[0].status = "completed");
  assert.equal(atGitHub("1").code, 0);
  const now = trunk({ "b.txt": "b\n" });
  assert.equal(atGitHub("trunk").code, 0);
  assert.equal(titles().at(-1), `The Mac's part of ${now}`);
  assert.equal(atGitHub(now).code, 1, "it plays already");
  // A red one stays red here too.
  write(join(root, "hub.json"), JSON.stringify(clean));
  says(head, "failure", "Failed: process a_guard, on GitHub's Macs", { context: "Mac" });
  assert.match(atGitHub("1").error, /^The Mac's part of \w{7} is red\. Failed: process a_guard, on GitHub's Macs\nWhat helps is a new commit/m);
  write(join(root, "hub.json"), JSON.stringify(clean));
  assert.match(atGitHub(head).error, /^trunk was never at /m);
  edit(one => one.asked = { head: { repo: { id: 8, full_name: "stranger/some" } } });
  assert.match(atGitHub("1").error, /^#1 comes from stranger\/some, /m);
  assert.match(run("mac", "1", "--somewhere").error, /^After the number, .* only --at-github can stand\.$/m);
  assert.match(run("mac", "1", "--at-github", "2").error, /^After the number, /m);
  assert.deepEqual([titles(), ofMac(head)], [[], []], "nobody was asked");
});

test("a yes of GitHub's Macs counts only if mac.yml of trunk said it of this very commit, and a red one whoever said it, also on a Mac", () => {
  const runs = "crates/host/src/orchard/runs.rs", check = STRICT.replace("data", "start"), SAYS = "Passed the Mac's part: 5 tests, 1 skipped, in 12 min, on GitHub's Macs";
  const old = git("rev-parse", "origin/trunk"), other = commit({ "x.txt": "x\n" }, { onto: old, branch: "other" }), head = pull({ [runs]: "// a\nfn a() {}\n" }, { check, isRead: false });
  review(head, { kind: "Strict review", strict: "Strict: start" });
  const ofGitHub = { context: "Mac", creator: { login: "github-actions[bot]", type: "Bot" }, target_url: "https://github.com/a/b/actions/runs/100" };
  const good = { id: 100, status: "completed", conclusion: "success", path: ".github/workflows/mac.yml", event: "workflow_dispatch", head_branch: "trunk", head_sha: old, display_title: `The Mac's part of ${head}`, jobs: [{ name: "rust:1/3", conclusion: "success" }, { name: "Result", conclusion: "success" }] }, clean = hub();
  const NOT = /the Mac's part did not pass at \w{7}: No result: GitHub does not show that \.github\/workflows\/mac\.yml of trunk said "Passed the Mac's part: .*", or its run has not ended yet\./;
  for (const [name, its, more] of [
    ["the workflow of a branch", { path: ".github/workflows/github.yml" }], ["a run of the same file in a branch", { head_branch: "part" }], ["one that a push began", { event: "push" }],
    ["one of another commit", { display_title: `The Mac's part of ${other}` }], ["one that did not end well", { conclusion: "failure" }], ["one that still runs", { conclusion: null, status: "in_progress" }],
    ["a file that trunk never had, under its name", { head_sha: other }], ["a run that GitHub does not know", { id: 101 }], ["no run at all", {}, { target_url: null }], ["an address that is none", {}, { target_url: "https://github.com/a/b/actions/runs/100/x" }],
    ["one that joined nothing, as after a tag with the name of trunk", { jobs: good.jobs.map(one => ({ ...one, conclusion: "skipped" })) }], ["one without the job that joins", { jobs: good.jobs.slice(0, 1) }], ["one whose jobs GitHub does not name", { jobs: null }],
    ["somebody whom GitHub does not name", { conclusion: "failure" }, { creator: null }],
  ]) {
    write(join(root, "hub.json"), JSON.stringify(clean));
    change(now => now.runs = [{ ...good, ...its }]);
    says(head, "success", SAYS, { ...ofGitHub, ...more });
    refuses(NOT);
    assert(!name || hub().pulls[0].state === "OPEN", name);
  }
  // A silent GitHub is a no.
  write(join(root, "hub.json"), JSON.stringify(clean));
  change(now => Object.assign(now, { runs: [good], isSilent: ["/actions/runs/"] }));
  says(head, "success", SAYS, ofGitHub);
  refuses(NOT);
  change(now => delete now.isSilent);
  const before = hub();
  assert(readFileSync(new URL("../.github/workflows/mac.yml", import.meta.url), "utf8").includes("\n    name: Result\n"));
  // Nobody has to prove a no.
  says(head, "failure", "Failed: process a_guard, on GitHub's Macs", { ...ofGitHub, target_url: null, minutes: 5 });
  refuses(/^#1 is red on a Mac, because the Mac's part did not pass at \w{7}: Failed: process a_guard, on GitHub's Macs\./m);
  // A no that a later answer lacks was still said.
  change(now => now.forgets = true);
  const forgets = hub();
  assert.match(works("status", "1"), /^ {2}red on a Mac at /m);
  write(join(root, "hub.json"), JSON.stringify(forgets));
  refuses(/^#1 is red on a Mac, because the Mac's part did not pass at \w{7}: Failed: process a_guard, on GitHub's Macs\./m);
  write(join(root, "hub.json"), JSON.stringify(before));
  assert.match(works("status", "1"), new RegExp(`^ {2}on a Mac at ${head.slice(0, 7)}: Passed the Mac's part: 5 tests, 1 skipped, in 12 min, on GitHub's Macs$`, "m"));
  assert.match(works("merge", "1"), /^The Mac's part: Passed the Mac's part: 5 tests, 1 skipped, in 12 min, on GitHub's Macs$/m);
});

test("a yes of GitHub's Macs also counts at an older commit of a change and at trunk, by the run of that commit, also on a Mac", () => {
  const runs = "crates/host/src/orchard/runs.rs", check = STRICT.replace("data", "start"), first = git("rev-parse", "origin/trunk"), byGitHub = (at, of = at) => {
    change(now => now.runs = [{ id: 100, status: "completed", conclusion: "success", path: ".github/workflows/mac.yml", event: "workflow_dispatch", head_branch: "trunk", head_sha: first, display_title: `The Mac's part of ${of}`, jobs: [{ name: "Result", conclusion: "success" }] }]);
    says(at, "success", "Passed the Mac's part: 5 tests, 1 skipped, in 12 min, on GitHub's Macs", { context: "Mac", creator: { type: "Bot" }, target_url: "https://github.com/a/b/actions/runs/100" });
  };
  // Trunk was red on a Mac, and only its own later yes ends that.
  const second = trunk({ "b.txt": "b\n" }), isRed = new RegExp(`^trunk IS RED ON A MAC since ${first.slice(0, 7)} or before: Failed: process a_guard$`, "m"), newest = () => /passed everything, also the Mac's part: (\w+)/.exec(works("status"))?.[1];
  says(first, "failure", "Failed: process a_guard", { context: "Mac" });
  says(second, "success", "Passed the whole: 5 tests");
  const before = hub();
  byGitHub(second, first);
  assert.equal(newest(), undefined);
  assert.match(works("status"), isRed);
  write(join(root, "hub.json"), JSON.stringify(before));
  byGitHub(second);
  assert.equal(newest(), second);
  assert.doesNotMatch(works("status"), isRed);
  const ran = pull({ [runs]: "// a\nfn a() {}\n" }, { onto: first, check, isRead: false }), last = merged(ran, second, undefined, check);
  review(last, { kind: "Strict review", strict: "Strict: start" });
  byGitHub(ran, last);
  refuses(/the Mac's part did not pass at \w{7}: No result: GitHub does not show that/);
  byGitHub(ran);
  assert.match(works("merge", "1"), new RegExp(`The Mac's part passed at ${ran.slice(0, 7)}, and only trunk came after that\\.`));
});

test("what GitHub's check of trunk left there gets its issue", () => {
  const at = trunk({ "b.txt": "b\n" }), one = { commit: at, file: "journeys/go-back.rs", name: "goes back", step: "Rust: the tests", is: "held", why: "it is a safety test", tries: { of: 9, passed: 9 }, load: { then: 31, again: 9 }, first: "it broke", said: "it broke\nand more" };
  assert.match(works("chance", "trunk"), /^No test failed by chance at \w{7}\.$/m);
  change(now => now.checks.push({ sha: at, output: { text: `What it reads:\n\n<!-- again ${JSON.stringify([one])} -->` } }));
  assert.match(works("chance", at), /^journeys\/go-back\.rs › goes back: https:\/\/example\.test\/issues\/100$/m);
  assert.match(hub().issues[0].title, /^Fails by chance: journeys\/go-back\.rs/);
  // The other one that runs the whole found something else at the same commit.
  const two = trunk({ "c.txt": "c\n" }), left = ["reads", "focus"].map(name => ({ sha: two, output: { text: `What it reads:\n\n<!-- again ${JSON.stringify([{ ...one, commit: two, file: `web/tests/browser/${name}.spec.ts` }])} -->` } }));
  change(now => now.checks.push(...left));
  assert.deepEqual(works("chance", two).match(/\w+(?=\.spec\.ts › goes back: https)/g), ["reads", "focus"]);
  assert.match(run("chance", "abc").error, /^Name the whole ID/);
  assert.match(run().error, /^Usage: /);
});

test("it asks GitHub over HTTPS, also in a copy that was made over SSH, also on a Mac", () => {
  for (const url of ["git@github.com:somebody/some.git", "ssh://git@github.com/somebody/some.git"]) {
    git("config", "remote.origin.url", url);
    // Nobody listens there, so nothing leaves this computer.
    git("config", "http.proxy", "http://127.0.0.1:9");
    git("config", "core.sshCommand", `touch "${root}/ssh"; false`);
    assert.match(run("chance", "trunk").error, /https:\/\/github\.com\/somebody\/some\.git/);
    assert(!existsSync(join(root, "ssh")));
  }
});

function groupOf(head, base = git("rev-parse", "origin/trunk"), tree = git("merge-tree", "--write-tree", base, head)) {
  const commit = git("commit-tree", tree, "-p", base, "-p", head, "-m", "Queue");
  git("push", "--quiet", "origin", `${commit}:refs/heads/temporary-${commit}`);
  change(now => now.queue = [{ id: "one", position: 1, baseCommit: { oid: base }, headCommit: { oid: commit }, state: "QUEUED", pullRequest: { number: 1, headRefOid: head } }]);
  return { base_ref: "refs/heads/trunk", base_sha: base, head_sha: commit, head_ref: `refs/heads/gh-readonly-queue/trunk/pr-1-${base}` };
}
const queueRun = "https://example.test/somebody/some/actions/runs/8";
function gate(when, group, jobs = {}, mode = "") {
  const event = join(root, "event"), output = join(root, "output");
  write(event, JSON.stringify(when === "admit" ? { pull_request: group } : { merge_group: group }));
  write(output, "");
  const { status, stdout, stderr } = spawnSync(process.execPath, ["scripts/merge.mjs", "gate", when], { cwd: repo, encoding: "utf8",
    env: { ...env(), MODE: mode, GITHUB_SHA: group.head_sha, GITHUB_REPOSITORY: "somebody/some", GITHUB_RUN_ID: "8", GITHUB_SERVER_URL: "https://example.test", GITHUB_EVENT_PATH: event, GITHUB_OUTPUT: output, JOBS: JSON.stringify(jobs) } });
  return { status, said: stdout + stderr, output: readFileSync(output, "utf8") };
}
const encoded = failures => Buffer.from(JSON.stringify(failures)).toString("base64");
function chainOf() {
  const { queue } = hub();
  return JSON.stringify({ judge: queue[0].baseCommit.oid, links: queue.map(one => ({ id: one.id, number: one.pullRequest.number, head: one.pullRequest.headRefOid, commit: one.headCommit.oid, base: one.baseCommit.oid })) });
}
const outputs = mac => `mac=${mac}\ndivision=group\njudge=${hub().queue[0].baseCommit.oid}\nparent=${hub().queue.at(-1).baseCommit.oid}\nchain=${chainOf()}\n`;
const passed = (commit, failures = [], chain = chainOf()) => ({
  review: { result: "success", outputs: { mac: "no", chain } },
  linux: { result: "success", outputs: { state: "success", commit, passed: "500", guarded: "data,rights,start", failures: encoded(failures) } },
  retry: { result: "skipped", outputs: {} }, mac: { result: "skipped", outputs: {} }, second: { result: "skipped", outputs: {} },
});

test("queue admission and both reads of the group enforce the review, origin and current head before a run", () => {
  const head = pull(DATA, { check: "" }), group = groupOf(head), admission = { number: 1, head: { sha: head } };
  assert.equal(gate("admit", admission).status, 0, "labels have no effect before activation");
  change(now => now.rules = [queueRule, requiredGate]);
  assert.match(gate("admit", admission).said, /no strict review/);
  assert.match(gate("before", group).said, /no strict review/);
  review(head, { kind: "Strict review" });
  assert.equal(gate("admit", admission).status, 0);
  assert.match(gate("admit", { ...admission, head: { sha: group.base_sha } }).said, /moved/);
  assert.equal(gate("before", group).output, outputs("no"));
  assert.match(works("status"), /Queue: #1 \(QUEUED\)/);
  const before = hub();
  for (const [how, why] of [
    [one => one.asked = { head: { repo: { id: 9 } } }, /comes from/],
    [one => one.asked = { user: { login: "outsider" } }, /may write/],
    [one => one.reviews.push({ authorAssociation: "MEMBER", author: { login: "me" }, state: "CHANGES_REQUESTED", body: "" }), /asked for changes/],
    [one => one.comments.push({ authorAssociation: "OWNER", body: "Please wait." }), /may say no/],
    [one => one.isDraft = true, /draft/],
  ]) {
    edit(how);
    for (const when of ["before", "after"]) assert.match(gate(when, group, passed(group.head_sha)).said, why);
    write(join(root, "hub.json"), JSON.stringify(before));
  }
  review(head, { kind: "Strict review", found: "one thing open" });
  assert.match(gate("after", group, passed(group.head_sha)).said, /one thing open/);
  assert.deepEqual(hub().statuses, []);
});

test("queue checks exactly the merge tree and refuses a second change, an older base or a different branch, also on a Mac", () => {
  const head = pull(), base = trunk({ "b.txt": "new\n" }), group = groupOf(head);
  const ok = gate("before", group);
  assert.equal(ok.status, 0, ok.said);
  const wrong = groupOf(head, base, git("rev-parse", `${head}^{tree}`));
  assert.match(gate("before", wrong).said, /not exactly/);
  for (const how of [{ base_ref: "refs/heads/other" }, { head_ref: "refs/heads/gh-readonly-queue/trunk/pr-2-x" }, { head_sha: head }]) assert.equal(gate("before", { ...group, ...how }).status, 1);
  change(now => now.queue = []);
  assert.match(gate("before", group).said, /in the queue/);
  groupOf(head);
  trunk({ "c.txt": "newer\n" });
  assert.match(gate("after", group, passed(group.head_sha)).said, /trunk moved/);
  assert.equal(hub().statuses.some(one => one.context === "Linux at GitHub"), false);
});

test("queue requires all guards, an explicit pass on the group and a Mac for start, also on a Mac", () => {
  const head = pull(DATA, { check: "" }), group = groupOf(head), commit = group.head_sha;
  review(head, { kind: "Strict review", strict: "Strict: start" });
  assert.equal(gate("before", group).output, outputs("yes"));
  const jobs = passed(commit);
  jobs.review.outputs.mac = "yes";
  jobs.mac = structuredClone(jobs.linux);
  assert.match(gate("after", group, jobs).said, /Mac's part did not pass/);
  says(commit, "success", "Passed the Mac's part: 5 tests", { context: "Mac", target_url: queueRun, creator: { type: "Bot" } });
  for (const how of [one => one.review.result = "skipped", one => one.linux.result = "cancelled", one => one.linux.outputs.passed = "0", one => one.linux.outputs.guarded = "data", one => one.linux.outputs.commit = head,
    one => one.mac.outputs.commit = head, one => one.mac.outputs.state = "error", one => one.linux.outputs = {}, one => one.linux.outputs.state = "failure"]) {
    const wrong = structuredClone(jobs);
    how(wrong);
    assert.equal(gate("after", group, wrong).status, 1, String(how));
  }
  assert.equal(hub().statuses.length, 1);
  jobs.retry = structuredClone(jobs.linux);
  jobs.linux.outputs.state = "failure";
  assert.equal(gate("after", group, jobs).status, 1, "no retry erases a failure");
  jobs.linux.outputs.state = "error";
  const yes = gate("after", group, jobs);
  assert.equal(yes.status, 0, yes.said);
  assert.deepEqual(hub().statuses.map(one => one.context), ["Mac"], "only a push can give the whole result");
  says(commit, "failure", "Failed: a_guard", { context: "Mac" });
  assert.match(gate("after", group, jobs).said, /Failed: a_guard/);
  assert.match(gate("before", group).said, /red on a Mac/);
});

test("the live queue pins the jobs at both reads and leaves the whole status for main", () => {
  const head = pull({ "docs/read.md": "An example.\n" }), group = groupOf(head);
  for (const dir of ["web/tests/browser", "artifact-types"]) mkdirSync(join(repo, dir), { recursive: true });
  const before = gate("before", group, {}, "affected");
  assert.equal(before.status, 0, before.said);
  const jobs = passed(group.head_sha);
  Object.assign(jobs.review.outputs, Object.fromEntries(before.output.trim().split("\n").map(line => line.split(/=(.*)/))));
  assert.equal(jobs.review.outputs.selection, "lint,small");
  assert.equal(gate("after", group, jobs, "affected").status, 1);
  jobs.linux.outputs.selection = "lint,small";
  const yes = gate("after", group, jobs, "affected");
  assert.equal(yes.status, 0, yes.said);
  assert(!hub().statuses.some(one => one.context === "Linux at GitHub"));
  assert.match(gate("before", group, {}, "full").output, /selection=all/);
  assert.equal(gate("after", group, jobs, "full").status, 1);
  jobs.review.outputs.selection = "all";
  assert.equal(gate("after", group, jobs, "affected").status, 1);
});

test("queue records the first twenty passes for the keeper and stops at an open issue", () => {
  const head = pull(), group = groupOf(head), commit = group.head_sha;
  const one = { commit, file: "journeys/go-back.rs", name: "goes back", step: "Rust: the tests", is: "held", tries: { of: 20, passed: 20 }, load: { then: 3, again: 2 }, said: "first" };
  for (const wrong of [{ commit: head }, { tries: { of: 20, passed: 19 } }, { tries: { of: 5, passed: 5 } }, { is: "real" }]) assert.equal(gate("after", group, passed(commit, [{ ...one, ...wrong }])).status, 1);
  assert.deepEqual(hub().checks, []);
  const first = gate("after", group, passed(commit, [one]));
  assert.equal(first.status, 0, first.said);
  assert.equal(hub().issues.length, 0);
  assert.match(works("chance", commit), /goes back/);
  assert.match(gate("after", group, passed(commit, [one])).said, /failed again. See #100/);
});

const queueRule = { type: "merge_queue", parameters: { grouping_strategy: "ALLGREEN", merge_method: "MERGE", max_entries_to_merge: 1 } }, requiredGate = { type: "required_status_checks", parameters: { required_status_checks: [{ context: "Orchard queue", integration_id: 15368 }] } };
const publishMerge = commit => git("push", "--quiet", "origin", commit + ":refs/pull/1/merge");

function two(first = { "a.txt": "a" }, second = { "b.txt": "b" }, bad = "") {
  const base = trunk({ ".github/workflows/queue.yml": "name: Queue\n", "crates/store/src/lib.rs": "pub const VERSION: i64 = 1; // First\n", "crates/store/src/schema.sql": "", "crates/store/src/host.sql": "" });
  const a = pull(first, { isRead: false }), b = commit(second, { onto: base, branch: "second" });
  review(a, { kind: "Strict review", strict: "Strict: data, rights" });
  const parent = groupOf(a, base, bad === "first" ? git("rev-parse", base + "^{tree}") : undefined), [one] = hub().queue;
  const group = groupOf(b, parent.head_sha, bad === "second" ? git("rev-parse", b + "^{tree}") : undefined);
  change(now => {
    const [pull] = now.pulls;
    now.pulls.push({ ...pull, number: 2, headRefName: "second", headRefOid: b, comments: pull.comments.map(comment => ({ ...comment, body: comment.body.replace(a, b) })) });
    now.rules = [queueRule, requiredGate];
    Object.assign(now.queue[0], { id: "two", position: 2, pullRequest: { number: 2, headRefOid: b } });
    now.queue.unshift(one);
  });
  group.head_ref = group.head_ref.replace("pr-1-", "pr-2-");
  return { group, parent, a, b };
}

test("two groups can be requested separately, and the last job accepts a live parent or that same commit on trunk", () => {
  const { group, parent, a, b } = two();
  publishMerge(parent.head_sha);
  const tree = git("merge-tree", "--write-tree", parent.base_sha, b);
  git("push", "--quiet", "origin", git("commit-tree", tree, "-p", parent.base_sha, "-p", b, "-m", "Test") + ":refs/pull/2/merge");
  works("queue", "1");
  assert.equal(hub().auto.at(-1), a);
  edit(one => one.autoMergeRequest = {});
  works("queue", "2");
  assert.equal(hub().auto.at(-1), b);
  const before = gate("before", group), jobs = passed(group.head_sha);
  assert.equal(before.status, 0, before.said);
  assert.equal(before.output, outputs("no"), before.said);
  assert.equal(gate("before", { ...group, base_sha: parent.base_sha }).status, 0);
  const live = gate("after", group, jobs);
  assert.equal(live.status, 0, live.said);
  change(now => {
    now.queue.shift();
    now.queue[0].position = 1;
    now.pulls[0].state = "MERGED";
  });
  assert.match(gate("after", group, jobs).said, /queue changed/);
  git("push", "--quiet", "origin", parent.head_sha + ":refs/heads/trunk");
  change(now => {
    now.stale = [[{ id: "one", position: 1, state: "MERGEABLE", baseCommit: { oid: parent.base_sha }, headCommit: { oid: parent.head_sha }, pullRequest: { number: 1, headRefOid: a } }, { ...now.queue[0], position: 2 }]];
    now.queue[0].baseCommit.oid = parent.base_sha;
  });
  const landed = gate("after", group, jobs);
  assert.equal(landed.status, 0, landed.said);
  trunk({ "other": "different" }, parent.head_sha);
  assert.match(gate("after", group, jobs).said, /trunk moved/);
});

test("a reviewer requirement survives the earlier group landing during the check", () => {
  const { group, parent } = two({ "docs/one.md": "one" }, { "docs/two.md": "two" });
  change(now => now.pulls[1].comments[0].body = now.pulls[1].comments[0].body.replace("data, rights", "data"));
  for (const dir of ["web/tests/browser", "artifact-types"]) mkdirSync(join(repo, dir), { recursive: true });
  const before = gate("before", group, {}, "affected"), jobs = passed(group.head_sha);
  assert.equal(before.status, 0, before.said);
  Object.assign(jobs.review.outputs, Object.fromEntries(before.output.trim().split("\n").map(line => line.split(/=(.*)/))));
  jobs.linux.outputs.selection = jobs.review.outputs.selection;
  jobs.linux.outputs.guarded = "data";
  const after = () => gate("after", group, jobs, "affected");
  assert.match(after().said, /every required guard/);
  change(now => {
    now.queue.shift();
    now.queue[0].position = 1;
    now.pulls[0].state = "MERGED";
  });
  git("push", "--quiet", "origin", parent.head_sha + ":refs/heads/trunk");
  assert.match(after().said, /every required guard/);
  jobs.linux.outputs.guarded = "data,rights";
  const passedBoth = after();
  assert.equal(passedBoth.status, 0, passedBoth.said);
});

test("two groups keep a Mac failure on the join until the parent lands", () => {
  const { group, parent, b } = two(), jobs = passed(group.head_sha);
  says(group.head_sha, "failure", "Failed: a_guard", { context: "Mac" });
  const red = () => hub().statuses.some(one => one.sha === b && one.context === "Mac" && one.state === "failure");
  assert.match(gate("after", group, jobs).said, /Failed: a_guard/);
  assert.equal(red(), false);
  change(now => {
    now.queue.shift();
    now.queue[0].position = 1;
    now.pulls[0].state = "MERGED";
  });
  git("push", "--quiet", "origin", parent.head_sha + ":refs/heads/trunk");
  assert.match(gate("after", group, jobs).said, /Failed: a_guard/);
  assert.equal(red(), true);
});

test("two groups need live ordered entries, the same reviews and heads, and a rule that lands one at a time", () => {
  const { group, parent } = two(), jobs = passed(group.head_sha), saved = hub();
  for (const [how, why] of [
    [now => now.queue[0].state = "UNMERGEABLE", /live/],
    [now => now.queue[0].position = 2, /ordered/],
    [now => now.queue[0].pullRequest.headRefOid = parent.base_sha, /head moved/],
    [now => now.queue[1].baseCommit.oid = group.head_sha, /link is missing/],
    [now => now.queue[1].headCommit.oid = parent.head_sha, /another group/],
    [now => now.queue[0].headCommit = null, /live/],
    [now => now.pulls[0].comments = [], /has no/],
    [now => now.pulls[0].reviews.push({ state: "CHANGES_REQUESTED", author: { login: "me" } }), /asked for changes/],
    [now => now.pulls[0].asked = { head: { repo: { id: 9 } } }, /comes from/],
    [now => now.rules[0].parameters.grouping_strategy = "HEADGREEN", /every group green/],
    [now => now.rules[0].parameters.merge_method = "SQUASH", /merge commits/],
    [now => now.rules[0].parameters.max_entries_to_merge = 2, /one landing/],
    [now => now.queue.unshift({ pullRequest: { number: 3 } }), /too many/],
  ]) {
    change(how);
    assert.match(gate("before", group).said, why, String(how));
    assert.equal(gate("after", group, jobs).status, 1, String(how));
    write(join(root, "hub.json"), JSON.stringify(saved));
  }
  change(now => now.queue[0].id = "back");
  assert.match(gate("after", group, jobs).said, /queue changed/);
  assert.deepEqual(hub().statuses, saved.statuses);
});

for (const which of ["first", "second"]) test("two groups reject a wrong tree in the " + which, () => {
  const { group } = two(undefined, undefined, which);
  assert.match(gate("before", group).said, /not exactly/);
});
for (const path of ["scripts/places.mjs", ".github/workflows/github.yml", ".config/mise.toml"]) test("two groups wait for a change of " + path, () => {
  const { group } = two({ [path]: "changed" });
  assert.match(gate("before", group).said, /changes how checks run/);
});
test("two groups check data numbers against each link, including the parent", () => {
  const { group } = two({ "crates/store/src/lib.rs": "pub const VERSION: i64 = 2; // More\n" }, DATA);
  assert.match(gate("before", group).said, /has the number 2 too/);
});
test("two groups keep the evidence about tests that failed by chance", () => {
  const { group, parent } = two(), commit = group.head_sha;
  const one = { commit: parent.head_sha, file: "journeys/go-back.rs", name: "goes back", step: "Rust: the tests", is: "held", tries: { of: 20, passed: 20 }, load: { then: 3, again: 2 }, said: "first" };
  const before = gate("before", parent);
  assert.equal(before.status, 0, before.said);
  const first = gate("after", parent, passed(one.commit, [one], /^chain=(.+)$/m.exec(before.output)[1]));
  assert.equal(first.status, 0, first.said);
  assert.match(gate("after", group, passed(commit, [{ ...one, commit }])).said, /failed in both/);
  works("chance", commit);
  assert.match(gate("after", group, passed(commit)).said, /failed again. See #100/);
});

test("queue notices a stale test merge before adding the label or asking for auto-merge", () => {
  const head = pull(), old = groupOf(head);
  change(now => now.rules = [queueRule, requiredGate]);
  refuses(/no test merge/, "queue", "1");
  publishMerge(old.head_sha);
  trunk({ ".github/workflows/queue.yml": "name: New queue\n" });
  refuses(/lacks the workflows.*Update the branch/, "queue", "1");
  assert.equal(hub().auto, undefined);
  assert.equal(hub().edited, undefined);
  git("push", "--quiet", "origin", ":refs/pull/1/merge");
  publishMerge(groupOf(head).head_sha);
  trunk({ ".github/workflows/github.yml": "name: New checks\n" });
  refuses(/lacks the workflows/, "queue", "1");
  assert.equal(hub().edited, undefined);
  git("push", "--quiet", "origin", ":refs/pull/1/merge");
  publishMerge(groupOf(head).head_sha);
  works("queue", "1");
});

test("queue refuses auto-merge before both rules and pins it to a reviewed head", () => {
  trunk({ ".github/workflows/queue.yml": "name: Queue\n" });
  const head = pull();
  for (const rules of [[], [queueRule], [requiredGate]]) {
    change(now => now.rules = rules);
    refuses(/before auto-merge/, "queue", "1");
  }
  assert.equal(hub().auto, undefined);
  change(now => now.rules = [queueRule, requiredGate]);
  publishMerge(groupOf(head).head_sha);
  works("queue", "1");
  assert.deepEqual(hub().auto, ["pr", "merge", "1", "--auto", "--match-head-commit", head]);
  refuses(/Use queue 1/);
  change(now => now.rules = []);
  edit(one => one.autoMergeRequest = {});
  refuses(/auto-merge before the queue/);
});

test("queue evidence on the commit that landed proves the Mac's part only with both completed jobs, also on a Mac", () => {
  const head = pull(), group = groupOf(head), commit = group.head_sha;
  const jobs = passed(commit);
  jobs.review.outputs.mac = "yes";
  jobs.mac = structuredClone(jobs.linux);
  says(commit, "success", "Passed the Mac's part: 5 tests", { context: "Mac", target_url: queueRun, creator: { type: "Bot" } });
  const ready = gate("after", group, jobs);
  assert.equal(ready.status, 0, ready.said);
  git("push", "--quiet", "origin", `${commit}:refs/heads/trunk`);
  edit(one => one.state = "MERGED");
  const proof = { id: 8, status: "completed", path: ".github/workflows/queue.yml", event: "merge_group", head_sha: commit,
    jobs: ["Group on Mac again / Result", "Orchard queue"].map(name => ({ name, conclusion: "success" })) };
  const newest = () => /passed everything, also the Mac's part: (\w+)/.exec(works("status"))?.[1];
  change(now => now.runs = [proof]);
  assert.equal(newest(), undefined, "the queue cannot stand in for the independent run on main");
  says(commit, "success", "Passed the whole: 5 tests", { context: "Linux at GitHub" });
  for (const bad of [{ head_sha: head }, { event: "pull_request" }, { status: "in_progress" }, { jobs: proof.jobs.slice(1) }, { jobs: proof.jobs.slice(0, 1) }]) {
    change(now => now.runs = [{ ...proof, ...bad }]);
    assert.equal(newest(), undefined);
  }
  change(now => now.runs = [proof]);
  assert.equal(newest(), commit);
});

test("queue repairs require a writer's explanation for this exact reviewed head and every red commit", () => {
  trunk({ ".github/workflows/queue.yml": "name: Queue\n" });
  change(now => now.rules = [queueRule, requiredGate]);
  const before = git("rev-parse", "origin/trunk"), red = trunk({ "bad.txt": "bad\n" });
  says(red, "failure", "Red, and real: Web", { minutes: 90, context: "Linux at GitHub" });
  pull(undefined, { onto: before });
  refuses(/Use queue 1 --repairs/, "merge", "1", "--repairs", "Fix");
  refuses(/queue 1 --repairs/, "queue", "1");
  refuses(/does not contain/, "queue", "1", "--repairs", "Fix");
  const head = pull(undefined, { onto: red }), group = groupOf(head), admission = { number: 1, head: { sha: head } };
  for (const args of [["--repairs", " "], ["--force", "Fix"], ["--repairs", "Fix", "more"]]) refuses(/Name one/, "queue", "1", ...args);
  assert.equal(hub().auto, undefined);
  publishMerge(group.head_sha);
  works("queue", "1", "--repairs", "Restore the missing page.");
  const [body] = hub().said;
  assert.equal(body, `Answer: ${head} repairs trunk at ${red}. Restore the missing page.\n\nNothing open.`);
  const comment = { authorAssociation: "COLLABORATOR", author: { login: "somebody" }, body, createdAt: ago(1) };
  const check = () => [gate("admit", admission), gate("before", group), gate("after", group, passed(group.head_sha))];
  edit(one => one.comments.push(comment));
  for (const bad of [{ author: { login: "stranger" } }, { body: body.replace(head, before) }, { body: body.replace(red, before) }, { body: body.replace("Restore the missing page.", "") }]) {
    edit(one => one.comments[one.comments.length - 1] = { ...comment, ...bad });
    for (const result of check()) assert.match(result.said, /queue 1 --repairs/);
  }
  edit(one => one.comments[one.comments.length - 1] = comment);
  for (const result of check()) assert.equal(result.status, 0, result.said);
});
test("An inline objection, even on the second page, counts and can ask for more guards", () => {
  const head = pull(), line = (body, author_association = "OWNER") => ({ author_association, created_at: ago(1), html_url: "https://example.test/line", body });
  const say = body => edit(one => one.inline = [...Array(100).fill(line("Please wait", "NONE")), line(body)]);
  say("Please wait");
  refuses(/comment that is no review/);
  say(`Review at ${head} by Other: still wrong`);
  refuses(/by Other.*still wrong/);
  say("Strict: data");
  refuses(/did not run all that guards data/);
  assert.match(works("status", "1"), /in https:\/\/example.test\/line counts as data/);
  say("Answer\n\nNothing open.");
  change(now => now.isSilent = ["/comments?"]);
  assert.equal(run("merge", "1").code, 1);
  assert(!isMerged());
  change(now => now.isSilent = []);
  works("merge", "1");
});

test("A yes has to be visible at the very top, and the answer about strictness too", () => {
  const head = pull(undefined, { isRead: false }), yes = `Review at ${head} by Reader: nothing open`, both = yes + "\nStrict: no";
  for (const body of [`<!--\n${both}\n-->`, ` \t${both}`, `-     ${both}`, `1.     ${both}`, `\n<!--\n-->\n${both}`, `> a quote\n${both}`, `${yes}\n<!--\nStrict: no\n-->`, `${yes}\n    Strict: no`]) {
    edit(one => one.comments = [{ authorAssociation: "OWNER", createdAt: ago(1), body }]);
    assert.equal(run("merge", "1").code, 1, body);
    assert(!isMerged());
  }
});

test("Free words after Answer or below a yes can object without any special wording", () => {
  const head = pull(), yes = `Review at ${head} by Other: nothing open\nStrict: no`, comments = hub().pulls[0].comments;
  for (const body of ["Answer: wait for a repair", "Answer\n\nIt loses the first draft.", yes + "\nIt loses the first draft.", yes + "\nNothing open.\nWait.", yes + "\n<!--\nNothing open.\n-->"]) {
    edit(one => one.comments = [...comments, { authorAssociation: "MEMBER", createdAt: ago(1), body }]);
    assert.equal(run("merge", "1").code, 1, body);
    assert(!isMerged());
  }
});
