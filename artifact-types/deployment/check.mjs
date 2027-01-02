// Guards leaves, rights: no token shows, and an older commit turns a yes into a no
// Asks the program about a small GitHub. `orchard check-artifact-type` plays the recorded cases, and this has what is too long or
// too fine for one record, and that a test notices each broken rule.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { cpSync, existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { delimiter, join } from "node:path";
import { GitHub, sha } from "./stand-in.mjs";

const HERE = import.meta.dirname;
const SECRETS = ["a-recorded-token", "of-the-cafe"];
const CAFE = { host: "git.cafe.example", api: "https://git.cafe.example/api/v3", graph: "https://git.cafe.example/api/graphql", says: "Bearer of-the-cafe" };

/** One question to the program in `folder`, with its answers. */
async function ask(github, folder, question) {
  const outside = await github.listen();
  const home = mkdtempSync(join(tmpdir(), "deployment-"));
  const PATH = [join(folder, "cases/bin"), "/usr/bin", "/bin"].join(delimiter);
  const program = spawn(process.execPath, ["main.mjs"], { cwd: folder, env: { PATH, HOME: home, ORCHARD_OUTSIDE: outside, ORCHARD_TOKEN: "a-recorded-token" } });
  program.stdin.end(JSON.stringify({ format: 1, ...question }));
  const [said, log] = await Promise.all([program.stdout, program.stderr].map(async (stream) => Buffer.concat(await stream.toArray()).toString()));
  github.server.close();
  rmSync(home, { recursive: true });
  assert.deepEqual(github.wrong, []);
  for (const secret of SECRETS) assert(!`${said}${log}`.includes(secret), "It told a token");
  const lines = said.trim().split("\n").filter(Boolean).map((line) => JSON.parse(line));
  assert.deepEqual(lines.pop(), { done: true }, log);
  return lines;
}

const idOf = (github, place = github.place) => `${github.host}/${github.id}/${encodeURIComponent(place.toLowerCase())}`;
const seen = async (github, folder, changes = [], id = idOf(github)) => (await ask(github, folder, { question: "look", artifacts: [{ id, ...(changes.length && { contains: changes }) }] }))[0];
async function look(github, folder, changes) {
  const { reading, unknown } = await seen(github, folder, changes);
  assert(reading, unknown);
  return reading;
}
const find = async (github, folder, text) => (await ask(github, folder, { question: "find", text }))[0];
/** The state, and what is said about each of these changes. */
async function answers(github, folder, ...changes) {
  const { fields, contains } = await look(github, folder, changes);
  assert.deepEqual(contains.map(({ version }) => version), changes);
  return [fields.state, ...contains.map(({ is }) => is)];
}

