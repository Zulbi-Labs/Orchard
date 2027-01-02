// Guards leaves, rights, data: no token shows or goes to another server, no action without asking first, and a lost answer does nothing twice
// Plays the cases against a GitHub that answers like the real one: only what a request asks for.
// `orchard check-artifact-type` gives each recorded answer whole, so it cannot notice a field that the program forgot to ask for.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { cpSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import vm from "node:vm";
import { apart, checksOf, countedOn, notPassed, outcome } from "./checks.mjs";
import { evidence, withinBudget } from "./evidence.mjs";
import { recorded } from "./recorded.mjs";

for (const commit of ["127327ae2", "a1ed8cd69", "4464e8390", "4070647c7", "1c5f021ed", "dcd923682", "a2df2e4fb"]) {
  const fields = recorded(commit);
  assert.equal(fields.checks, "passed_some_skipped", commit);
  assert.equal(fields.checks_stopped, "", commit);
  assert.equal(fields.checks_failed, "", commit);
  assert.equal(fields.checks_running, 0, commit);
  assert(fields.checks_not_run, commit);
}
for (const commit of ["61090ebf5", "af08ff15e", "9af8f8867"]) {
  const fields = recorded(commit);
  assert.equal(fields.checks, "failed", commit);
  assert.equal(fields.checks_failed, "Result", commit);
}

// Each name has its own history, including when the other jobs of the workflow pass.
for (const last of ["SKIPPED", "NEUTRAL", "SUCCESS"]) {
  for (const first of ["FAILURE", "CANCELLED", null, "SKIPPED", "SUCCESS"]) {
    const suite = (runNumber, conclusion) => ({ conclusion, workflowRun: { event: "pull_request", runNumber, workflow: { databaseId: 9, name: "Linux" } } });
    const job = (checkSuite, name, conclusion) => ({ checkSuite, status: conclusion ? "COMPLETED" : "IN_PROGRESS", conclusion, name });
    for (const conclusion of [last, "SUCCESS"]) {
      const nodes = [suite(1, first), suite(2, conclusion)];
      const jobs = [job(nodes[0], "Test", first), job(nodes[1], "Test", last), job(nodes[1], "Build", "SUCCESS")];
      const result = countedOn({ nodes, pageInfo: { hasNextPage: false } }, jobs);
      const { checks } = checksOf(result.checks, [], [{ name: "Test", app: null }]);
      const fields = apart(checks, result.stopped, result.whole);
      const replaced = first === "CANCELLED" && conclusion === "SUCCESS";
      const expected = last === "SUCCESS" && first !== null ? "SUCCESS" : replaced ? "SKIPPED" : first;
      assert.equal(fields.checks_running, expected === null ? 1 : 0);
      assert.equal(fields.checks_stopped, expected === "CANCELLED" ? "Test" : "");
      assert.equal(fields.checks_failed, expected === "FAILURE" ? "Test" : "");
      assert.equal(fields.checks_not_run, expected === "SKIPPED" ? "Test" : "");
      assert.equal(outcome(checks, true), expected === null ? "waiting" : expected === "SUCCESS" ? "passed" : expected === "SKIPPED" ? "passed_some_skipped" : "failed");
    }
  }
}

// Neither the order in the reply nor the end of a slow job says which attempt began last.
{
  const states = ["queued", "starting", "between", "waiting", "stopped", "not_started", "active", "cancelled", "failed", "passed", "skipped"];
  const at = (n) => `2026-12-01T09:0${n}:00Z`;
  const unfinished = (state) => ["queued", "starting", "between", "active"].includes(state);
  const silent = (state) => ["waiting", "stopped", "not_started"].includes(state);
  const answered = (state) => ["cancelled", "failed", "passed"].includes(state);

  function attempt(state, runNumber, event, start, end, extra) {
    const conclusion = {
      waiting: "ACTION_REQUIRED", stopped: "CANCELLED", not_started: "STARTUP_FAILURE",
      cancelled: "CANCELLED", failed: "FAILURE", passed: "SUCCESS", skipped: extra ? "SUCCESS" : "SKIPPED",
    }[state] ?? null;
    const status = conclusion ? "COMPLETED" : state === "queued" ? "QUEUED" : "IN_PROGRESS";
    const visible = state !== "queued" && !silent(state);
    const suite = { conclusion, status, updatedAt: at(visible && conclusion ? end : start), workflowRun: { workflow: { databaseId: 7, name: "CI" }, event, runNumber } };
    const jobs = [];
    const job = (name, result) => jobs.push({
      name, checkSuite: suite, status: result ? "COMPLETED" : "IN_PROGRESS", conclusion: result,
      startedAt: at(start), completedAt: result && at(end),
    });
    if (state === "starting") job("Build", null);
    else if (state === "between" || (extra && visible)) job("Build", "SUCCESS");
    if (answered(state) || state === "active" || state === "skipped") job("Unit", state === "skipped" ? "SKIPPED" : conclusion);
    return { suite, jobs };
  }

  for (const first of states) for (const last of states) {
    for (const same of [true, false]) for (const required of [true, false]) for (const again of [true, false]) {
      for (const slow of [false, true]) for (const other of ["neither", "first", "last", "both"]) {
        const a = attempt(first, again ? 2 : 1, "push", 1, slow ? 5 : 2, ["first", "both"].includes(other));
        const b = attempt(last, again ? 1 : 2, same ? "push" : "pull_request", 3, 4, ["last", "both"].includes(other));
        const result = countedOn({ nodes: [b.suite, a.suite], pageInfo: { hasNextPage: false } }, [...b.jobs, ...a.jobs]);
        const { checks } = checksOf(result.checks, [], required ? [{ name: "Unit", app: null }] : []);
        const fields = apart(checks, result.stopped, result.whole, result.running);
        const why = JSON.stringify({ first, last, same, required, again, slow, other });
        const newer = same && answered(last);
        const waiting = unfinished(first) || unfinished(last);
        // Only a higher number can replace a cancellation. A retry of a lower number may start later.
        const replaces = (state, build) => unfinished(state) || state === "passed" || (state === "skipped" && build);
        const replacesFirst = same && !again && replaces(last, ["last", "both"].includes(other));
        const replacesLast = same && again && replaces(first, ["first", "both"].includes(other));
        const stopped = (last === "stopped" ? !replacesLast : silent(last)) ||
          (first === "stopped" ? !replacesFirst : silent(first) && !newer);
        const cancelled = (last === "cancelled" && !replacesLast) || (first === "cancelled" && !newer && !replacesFirst);
        const failed = last === "failed" || (first === "failed" && !newer);
        assert.equal(fields.checks_running > 0, waiting, why);
        assert.equal(!!fields.checks_stopped?.includes("CI"), stopped, why);
        assert.equal(!!fields.checks_stopped?.includes("Unit"), cancelled, why);
        assert.equal(!!fields.checks_failed, failed, why);
        if (waiting || failed || stopped || cancelled) assert(!outcome(checks, result.whole)?.startsWith("passed"), why);
        if (last === "passed" && same && !unfinished(first)) assert.equal(outcome(checks, result.whole), stopped ? null : "passed", why);
        if (last === "skipped" && first === "skipped" && required) assert.equal(fields.checks_not_run, "Unit", why);
      }
    }
  }
}

