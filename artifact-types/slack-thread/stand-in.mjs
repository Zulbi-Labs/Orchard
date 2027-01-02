// A small Slack for the tests, on 127.0.0.1. It answers in the shapes of Slack's documentation, and refuses what that does not have.
// It shows that the program and the documentation fit together. It cannot show that the real Slack does what is written there.
import assert from "node:assert/strict";
import { createServer } from "node:http";

export const NOW = "Fri, 25 Dec 2026 09:00:00 GMT";
export const TOKEN = "a-recorded-token";
/** Of a person in the same workspace, if a test adds it to `accounts`. */
export const KIMS = "the-token-of-kim";
export const ROOT = "1782000000.000100";
export const LINK = `https://acme.slack.com/archives/C0KITCHEN/p${ROOT.replace(".", "")}`;

const PEOPLE = [["U0KIM", "Kim Lee"], ["U0ANA", "Ana Ünal"], ["U0BO", "Bo Kim"]];
/** Slack gives a sign back by its name, and writes the address of a link in marks. */
const GIVES = { "🍳": ":fried_egg:", "👍🏽": ":+1::skin-tone-4:", "❤️": ":heart:" };
const parsed = (text) => text.replace(/🍳|👍🏽|❤️/gu, (sign) => GIVES[sign])
  .replace(/https?:\/\/[^\s<>|]+/g, (url) => `<${url}>`).replace(/(?<![\w/.:])[a-z]+\.example\b/g, (name) => `<http://${name}|${name}>`);

export class Slack {
  requests = [];
  wrong = [];
  /** `{ on: "chat.postMessage", does }`. Each happens once, and gives another answer or changes something first. */
  troubles = [];
  page = 1000;
  minute = 0;
  /** Whether the time of an answer gives only that answer. The documentation leaves it open. */
  alone = true;
  shown = true;
  joined = true;
  scopes = ["channels:history", "channels:read", "users:read", "chat:write", "reactions:write"];

  constructor({ person = false, team = "T0ACME", host = "acme.slack.com", token = TOKEN, org, root = ROOT } = {}) {
    Object.assign(this, { team, host, org, root, accounts: { [token]: person } });
    this.channel = {
      id: "C0KITCHEN", name: "kitchen", is_channel: true, is_group: false, is_im: false, is_mpim: false, is_private: false, created: 1781000000, creator: "U0KIM",
      is_archived: false, is_frozen: false, is_general: false, is_member: true, is_shared: false, is_ext_shared: false, is_org_shared: false, is_pending_ext_shared: false,
    };
    const user = (id, name, more) => [id, { id, team_id: team, name: name.split(" ")[0].toLowerCase(), real_name: name, deleted: false, is_bot: false, profile: { real_name: name, display_name: name }, ...more }];
    this.people = Object.fromEntries([...PEOPLE.map(([id, name]) => user(id, name)), user("U0ORCH", "Orchard", { is_bot: true })]);
    this.bots = { B0ORCH: { id: "B0ORCH", deleted: false, name: "Orchard", app_id: "A0ORCH", user_id: "U0ORCH" }, B0STOVE: { id: "B0STOVE", deleted: false, name: "Stove alarm", app_id: "A0STOVE" } };
    this.messages = [{ type: "message", user: "U0ANA", text: "Do we have a new menu?", ts: this.root }];
  }

  /** What another person does there. */
  write(user, text, more = {}) {
    const ts = `${1782000060 + this.minute++ * 60}.000200`;
    const one = { type: "message", ...(user && { user }), text, ts, thread_ts: this.root, parent_user_id: "U0ANA", ...more };
    this.messages.push(one);
    this.messages[0].thread_ts = this.root;
    return one;
  }
  edit(message, text, user = message.user) {
    Object.assign(message, { text, edited: { user, ts: "1782009999.000000" } });
  }
  /** The first one leaves something in its place, as people who use Slack describe it. The documentation does not. */
  remove(message) {
    const at = this.messages.indexOf(message);
    if (at) this.messages.splice(at, 1);
    else this.messages[0] = { type: "message", subtype: "tombstone", user: "USLACKBOT", text: "This message was deleted.", hidden: true, ts: this.root, thread_ts: this.root };
  }

  async listen() {
    this.server = createServer(async (request, response) => {
      const text = Buffer.concat(await request.toArray()).toString();
      const url = request.url.slice(1);
      let answer;
      try {
        if (request.method === "GET") assert.equal(text, "", "A question has no body");
        else assert.equal(request.headers["content-type"], "application/json; charset=utf-8");
        answer = this.answer(request.method, url, request.headers.authorization, JSON.parse(text || "null"));
      } catch (error) {
        this.wrong.push(`${request.method} ${url}: ${error.message}`);
        answer = { status: 501, body: {} };
      }
      const { status = 200, headers = {}, body, lost = false } = answer;
      // As it was then, because the thread goes on changing.
      this.requests.push(structuredClone({ method: request.method, url, sent: JSON.parse(text || "null"), status, headers, body }));
      if (lost) return request.socket.destroy();
      response.writeHead(status, { date: NOW, "content-type": typeof body === "string" ? "text/html" : "application/json; charset=utf-8", ...headers });
      return response.end(typeof body === "string" ? body : JSON.stringify(body));
    });
    await new Promise((ready) => this.server.listen(0, "127.0.0.1", ready));
    return `http://127.0.0.1:${this.server.address().port}`;
  }