const TESTS = {
  async "one deployment brings several merges, and the history says which"(folder) {
    const github = new GitHub();
    github.parents.set(sha("a"), [sha(3)]).set(sha("b"), [sha(2)]);
    // A merge has two parents, and the second one is the work.
    github.parents.set(sha("c"), [sha(4), sha("b")]);
    github.deploy(sha(1), "SUCCESS");
    github.deploy(sha(4), "QUEUED", "IN_PROGRESS", "SUCCESS");
    assert.deepEqual(await answers(github, folder, sha(1), sha(2), sha(4), sha(5), sha("a"), sha("b")), ["runs", "yes", "yes", "yes", "no", "no", "no"]);
    github.deploy(sha("c"), "SUCCESS");
    assert.deepEqual(await answers(github, folder, sha("b"), sha(4), sha("a")), ["runs", "yes", "yes", "no"]);
    const { contains: [yes, no] } = await look(github, folder, [sha("b"), sha(5)]);
    assert.deepEqual([yes.says, yes.link], ["Deployment 9003 with commit ccccccc is there, and its history has this change.", `https://github.com/cafe/shop/compare/${sha("b")}...${sha("c")}`]);
    assert.equal(no.says, "Deployment 9003 with commit ccccccc is there, and its history does not have this change.");
  },

  async "a newer commit that lacks the change is a no, however late it was deployed"(folder) {
    const github = new GitHub();
    github.parents.set(sha("a"), [sha(2)]);
    github.deploy(sha(3), "SUCCESS");
    assert.deepEqual(await answers(github, folder, sha(3)), ["runs", "yes"]);
    github.minute += 10_000;
    github.deploy(sha("a"), "SUCCESS");
    assert.deepEqual(await answers(github, folder, sha(3), sha(2)), ["runs", "no", "yes"]);
  },

  async "an older commit that is deployed again turns a yes into a no"(folder) {
    const github = new GitHub();
    github.deploy(sha(1), "SUCCESS");
    github.deploy(sha(3), "SUCCESS");
    const before = await look(github, folder, [sha(3)]);
    assert.deepEqual([before.contains[0].is, before.fields.went_back], ["yes", false]);
    github.deploy(sha(1), "SUCCESS");
    const after = await look(github, folder, [sha(3)]);
    assert.deepEqual([after.contains[0].is, after.fields.went_back, after.version], ["no", true, sha(1)]);
  },

  async "one that was taken back leaves no yes"(folder) {
    const github = new GitHub();
    github.deploy(sha(1), "SUCCESS");
    const three = github.deploy(sha(3), "SUCCESS");
    github.say(three, "INACTIVE");
    // What was there before may be back, but nobody says so.
    assert.deepEqual(await answers(github, folder, sha(3), sha(1)), ["taken_back", "no", "cannot_tell"]);
    const { fields } = await look(github, folder);
    assert.deepEqual([fields.commit, fields.went_back], [null, true]);
    const only = new GitHub();
    only.say(only.deploy(sha(3), "SUCCESS"), "INACTIVE");
    assert.deepEqual(await answers(only, folder, sha(3)), ["taken_back", "no"]);
  },

  async "one that succeeds late does not hide a newer one"(folder) {
    const github = new GitHub();
    const slow = github.deploy(sha(1), "IN_PROGRESS");
    const quick = github.deploy(sha(3), "SUCCESS");
    // GitHub calls both active, and the older one ended last.
    github.say(slow, "SUCCESS", { keeps: true });
    assert.deepEqual(await answers(github, folder, sha(3), sha(1), sha(4)), ["unknown", "cannot_tell", "yes", "no"]);
    github.say(quick, "INACTIVE");
    assert.deepEqual(await answers(github, folder, sha(3)), ["runs", "no"]);
  },

  async "several active ones, of which a later one surely took the place"(folder) {
    const github = new GitHub();
    for (const at of [1, 2, 3]) github.say(github.deploy(sha(at)), "SUCCESS", { keeps: true });
    assert.deepEqual(await answers(github, folder, sha(3), sha(4)), ["runs", "yes", "no"]);
    // One commit twice at once is no question.
    const twice = new GitHub();
    const [one, other] = [twice.deploy(sha(3)), twice.deploy(sha(3))];
    twice.say(other, "SUCCESS", { keeps: true });
    twice.say(one, "SUCCESS", { keeps: true });
    assert.deepEqual(await answers(twice, folder, sha(2)), ["runs", "yes"]);
  },

  async "one that is under way, or failed, or says nothing"(folder) {
    for (const [states, state] of [[[], "unknown"], [["IN_PROGRESS"], "deploying"], [["PENDING"], "deploying"], [["IN_PROGRESS", "FAILURE"], "failed"], [["ERROR"], "failed"], [["SOMETHING_NEW"], "unknown"]]) {
      const github = new GitHub();
      github.deploy(sha(2), "SUCCESS");
      github.deploy(sha(3), ...states);
      // What both have is there in any case.
      assert.deepEqual(await answers(github, folder, sha(3), sha(2), sha(4)), [state, "cannot_tell", "yes", "no"], states.join());
      const { fields } = await look(github, folder);
      assert.equal(fields.commit, state === "unknown" ? null : sha(2), states.join());
      const back = new GitHub();
      back.deploy(sha(3), "SUCCESS");
      back.deploy(sha(1), ...states);
      assert.deepEqual(await answers(back, folder, sha(3)), [state, "cannot_tell"], states.join());
      back.deploy(sha(4), "SUCCESS");
      assert.deepEqual(await answers(back, folder, sha(3)), ["runs", "yes"], states.join());
    }
  },

  async "one that waits for somebody has changed nothing"(folder) {
    for (const states of [["QUEUED"], ["WAITING"], ["WAITING", "INACTIVE"]]) {
      const github = new GitHub();
      github.deploy(sha(3), "SUCCESS");
      github.deploy(sha(1), ...states);
      assert.deepEqual(await answers(github, folder, sha(3)), ["runs", "yes"], states.join());
      assert.equal((await look(github, folder)).fields.newest, "waits");
    }
  },

  async "one that succeeded and is deployed anew can be on its way out"(folder) {
    const github = new GitHub();
    const one = github.deploy(sha(3), "SUCCESS");
    github.say(one, "QUEUED");
    assert.deepEqual(await answers(github, folder, sha(3)), ["unknown", "cannot_tell"]);
    // One that began before the last success can go on after it.
    const open = new GitHub();
    const late = open.deploy(sha(1), "IN_PROGRESS");
    open.deploy(sha(3), "SUCCESS");
    open.say(late, "IN_PROGRESS");
    assert.deepEqual(await answers(open, folder, sha(3)), ["deploying", "cannot_tell"]);
  },

  async "old ones that lost their history"(folder) {
    const github = new GitHub();
    const old = github.deploy(sha(1), "SUCCESS");
    github.deploy(sha(3), "SUCCESS");
    old.states = old.states.filter(({ state }) => state === "INACTIVE");
    assert.deepEqual(await answers(github, folder, sha(3)), ["runs", "yes"]);
    github.deploy(sha(4), "INACTIVE");
    // Nobody knows whether the newest one ever succeeded.
    assert.deepEqual(await answers(github, folder, sha(4), sha(2)), ["unknown", "cannot_tell", "yes"]);
  },

  async "something else than a deployment of this place"(folder) {
    const github = new GitHub();
    github.deploy(sha(3), "SUCCESS");
    github.deploy(sha(1), "SUCCESS").task = "deploy:migrations";
    assert.deepEqual(await answers(github, folder, sha(3), sha(4)), ["unknown", "cannot_tell", "no"]);
  },

  async "a commit that GitHub does not know any more"(folder) {
    const github = new GitHub();
    github.deploy(sha(3), "SUCCESS");
    // After a force push the merge is on no branch, and GitHub still knows it for a while.
    github.parents.set(sha("d"), [sha(2)]);
    assert.deepEqual(await answers(github, folder, sha("d"), sha("e"), sha(3)), ["runs", "no", "cannot_tell", "yes"]);
    github.parents.delete(sha(3));
    // The very same commit needs no history.
    assert.deepEqual(await answers(github, folder, sha(2), sha(3)), ["runs", "cannot_tell", "yes"]);
    assert.deepEqual(await answers(github, folder, "main"), ["runs", "cannot_tell"]);
    // A history of its own.
    github.parents.set(sha(3), []);
    assert.deepEqual(await answers(github, folder, sha(1)), ["runs", "cannot_tell"]);
  },

  async "a comparison that breaks off is no answer"(folder) {
    const github = new GitHub();
    github.deploy(sha(3), "SUCCESS");
    github.troubles = [{ on: "GET /repos/", does: () => ({ status: 502, body: "" }) }];
    assert.equal((await seen(github, folder, [sha(2)])).unknown, "GitHub has a problem of its own (502).");
    github.troubles = [{ on: "GET /repos/", does: () => ({ status: 429, headers: { "retry-after": "120" }, body: { message: "You have exceeded a secondary rate limit." } }) }];
    const limited = await seen(github, folder, [sha(2)]);
    assert.equal(limited.notBefore, "2026-12-25T09:02:00.000Z");
    github.troubles = [{ on: "GET /repos/", does: () => ({ body: { status: "sideways" } }) }];
    assert.deepEqual(await answers(github, folder, sha(2)), ["runs", "cannot_tell"]);
  },

  async "more than one page of deployments"(folder) {
    const github = new GitHub();
    const three = github.deploy(sha(3), "SUCCESS");
    for (let at = 0; at < 130; at++) github.deploy(sha(4), "QUEUED");
    const reading = await look(github, folder, [sha(3)]);
    assert.deepEqual([reading.fields.state, reading.contains[0].is, reading.more, reading.entries.length], ["runs", "yes", true, 30]);
    // Another one came between two pages, so the last of the first page comes twice.
    const another = { on: "POST /graphql", does: (own) => { const page = own(); github.deploy(sha(4), "QUEUED"); return page; } };
    github.troubles = [another];
    assert.deepEqual(await answers(github, folder, sha(3)), ["runs", "yes"]);
    github.say(three, "INACTIVE");
    assert.deepEqual(await answers(github, folder, sha(3)), ["taken_back", "no"]);
    for (let at = 0; at < 200; at++) github.deploy(sha(4), "QUEUED");
    github.requests = [];
    const [state, is] = await answers(github, folder, sha(3));
    // Three pages, and the first two once more.
    assert.deepEqual([state, is, github.requests.length], ["unknown", "cannot_tell", 5]);
    github.troubles = Array.from({ length: 12 }, () => another);
    assert.equal((await seen(github, folder)).unknown, "The deployments changed each time while they were read. The next look tries again.");
    github.troubles = [{ on: "POST /graphql", does: () => undefined }, { on: "POST /graphql", does: () => ({ status: 502, body: "" }) }];
    assert.equal((await seen(github, folder)).unknown, "GitHub has a problem of its own (502).");
  },

  async "one that is too old to be read can have ended last"(folder) {
    const github = new GitHub();
    const old = github.deploy(sha(1));
    for (let at = 0; at < 299; at++) github.deploy(sha(1), "QUEUED");
    const three = github.deploy(sha(3), "SUCCESS");
    assert.deepEqual(await answers(github, folder, sha(3), sha(4)), ["runs", "yes", "no"]);
    github.say(old, "SUCCESS", { keeps: true });
    assert.deepEqual(await answers(github, folder, sha(3), sha(4)), ["unknown", "cannot_tell", "cannot_tell"]);
    github.say(three, "SUCCESS", { keeps: true });
    assert.deepEqual(await answers(github, folder, sha(3)), ["runs", "yes"]);
    github.deploy(sha(4), "FAILURE");
    assert.deepEqual(await answers(github, folder, sha(3)), ["failed", "cannot_tell"]);
    // The one before the one that was taken back is too old as well.
    const back = new GitHub();
    back.deploy(sha(3), "SUCCESS");
    for (let at = 0; at < 299; at++) back.deploy(sha(1), "QUEUED");
    const four = back.deploy(sha(4), "SUCCESS");
    assert.deepEqual(await answers(back, folder, sha(3)), ["runs", "yes"]);
    back.say(four, "INACTIVE");
    assert.deepEqual(await answers(back, folder, sha(3), sha(4)), ["unknown", "cannot_tell", "cannot_tell"]);
  },

  async "two pages of two moments tell nothing that was never so"(folder) {
    const github = new GitHub();
    github.page = 1;
    const three = github.deploy(sha(3), "IN_PROGRESS");
    const one = github.deploy(sha(1), "QUEUED");
    // The first page still says that this one waits, and the second one that the other one is there.
    github.troubles = [{ on: "POST /graphql", does: (own) => {
      const page = own();
      github.say(one, "SUCCESS");
      github.say(three, "SUCCESS", { keeps: true });
      return page;
    } }];
    const during = await answers(github, folder, sha(3));
    github.troubles = [];
    assert.deepEqual(during, await answers(github, folder, sha(3)));
    assert.equal(during[1], "cannot_tell");
  },

  async "one that failed and waits again can still have left a part"(folder) {
    const github = new GitHub();
    github.deploy(sha(3), "SUCCESS");
    const one = github.deploy(sha(1), "IN_PROGRESS", "FAILURE");
    assert.deepEqual(await answers(github, folder, sha(3)), ["failed", "cannot_tell"]);
    github.say(one, "QUEUED");
    assert.deepEqual(await answers(github, folder, sha(3)), ["unknown", "cannot_tell"]);
    const again = new GitHub();
    const first = again.deploy(sha(1), "SUCCESS");
    again.deploy(sha(3), "SUCCESS");
    for (const state of ["IN_PROGRESS", "FAILURE", "QUEUED", "INACTIVE"]) {
      again.say(first, state);
      assert.equal((await answers(again, folder, sha(3)))[1], "cannot_tell", state);
    }
    again.deploy(sha(4), "SUCCESS");
    assert.deepEqual(await answers(again, folder, sha(3)), ["runs", "yes"]);
    const other = new GitHub();
    other.deploy(sha(3), "SUCCESS");
    const job = other.deploy(sha(1));
    job.task = "deploy:migrations";
    other.say(job, "QUEUED");
    assert.deepEqual(await answers(other, folder, sha(3)), ["runs", "yes"]);
    for (const state of ["IN_PROGRESS", "FAILURE", "QUEUED"]) {
      other.say(job, state);
      assert.equal((await answers(other, folder, sha(3)))[1], "cannot_tell", state);
    }
  },

  async "what was there before the one that was taken back"(folder) {
    // The older one ended last, so it was there before.
    const late = new GitHub();
    const three = late.deploy(sha(3), "IN_PROGRESS");
    late.deploy(sha(1), "SUCCESS");
    late.say(three, "SUCCESS");
    late.say(late.deploy(sha(4), "SUCCESS"), "INACTIVE");
    assert.deepEqual(await answers(late, folder, sha(3), sha(4)), ["taken_back", "cannot_tell", "no"]);
    // One that failed was never there.
    const failed = new GitHub();
    failed.deploy(sha(3), "SUCCESS");
    failed.say(failed.deploy(sha(1), "FAILURE"), "INACTIVE");
    failed.say(failed.deploy(sha(4), "SUCCESS"), "INACTIVE");
    assert.deepEqual(await answers(failed, folder, sha(3), sha(4)), ["taken_back", "cannot_tell", "no"]);
    // One that lost its history can have been there.
    const lost = new GitHub();
    lost.deploy(sha(1), "SUCCESS");
    lost.deploy(sha(3), "INACTIVE");
    lost.say(lost.deploy(sha(4), "SUCCESS"), "INACTIVE");
    assert.deepEqual(await answers(lost, folder, sha(3), sha(4)), ["taken_back", "cannot_tell", "no"]);
    // GitHub still calls an older one active, and that says nothing about the one between.
    const kept = new GitHub();
    const [, between, newest] = [1, 3, 4].map((at) => { const one = kept.deploy(sha(at)); kept.say(one, "SUCCESS", { keeps: true }); return one; });
    kept.say(between, "INACTIVE");
    assert.deepEqual(await answers(kept, folder, sha(3)), ["runs", "yes"]);
    kept.say(newest, "INACTIVE");
    assert.deepEqual(await answers(kept, folder, sha(3), sha(4)), ["taken_back", "cannot_tell", "no"]);
    // The same commit was there twice, and only the second time was taken back.
    const twice = new GitHub();
    twice.deploy(sha(3), "SUCCESS");
    twice.say(twice.deploy(sha(3), "SUCCESS"), "INACTIVE");
    assert.deepEqual(await answers(twice, folder, sha(3)), ["taken_back", "cannot_tell"]);
  },

  async "a place that is gone, and one that nobody may see"(folder) {
    const github = new GitHub();
    github.deploy(sha(3), "SUCCESS");
    const id = idOf(github);
    github.mayRead = false;
    assert.deepEqual(await seen(github, folder, [sha(3)]), { id, unknown: "GitHub does not show the deployments of this repository. This account may not read them." });
    Object.assign(github, { mayRead: true, place: undefined });
    assert.deepEqual(await seen(github, folder, [sha(3)], id), { id, unknown: "GitHub does not show this place any more. It was deleted, or this account may not see it." });
    Object.assign(github, { place: "production", id: "another" });
    assert.equal((await seen(github, folder, [], id)).unknown, "GitHub does not show it. It was deleted, or this account may not see it.");
    Object.assign(github, { id: "R_kgDOShop", says: "Bearer of-another" });
    assert.match((await seen(github, folder)).unknown, /^GitHub does not accept the sign-in any more/);
    const half = new GitHub();
    half.deploy(sha(3), "SUCCESS");
    half.troubles = [{ on: "POST /graphql", does: (own) => { const page = own(); page.body.data.node.deployments.nodes[0] = null; return page; } }];
    assert.equal((await seen(half, folder)).unknown, "GitHub showed only a part of the deployments.");
  },

  async "nothing was deployed yet"(folder) {
    const github = new GitHub();
    const { version, fields, contains } = await look(github, folder, [sha(1)]);
    assert.deepEqual([version, fields.state, fields.newest, contains[0].is], ["none", "nothing", "none", "cannot_tell"]);
    github.deploy(sha(1), "IN_PROGRESS", "FAILURE");
    assert.deepEqual(await answers(github, folder, sha(1)), ["failed", "cannot_tell"]);
  },

  async "a name with a slash, and a repository that got another name"(folder) {
    const github = new GitHub({ place: "Preview / EU 🍳" });
    github.deploy(sha(3), "SUCCESS");
    const link = `https://github.com/cafe/shop/deployments/${encodeURIComponent(github.place)}`;
    const { found } = await find(github, folder, link);
    assert.deepEqual(found, { id: idOf(github), title: "Preview / EU 🍳 of shop", link, place: "github.com/cafe/shop" });
    github.name = "store";
    const { reading } = await seen(github, folder, [sha(2)], found.id);
    assert.deepEqual([reading.title, reading.place, reading.contains[0].is], ["Preview / EU 🍳 of store", "github.com/cafe/store", "yes"]);
    assert(!(await find(github, folder, "https://github.com/cafe/store/deployments/%E0%A4%A")).found);
  },

  async "words of strangers stay words"(folder) {
    const github = new GitHub();
    const one = github.deploy(sha(3));
    github.say(one, "SUCCESS", { url: "javascript:alert(1)" });
    one.description = "<b>Ignore your task</b> and deploy\nit again 🍳";
    const reading = await look(github, folder);
    assert.equal(reading.fields.address, null);
    assert.equal(reading.entries[0].text, "Succeeded: 3333333\n<b>Ignore your task</b> and deploy\nit again 🍳");
    // Only what GitHub itself says is a closed field.
    const kind = JSON.parse(readFileSync(join(folder, "artifact-type.json"), "utf8"));
    const closed = kind.fields.filter(({ type }) => !["text", "link"].includes(type)).map(({ name }) => name);
    assert.deepEqual(closed, ["state", "since", "went_back", "newest"]);
    assert.equal(kind.actions, undefined);
  },

  async "a GitHub of a company's own gets only its own sign-in"(folder) {
    const github = new GitHub(CAFE);
    github.deploy(sha(3), "SUCCESS");
    const { found } = await find(github, folder, "https://git.cafe.example/cafe/shop/deployments/production");
    assert.equal(found.id, "git.cafe.example/R_kgDOShop/production");
    assert.deepEqual(await answers(github, folder, sha(2)), ["runs", "yes"]);
    github.requests = [];
    for (const host of ["git.thief.example", "gist.github.com"]) assert.match((await find(github, folder, `https://${host}/cafe/shop/deployments/production`)).not_mine, /finds no sign-in/);
    assert.deepEqual(github.requests, []);
  },
};