// A replacement can be queued before the cancellation is recorded. Its first job may have another name.
for (const gap of [3, 20]) for (const visible of [false, true]) {
  const workflow = { databaseId: 7, name: "CI" };
  const event = "pull_request";
  const updatedAt = "2026-12-01T09:00:00Z";
  const older = { workflowRun: { workflow, event, runNumber: 7 }, conclusion: "CANCELLED", updatedAt: new Date(Date.parse(updatedAt) + gap * 1000).toISOString() };
  const fields = (conclusion, changes = {}, answer = conclusion) => {
    const next = { workflowRun: { workflow, event, runNumber: 8, ...changes }, conclusion, updatedAt };
    const job = (checkSuite, name, conclusion) => ({ checkSuite, name, status: "COMPLETED", startedAt: checkSuite.updatedAt, conclusion });
    const jobs = visible ? [job(older, "matrix.part", "CANCELLED")] : [];
    if (answer) jobs.push(job(next, "rust:3/5", answer));
    const result = countedOn({ nodes: [next, older], pageInfo: { hasNextPage: false } }, jobs);
    return apart(checksOf(result.checks, [], []).checks, result.stopped, result.whole, result.running);
  };
  const waiting = fields(null);
  assert.equal(waiting.checks_running, 1);
  assert.equal(waiting.checks_stopped, null);
  assert.equal(fields("SUCCESS").checks_stopped, "");
  const stopped = visible ? "matrix.part" : "CI";
  for (const changes of [{ event: "push" }, { workflow: { ...workflow, databaseId: 8 } }, { runNumber: 6 }]) {
    assert.equal(fields("SUCCESS", changes).checks_stopped, stopped);
    assert.equal(fields(null, changes).checks_stopped, stopped);
  }
  assert.equal(fields("SUCCESS", {}, "SKIPPED").checks_stopped, stopped);
  assert.equal(fields("SUCCESS", {}, null).checks_stopped, stopped);
  assert.equal(fields("FAILURE").checks_stopped, stopped);
  assert.equal(fields("FAILURE").checks_failed, "rust:3/5");
  assert(fields("CANCELLED").checks_stopped.includes(stopped));
}

// An old success cannot meet a requirement on the replacement. Keep the failure and the skipped name.
{
  const workflow = { databaseId: 7, name: "CI" };
  const run = (runNumber, conclusion, updatedAt) => ({ workflowRun: { workflow, event: "push", runNumber }, conclusion, updatedAt });
  const cancelled = run(7, "CANCELLED", "2026-12-01T09:00:20Z");
  const replacement = run(8, "SUCCESS", "2026-12-01T09:00:00Z");
  const job = (checkSuite, name, conclusion) => ({ checkSuite, name, status: "COMPLETED", startedAt: checkSuite.updatedAt, conclusion });
  const jobs = [job(cancelled, "Old", "SUCCESS"), job(cancelled, "Mac", "SKIPPED"), job(cancelled, "Unit", "FAILURE"),
    job(cancelled, "Build", "CANCELLED"), job(replacement, "Build", "SUCCESS")];
  const head = countedOn({ nodes: [cancelled, replacement], pageInfo: { hasNextPage: false } }, jobs);
  const { checks } = checksOf(head.checks, [], [{ name: "Old", app: null }]);
  assert(checks.some((check) => check.name === "Old" && check.state === "missing"));
  assert.deepEqual(apart(checks, head.stopped, head.whole), {
    checks_running: 0, checks_stopped: "", checks_failed: "Unit", checks_not_run: "Old; Mac",
  });
}

const HERE = import.meta.dirname;
const TOKENS = { "api.github.com": "a-recorded-token", "git.cafe.example": "of-the-cafe" };
const read = (name) => JSON.parse(readFileSync(join(HERE, "cases", name), "utf8"));

/** What a GraphQL request asks for, as a tree, and the variables that it declares and uses. */
function parse(query) {
  const words = query.match(/"(?:\\.|[^"\\])*"|\.\.\.|\$?\w+|[^\s,]/g);
  const skip = () => { for (let deep = 1; deep;) { const word = words.shift(); deep += (word === "(") - (word === ")"); } };
  const fields = () => {
    const all = [];
    while (words[0] !== "}") {
      const name = words.shift();
      const one = { key: name, on: name === "..." };
      if (one.on) words.splice(0, 2);
      else if (words[0] === ":") words.splice(0, 2);
      if (words[0] === "(") { words.shift(); skip(); }
      if (words[0] === "{") { words.shift(); one.inside = fields(); }
      all.push(one);
    }
    words.shift();
    return all;
  };
  const count = (name) => words.filter((word) => word === name).length;
  const variables = [...new Set(words.filter((word) => word[0] === "$"))];
  const unused = variables.filter((name) => count(name) < 2);
  words.splice(0, words.indexOf("{") + 1);
  return { asks: fields(), variables: variables.map((name) => name.slice(1)), unused };
}

/** Of a recorded answer only what was asked for. */
function only(value, asks, path) {
  if (Array.isArray(value)) return value.map((one) => only(one, asks, path));
  if (value === null || !asks) return value;
  const out = {};
  for (const { key, on, inside } of asks) {
    if (on) {
      const known = inside.filter((field) => field.on || field.key in value);
      Object.assign(out, only(value, known, path));
      continue;
    }
    assert(key in value, `It asks for ${path}.${key}, and the case does not know that`);
    const said = only(value[key], inside, `${path}.${key}`);
    out[key] = said && typeof said === "object" && !Array.isArray(said) ? { ...out[key], ...said } : said;
  }
  return out;
}

const within = (part, all) => (part && typeof part === "object" && !Array.isArray(part)
  ? all && typeof all === "object" && Object.entries(part).every(([name, value]) => within(value, all[name])) : JSON.stringify(part) === JSON.stringify(all));

/** One question to the program in `folder`, with its answers. */
async function play(step, folder = HERE, reply = { yes: true }, prepared = reply?.yes) {
  const waits = [...(step.outside ?? [])];
  const wrong = [];
  const server = createServer(async (request, response) => {
    const sent = JSON.parse(Buffer.concat(await request.toArray()).toString() || "null");
    try {
      const url = request.url.slice(1);
      const at = waits.findIndex((one) => (one.method ?? "GET") === request.method && one.url === url && (one.sends === undefined || within(one.sends, sent)));
      assert(at >= 0, `It sent what the case does not know: ${request.method} ${url} ${JSON.stringify(sent?.variables ?? sent)}`);
      const token = TOKENS[new URL(url).host];
      assert.equal(request.headers.authorization, token && `Bearer ${token}`, `The wrong token for ${url}`);
      const [{ status, headers = {}, body }] = waits.splice(at, 1);
      let answer = body;
      if (sent?.query) {
        const { asks, variables, unused } = parse(sent.query);
        assert.deepEqual([unused, Object.keys(sent.variables).sort()], [[], variables.sort()], "GitHub refuses a variable that is not used or not declared");
        if (body?.data) answer = { ...body, data: only(body.data, asks, "") };
      }
      response.writeHead(status, { ...headers, ...(headers.location && status !== 302 && { location: `http://${request.headers.host}/${headers.location}` }) }).end(typeof answer === "string" ? answer : JSON.stringify(answer));
    } catch (error) {
      wrong.push(error.message);
      response.writeHead(500).end();
    }
  });
  await new Promise((ready) => server.listen(0, "127.0.0.1", ready));
  const home = mkdtempSync(join(tmpdir(), "pull-request-"));
  const program = spawn(process.execPath, ["main.mjs"], {
    cwd: folder,
    env: { PATH: `${join(folder, "cases/bin")}:/usr/bin:/bin`, HOME: home, ORCHARD_TOKEN: TOKENS["api.github.com"], ORCHARD_OUTSIDE: `http://127.0.0.1:${server.address().port}` },
  });
  program.stdin.write(JSON.stringify({ format: 1, ...step.ask }) + "\n");
  let output = "";
  program.stdout.on("data", (chunk) => {
    output += chunk;
    if (output === '{"prepareMerge":true}\n') {
      output = "";
      if (prepared) program.stdin.write('{"ready":true}\n');
      else program.stdin.end(reply ? JSON.stringify(reply) + "\n" : "");
    } else if (output === '{"mayI":true}\n') program.stdin.end(reply ? JSON.stringify(reply) + "\n" : "");
  });
  if (step.ask.question !== "act") program.stdin.end();
  const [said, log] = await Promise.all([program.stdout, program.stderr].map(async (stream) => Buffer.concat(await stream.toArray()).toString()));
  server.close();
  rmSync(home, { recursive: true });
  assert.deepEqual(wrong, []);
  assert.deepEqual(waits.map(({ url }) => url), [], "It did not send all that the case knows");
  for (const token of Object.values(TOKENS)) assert(!`${said}${log}`.includes(token), "It told a token");
  const lines = said.trim().split("\n").map((line) => JSON.parse(line));
  if (lines[0]?.prepareMerge) assert.deepEqual(lines.shift(), { prepareMerge: true });
  if (lines[0]?.mayI) assert.deepEqual(lines.shift(), { mayI: true });
  else if (step.ask.question === "act") assert(lines[0]?.refused || lines[0]?.held || lines[0]?.accountChanged, "An action succeeded without asking.");
  assert.deepEqual(lines.pop(), { done: true }, log);
  return lines;
}