  answer(method, url, says, sent) {
    const { origin, pathname, searchParams } = new URL(url);
    assert.equal(origin, "https://slack.com", "This is another address");
    const name = pathname.replace(/^\/api\//, "");
    const args = method === "GET" ? Object.fromEntries(searchParams) : sent;
    const own = () => ({ body: this.own(method, name, args, says) });
    const at = this.troubles.findIndex(({ on }) => on === name);
    return at < 0 ? own() : this.troubles.splice(at, 1)[0].does(own) ?? own();
  }

  own(method, name, args, says) {
    const no = (error, more) => ({ ok: false, error, ...more });
    this.person = this.accounts[says?.replace("Bearer ", "")];
    if (this.person === undefined) return no("invalid_auth");
    this.me = this.person ? "U0KIM" : "U0ORCH";
    const [does, names, scope] = {
      "auth.test": ["POST", []],
      "conversations.info": ["GET", ["channel"], "channels:read"],
      "conversations.replies": ["GET", ["channel", "ts", "limit", "cursor", "include_all_metadata"], "channels:history"],
      "users.info": ["GET", ["user"], "users:read"],
      "bots.info": ["GET", ["bot"], "users:read"],
      "chat.getPermalink": ["GET", ["channel", "message_ts"]],
      "chat.postMessage": ["POST", ["channel", "thread_ts", "text", "reply_broadcast", "unfurl_links", "unfurl_media", "metadata"], "chat:write"],
      "reactions.add": ["POST", ["channel", "timestamp", "name"], "reactions:write"],
    }[name] ?? assert.fail("There is no such method");
    assert.equal(method, does);
    assert.deepEqual(Object.keys(args).filter((one) => !names.includes(one)), [], "It asks for something that it does not need or that the documentation does not have");
    if (scope && !this.scopes.includes(scope)) return no("missing_scope", { needed: scope, provided: this.scopes.join(",") });
    if ("channel" in args && (args.channel !== this.channel.id || !this.shown)) return no("channel_not_found");
    return this[name](args, no);
  }

  "auth.test"() {
    const more = { ...(!this.person && { bot_id: "B0ORCH" }), ...(this.org && { enterprise_id: this.org }), is_enterprise_install: false };
    return { ok: true, url: `https://${this.host}/`, team: "Acme", user: this.people[this.me].name, team_id: this.team, user_id: this.me, ...more };
  }

  "conversations.info"() {
    return { ok: true, channel: this.channel };
  }

  "conversations.replies"({ ts, limit, cursor, include_all_metadata: whole }, no) {
    if (!this.joined) return no("not_in_channel");
    assert(Number(limit) >= 1 && Number(limit) <= 200);
    if (!this.messages.some((one) => one.ts === ts || one.thread_ts === ts)) return no("thread_not_found");
    const answer = this.alone && ts !== this.root && this.messages.find((one) => one.ts === ts);
    if (answer) return { ok: true, messages: [answer], has_more: false };
    const from = cursor ? Number(Buffer.from(cursor, "base64").toString().split(":")[1]) : 0;
    const to = from + Math.min(Number(limit), this.page);
    const more = to < this.messages.length;
    const messages = this.messages.slice(from, to).map(({ metadata, ...one }) => ({ ...one, ...(metadata && whole === "true" && { metadata }) }));
    return { ok: true, messages, has_more: more, ...(more && { response_metadata: { next_cursor: Buffer.from(`next:${to}`).toString("base64") } }) };
  }

  "users.info"({ user }, no) {
    return this.people[user] ? { ok: true, user: this.people[user] } : no("user_not_found");
  }

  "bots.info"({ bot }, no) {
    return this.bots[bot] ? { ok: true, bot: this.bots[bot] } : no("bot_not_found");
  }

  "chat.getPermalink"({ message_ts: ts }) {
    return { ok: true, channel: this.channel.id, permalink: `https://acme.enterprise.slack.com/archives/${this.channel.id}/p${ts.replace(".", "")}` };
  }

  "chat.postMessage"({ thread_ts: root, text, metadata }, no) {
    if (!this.joined) return no("not_in_channel");
    if (this.channel.is_archived) return no("is_archived");
    if (!text) return no("no_text");
    assert(text.length <= 4000, "Slack makes several messages of it");
    assert.equal(root, this.root);
    assert.match(metadata.event_type, /^[\w-]+$/);
    assert(!/<(?!!(here|channel|everyone)>)|&(?!(amp|lt|gt);)/.test(text), "It has marks that nobody asked for");
    const message = this.write(this.me, parsed(text), { app_id: "A0ORCH", ...(!this.person && { bot_id: "B0ORCH", bot_profile: { id: "B0ORCH", name: "Orchard" } }), metadata });
    const { metadata: _, ...shown } = message;
    return { ok: true, channel: this.channel.id, ts: message.ts, message: shown };
  }

  "reactions.add"({ timestamp, name }, no) {
    const message = this.messages.find(({ ts }) => ts === timestamp);
    if (!message) return no("message_not_found");
    if (!/^[a-z0-9_+-]+(::skin-tone-[2-6])?$/.test(name) || name === "no_such") return no("invalid_name");
    message.reactions ??= [];
    const one = message.reactions.find((each) => each.name === name) ?? message.reactions[message.reactions.push({ name, users: [], count: 0 }) - 1];
    if (one.users.includes(this.me)) return no("already_reacted");
    one.count = one.users.push(this.me);
    return { ok: true };
  }
}