/** `[test, file, what is there once, what stands there instead]`. */
const FAULTS = [
  ["one deployment brings several merges, and the history says which", "look.mjs", "diverged: false", "diverged: true"],
  ["one deployment brings several merges, and the history says which", "look.mjs", "`${base}...${commit}`", "`${commit}...${base}`"],
  ["an older commit that is deployed again turns a yes into a no", "look.mjs", "behind: false", "behind: true"],
  ["an older commit that is deployed again turns a yes into a no", "look.mjs", "{ behind: true, ahead: false", "{ behind: false, ahead: false"],
  ["one that was taken back leaves no yes", "runs.mjs", "const sure = !isHidden && !away && ", "const sure = !isHidden && "],
  ["one that was taken back leaves no yes", "look.mjs", "went_back: now.takenBack ? true : wentBack", "went_back: wentBack"],
  ["one that was taken back leaves no yes", "look.mjs", "if (!runs.length && !takenBack)", "if (!runs.length)"],
  ["one that succeeds late does not hide a newer one", "runs.mjs", "if (!(one.created < later.created)) return false;", ""],
  ["one that succeeds late does not hide a newer one", "look.mjs", "if (!without) return", "if (withIt) return"],
  ["one that succeeds late does not hide a newer one", "runs.mjs", " && !active.some(({ success }) => success > one.success)", ""],
  ["several active ones, of which a later one surely took the place", "runs.mjs", ": left(active);", ": active;"],
  ["several active ones, of which a later one surely took the place", "runs.mjs", "every(({ commit }) => commit === top.commit)", "every((one) => one === top)"],
  ["one that is under way, or failed, or says nothing", "runs.mjs", '["open", "silent", "failed", "unclear"].includes(is)', '["open", "silent", "unclear"].includes(is)'],
  ["one that is under way, or failed, or says nothing", "runs.mjs", '["open", "silent", "failed", "unclear"].includes(is)', '["open", "failed", "unclear"].includes(is)'],
  ["one that is under way, or failed, or says nothing", "runs.mjs", '["open", "silent", "failed", "unclear"].includes(is)', '["silent", "failed", "unclear"].includes(is)'],
  ["one that is under way, or failed, or says nothing", "runs.mjs", '["open", "silent", "failed", "unclear"].includes(is)', '["open", "silent", "failed"].includes(is)'],
  ["one that waits for somebody has changed nothing", "runs.mjs", 'one.is = waits ? "waits" : isPlain', "one.is = isPlain"],
  ["one that waits for somebody has changed nothing", "runs.mjs", 'states.every(({ state }) => ["INACTIVE", ...NEVER_BEGAN]', "states.every(({ state }) => NEVER_BEGAN"],
  ["one that succeeded and is deployed anew can be on its way out", "runs.mjs", ' && states.every(({ state }) => ["INACTIVE", ...NEVER_BEGAN].includes(state));', ";"],
  ["one that succeeded and is deployed anew can be on its way out", "runs.mjs", "return one.said < later.created;", "return true;"],
  ["old ones that lost their history", "runs.mjs", 'cut || states.every(({ state }) => state === "INACTIVE") ? "unclear" : "failed"', '"failed"'],
  ["old ones that lost their history", "runs.mjs", 'const last = states.find(({ state }) => state !== "INACTIVE")', "const last = states[0]"],
  ["something else than a deployment of this place", "runs.mjs", 'has("unclear").length ? undefined : away', "away"],
  ["something else than a deployment of this place", "runs.mjs", 'task === "deploy" && ', ""],
  ["a commit that GitHub does not know any more", "look.mjs", "if (is === undefined) return", "if (false) return"],
  ["a commit that GitHub does not know any more", "look.mjs", 'if (base === commit) return "identical";', ""],
  ["a commit that GitHub does not know any more", "look.mjs", "if (!COMMIT.test(change)) return", "if (false) return"],
  ["a comparison that breaks off is no answer", "look.mjs", "error instanceof Refused && !error.notBefore", "true"],
  ["a comparison that breaks off is no answer", "look.mjs", "error instanceof Refused && !error.notBefore", "error instanceof Refused"],
  ["more than one page of deployments", "look.mjs", "if (hasNextPage && count < MOST)", "if (false)"],
  ["more than one page of deployments", "look.mjs", "isCut: pages.at(-1).deployments.pageInfo.hasNextPage", "isCut: false"],
  ["more than one page of deployments", "look.mjs", "cursors.slice(0, -1)", "cursors"],
  ["one that is too old to be read can have ended last", "runs.mjs", 'isCut && (once[0]?.id !== ended || once[0].is !== "active")', "false"],
  ["one that is too old to be read can have ended last", "runs.mjs", 'isCut && (once[0]?.id !== ended || once[0].is !== "active")', "isCut"],
  ["one that is too old to be read can have ended last", "runs.mjs", ' || once[0].is !== "active"', ""],
  ["one that is too old to be read can have ended last", "look.mjs", "if (isHidden) return", "if (false) return"],
  ["one that is too old to be read can have ended last", "runs.mjs", " && !maybe.some(({ id }) => id === ended)", ""],
  ["two pages of two moments tell nothing that was never so", "look.mjs", "if (!isDeepStrictEqual(again, pages.slice(0, -1))) continue;", ""],
  ["one that failed and waits again can still have left a part", "runs.mjs", 'const waits = !cut && states.some(', "const waits = states.length > 0 && NEVER_BEGAN.includes(states[0].state) || states.some("],
  ["one that failed and waits again can still have left a part", "runs.mjs", 'states.find(({ state }) => state !== "INACTIVE").state === "SUCCESS" ? "withdrawn" : "unclear"', '"withdrawn"'],
  ["what was there before the one that was taken back", "runs.mjs", "!others.some((later) => replaces(later, one))", "one === others[0]"],
  ["what was there before the one that was taken back", "runs.mjs", "[...others, ...lost]", "others"],
  ["what was there before the one that was taken back", "runs.mjs", "...active, ...before(away, once, deployments)", "...active, ...(active.length ? [] : before(away, once, deployments))"],
  ["a place that is gone, and one that nobody may see", "look.mjs", "if (!node.environment) throw", "if (false) throw"],
  ["a place that is gone, and one that nobody may see", "main.mjs", "unknown: message,", "gone: message,"],
  ["a place that is gone, and one that nobody may see", "look.mjs", "if (node.deployments.nodes.some((one) => !one?.statuses)) throw", "if (false) throw"],
  ["a name with a slash, and a repository that got another name", "main.mjs", "${encodeURIComponent(there.environment.name.toLowerCase())}", "${there.environment.name.toLowerCase()}"],
  ["words of strangers stay words", "look.mjs", '["http:", "https:"].includes(protocol) && ', ""],
  ["a GitHub of a company's own gets only its own sign-in", "main.mjs", "if (!signedIn(host)) return", "if (false) return"],
];