async function playCase(name, folder) {
  const steps = read(name).steps;
  if (name === "asked.json") {
    const renamed = structuredClone(steps[0]);
    const first = renamed.outside[0].body.data.node;
    first.asked.nodes[0].requestedReviewer.login = "formerly-lou";
    first.asked.nodes.at(-1).requestedReviewer.login = "formerly-pat";
    // Conflicting names for the same ID leave the ID alone on display.
    renamed.answers[0].reading.data.accounts.shift();
    steps.push(renamed);
    const hidden = structuredClone(steps[5]);
    hidden.outside[1].body.data.node.behalf.nodes[0].onBehalfOf.nodes = [];
    steps.push(hidden);
    for (const missing of ["request", "author", "team", "review"]) {
      const step = structuredClone(steps[missing === "request" || missing === "author" ? 0 : 3]);
      const pr = step.outside[0].body.data.node;
      if (missing === "request") delete pr.asked.nodes[0].requestedReviewer.id;
      if (missing === "author") delete pr.opinions.nodes[0].author.id;
      if (missing === "team") step.outside[1].body.data.node.behalf.nodes[0].onBehalfOf.nodes[0].id = null;
      if (missing === "review") step.outside[1].body.data.node.behalf.nodes[0].fullDatabaseId = null;
      const { reading } = step.answers[0];
      reading.fields.asked_without_approval = null;
      delete reading.data.unapproved;
      for (const account of reading.data.accounts) delete account.waiting;
      steps.push(step);
    }
  }
  if (name === "merge.json") {
    // The extra look at failed checks may be the only one that sees the hold.
    const held = structuredClone(steps.find(({ ask, answers }) => ask.input.despite && answers[0].did));
    held.outside.splice(2);
    const pr = held.outside[1].body.data.node;
    pr.labels = { nodes: [{ name: "hold" }], totalCount: 1 };
    held.answers = [{ held: { version: pr.headRefOid, says: "It is on hold: the label “hold”, and GitHub does not say who set it. Nothing was merged." } }];
    steps.push(held);
  }
  for (const [at, step] of steps.entries()) {
    await play(step, folder).then((lines) => assert.deepEqual(lines, step.answers)).catch((error) => {
      throw new Error(`${name}, step ${at + 1}: ${error.message}`);
    });
  }
}

