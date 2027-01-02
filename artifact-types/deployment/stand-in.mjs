// A small GitHub for the tests and the demo, on 127.0.0.1. Its answers have the shapes that public repositories gave in December 2026.
// It shows that the program understands those. It cannot show that GitHub goes on answering like this.
import assert from "node:assert/strict";
import { createServer } from "node:http";

export const NOW = "Fri, 25 Dec 2026 09:00:00 GMT";
/** A commit of the made-up history: `sha(3)` is the third merge. */
export const sha = (of) => String(of).repeat(40).slice(0, 40);

export class GitHub {
  requests = [];
  wrong = [];
  /** `{ on: "POST /graphql", does }`. Each happens once, and gives another answer or changes something first. */
  troubles = [];
  /** The newest one first, as GitHub gives them. */
  deployments = [];
  page = 100;
  minute = 0;
  next = 9001;
  mayRead = true;
  /** Nine merges on one line. */
  parents = new Map(Array.from({ length: 9 }, (_, at) => [sha(at + 1), at ? [sha(at)] : []]));

  constructor({ host = "github.com", api = "https://api.github.com", graph = `${api}/graphql`, says = "Bearer a-recorded-token", owner = "cafe", name = "shop", id = "R_kgDOShop", place = "production" } = {}) {
    Object.assign(this, { host, api, graph, says, owner, name, id, place });
  }

  time() {
    return new Date(Date.parse("2026-12-20T08:00:00Z") + this.minute++ * 60_000).toISOString().replace(".000Z", "Z");
  }

  /** Each of `states` comes a minute after the one before. */
  deploy(commit, ...states) {
    const one = { databaseId: this.next++, commitOid: commit, createdAt: this.time(), task: "deploy", latestEnvironment: this.place, description: null, by: "kim", states: [] };
    this.deployments.unshift(one);
    for (const state of states) this.say(one, state);
    return one;
  }

  /** GitHub makes the ones before inactive by itself once another one succeeded. */
  say(one, state, { url = "", keeps = false } = {}) {
    one.states.unshift({ state, createdAt: this.time(), environmentUrl: url });
    if (state !== "SUCCESS" || keeps) return;
    for (const other of this.deployments) if (other !== one && other.states[0]?.state === "SUCCESS") other.states.unshift({ state: "INACTIVE", createdAt: this.time(), environmentUrl: "" });
  }

  /** The one that ended last, and not the one that was created last. Public repositories showed that. */
  get ended() {
    const ends = this.deployments.flatMap((one) => one.states.filter(({ state }) => ["SUCCESS", "FAILURE", "ERROR"].includes(state)).map(({ createdAt }) => ({ one, createdAt })));
    const last = ends.reduce((known, end) => (known && known.createdAt >= end.createdAt ? known : end), undefined);
    return last ? { databaseId: last.one.databaseId } : null;
  }

  /** The history that a commit has. Undefined for one that GitHub does not know. */
  history(commit) {
    if (!this.parents.has(commit)) return undefined;
    const all = new Set([commit]);
    for (const one of all) for (const parent of this.parents.get(one) ?? []) all.add(parent);
    return all;
  }

  relation(base, head) {
    const [ofBase, ofHead] = [this.history(base), this.history(head)];
    if (!ofBase || !ofHead || ofBase.isDisjointFrom(ofHead)) return undefined;
    if (base === head) return "identical";
    return ofHead.has(base) ? "ahead" : ofBase.has(head) ? "behind" : "diverged";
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
      const { status = 200, headers = {}, body = null } = answer;
      this.requests.push(structuredClone({ method: request.method, url, sent, status, headers, body }));
      response.writeHead(status, { date: NOW, "content-type": "application/json", ...headers });
      response.end(typeof body === "string" ? body : JSON.stringify(body));
    });
    await new Promise((ready) => this.server.listen(0, "127.0.0.1", ready));
    return `http://127.0.0.1:${this.server.address().port}`;
  }

  answer(method, url, says, sent) {
    const path = url === this.graph ? "/graphql" : url.startsWith(`${this.api}/`) ? url.slice(this.api.length) : assert.fail("This is another address");
    const at = this.troubles.findIndex(({ on }) => on.split(" ")[0] === method && path.startsWith(on.split(" ")[1]));
    const own = () => this.own(method, path, says, sent);
    return at < 0 ? own() : this.troubles.splice(at, 1)[0].does(own) ?? own();
  }

  own(method, path, says, sent) {
    if (says !== this.says) return { status: 401, body: { message: "Bad credentials", status: "401" } };
    if (path === "/graphql") {
      assert.equal(method, "POST");
      assert(!sent.query.includes("mutation"), "It wants to change something");
      return { body: sent.variables.id ? this.look(sent.variables) : this.find(sent.variables) };
    }
    assert.equal(method, "GET", "It wants to change something");
    const [, repository, base, head] = path.match(/^\/repos\/([^/]+\/[^/]+)\/compare\/([0-9a-f]+)\.\.\.([0-9a-f]+)\?per_page=1&page=2$/) ?? assert.fail("There is no such address");
    const status = repository === `${this.owner}/${this.name}` && this.mayRead && this.relation(base, head);
    return status ? { body: { status, files: [] } } : { status: 404, body: { message: "Not Found", status: "404" } };
  }

  isHere(place) {
    return this.place?.toLowerCase() === place.toLowerCase();
  }

  get about() {
    return { name: this.name, nameWithOwner: `${this.owner}/${this.name}`, url: `https://${this.host}/${this.owner}/${this.name}` };
  }

  find({ owner, name, place }) {
    if (`${owner}/${name}`.toLowerCase() !== `${this.owner}/${this.name}`.toLowerCase()) {
      return { data: { repository: null }, errors: [{ type: "NOT_FOUND", path: ["repository"], message: `Could not resolve to a Repository with the name '${owner}/${name}'.` }] };
    }
    const environment = this.isHere(place) ? { name: this.place } : null;
    const missing = { type: "NOT_FOUND", path: ["repository", "environment"], message: `Could not resolve to an Environment with the name ${place}` };
    return { data: { repository: { id: this.id, ...this.about, environment } }, ...(!environment && { errors: [missing] }) };
  }

  look({ id, place, places, after }) {
    assert.deepEqual(places, [place]);
    if (id !== this.id) return { data: { viewer: { login: "kim" }, node: null }, errors: [{ type: "NOT_FOUND", path: ["node"], message: `Could not resolve to a node with the global id of '${id}'` }] };
    const environment = this.isHere(place) ? { name: this.place, latestCompletedDeployment: this.ended } : null;
    const errors = environment ? [] : [{ type: "NOT_FOUND", path: ["node", "environment"], message: `Could not resolve to an Environment with the name ${place}` }];
    let deployments = null;
    if (this.mayRead) {
      const from = after ? Number(after) : 0;
      const nodes = this.deployments.slice(from, from + this.page).map(({ states, by, ...one }) => ({
        ...one, creator: { __typename: "User", login: by, databaseId: 7 }, statuses: { totalCount: states.length, nodes: states.slice(0, 20) },
      }));
      const hasNextPage = from + this.page < this.deployments.length;
      deployments = { totalCount: this.deployments.length, pageInfo: { hasNextPage, endCursor: String(from + nodes.length) }, nodes };
    } else errors.push({ type: "FORBIDDEN", path: ["node", "deployments"], message: "Resource not accessible by personal access token" });
    return { data: { viewer: { login: "kim" }, node: { ...this.about, environment, deployments } }, ...(errors.length && { errors }) };
  }
}
