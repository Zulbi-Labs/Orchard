// A small Jira for the tests, on 127.0.0.1. It answers in the shapes of Atlassian's documentation, and refuses what that does not have.
// It shows that the program and the documentation fit together. It cannot show that the real Jira does what is written there.
import assert from "node:assert/strict";
import { createServer } from "node:http";

export const NOW = "Fri, 25 Dec 2026 09:00:00 GMT";
const CATEGORIES = { to_do: { id: 2, key: "new", name: "To Do" }, in_progress: { id: 4, key: "indeterminate", name: "In Progress" }, done: { id: 3, key: "done", name: "Done" } };
const SPRINT = "customfield_10020";

/** A workflow of somebody's own. `steps` are `[number, name, to, wanted fields]` for each state, by its number. */
const STATES = { 1: ["Backlog", "to_do"], 2: ["In der Küche 🍳", "in_progress"], 3: ["Tasting", "in_progress"], 4: ["Served", "done"], 5: ["Thrown away", "done"] };
const STEPS = {
  1: [["11", "Start cooking", 2]],
  2: [["21", "Hand to tasting", 3], ["22", "Put back", 1], ["23", "Throw away", 5, ["resolution"]]],
  3: [["31", "Good", 4], ["32", "Again", 2], ["33", "Very good", 4]],
  4: [["41", "Open again", 1]],
  5: [],
};

const PEOPLE = [["kim", "Kim Lee"], ["ana", "Ana Ünal"], ["bo", "Bo Kim"], ["bo2", "Bo Kim"], ["kimb", "Kimberly Oak"]];

export class Jira {
  requests = [];
  wrong = [];
  /** `{ on: "POST /comment", does }`. Each happens once, and gives another answer or changes something first. */
  troubles = [];
  page = 100;
  /** Who may not have the ticket. */
  barred = [];
  minute = 0;

  constructor({ base = "acme.atlassian.net", api = `https://${base}/rest/api/3`, says = `Basic ${Buffer.from("kim@acme.example:a-recorded-token").toString("base64")}`, cloud = true } = {}) {
    Object.assign(this, { base, api, says, cloud, steps: structuredClone(STEPS), states: structuredClone(STATES) });
    this.people = Object.fromEntries(PEOPLE.map(([id, displayName]) => [id, {
      self: `https://${base}/rest/api/${cloud ? 3 : 2}/user?${cloud ? "accountId" : "username"}=${id}`, displayName, active: true, emailAddress: `${id}@acme.example`,
      ...(cloud ? { accountId: `5b10${id}`, accountType: "atlassian" } : { name: id, key: `JIRAUSER-${id}` }),
    }]));
    this.ticket = {
      id: "10042", key: "SHOP-12", before: [], shown: true, comments: [], history: [], marks: {},
      fields: {
        summary: "New menu", description: this.words("The old one is from last year."), status: this.state(1), project: { id: "10000", key: "SHOP", name: "Shop" },
        issuetype: { id: "10001", name: "Story", subtask: false }, priority: { id: "3", name: "Medium" }, assignee: null, creator: this.people.kim, reporter: this.people.ana,
        created: "2026-12-01T08:00:00.000+0000", updated: "2026-12-01T08:00:00.000+0000", fixVersions: [], resolution: null, issuelinks: [], [SPRINT]: null,
      },
    };
  }

  words(text) {
    return this.cloud ? { type: "doc", version: 1, content: [{ type: "paragraph", content: [{ type: "text", text }] }] } : text;
  }

  state(id) {
    const [name, category] = this.states[id];
    return { self: `https://${this.base}/rest/api/3/status/${id}`, id: String(id), name, statusCategory: CATEGORIES[category] };
  }

  time() {
    return new Date(Date.parse("2026-12-20T08:00:00Z") + this.minute++ * 60_000).toISOString().replace("Z", "+0000");
  }

  /** What another person does there. */
  write(who, body, more = {}) {
    const at = this.time();
    const one = { id: String(30_000 + this.ticket.comments.length), author: this.people[who], updateAuthor: this.people[who], body: typeof body === "string" ? this.words(body) : body, created: at, updated: at, ...more };
    this.ticket.comments.push(one);
    return one;
  }

  change(who, field, fieldId, value, from, to, more = {}) {
    if (fieldId) this.ticket.fields[fieldId] = value;
    this.ticket.history.push({ id: String(70_000 + this.ticket.history.length), author: this.people[who], created: this.time(), items: [{ field, fieldtype: "jira", ...(this.cloud && { fieldId: fieldId ?? field.toLowerCase() }), from: null, fromString: from, to: null, toString: to }], ...more });
  }