/** Without each of these a case has to fail. The first three are those that nobody noticed once. */
const FAULTS = [
  ["merge.json", "look.mjs", "checkHold?.(hold, pr?.headRefOid);", ""],
  ["merge-queue.json", "act.mjs", "  await stillFree();\n  await permission();", "  await permission();"],
  ["merge-queue.json", "act.mjs", "  await beforeWrite();\n  written = true;\n  return graphql", "  written = true;\n  return graphql"],
  ["comment.json", "github.mjs", "answer.status === 408 || answer.status >= 500", "false"],
  ["create.json", "github.mjs", "answer.status === 408 || answer.status >= 500", "false"],
  ["merge-queue.json", "act.mjs", ", expectedHeadOid: $head", ""],
  ["conversations.json", "look.mjs", "id isResolved isOutdated", "id isOutdated"],
  ["conversations.json", "look.mjs", "id isResolved isOutdated", "isResolved isOutdated"],
  ["many-files.json", "look.mjs", "MOST_FILES = 300", "MOST_FILES = 100"],
  ["skipped.json", "checks.mjs", '? "passed" : "passed_some_skipped"', '? "passed" : "passed"'],
  ["whose-check.json", "checks.mjs", "(app === null || check.checkSuite?.app?.databaseId === app)", "true"],
  ["whose-check.json", "checks.mjs", "if (!known) return null;", ""],
  ["apps-review.json", "evidence.mjs", ' && author?.__typename === "User"', ""],
  ["ask-review.json", "act.mjs", "organization.toLowerCase() !== owner.toLowerCase() || ", ""],
  ["ask-review.json", "act.mjs", "if (!names.some(", "if (false && !names.some("],
  ["merge-unsure.json", "act.mjs", " || pr.timelineItems.nodes.length > 0", ""],
  ["make-ready.json", "act.mjs", 'make_ready: (pr) => pr.state === "OPEN" && ', "make_ready: (pr) => "],
  ["accepted.json", "act.mjs", "|| commit !== version", "|| (commit && commit !== version)"],
  ["test-merge.json", "look.mjs", "checksOf(head.checks, test.checks,", "checksOf(head.checks, [],"],
  ["test-merge.json", "look.mjs", " && !unsettled", ""],
  ["test-merge.json", "checks.mjs", " || (check.on !== where && meets(check, one))", ""],
  ["merge.json", "act.mjs", "if (unnamed.length) no(", "if (false) no("],
  ["merge.json", "act.mjs", "if (seen !== version) no(", "if (false) no("],
  ["old-run.json", "checks.mjs", "newest(run(check), counting.filter(({ event }) => event === run(check).event))", "true"],
  ["old-run.json", "checks.mjs", "check.current && ", ""],
  ["old-run.json", "checks.mjs", "EVENTS.includes(run(check)?.event)", "!!run(check)"],
  ["old-run.json", "checks.mjs", "!silent.length && ", ""],
  ["waits-for-a-yes.json", "look.mjs", "tip?.oid === pr.headRefOid ? tip.checkSuites : null", "pr.statusCheckRollup ? tip.checkSuites : { nodes: [], pageInfo: { hasNextPage: false } }"],
  ["waits-for-a-yes.json", "checks.mjs", "silent.filter(({ conclusion }) => conclusion)", "silent"],
  ["waits-for-a-yes.json", "checks.mjs", "whole || left.stopped.length ? ", "whole ? "],
  ["create.json", "create.mjs", "if (made.head.sha !== id)", "if (false)"],
  ["create.json", "create.mjs", "base, draft });", "base });"],
  ["create.json", "create.mjs", "error instanceof Refused ? ", "true ? "],
  ["create.json", "create.mjs", "if (!name || rest.length)", "if (false)"],
  ["find.json", "main.mjs", "${ownerNow}/${nameNow}", "${owner}/${repository}"],
  ["odd-links.json", "github.mjs", "if (BELOW.test(host)) return false;", ""],
  ["two-servers.json", "github.mjs", "return tokens.get(host);", 'return tokens.get("github.com");'],
  ["two-servers.json", "github.mjs", "if (!signedIn(host)) throw denied(signIn(host), true);", ""],
  ["token.json", "github.mjs", ', redirect: "manual"', ""],
  ["token.json", "github.mjs", '.replaceAll(token, "…")', ""],
  ["asked.json", "look.mjs", "last.set(one.id,", "last.set(one.login ?? one.combinedSlug,"],
  ["asked.json", "look.mjs", "author.id === one.id", "author.login === one.login"],
  ["asked.json", "look.mjs", "one.id === team.id", "one.combinedSlug === team.combinedSlug"],
  ["asked.json", "look.mjs", " && submittedAt > at", ""],
  ["asked.json", "look.mjs", "if (!one) return null;", "if (!one) continue;"],
  ["asked.json", "look.mjs", 'if (one.__typename !== "Bot") ', ""],
  ["asked.json", "look.mjs", 'waits: __typename === "ReviewRequestedEvent"', "waits: true"],
  ["asked.json", "look.mjs", '"APPROVED" && commit?.oid === version', '"APPROVED"'],
  ["asked.json", "look.mjs", "hidden.size || ", ""],
  ["parts.json", "checks.mjs", " || at === 0", ""],
  ["parts.json", "checks.mjs", 'state !== "pending" || ', "true || "],
  ["parts.json", "checks.mjs", "(one.at === other.at ? 0 : one.at < other.at ? 1 : -1)", "0"],
  ["parts.json", "checks.mjs", "one.at === other.at ? 0 : ", ""],
  ["parts.json", "checks.mjs", "?? QUEUED", '?? ""'],
  ["parts.json", "look.mjs", "counted.every(isFine) && ", ""],
  ["parts.json", "look.mjs", "=> !required && follow", "=> follow"],
  ["why-failed.json", "checks.mjs", 'const SAYS_NO = "failure";', 'const SAYS_NO = "cancelled";'],
  ["why-failed.json", "checks.mjs", 'ended === SAYS_NO ? "failed" : "stopped"', '"failed"'],
  ["why-failed.json", "checks.mjs", 'lines.findLastIndex((line) => line.startsWith("##[error]"))', "-1"],
  ["why-failed.json", "checks.mjs", "text.length > LONGEST_SAID ?", "false ?"],
  ["why-failed.json", "checks.mjs", "says !== ended && says", "says"],
  ["why-failed.json", "checks.mjs", "      return null;", "      throw error;"],
  ["unknown.json", "github.mjs", "throw denied(missing ? HIDDEN", "throw new Refused(missing ? HIDDEN"],
  ["apps-review.json", "evidence.mjs", 'type: "app"', 'type: "person"'],
  ["why-failed.json", "github.mjs", "await reach(there)", "await reach(there, { headers: { authorization: `Bearer ${token}` } })"],
  ["why-failed.json", "github.mjs", '!there?.startsWith("https://")', "!there"],
  ["whose-check.json", "checks.mjs", "checks_not_run: whole ? ", "checks_not_run: true ? "],
  ["parts.json", "look.mjs", 'pr.mergeable === "UNKNOWN" || counted.every(isFine)', "true"],
  ["hold.json", "act.mjs", 'merges || action === "merge"', "merges"],
  ["hold.json", "act.mjs", "prepareMerge = merges ||", "prepareMerge ="],
  ["hold.json", "act.mjs", "if (on) throw", "if (false) throw"],
  ["hold.json", "act.mjs", "if (error instanceof Held)", "if (false)"],
  ["hold.json", "act.mjs", "if (on === null) no(", "if (false) no("],
  ["hold.json", "labels.mjs", '!hidden.has("labels") && pr.labels && shown.length === pr.labels.totalCount', "true"],
  ["hold.json", "labels.mjs", " && shown.length === pr.labels.totalCount", ""],
  ["hold.json", "labels.mjs", "shown.some((_, from) => shown.some((_, to) => shown.slice(from, to + 1).join(\"\") === all))", 'shown.join("").includes(all)'],
  ["hold.json", "labels.mjs", "shown.some((_, from) => shown.some((_, to) => shown.slice(from, to + 1).join(\"\") === all))", '` ${shown.join(" ")} `.includes(` ${words(wanted).join(" ")} `)'],
  ["hold-and-push.json", "act.mjs", "version: error.version", "version"],
  ["hold-and-push.json", "act.mjs", "if (node?.headRefOid !== version) no(", "if (false) no("],
  ["hold-and-push.json", "act.mjs", "      await stillFree();\n      no(", "      no("],
  ["hold-and-push.json", "act.mjs", "  const { on, by } = heldBy(", '  if (node?.headRefOid !== version) no("Another one.");\n  const { on, by } = heldBy('],
  ["hold.json", "labels.mjs", "label.includes(wanted)", "false"],
  ["hold.json", "labels.mjs", "findLast", "find"],
  ["merge-queue.json", "act.mjs", ".mergeQueueEntry.position}.`, version, asked: true }", ".mergeQueueEntry.position}.`, version }"],
  ["drafts.json", "look.mjs", "known(name, pr[name]?.filteredCount)", "pr[name]?.filteredCount ?? 0"],
  ["drafts.json", "look.mjs", "if (![readied, again].every(", "if (![readied, again].some("],
  ["drafts.json", "look.mjs", " || readied > 0", ""],
  ["drafts.json", "look.mjs", "itemTypes: CONVERT_TO_DRAFT_EVENT, last: 1) { filteredCount }", "itemTypes: CONVERT_TO_DRAFT_EVENT, last: 1) { totalCount }"],
];

async function withFault([name, file, right, wrong]) {
  const folder = mkdtempSync(join(tmpdir(), "pull-request-"));
  try {
    cpSync(HERE, folder, { recursive: true });
    const text = readFileSync(join(folder, file), "utf8");
    assert.equal(text.split(right).length, 2, `${file} does not have this once: ${right}`);
    writeFileSync(join(folder, file), text.replace(right, () => wrong));
    await assert.rejects(playCase(name, folder), `${name} does not notice ${file} without: ${right}`);
  } finally {
    rmSync(folder, { recursive: true });
  }
}