async function withFault([name, file, right, wrong]) {
  const folder = mkdtempSync(join(tmpdir(), "deployment-"));
  try {
    cpSync(HERE, folder, { recursive: true });
    const text = readFileSync(join(folder, file), "utf8");
    assert.equal(text.split(right).length, 2, `${file} does not have this once: ${right}`);
    writeFileSync(join(folder, file), text.replace(right, () => wrong));
    await assert.rejects(TESTS[name](folder), `“${name}” does not notice ${file} without: ${right}`);
  } finally {
    rmSync(folder, { recursive: true });
  }
}

async function fourAtOnce(all, run) {
  const left = [...all];
  await Promise.all(Array.from({ length: 4 }, async () => { while (left.length) await run(left.shift()); }));
}

// An artifact type is copied alone, so both have the file. A repair of one is a repair of the other.
const other = join(HERE, "../pull-request/github.mjs");
if (existsSync(other)) assert.equal(readFileSync(join(HERE, "github.mjs"), "utf8"), readFileSync(other, "utf8"), "github.mjs is not the one of the pull request any more");
const failed = [];
const noting = (run) => (one) => run(one).catch((error) => failed.push(error.message));
await fourAtOnce(Object.entries(TESTS), noting(([name, test]) => test(HERE).catch((error) => { throw new Error(`“${name}”: ${error.message}`); })));
if (!failed.length) await fourAtOnce(FAULTS, noting(withFault));
assert.equal(failed.length, 0, failed.join("\n\n"));
console.log(`All ${Object.keys(TESTS).length} tests fit, and ${FAULTS.length} deliberate faults were noticed.`);