  move(who, id, more) {
    const state = this.state(id);
    this.change(who, "status", "status", state, this.ticket.fields.status.name, state.name, more);
  }

  link(type, side, key, state) {
    const other = { id: "10050", key, self: `https://${this.base}/rest/api/3/issue/10050`, fields: { summary: "Buy a stove", status: state ? this.state(state) : { name: "Hidden" } } };
    this.ticket.fields.issuelinks.push({ id: String(500 + this.ticket.fields.issuelinks.length), type, [side]: other });
  }

  async listen() {
    this.server = createServer(async (request, response) => {
      const sent = JSON.parse(Buffer.concat(await request.toArray()).toString() || "null");
      const url = request.url.slice(1);
      let answer;
      try {
        answer = this.answer(request.method, url, request.headers.authorization, sent);
      } catch (error) {
        this.wrong.push(`${request.method} ${url}: ${error.message}`);
        answer = { status: 501 };
      }
      const { status = 200, headers = {}, body = null, lost = false } = answer;
      // As it was then, because the ticket goes on changing.
      this.requests.push(structuredClone({ method: request.method, url, sent, status, headers, body }));
      if (lost) return request.socket.destroy();
      response.writeHead(status, { date: NOW, "content-type": typeof body === "string" ? "text/html" : "application/json", ...headers });
      return response.end(body === null ? "" : typeof body === "string" ? body : JSON.stringify(body));
    });
    await new Promise((ready) => this.server.listen(0, "127.0.0.1", ready));
    return `http://127.0.0.1:${this.server.address().port}`;
  }

  answer(method, url, says, sent) {
    assert(url.startsWith(`${this.api}/`), "This is another address");
    const { pathname, searchParams } = new URL(url);
    const path = pathname.slice(new URL(this.api).pathname.length);
    const asks = Object.fromEntries(searchParams);
    const at = this.troubles.findIndex(({ on }) => on.split(" ")[0] === method && path.endsWith(on.split(" ")[1]));
    const own = () => this.own(method, path, asks, says, sent);
    return at < 0 ? own() : this.troubles.splice(at, 1)[0].does(own) ?? own();
  }

  own(method, path, asks, says, sent) {
    const gone = { status: 404, body: { errorMessages: ["Issue does not exist or you do not have permission to see it."], errors: {} } };
    const only = (...names) => assert.deepEqual(Object.keys(asks).filter((name) => !names.includes(name)), [], "It asks for something that the documentation does not have");
    if (says !== this.says) {
      const headers = { "x-seraph-loginreason": "AUTHENTICATED_FAILED" };
      return path === "/myself" ? { status: 401, headers, body: "Client must be authenticated to access this resource." } : { ...gone, headers };
    }
    if (path === "/myself") return { body: this.people.kim };
    if (path === "/user/search" || path === "/user/assignable/search") {
      const all = Object.values(this.people);
      const begins = (query) => (one) => [one.displayName, one.emailAddress, one.name].some((text) => (
        text?.toLowerCase().split(" ").some((_, at, words) => words.slice(at).join(" ").startsWith(query.toLowerCase()))));
      const may = (one) => !this.barred.includes(one);
      if (path === "/user/search") {
        assert(this.cloud, "A server of one's own finds nobody by such a query");
        only("query", "startAt", "maxResults");
        const from = Number(asks.startAt ?? 0);
        return { body: all.filter(begins(asks.query)).slice(0, 1000).slice(from, from + Math.min(Number(asks.maxResults ?? 50), this.page)) };
      }
      assert.equal(asks.issueKey, this.ticket.key);
      // With a query the Cloud gives those of the first users who may have it, and nobody can tell how many it left out.
      only(this.cloud ? "accountId" : "username", "issueKey", ...(this.cloud ? [] : ["maxResults"]));
      if (this.cloud) return { body: all.filter((one) => one.accountId === asks.accountId && may(one)) };
      return { body: all.filter(begins(asks.username)).filter(may).slice(0, Math.min(Number(asks.maxResults ?? 50), 100)) };
    }
    const mark = path.match(/^\/comment\/(\d+)\/properties\/([\w.-]+)$/);
    if (mark) {
      const value = this.ticket.marks[mark[1]]?.[mark[2]];
      return value ? { body: { key: mark[2], value } } : { status: 404, body: { errorMessages: [`The property ${mark[2]} does not exist.`], errors: {} } };
    }
    const [, name, part = ""] = path.match(/^\/issue\/([^/]+)(\/.*)?$/) ?? assert.fail("There is no such address");
    const { ticket } = this;
    if (!ticket.shown || ![ticket.id, ticket.key, ...ticket.before].includes(name)) return gone;
    return this[`${method} ${part}`]?.(asks, sent, only) ?? assert.fail("There is no such address");
  }