/** What the panel shows of a reading, as text, or what it says to Orchard once somebody taps `tapped`. An element that is made of text makes this fail. */
function panel({ title, link, version, fields, entries, data }, { actions, tapped } = {}) {
  class Element {
    children = []; style = { setProperty() {} }; dataset = {}; classList = { add() {} };
    append(...all) { this.children.push(...all); }
    replaceChildren(...all) { this.children = all; }
    setAttribute() {}
    focus() {}
    set textContent(text) { this.children = [text]; }
    get textContent() { return this.children.map((one) => (one instanceof Element ? one.textContent : String(one))).join(" "); }
    get firstChild() { return this.children[0]; }
    get lastChild() { return this.children.at(-1); }
    set innerHTML(_) { throw new Error("The panel makes elements of text"); }
    set outerHTML(_) { throw new Error("The panel makes elements of text"); }
  }
  const main = new Element();
  let hear;
  const said = [];
  const parent = { postMessage: (message) => said.push(message) };
  const document = {
    title: "", documentElement: new Element(), createElement: () => new Element(), createElementNS: () => new Element(),
    querySelector: () => main, querySelectorAll: () => [], getElementById: () => null,
  };
  const [, script] = readFileSync(join(HERE, "panel.html"), "utf8").match(/<script type="module">([^]*)<\/script>/);
  vm.runInNewContext(script, { document, parent, addEventListener: (_, listen) => { hear = listen; }, ResizeObserver: class { observe() {} } });
  const artifact = {
    title, link, version, state: "known", news: [], drafts: [], data, ...(actions && { actions }),
    fields: Object.fromEntries(Object.entries(fields).filter(([, value]) => value !== null)),
    entries: entries.map(({ by, where, ...entry }) => ({ ...entry, by: by.name, place: where })),
  };
  hear({ source: parent, data: { jsonrpc: "2.0", method: "ui/notifications/tool-result", params: { structuredContent: artifact } } });
  if (!tapped) return main.textContent;
  const all = (one) => (one instanceof Element ? [one, ...one.children.flatMap(all)] : []);
  all(main).find(({ id }) => id === tapped).onclick();
  return said.at(-1);
}

function reviewProof() {
  const author = { __typename: "User", databaseId: 7 };
  const before = { author, authorCanPushToRepository: true, commit: { oid: "now" }, state: "APPROVED", fullDatabaseId: "1" };
  const after = { ...before, state: "CHANGES_REQUESTED", fullDatabaseId: "2" };
  const pr = { headRefOid: "now", reviews: { pageInfo: {}, nodes: [before, after] } };
  const parts = () => evidence("example.org", pr, new Set(), { entries: [] }, [], true, [after]);
  assert.deepEqual(parts().votes.items.map((item) => item.counts), ["no", "yes"]);
  pr.headRefOid = "after a push";
  assert.deepEqual(parts().votes.items.map((item) => item.counts), ["no", "yes"]);
  assert.equal(parts().votes.items[1].version, "now");
  const earlier = evidence("example.org", pr, new Set(), { entries: [] }, [], true, [before]);
  assert.deepEqual(earlier.votes.items.map((item) => item.counts), ["no", "no"]);
  pr.headRefOid = "now";
  pr.reviews.nodes.reverse();
  assert.deepEqual(parts().votes.items.map((item) => item.counts), ["yes", "no"]);
  after.state = "DISMISSED";
  assert.deepEqual(parts().votes.items.map((item) => item.counts), ["no", "no"]);
  after.state = "APPROVED";
  after.author = { __typename: "Bot", databaseId: 7 };
  assert.equal(parts().votes.items[0].counts, "no");
  assert.equal(parts().votes.items[0].voterType, "app");
  after.author.__typename = "Mannequin";
  assert.equal(parts().votes.items[0].voterType, undefined);
  const talk = { comments: ["old", "new"], request: "old", earlierRequest: "old", partial: false };
  const trimmed = { entries: [{ id: "old", text: "x".repeat(500) }, { id: "new" }],
    data: { conversations: [talk] }, details: { parts: { discussion: { status: "complete", items: [] } } } };
  withinBudget("one", trimmed, 400);
  assert.deepEqual(talk, { comments: ["new"], partial: true });
  for (const key of ["discussion", "votes"]) {
    const items = Array.from({ length: 80 }, (_, i) => ({ entry: String(i) }));
    const reading = { details: { parts: { [key]: { items, status: "complete" } } } };
    withinBudget("one", reading, 400);
    assert.equal(items.at(-1).entry, "79");
    assert.equal(reading.details.parts[key].status, "partial");
  }
}
reviewProof();

async function sourceAnswers() {
  for (const [types, key] of [
    [["FORBIDDEN", "INTERNAL"], "unsure"],
    [["INSUFFICIENT_SCOPES", "RATE_LIMITED"], "unsure"],
    [["FORBIDDEN", "UNPROCESSABLE"], "refused"],
  ]) {
    const [, step] = read("merge-queue.json").steps;
    step.outside.at(-1).body.errors = types.map((type) => ({ type, message: type }));
    const [answer] = await play(step);
    assert.deepEqual(Object.keys(answer), [key], JSON.stringify({ types, answer }));
  }
  for (const data of [null, { viewer: null, node: null }, { viewer: { id: "one", login: "reader" }, node: null }]) {
    const step = read("unknown.json").steps.find(({ outside }) => outside?.[0]?.body?.errors?.[0]?.type === "RATE_LIMITED");
    step.outside[0].body = { data, errors: [{ type: "RATE_LIMITED", message: "Slow down" }] };
    assert.deepEqual(await play(step), step.answers);
  }
}

async function reviewComparison() {
  for (const name of ["parts.json", "why-failed.json"]) {
    const [, step] = read(name).steps;
    step.outside.splice(3);
    Object.assign(step.outside.at(-1), { status: 401, body: { message: "Expired" } });
    assert.equal((await play(step))[0].denied, true);
  }
  for (const hidden of [true, false]) {
    const [step] = read("test-merge.json").steps;
    const { body } = step.outside[0];
    if (hidden) body.errors = [{ path: ["node", "baseRefOid"] }];
    else body.data.node.baseRefOid = null;
    const { checks } = (await play(step))[0].reading.details.parts;
    assert.equal(checks.status, "partial");
    assert(checks.items.some((one) => one.result === "failed" && !one.testMerge));
  }
  const [step] = read("skipped.json").steps;
  const { node, viewer } = step.outside[0].body.data;
  const { headRefOid, baseRefOid, url } = node;
  step.ask.artifacts[0].diff = headRefOid;
  const file = { filename: "menu", patch: "-Tea\n+Coffee", additions: 1, deletions: 1 };
  const after = { viewer: { ...viewer }, node: { headRefOid, baseRefOid, url } };
  step.outside.push(
    { url: "https://api.github.com/repos/cafe/shop/pulls/12/files?per_page=100&page=1", status: 200, body: [file] },
    { method: "POST", url: "https://api.github.com/graphql", status: 200, body: { data: after } },
  );
  const [{ reading }] = await play(step);
  assert.deepEqual(reading.details.parts.diff, { status: "complete", items: [{ path: file.filename, patch: file.patch }] });
  const patchDenied = structuredClone(step);
  patchDenied.outside.pop();
  patchDenied.outside.at(-1).status = 403;
  assert.deepEqual((await play(patchDenied))[0].reading.details.parts.diff, { status: "denied" });
  patchDenied.outside.at(-1).status = 503;
  assert.deepEqual((await play(patchDenied))[0].reading.details.parts.diff, { status: "unknown" });
  patchDenied.outside.at(-1).status = 401;
  assert.equal((await play(patchDenied))[0].denied, true);
  const readDenied = { ...step, outside: [{ ...step.outside[0] }] };
  for (const expired of [readDenied, patchDenied]) {
    Object.assign(expired.outside.at(-1), {
      status: 401, body: { message: "Expired" },
      headers: { "retry-after": "30", date: "Fri, 25 Dec 2026 08:00:00 GMT" },
    });
    const [result] = await play(expired);
    assert.equal(result.denied, true);
    assert.equal(result.notBefore, "2026-12-25T08:00:30.000Z");
  }
  for (const type of ["NOT_FOUND", "FORBIDDEN", "INSUFFICIENT_SCOPES"]) {
    const refused = structuredClone(step);
    refused.outside.at(-1).body = { data: { viewer, node: null }, errors: [{ type, message: "Private" }] };
    assert.equal((await play(refused))[0].denied, true);
  }
  for (const status of [401, 403, 404, 503]) {
    const denied = structuredClone(step);
    denied.outside = [{ ...step.outside[0], status, body: { message: "Unavailable" } }];
    assert.equal((await play(denied))[0].denied, status === 503 ? undefined : true);
  }
  node.body = "a".repeat(16_001);
  assert.equal((await play(step))[0].reading.details.parts.discussion.status, "partial");
  for (const field of ["baseRefOid", "headRefOid", "url", "id"]) {
    const one = field === "id" ? after.viewer : after.node;
    const saved = one[field];
    one[field] = "changed";
    assert.match((await play(step))[0].unknown, /comparison changed/);
    one[field] = saved;
  }
  file.patch = "+" + "x".repeat(16_000);
  const [cut] = await play(step);
  assert.equal(cut.reading.details.parts.diff.status, "partial");
  assert(Buffer.byteLength(JSON.stringify(cut)) < 256 * 1024);
  delete file.patch;
  assert.deepEqual((await play(step))[0].reading.details.parts.diff, { status: "partial", items: [] });
}

