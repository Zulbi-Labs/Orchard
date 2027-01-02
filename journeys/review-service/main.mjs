// A review service in the folder that `where` names. `all` has its changes in GitHub's words, because the stand-in for `gh` reads it too.
// `reviews.json` has what people and checks said: `checks` and `approvals` by commit, and `comments`. With `stale`, which is a commit, a look answers as it did while that one was the newest, as a service with several copies of its data can. It says when that state was new: one minute for each commit up to it.
// Its repository takes a merge only of the newest commit, once its checks passed and somebody approved exactly that one. Each question is a line in `questions`.
import { createInterface } from "node:readline";
import { execFileSync } from "node:child_process";
import { appendFileSync, readFileSync, renameSync, writeFileSync } from "node:fs";

const folder = readFileSync(new URL("./where", import.meta.url), "utf8");
const say = (line) => process.stdout.write(JSON.stringify(line) + "\n");
const read = (name) => JSON.parse(readFileSync(`${folder}/${name}`, "utf8"));
// The test and `gh` read these files meanwhile, and one that is written in place is empty for a moment.
const write = (name, what) => { writeFileSync(`${folder}/${name}.new`, what); renameSync(`${folder}/${name}.new`, `${folder}/${name}`); };
const lines = createInterface({ input: process.stdin });
const replies = lines[Symbol.asyncIterator]();
const next = async () => JSON.parse((await replies.next()).value);
const asked = await next();
appendFileSync(`${folder}/questions`, JSON.stringify(asked) + "\n");

const place = "github.com/tide/timer";
const link = ({ number }) => `https://${place}/pull/${number}`;
const change = (id) => read("all").find(({ number }) => id === `change-${number}`);

function reading(one, version) {
  const { checks, approvals, comments, stale, conversations, sums, cut, repository } = read("reviews.json");
  const entries = comments.filter(({ about }) => !stale || about === stale);
  // A repair replaces the line it was asked to change. GitHub keeps the
  // conversation and its author, but no longer points at a current line.
  for (const thread of conversations ?? []) {
    const comment = entries.find(({ id }) => id === thread.comments.at(-1));
    if (comment?.where === "quiet.txt:1" && comment.about !== version) {
      const first = (commit) => execFileSync("git", ["--git-dir", repository, "show", `${commit}:quiet.txt`], { encoding: "utf8" }).split("\n")[0];
      if (first(comment.about) !== first(version)) thread.outdated = true;
    }
    if (thread.outdated && thread.request) {
      thread.earlierRequest = thread.request;
      delete thread.request;
    }
  }
  const its = { checks: checks[version] ?? "waiting", approvals: (approvals[version] ?? []).length };
  const state = one.merged_at ? "merged" : one.state;
  const merge = state === "open" && !one.draft && its.checks === "passed" && its.approvals > 0 ? "ready" : "not_allowed_yet";
  const commits = execFileSync("git", ["--git-dir", read("reviews.json").repository, "rev-list", "--count", version], { encoding: "utf8" });
  const changedAt = new Date(Number(commits) * 60_000).toISOString();
  return { title: one.title, link: link(one), place, version, changedAt, fields: { state, draft: one.draft, was_draft: one.was_draft, drafts_again: 0, on_hold: false, held_by: null, against: 0, ...its, merge }, entries, data: { conversations, sums, cut, account: "viewer" } };
}

function act({ artifact, action }) {
  const one = change(artifact.id), now = reading(one, one.head.sha);
  if (artifact.version !== now.version) return { refused: "It has another commit now." };
  if (action === "answer") return { did: { says: "Answered.", entry: "line-77" } };
  if (action === "make_ready") write("all", JSON.stringify([{ ...one, draft: false }]));
  if (action === "merge") {
    if (now.fields.merge !== "ready") return { refused: "The repository does not allow that yet." };
    execFileSync("git", ["--git-dir", read("reviews.json").repository, "update-ref", "refs/heads/main", now.version]);
    write("all", JSON.stringify([{ ...one, state: "closed", merged_at: "2026-01-01T00:00:00Z", merge_commit_sha: now.version }]));
  }
  return { did: { says: "It is done.", version: now.version } };
}

function create({ commit, input }) {
  const repo = { full_name: "tide/timer" }, number = read("all").length + 7;
  const one = { number, title: input.title, body: input.text, user: { login: "kim" }, draft: input.draft, was_draft: input.draft, state: "open", merged_at: null, head: { sha: commit.id, repo }, base: { ref: commit.base, repo } };
  write("all", JSON.stringify([one, ...read("all")]));
  return { did: { says: "It is open.", made: { id: `change-${number}`, title: one.title, link: link(one), place } } };
}

if (asked.question === "find") {
  const one = read("all").find((each) => link(each) === asked.text);
  say(one ? { found: { id: `change-${one.number}`, title: one.title, link: link(one), place } } : { not_mine: "No change has this address." });
} else if (asked.question === "look") {
  const { unavailable, stale } = read("reviews.json");
  for (const { id } of asked.artifacts) {
    say(unavailable ? { id, unknown: "Try again later." } : { id, reading: reading(change(id), stale ?? change(id).head.sha) });
  }
} else if (asked.question === "act") {
  say({ mayI: true });
  say((await next()).yes ? act(asked) : { refused: "Orchard said no." });
} else if (asked.question === "create") say(create(asked));
say({ done: true });
lines.close();