  "GET "(asks, _, only) {
    only("fields", "expand");
    const { id, key, fields, history } = this.ticket;
    const schema = { summary: { type: "string", system: "summary" }, [SPRINT]: { type: "array", items: "json", custom: "com.pyxis.greenhopper.jira:gh-sprint", customId: 10020 } };
    const expand = (asks.expand ?? "").split(",");
    if (this.cloud) assert(!expand.includes("changelog"), "The Cloud has pages for that");
    const names = asks.fields.split(",");
    const some = names[0] === "*all" ? fields : Object.fromEntries(names.map((one) => [one, fields[one]]));
    return { body: { id, key, self: `${this.api}/issue/${id}`, fields: some, ...(expand.includes("schema") && { schema }), ...(expand.includes("changelog") && { changelog: { startAt: 0, maxResults: history.length, total: history.length, histories: history } }) } };
  }

  "GET /transitions"(asks, _, only) {
    only("expand");
    const field = (key, required) => ({ required, key, name: key === "resolution" ? "Resolution" : "Summary", hasDefaultValue: false, operations: ["set"], schema: { type: key, system: key } });
    const steps = this.steps[this.ticket.fields.status.id].map(([id, name, to, wants = []]) => (
      { id, name, to: this.state(to), hasScreen: wants.length > 0, isAvailable: true, fields: asks.expand === "transitions.fields" ? Object.fromEntries([["summary", true], ...wants.map((one) => [one, true])].map(([key, required]) => [key, field(key, required)])) : undefined }));
    return { body: { expand: "transitions", transitions: steps } };
  }

  "POST /transitions"(_, sent) {
    assert.deepEqual(Object.keys(sent).filter((name) => !["transition", "historyMetadata", "fields", "update"].includes(name)), []);
    const step = this.steps[this.ticket.fields.status.id].find(([id]) => id === sent.transition.id);
    if (!step) return { status: 400, body: { errorMessages: ["It seems that you have tried to perform an illegal workflow operation."], errors: {} } };
    if (step[3]) return { status: 400, body: { errorMessages: [], errors: { [step[3][0]]: "Resolution is required." } } };
    this.move("kim", step[2], { historyMetadata: sent.historyMetadata });
    return { status: 204 };
  }

  "PUT /assignee"(_, sent) {
    const name = this.cloud ? "accountId" : "name";
    assert.deepEqual(Object.keys(sent), [name]);
    const person = Object.values(this.people).find((one) => one[name] === sent[name]) ?? null;
    if (sent[name] && !person) return { status: 400, body: { errorMessages: [], errors: { assignee: "User does not exist." } } };
    this.change("kim", "assignee", "assignee", person, this.ticket.fields.assignee?.displayName ?? null, person?.displayName ?? null);
    return { status: 204 };
  }

  "GET /comment"(asks, _, only) {
    only("startAt", "maxResults", "orderBy");
    const all = asks.orderBy === "-created" ? this.ticket.comments.toReversed() : this.ticket.comments;
    const most = Math.min(Number(asks.maxResults ?? 50), this.page);
    return { body: { startAt: Number(asks.startAt), maxResults: most, total: all.length, comments: all.slice(Number(asks.startAt), Number(asks.startAt) + most) } };
  }

  "POST /comment"(_, sent) {
    assert.equal(typeof sent.body, this.cloud ? "object" : "string");
    if (this.cloud) {
      assert(sent.body.type === "doc" && sent.body.version === 1 && sent.body.content.length);
      for (const { type, content } of sent.body.content) assert(type === "paragraph" && content.every((one) => one.type === "hardBreak" || (one.type === "text" && one.text)), "A text must not be empty");
    }
    const one = this.write("kim", sent.body);
    this.ticket.marks[one.id] = Object.fromEntries((sent.properties ?? []).map(({ key, value }) => [key, value]));
    return { status: 201, body: one };
  }

  "GET /changelog"(asks, _, only) {
    assert(this.cloud, "A server of one's own has no pages for that");
    only("startAt", "maxResults");
    const { history } = this.ticket;
    const [from, most] = [Number(asks.startAt), Math.min(Number(asks.maxResults), this.page)];
    return { body: { self: `${this.api}/issue/${this.ticket.id}/changelog`, startAt: from, maxResults: most, total: history.length, isLast: from + most >= history.length, values: history.slice(from, from + most) } };
  }
}