async function longLists() {
  const [step] = read("skipped.json").steps;
  const { node } = step.outside[0].body.data;
  const { nodes } = node.statusCheckRollup.contexts;
  const passed = nodes.find(({ conclusion }) => conclusion === "SUCCESS");
  node.statusCheckRollup.contexts.nodes = [...Array.from({ length: 2000 }, (_, at) => ({ ...passed, name: `part ${at}` })), { ...passed, name: "the last one", conclusion: "FAILURE" }];
  node.baseRef.rules.nodes = [];
  const [{ reading }] = await play(step);
  const shown = panel(reading);
  assert.equal(reading.details.parts.checks.status, "partial");
  assert(Buffer.byteLength(JSON.stringify(reading)) < 256 * 1024);
  assert.equal(reading.fields.checks, "failed");
  assert.deepEqual(reading.data.cut, ["checks"]);
  assert.equal(reading.data.checks[0].name, "the last one");
  assert.deepEqual(reading.data.sums.checks, { failed: 1, missing: 0, running: 0, skipped: 0, passed: 2000 });
  assert.match(shown, /Checks: 2000 of 2001 passed/);
  assert.match(shown, /1 check failed\./);
  assert.match(shown, new RegExp(`Only ${reading.data.checks.length} of 2001 are here`));
}

/** Orchard refuses a name with something hidden in it or a space at its end, and cuts a field in the middle of one. */
function names() {
  const check = (name, state = "skipped") => ({ name, state, on: "head" });
  const alike = Array.from({ length: 18 }, (_, at) => check(`Rust tests on Linux, part ${at + 1} of 18`));
  const { checks_not_run: listed } = apart(alike, [], true);
  assert(listed.length <= 500);
  const all = listed.split("; ");
  const more = Number(all.pop().match(/^and (\d+) more$/)[1]);
  assert.deepEqual([all, all.length + more], [alike.slice(0, all.length).map(({ name }) => name), 18]);
  assert.equal(notPassed([check(`${"a".repeat(79)} b`, "failed")]), "a".repeat(79));
  assert.equal(notPassed([check(" lint;\n\u202eall ", "failed"), check("\u200b", "failed")]), "lint, all; a check without a name");
}

async function strangers() {
  const [{ reading }] = read("strangers.json").steps[0].answers;
  const shown = panel(reading);
  for (const text of ["<img src=x onerror=alert(1)>", "</script><script>alert(2)</script>", "<svg onload=alert(3)>", "<b>src</b>/"]) assert(shown.includes(text), `The panel does not show as text: ${text}`);
  const words = panel(read("skipped.json").steps[0].answers[0].reading);
  assert.match(words, /was skipped, and is required/);
  assert.doesNotMatch(words, /All \d+ checks passed/);
  const [failed, , unknown] = read("test-merge.json").steps.map(({ answers }) => panel(answers[0].reading));
  assert.match(failed, /failed on GitHub's test merge/);
  assert.match(unknown, /2 of 2 checks that can be seen passed/);
  assert.match(unknown, /Nobody can tell which ones are required/);
  assert.doesNotMatch(unknown, /All 2 checks passed/);
}

/** How it is merged at its place only Orchard says. Without that word the panel names no way of its own. */
function merges() {
  const [{ reading }] = read("conversations.json").steps[0].answers;
  const suggests = (actions) => JSON.parse(JSON.stringify(panel(reading, { actions, tapped: "merge" }).params));
  const { base } = reading.fields;
  for (const method of ["merge", "rebase"]) assert.deepEqual(suggests({ merge: { input: { method, base } } }), { action: "merge", input: { method, base } });
  assert.deepEqual(suggests(undefined), { action: "merge", input: { base } });
  assert.deepEqual(suggests({ merge: { input: { base } } }), { action: "merge", input: { base } });
}

async function fourAtOnce(all, run) {
  const left = [...all];
  await Promise.all(Array.from({ length: 4 }, async () => { while (left.length) await run(left.shift()); }));
}

// This tip is only the tip in the last reading. The owner approved the
// difference against the merge base, which may survive a later tip.
async function oneComparison() {
  const first = read("merge.json").steps[0];
  const [asked, labels, sent] = first.outside;
  const { node, viewer } = asked.body.data;
  const tip = "ab".repeat(20), from = "cd".repeat(20);
  const target = { repository: node.repository.nameWithOwner, number: node.number, base: node.baseRefName, tip, queue: false };
  const last = structuredClone(labels);
  last.body.data.viewer = viewer;
  Object.assign(last.body.data.node, node, { baseRefOid: tip, reviewDecision: null, autoMergeRequest: null });
  const compare = {
    ask: { question: "comparison", artifact: first.ask.artifact, account: viewer.id },
    outside: [last, {
      url: `https://api.github.com/repos/${target.repository}/compare/${tip}...${node.headRefOid}?per_page=1`,
      status: 200, body: { base_commit: { sha: tip }, merge_base_commit: { sha: from } },
    }],
  };
  assert.deepEqual(await play(compare), [{ comparison: { ...target, from, head: node.headRefOid } }]);
  const ask = { ...first.ask, comparison: target };
  const exact = (outside) => play({ ask, outside }, HERE, { yes: true }, true);
  assert.deepEqual(await exact([asked, last, sent]), first.answers);
  const moved = structuredClone(asked);
  moved.body.data.node.isMergeQueueEnabled = true;
  assert.ok((await exact([moved]))[0].refused);
  const switched = structuredClone(last);
  switched.body.data.viewer = { id: "other" };
  assert.ok((await exact([asked, switched]))[0].refused);
  for (const name of ["merge-queue.json", "make-ready.json"]) {
    const step = read(name).steps[0];
    const before = step.outside[0], write = step.outside.at(-1);
    before.body.data.viewer = viewer;
    const check = structuredClone(last);
    Object.assign(check.body.data.node, before.body.data.node);
    step.ask.account = viewer.id;
    step.ask.comparison = { ...target, queue: name === "merge-queue.json" };
    step.outside = [before, check, write];
    assert.deepEqual(await play(step), step.answers);
    step.outside.pop();
    check.body.data.node.baseRefOid = "ef".repeat(20);
    assert.ok((await play(step))[0].refused);
    check.body.data.node.baseRefOid = tip;
    check.body.data.node.labels = { nodes: [{ name: "hold" }], totalCount: 1 };
    assert.ok((await play(step))[0].held);
  }
  for (const changed of [
    { baseRefName: "elsewhere" }, { baseRefOid: "ef".repeat(20) },
    { headRefOid: "ee".repeat(20) }, { isMergeQueueEnabled: true }, { isInMergeQueue: true },
    { reviewDecision: "CHANGES_REQUESTED" }, { mergeStateStatus: "BLOCKED" }, { mergeStateStatus: "UNKNOWN" },
    { autoMergeRequest: { enabledAt: "2026-01-01T00:00:00Z" } },
  ]) {
    const newer = structuredClone(last);
    Object.assign(newer.body.data.node, changed);
    assert.ok((await exact([asked, newer]))[0].refused, JSON.stringify(changed));
  }
}
await oneComparison();

const { token } = JSON.parse(readFileSync(join(HERE, "artifact-type.json"), "utf8"));
assert.deepEqual(token.slice(-2), ["--hostname", "github.com"], "Without a name gh gives the token of its default server");
{
  const [step] = read("conversations.json").steps;
  const [first, second] = step.outside[0].body.data.node.threads.nodes;
  first.comments.nodes[0].isMinimized = true;
  second.comments.nodes[0].isMinimized = true;
  const [{ reading }] = await play(step);
  const talks = reading.data.conversations;
  assert.deepEqual(talks[0].comments, ["line-502"]);
  assert.equal(talks[0].partial, true);
  assert.deepEqual(talks.find(({ id }) => id === "PRRT_2").comments, []);
  assert(!reading.entries.some(({ id }) => id === "line-501" || id === "line-503"));
}
{
  const [step] = read("conversations.json").steps;
  const [thread] = step.outside[0].body.data.node.threads.nodes;
  const comment = thread.comments.nodes[0];
  thread.comments.nodes = [comment];
  step.outside[0].body.data.viewer.databaseId = 101;
  comment.updatedAt = comment.publishedAt;
  comment.pullRequestReview = { authorCanPushToRepository: true, author: { ...comment.author } };
  async function request() {
    const [{ reading }] = await play(step);
    return reading.data.conversations.find(({ id }) => id === thread.id)?.request;
  }
  assert.deepEqual(await request(), { viewer: "github.com/101", entry: "line-501", writer: "github.com/102", updated: comment.updatedAt });
  thread.isOutdated = true;
  const [{ reading }] = await play(step);
  const earlier = reading.data.conversations.find(({ id }) => id === thread.id);
  assert.equal(earlier.request, undefined);
  assert.deepEqual(earlier.earlierRequest, { viewer: "github.com/101", entry: "line-501", writer: "github.com/102", updated: comment.updatedAt });
  thread.isOutdated = false;
  for (const [item, field, changed] of [
    [comment.pullRequestReview, "authorCanPushToRepository", false],
    [comment.pullRequestReview.author, "databaseId", 103],
    [comment.pullRequestReview.author, "__typename", "Bot"],
    [comment.author, "__typename", "Bot"],
    [comment, "pullRequestReview", null],
    [comment, "author", null],
    [comment, "isMinimized", true],
    [comment, "body", "a".repeat(16_001)],
    [comment, "body", "A copy\n\n<!-- orchard:op-2 -->"],
    [thread, "isOutdated", true],
    [thread, "isResolved", true],
    [thread.comments.pageInfo, "hasPreviousPage", true],
  ]) {
    const was = item[field];
    item[field] = changed;
    assert.equal(await request(), undefined, field);
    item[field] = was;
  }
}
await fourAtOnce(readdirSync(join(HERE, "cases")).filter((name) => name.endsWith(".json")), (name) => playCase(name));
{
  const [step] = read("old-run.json").steps;
  const pr = step.outside[0].body.data.node;
  const [previous, current] = pr.tip.nodes[0].commit.checkSuites.nodes;
  previous.conclusion = "FAILURE";
  current.conclusion = "SUCCESS";
  const jobs = pr.statusCheckRollup.contexts.nodes;
  jobs[0].conclusion = "FAILURE";
  jobs.push({ ...jobs[1], name: "safety", conclusion: "SKIPPED" });
  pr.mergeStateStatus = "CLEAN";
  const [{ reading }] = await play(step);
  assert.equal(reading.fields.checks, "failed");
  assert.equal(reading.fields.checks_ended_well, false);
  assert.equal(reading.fields.not_passed, "safety");
  assert.equal(reading.fields.checks_failed, "safety");
  assert(reading.data.checks.some((job) => job.name === "safety" && job.required && job.state === "failed"));
  const merge = read("merge.json").steps[9];
  merge.outside = [merge.outside[0], ...step.outside];
  const [answer] = await play(merge);
  assert.match(answer.refused, /did not name them: safety/);
}
{
  const [step] = read("old-run.json").steps;
  const pr = step.outside[0].body.data.node;
  const [one] = pr.tip.nodes[0].commit.checkSuites.nodes;
  const jobs = pr.statusCheckRollup.contexts.nodes;
  pr.mergeStateStatus = "CLEAN";
  jobs[1].name = "safety";
  jobs[0].startedAt = "2026-12-01T09:03:00Z";
  one.updatedAt = jobs[0].completedAt = "2026-12-01T09:06:00Z";
  one.conclusion = jobs[0].conclusion = "FAILURE";
  const fields = async () => (await play(step))[0].reading.fields;
  assert.equal((await fields()).checks_failed, "safety");
  jobs[0].startedAt = "2026-12-01T08:59:00Z";
  assert.equal((await fields()).checks, "passed");
  jobs.shift();
  jobs[0].startedAt = "2026-12-01T09:04:30Z";
  one.conclusion = "CANCELLED";
  const replaced = await fields();
  assert.equal(replaced.checks_stopped, "");
  assert.equal(replaced.checks, "passed");
  assert(replaced.checks_ended_well);
  one.conclusion = "TIMED_OUT";
  const stopped = await fields();
  assert.equal(stopped.checks_stopped, "CI");
  assert(!stopped.checks_ended_well);
  one.conclusion = null;
  const queued = await fields();
  assert.equal(queued.checks_running, 1);
  assert.equal(queued.checks, "waiting");
  assert.equal(queued.checks_ended_well, false);
  one.conclusion = "CANCELLED";
  one.updatedAt = "2026-12-01T09:04:00Z";
  assert.equal((await fields()).checks, "passed");
  jobs[0].conclusion = "SKIPPED";
  const skipped = await fields();
  assert.equal(skipped.checks_stopped, "CI");
  assert(!skipped.checks_ended_well);
  jobs.push({ ...jobs[0], name: "Build", conclusion: "SUCCESS" });
  const partial = await fields();
  assert.equal(partial.checks_stopped, "");
  assert.equal(partial.checks_not_run, "safety");
  assert.equal(partial.checks, "passed_some_skipped");
  assert(partial.checks_ended_well);
  for (const end of ["TIMED_OUT", "ACTION_REQUIRED", "STARTUP_FAILURE"]) {
    one.conclusion = end;
    const strict = await fields();
    assert.equal(strict.checks_stopped, "CI");
    assert(!strict.checks_ended_well);
  }
}
// A local hold taken during the last label check stops both kinds of write.
for (const name of ["merge.json", "merge-queue.json"]) {
  const step = read(name).steps.find(({ answers }) => answers[0].did);
  step.outside.pop();
  const no = "On hold in Orchard.";
  assert.deepEqual(await play(step, HERE, { no }, true), [{ refused: no }]);
}
for (const action of ["merge", "comment"]) {
  const step = read(`${action}.json`).steps[0];
  step.ask.account = "first";
  step.outside = step.outside.slice(0, 1);
  const data = step.outside[0].body.data;
  data.viewer = { id: "other" };
  assert.match((await play(step))[0].accountChanged, /account changed/);
  data.viewer.id = "first";
  for (const no of ["Paused.", "You said no.", "The rule changed."]) {
    assert.deepEqual(await play(step, HERE, { no }), [{ refused: no }]);
  }
  assert.match((await play(step, HERE, null))[0].refused, /no answer/);
}
for (const action of ["comment", "answer"]) {
  const { steps } = read(`${action}.json`);
  const send = steps[0];
  const line = "From Orchard, for kim\n\n";
  send.ask.input.text = line + send.ask.input.text;
  const body = send.outside.at(-1).sends;
  body.body = line + body.body;
  assert.deepEqual(await play(send), send.answers);
  const recover = steps.find((step) => step.ask.question === "did_it" && step.answers[0].did);
  const pr = recover.outside[0].body.data.node;
  const comments = action === "comment" ? pr.comments : pr.reviewThreads.nodes[0].comments;
  const own = comments.nodes.find((one) => one.viewerDidAuthor);
  for (const text of [body.body, body.body.slice(line.length)]) {
    own.body = text;
    assert.deepEqual(await play(recover), recover.answers);
  }
  own.body = send.ask.input.text;
  assert.ok((await play(recover))[0].unsure);
}
await fourAtOnce(FAULTS, withFault);
await sourceAnswers();
await reviewComparison();
await longLists();
names();
await strangers();
merges();
{
  // The first page no longer includes a single line comment. The conversations still exist.
  const [step] = read("conversations.json").steps;
  const pr = step.outside[0].body.data.node;
  const [comment] = pr.comments.nodes;
  pr.comments.pageInfo.hasPreviousPage = true;
  pr.comments.nodes = Array.from({ length: 100 }, (_, i) => ({
    ...comment, fullDatabaseId: String(1000 + i), body: "Later", createdAt: "2027-01-01T00:00:00Z",
  }));
  const [{ reading }] = await play(step);
  assert.equal(reading.fields.open_conversations, 2);
  assert.deepEqual(reading.data.sums.conversations, { open: 2, resolved: 1 });
  assert.equal(reading.data.conversations.length, 3);
  assert(reading.data.conversations.every((one) => one.partial && !one.comments.length));
}
{
  const [step] = read("conversations.json").steps;
  const response = step.outside[0].body;
  response.data.node.threads = null;
  response.errors = [{ type: "FORBIDDEN", path: ["node", "threads"], message: "Resource not accessible" }];
  const [{ reading }] = await play(step);
  assert.equal(reading.fields.open_conversations, null);
}
{
  const [step] = read("conversations.json").steps;
  const threads = step.outside[0].body.data.node.threads;
  const [first] = threads.nodes;
  threads.nodes = Array.from({ length: 2400 }, (_, i) => ({ ...first, id: "thread-" + i, isResolved: false }));
  const [{ reading }] = await play(step);
  assert(reading.data.cut.includes("conversations"));
  assert(reading.data.conversations.length < 2400);
  assert.deepEqual(reading.data.sums.conversations, { open: 2400, resolved: 0 });
}
console.log(`All cases fit, and ${FAULTS.length} deliberate faults were noticed.`);

// Permission to post an assessment goes with one exact thread, draft and signed-in account.
{
  const [step] = read("answer.json").steps;
  const [initial, , post] = step.outside;
  const { node: pr } = initial.body.data;
  const viewer = { id: "signed", databaseId: 101 };
  initial.body.data.viewer = viewer;
  Object.assign(pr, { isDraft: true, headRefName: "topic" });
  const author = { __typename: "User", databaseId: 102, login: "sam" };
  const review = { authorCanPushToRepository: true, author };
  const updatedAt = "2026-01-01T10:00:00Z";
  const line = (fullDatabaseId, body, replyTo = null) => ({
    fullDatabaseId, body, replyTo, updatedAt, state: "SUBMITTED", isMinimized: false, viewerDidAuthor: false,
    author, pullRequestReview: review, pullRequest: pr,
  });
  const root = { fullDatabaseId: "501" };
  const nodes = [line("501", "Is the order right?"), line("502", "Which comes first?", root)];
  const thread = { id: "PRRT_1", isResolved: false, isOutdated: false, comments: { pageInfo: { hasPreviousPage: false }, nodes } };
  const readThread = { ...initial, sends: { variables: { id: thread.id } }, body: { data: { viewer, node: thread } } };
  const labels = { ...initial, body: { data: { node: { headRefOid: pr.headRefOid, labels: { totalCount: 0, nodes: [] }, labeled: { nodes: [] } } } } };
  step.ask.account = viewer.id;
  step.ask.operation = "review-orchard-01";
  step.ask.settings.orchardReview = JSON.stringify({
    thread: thread.id, writer: "github.com/102", updated: updatedAt, viewer: "github.com/101", account: viewer.id,
    repository: pr.repository.nameWithOwner, branch: pr.headRefName, base: pr.baseRefName, comments: nodes.map(({ body }) => [author.login, body]),
  });
  post.sends.body = post.sends.body.replace("op-7", step.ask.operation);
  Object.assign(post.body, { in_reply_to_id: 501, body: post.sends.body, user: { id: viewer.databaseId } });
  step.outside.splice(2, 0, readThread, labels);
  assert.deepEqual(await play(step), step.answers);
  const repair = { ...step.ask, settings: { ...step.ask.settings, orchardReview: JSON.stringify({ ...JSON.parse(step.ask.settings.orchardReview), repaired: true }) } };
  thread.isOutdated = true;
  assert.deepEqual(await play({ ...step, ask: repair }), step.answers);
  for (const [item, field, other] of [
    [thread, "isResolved", true], [nodes[1], "body", "Edited"], [nodes[1], "updatedAt", "later"],
    [review, "authorCanPushToRepository", false], [viewer, "databaseId", 105],
  ]) {
    const was = item[field];
    item[field] = other;
    const [answer] = await play({ ask: repair, outside: step.outside.slice(0, 3) });
    assert(answer.refused, field);
    item[field] = was;
  }
  thread.isOutdated = false;
  for (const [item, field, other] of [
    [pr, "isDraft", false], [pr, "state", "MERGED"], [pr, "baseRefName", "other"], [pr, "headRefName", "other"],
    [thread, "isResolved", true], [thread, "isOutdated", true], [nodes[1], "body", "Edited"],
    [nodes[0], "isMinimized", true], [nodes[1], "updatedAt", "later"], [review, "authorCanPushToRepository", false],
    [viewer, "databaseId", 105],
  ]) {
    const was = item[field];
    item[field] = other;
    const [answer] = await play({ ...step, outside: step.outside.slice(0, 3) });
    assert(answer.refused, field);
    item[field] = was;
  }
  for (const invalid of ["null", "", "false", "0", undefined]) {
    const ask = { ...step.ask, settings: { ...step.ask.settings, orchardReview: invalid } };
    assert((await play({ ask, outside: step.outside.slice(0, 2) }))[0].refused);
  }
  const received = { ...line("590", post.body.body, root), viewerDidAuthor: true };
  nodes.push(received);
  const lost = { ask: { ...step.ask, question: "did_it" }, outside: [readThread] };
  assert.deepEqual(await play(lost), step.answers);
  for (const [field, value] of [["body", "different"], ["viewerDidAuthor", false], ["replyTo", null]]) {
    const was = received[field];
    received[field] = value;
    assert((await play(lost))[0].unsure);
    received[field] = was;
  }
}
