// Guards rights, tap, data: one tap sends one request and keeps its ID, and nothing that the owner wrote stays after they signed out
import assert from "node:assert/strict";
import { test } from "node:test";
import { Host, together, type Read } from "../../src/api/host.ts";
import { keptIn, type Kept } from "../../src/api/kept.ts";
import { read } from "../../src/api/paths.ts";
import { inMemory } from "../../src/api/key.ts";
import { giveBack, letGo, sentAway, tappedOf, toldOf } from "../../src/talk/sent.ts";
import type { LogLine } from "../../src/api/types.ts";
import { storage } from "./storage.ts";
import { ended, tab } from "./tab.ts";

const THING = "/api/thing" as Read<{ n: number }>;
const LOG = "/api/log-of/log" as Read<LogLine[]>;

interface Call {
  method: string;
  path: string;
  headers: Record<string, string>;
  body: Record<string, unknown> | undefined;
  answer: (status: number, body?: unknown) => void;
  drop: () => void;
}

/** A Host whose every answer the test decides. */
class Wire {
  calls: Call[] = [];
  thing = 1;
  /** The key of the session that the browser's cookie belongs to. Without it a page is signed out. */
  key = "token";
  /** Of every session here, the next one after the last. */
  began = new Map([["token", 1]]);
  /** Whether the browser has no room for another key. */
  full = false;
  keep = { ...inMemory("token") };
  signedOut = false;
  /** Whether that is because the owner signed out, and the Host still knows it. */
  left = false;
  /** Whether the program that runs there now is a demo. */
  demo = false;
  /** Of which session, and whether the Host that says it is a demo. */
  leftOf = { key: "token", demo: false };
  up = true;
  /** What the Host's clock says, if it says so. */
  date: Date | undefined;
  streams: { send: (text: string) => void; drop: () => void; close: () => void; cursor: string | undefined }[] = [];
  /** A stream then stays open although the page gave it up. */
  deaf = false;
  /** Paths that wait for the test instead of answering at once. */
  held = new Set<string>();

  fetch = ((input: string, init: RequestInit = {}) => new Promise<Response>((resolve, reject) => {
    const headers = init.headers as Record<string, string>;
    const method = init.method ?? "GET";
    const call: Call = {
      method, path: input, headers, body: init.body ? JSON.parse(init.body as string) : undefined,
      answer: (status, body) => resolve(Response.json(body ?? {}, { status, headers: { ...(this.date && { date: this.date.toUTCString() }) } })),
      drop: () => reject(new TypeError("network")),
    };
    init.signal?.addEventListener("abort", () => reject(new DOMException("aborted", "AbortError")));
    if (!this.up) return call.drop();
    const signedOut = this.signedOut || headers["x-orchard-page-key"] !== this.key;
    if (input === "/api/events") {
      if (signedOut) return call.answer(401, { error: "signed_out", message: "Bye" });
      const body = new ReadableStream<Uint8Array>({
        start: (controller) => {
          if (!this.deaf) init.signal?.addEventListener("abort", () => {
            try { controller.error(new DOMException("aborted", "AbortError")); } catch { /* already closed */ }
          });
          this.streams.push({
            cursor: headers["last-event-id"],
            send: (text) => controller.enqueue(new TextEncoder().encode(text)),
            drop: () => controller.error(new TypeError("network")),
            close: () => controller.close(),
          });
        },
      });
      return resolve(new Response(body, { status: 200 }));
    }
    this.calls.push(call);
    if (this.held.has(`${method} ${input}`)) return;
    if (input === "/api/session" && method === "POST" && !this.signedOut) return call.answer(200, { signedIn: true, owner: "Drew", began: this.numberOf(this.key), ...(this.demo && { demo: true }), ...(signedOut && { pageKey: this.key }) });
    if (input === "/api/session" && method === "GET") return call.answer(200, signedOut ? { signedIn: false, ...(this.left && headers["x-orchard-page-key"] === this.leftOf.key && { left: true, began: this.numberOf(this.leftOf.key), ...(this.leftOf.demo && { demo: true }) }) } : { signedIn: true, owner: "Drew", began: this.numberOf(this.key), ...(this.demo && { demo: true }) });
    if (signedOut) return call.answer(401, { error: "signed_out", message: "Bye" });
    call.answer(200, { n: this.thing });
  })) as typeof fetch;

  constructor() {
    const { write } = this.keep;
    this.keep.write = (key) => { if (this.full) this.keep.drop(this.keep.read()); else write(key); };
  }

  /** The number of a session. One that is new here is the newest. */
  numberOf(key: string): number {
    if (!this.began.has(key)) this.began.set(key, this.began.size + 1);
    return this.began.get(key)!;
  }

  posts = () => this.calls.filter((c) => c.method === "POST");
  reads = () => this.calls.filter((c) => c.path === THING);
}

/** Lets everything that is already on its way finish. It counts turns, not time, so a busy machine cannot fail a test. */
const settle = async () => {
  for (let turn = 0; turn < 20; turn++) await new Promise((done) => setImmediate(done));
};

async function open(more: ConstructorParameters<typeof Host>[0] = {}) {
  const wire = new Wire();
  let ids = 0;
  const host = new Host({ tabs: tab(), keep: wire.keep, ...more, fetch: wire.fetch, wait: () => new Promise((done) => setImmediate(done)), newId: () => `tap-${++ids}` });
  await host.open();
  await settle();
  assert.equal(host.status().online, true);
  return { wire, host };
}

/** The owner signs in with another code in another tab of this browser. */
function elsewhere(wire: Wire) {
  wire.key = "another";
  wire.keep.write("another");
}

test("a double tap sends one request", async () => {
  const { wire, host } = await open();
  wire.held.add("POST /api/act");
  const first = host.change("/api/act", { a: 1 });
  assert.equal(host.isBusy("/api/act"), true);
  assert.deepEqual(await host.change("/api/act", { a: 1 }), { kind: "ignored" });
  wire.posts()[0]!.answer(200, { n: 2 });
  assert.deepEqual(await first, { kind: "done", value: { n: 2 } });
  assert.equal(wire.posts().length, 1);
  assert.equal(wire.posts()[0]!.headers["x-orchard-page-key"], "token");
});

test("a tap that is seen to have happened is over, whatever becomes of its answer", async () => {
  for (const late of ["lost", "refused", "answered"]) {
    const { wire, host } = await open();
    wire.held.add("POST /api/act");
    const first = host.change("/api/act", { a: 1 });
    host.happened("/api/act");
    assert.equal(host.isBusy("/api/act"), false);
    const second = host.change("/api/act", { a: 1 });
    const [one, two] = wire.posts();
    assert.notEqual(two!.body!.requestId, one!.body!.requestId);
    if (late === "lost") one!.drop();
    if (late === "refused") one!.answer(409, { error: "outdated", message: "Old" });
    if (late === "answered") one!.answer(200, { n: 2 });
    assert.deepEqual(await first, { kind: "ignored" }, late);
    // The second one is still on its way, and nothing of the first one stands for it.
    assert.deepEqual([host.isBusy("/api/act"), host.isUnsure("/api/act")], [true, false], late);
    two!.answer(200, { n: 3 });
    assert.deepEqual(await second, { kind: "done", value: { n: 3 } }, late);
  }
});

test("each new tap has its own ID", async () => {
  const { wire, host } = await open();
  await host.change("/api/act", { a: 1 });
  await host.change("/api/act", { a: 1 });
  assert.deepEqual(wire.posts().map((c) => c.body!.requestId), ["tap-1", "tap-2"]);
});

test("a tap without an answer keeps its ID when it is repeated, and only then", async () => {
  const { wire, host } = await open();
  wire.held.add("POST /api/act");
  const lost = host.change("/api/act", { a: 1 });
  wire.posts()[0]!.drop();
  assert.deepEqual(await lost, { kind: "unknown" });
  assert.equal(host.status().online, false);
  await settle();
  assert.equal(host.status().online, true);
  wire.held.clear();
  await host.change("/api/act", { a: 1 });
  await host.change("/api/act", { a: 1 });
  assert.deepEqual(wire.posts().map((c) => c.body!.requestId), ["tap-1", "tap-1", "tap-2"]);

  wire.held.add("POST /api/act");
  const again = host.change("/api/act", { a: 1 });
  wire.posts().at(-1)!.drop();
  await again;
  await settle();
  wire.held.clear();
  await host.change("/api/act", { a: 2 });
  assert.equal(wire.posts().at(-1)!.body!.requestId, "tap-4", "another change is another tap");
});

test("being signed out by mistake says nothing about a tap whose answer was lost before", async () => {
  const { wire, host } = await open();
  wire.held.add("POST /api/act");
  const send = async (end: (one: ReturnType<typeof wire.posts>[number]) => void) => {
    const outcome = host.change("/api/act", { a: 1 });
    end(wire.posts().at(-1)!);
    const { kind } = await outcome;
    await settle();
    return [kind, host.isUnsure("/api/act")];
  };
  const mistaken = (one: ReturnType<typeof wire.posts>[number]) => one.answer(401, { error: "signed_out", message: "Bye" });
  assert.deepEqual(await send(mistaken), ["refused", false], "a first one did not happen");
  assert.deepEqual(await send((one) => one.drop()), ["unknown", true]);
  assert.deepEqual(await send(mistaken), ["refused", true]);
  assert.deepEqual(await send((one) => one.answer(200, {})), ["done", false]);
  assert.deepEqual(wire.posts().map((c) => c.body!.requestId), ["tap-1", "tap-2", "tap-2", "tap-2"]);
});

test("what was sent stays as it was until it is known what became of it", async () => {
  const { wire, host } = await open();
  const body = { a: 1, b: "as it was" };
  assert.equal(host.sentTo("/api/act"), undefined);
  wire.held.add("POST /api/act");
  const lost = host.change("/api/act", body);
  assert.equal(host.sentTo("/api/act"), undefined, "nothing is lost yet");
  assert.equal(host.tappedAt("/api/act"), body, "but it is known what goes out");
  wire.posts()[0]!.drop();
  await lost;
  await settle();
  assert.equal(host.sentTo("/api/act"), body);
  const again = host.change("/api/act", host.sentTo("/api/act")!);
  assert.equal(host.sentTo("/api/act"), body, "also while it goes out again");
  assert.equal(host.tappedAt("/api/act"), body);
  assert.deepEqual(wire.posts()[1]!.body, wire.posts()[0]!.body);
  wire.posts()[1]!.answer(409, { error: "outdated", message: "Something changed." });
  await again;
  assert.equal(host.sentTo("/api/act"), undefined, "a refusal says that it did not happen");
  assert.equal(host.tappedAt("/api/act"), undefined);
});

test("whoever listens hears what is news and what follows at once from the owner", async () => {
  const { wire, host } = await open();
  const heard: boolean[] = [];
  host.subscribe((isNews) => heard.push(isNews));
  const since = () => heard.splice(0);
  host.setDraft("note", "Ring");
  assert.deepEqual(since(), [false], "they write");
  const sent = host.change("/api/act", {});
  assert.deepEqual(since(), [false], "they tap");
  wire.posts()[0]!.answer(200, {});
  await sent;
  assert.equal(since().at(-1), true, "the answer");
  host.watch(THING);
  await settle();
  assert.deepEqual(new Set(since()), new Set([true]), "what loads");
});

test("a refusal gives the Host's words and loads everything again", async () => {
  const { wire, host } = await open();
  host.watch(THING);
  await settle();
  const before = wire.reads().length;
  wire.held.add("POST /api/act");
  const tap = host.change("/api/act", {});
  wire.thing = 7;
  wire.posts()[0]!.answer(409, { error: "outdated", message: "The design changed." });
  assert.deepEqual(await tap, { kind: "refused", refusal: { error: "outdated", message: "The design changed." } });
  await settle();
  assert.equal(wire.reads().length, before + 1);
  assert.deepEqual(host.peek(THING).value, { n: 7 });
  assert.equal(host.status().online, true);
});

test("a failure without the Host's words is not taken for a refusal", async () => {
  const { wire, host } = await open();
  wire.held.add("POST /api/act");
  const tap = host.change("/api/act", {});
  wire.posts()[0]!.answer(502, "Bad gateway");
  assert.deepEqual(await tap, { kind: "unknown" });
});

test("an answer that was on its way before a change is not shown after it", async () => {
  const { wire, host } = await open();
  wire.held.add(`GET ${THING}`);
  host.watch(THING);
  await host.change("/api/act", {}, THING);
  assert.deepEqual(host.peek(THING).value, { n: 1 });
  wire.held.clear();
  wire.thing = 3;
  wire.reads()[0]!.answer(200, { n: 0 });
  const seen: unknown[] = [];
  host.subscribe(() => seen.push(host.peek(THING).value));
  await settle();
  assert.deepEqual(host.peek(THING).value, { n: 3 });
  assert.ok(!seen.some((v) => (v as { n: number }).n === 0));
});

test("after the owner's change it says until when the page can still show what was there before, also over a lost connection", async () => {
  const { wire, host } = await open();
  host.watch(THING);
  await settle();
  assert.equal(host.isRenewing(), false);
  wire.streams.at(-1)!.send('id: 1\ndata: {"tasks":[],"projects":[],"threads":[]}\n\n');
  assert.equal(host.isRenewing(), false, "what others change is news");
  await settle();
  wire.held.add(`GET ${THING}`);
  await host.change("/api/act", {});
  assert.equal(host.isRenewing(), true);
  await settle();
  wire.reads().at(-1)!.answer(200, { n: 2 });
  await settle();
  assert.deepEqual([host.isRenewing(), host.peek(THING).value], [false, { n: 2 }]);

  await host.change("/api/act", {});
  wire.streams.at(-1)!.drop();
  await settle();
  assert.deepEqual([host.status().online, host.isRenewing()], [false, true]);
  wire.held.clear();
  wire.reads().at(-1)!.answer(200, { n: 3 });
  await settle();
  assert.deepEqual([host.status().online, host.isRenewing()], [true, false]);
});

test("while everything loads after the owner's change, only what replaces an answer from after it is news of somebody else", async () => {
  const { wire, host } = await open();
  host.watch(THING);
  host.watch("/api/slow");
  await settle();
  const event = (n: number) => wire.streams.at(-1)!.send(`id: ${n}\ndata: {"tasks":[],"projects":[],"threads":[]}\n\n`);
  event(1);
  await settle();
  assert.equal(host.news(), 0, "at any other time every difference is news");
  wire.held.add("GET /api/slow");
  wire.thing = 2;
  await host.change("/api/act", {}, THING);
  await settle();
  assert.deepEqual([host.peek(THING).value, host.isRenewing(), host.news()], [{ n: 2 }, true, 0], "that is the owner's own change");
  wire.thing = 3;
  event(2);
  await settle();
  assert.deepEqual([host.peek(THING).value, host.isRenewing(), host.news()], [{ n: 3 }, true, 1]);
  await host.change("/api/act", {}, THING);
  await settle();
  assert.equal(host.news(), 1, "what was there is from before this one");

  wire.held.add(`GET ${THING}`).add("POST /api/act");
  const tap = host.change("/api/act", {}, THING);
  wire.posts().at(-1)!.answer(200, { n: 4 });
  await tap;
  await settle();
  assert.deepEqual([host.peek(THING).value, host.news()], [{ n: 4 }, 1]);
  wire.reads().at(-1)!.answer(200, { n: 5 });
  await settle();
  assert.deepEqual([host.peek(THING).value, host.isRenewing(), host.news()], [{ n: 5 }, true, 2], "the answer to the tap was read too");
});

test("whoever comes after a change gets nothing from before it, also if a load for nobody was still on its way", async () => {
  const { wire, host } = await open();
  const leave = host.watch(THING);
  await settle();
  wire.held.add(`GET ${THING}`);
  void host.again(THING);
  leave();
  await host.change("/api/act", {});
  assert.equal(host.peek(THING).value, undefined);
});

test("a second place that shows the same thing asks for it only if it is not there", async () => {
  const { wire, host } = await open();
  const first = host.watch(THING);
  await settle();
  const second = host.watch(THING);
  await settle();
  assert.equal(wire.reads().length, 1);
  wire.streams[0]!.send('id: 1\ndata: {"tasks":[],"projects":[]}\n\n');
  await settle();
  assert.equal(wire.reads().length, 2, "both follow the same changes");
  first();
  second();
  host.watch(THING);
  await settle();
  assert.equal(wire.reads().length, 3, "nobody kept it up to date meanwhile");
});

test("several reads count together once all are here, and a refused one speaks for them", () => {
  const refusal = { error: "forbidden", message: "No." } as const;
  assert.deepEqual(together({ a: { value: 1 }, b: {} }), {});
  assert.deepEqual(together({ a: { value: 0 }, b: { value: [] } }), { value: { a: 0, b: [] } });
  assert.deepEqual(together({ a: { value: 1 }, b: {}, c: { refusal } }), { refusal });
  assert.deepEqual(together({}), { value: {} });
});

test("every event loads again, and many at once do not pile up", async () => {
  const { wire, host } = await open();
  host.watch(THING);
  await settle();
  wire.held.add(`GET ${THING}`);
  const before = wire.reads().length;
  for (let i = 1; i <= 20; i++) wire.streams[0]!.send(`id: ${i}\ndata: {"tasks":[],"projects":[]}\n\n`);
  await settle();
  assert.equal(wire.reads().length, before + 1);
  wire.held.clear();
  wire.thing = 9;
  wire.reads().at(-1)!.answer(200, { n: 8 });
  await settle();
  assert.equal(wire.reads().length, before + 2, "one more, because things changed meanwhile");
  assert.deepEqual(host.peek(THING).value, { n: 9 });
});

test("a change that arrives in the instant in which a load ends is not lost", async () => {
  for (let turns = 0; turns < 8; turns++) {
    const { wire, host } = await open();
    let armed = true;
    host.subscribe(() => {
      if (!armed || host.peek(THING).value === undefined) return;
      armed = false;
      void (async () => {
        for (let turn = 0; turn < turns; turn++) await undefined;
        wire.thing = 2;
        void host.again(THING);
      })();
    });
    host.watch(THING);
    await settle();
    assert.deepEqual(host.peek(THING).value, { n: 2 }, `${turns} turns after the answer`);
  }
});

test("what one line of a log holds is loaded once, also if something changes while it is on its way", async () => {
  const { wire, host } = await open();
  const line = "/api/threads/h2/log/1" as Read<{ got: string }>;
  const asked = () => wire.calls.filter(({ path }) => path === line);
  wire.held.add(`GET ${line}`);
  host.watch(line);
  host.watch(THING);
  await settle();
  const others = wire.reads().length;
  wire.streams[0]!.send('id: 1\ndata: {"tasks":[],"projects":[]}\n\n');
  await settle();
  assert.equal(wire.reads().length, others + 1, "everything else is loaded again");
  asked()[0]!.answer(200, { got: "whole" });
  await settle();
  assert.deepEqual(host.peek(line), { value: { got: "whole" } });
  wire.streams[0]!.send('id: 2\ndata: {"tasks":[],"projects":[]}\n\n');
  await settle();
  assert.equal(asked().length, 1);
});

test("what one line of a log holds is asked for again if its answer was lost or refused", async () => {
  const { wire, host } = await open();
  const line = "/api/threads/h2/log/1" as Read<{ got: string }>;
  const asked = () => wire.calls.filter(({ path }) => path === line);
  wire.held.add(`GET ${line}`);
  host.watch(line);
  await settle();
  wire.streams[0]!.drop();
  await settle();
  assert.equal(asked().length, 2);
  asked()[1]!.answer(500, { error: "busy", message: "Not now." });
  await settle();
  wire.streams[1]!.send('id: 1\ndata: {"tasks":[],"projects":[]}\n\n');
  await settle();
  asked()[2]!.answer(200, { got: "whole" });
  await settle();
  assert.deepEqual(host.peek(line), { value: { got: "whole" } });
});

test("it reconnects with the last cursor and loads everything", async () => {
  const { wire, host } = await open();
  host.watch(THING);
  wire.streams[0]!.send('id: 41\ndata: {"tasks":[],"projects":[]}\n\nid: 4');
  await settle();
  wire.up = false;
  wire.streams[0]!.drop();
  await settle();
  await settle();
  assert.equal(host.status().online, false);
  assert.deepEqual(host.peek(THING).value, { n: 1 }, "what was shown stays readable");
  wire.thing = 2;
  wire.up = true;
  await settle();
  await settle();
  assert.equal(host.status().online, true);
  assert.equal(wire.streams.at(-1)!.cursor, "41", "half an event does not count");
  assert.deepEqual(host.peek(THING).value, { n: 2 });
});

test("a question that goes on to GitHub keeps nobody offline, and events do not repeat it", async () => {
  const { wire, host } = await open();
  const slow = "/api/tasks/t/pull-request" as Read<{ n: number }>;
  const asked = () => wire.calls.filter(({ path }) => path === slow).length;
  wire.held.add(`GET ${slow}`);
  host.watch(slow);
  await settle();
  wire.streams[0]!.send('id: 1\ndata: {"tasks":[],"projects":[]}\n\n');
  await settle();
  assert.equal(asked(), 1);
  wire.up = false;
  wire.streams[0]!.drop();
  await settle();
  await settle();
  wire.up = true;
  await settle();
  await settle();
  assert.equal(host.status().online, true);
  assert.equal(asked(), 2, "the first answer was lost with the connection");
  wire.calls.at(-1)!.answer(200, { n: 5 });
  await settle();
  assert.deepEqual(host.peek(slow).value, { n: 5 });
});

test("a pull request is looked at once, and again only when the owner says so", async () => {
  const { wire, host } = await open();
  const look = "/api/projects/p/pull-request?link=x" as Read<{ n: number }>;
  const asked = () => wire.calls.filter(({ path }) => path === look).length;
  const cut = async () => {
    wire.streams.at(-1)!.drop();
    await settle();
    await settle();
    assert.equal(host.status().online, true);
  };
  wire.held.add(`GET ${look}`);
  host.watch(look);
  await cut();
  assert.equal(asked(), 2, "the first answer was lost with the connection");
  wire.held.clear();
  wire.calls.at(-1)!.answer(200, { n: 5 });
  await settle();
  await cut();
  await host.change("/api/thing", {});
  await settle();
  assert.equal(asked(), 2);
  assert.deepEqual(host.peek(look).value, { n: 5 });
  await host.again(look);
  assert.equal(asked(), 3);
});

test("whoever comes back to a pull request while GitHub is still asked gets an answer, also if something changed meanwhile", async () => {
  const { wire, host } = await open();
  const look = "/api/projects/p/pull-request?link=x" as Read<{ n: number }>;
  wire.held.add(`GET ${look}`);
  host.watch(look)();
  await host.change("/api/thing", {});
  await settle();
  host.watch(look);
  wire.held.clear();
  wire.thing = 2;
  wire.calls.find(({ path }) => path === look)!.answer(200, { n: 1 });
  await settle();
  assert.deepEqual(host.peek(look).value, { n: 2 });
});

test("an answer and the word that there was none are never there together", async () => {
  const { wire, host } = await open();
  const look = "/api/projects/p/pull-request?link=x" as Read<{ n: number }>;
  wire.held.add(`GET ${look}`);
  host.watch(look);
  wire.calls.at(-1)!.drop();
  // Before the connection is back, which asks again by itself.
  while (host.look(look) !== "unanswered") await undefined;
  const seen: unknown[] = [];
  host.subscribe(() => {
    void (async () => {
      for (let turn = 0; turn < 8; turn++, await undefined) if (host.peek(look).value !== undefined) seen.push(host.look(look));
    })();
  });
  wire.held.clear();
  await settle();
  assert.deepEqual(host.peek(look).value, { n: 1 });
  assert.ok(seen.length > 0 && !seen.includes("unanswered"), String(seen));
});

test("a tool that hangs over the list of its models keeps nobody offline, and events ask again", async () => {
  const { wire, host } = await open();
  const slow = "/api/accounts/a/models" as Read<{ n: number }>;
  const asked = () => wire.calls.filter(({ path }) => path === slow).length;
  host.watch(slow);
  host.watch(THING);
  await settle();
  wire.streams[0]!.send('id: 1\ndata: {"tasks":[],"projects":[]}\n\n');
  await settle();
  assert.equal(asked(), 2);
  wire.held.add(`GET ${slow}`);
  wire.up = false;
  wire.streams[0]!.drop();
  await settle();
  await settle();
  assert.equal(host.status().online, false);
  wire.up = true;
  await settle();
  await settle();
  assert.equal(host.status().online, true);
  assert.equal(asked(), 3);
  assert.equal((await host.change("/api/act", {})).kind, "done");
  await settle();
  // A change came while it was asked, so the old answer does not count.
  wire.held.clear();
  wire.calls.filter(({ path }) => path === slow).at(-1)!.answer(200, { n: 5 });
  await settle();
  assert.equal(asked(), 4);
  assert.deepEqual(host.peek(slow).value, { n: 1 });
});

test("nothing is sent or kept while offline", async () => {
  const { wire, host } = await open();
  wire.up = false;
  wire.streams[0]!.drop();
  await settle();
  await settle();
  assert.deepEqual(await host.change("/api/act", {}), { kind: "ignored" });
  wire.up = true;
  await settle();
  await settle();
  assert.equal(host.status().online, true);
  assert.equal(wire.posts().length, 0);
});

test("losing the session clears everything but what the owner is writing", async () => {
  const { wire, host } = await open();
  host.watch(THING);
  host.setDraft("note", "private");
  await settle();
  wire.signedOut = true;
  wire.streams[0]!.send('data: {"tasks":[],"projects":[]}\n\n');
  await settle();
  assert.deepEqual(host.status().phase, { kind: "signed_out", ended: "itself" });
  assert.equal(host.peek(THING).value, undefined);
  assert.equal(host.draft("note"), "private");
  const streams = wire.streams.length;
  await settle();
  assert.equal(wire.streams.length, streams, "it stops following events");
});

test("an answer from an ended session changes nothing", async () => {
  const { wire, host } = await open();
  wire.held.add("POST /api/act");
  const tap = host.change("/api/act", {}, THING);
  wire.signedOut = true;
  wire.streams[0]!.drop();
  await settle();
  await settle();
  assert.equal(host.status().phase.kind, "signed_out");
  wire.posts()[0]!.answer(200, { n: 5 });
  assert.deepEqual(await tap, { kind: "ignored" });
  assert.equal(host.peek(THING).value, undefined);
});

test("a log starts with its newest page, asks only for what is new, and gives older pages on request", async () => {
  const wire = new Wire();
  const asked: string[] = [];
  let written = [1, 2, 3, 4, 5];
  const host = new Host({
    tabs: tab(),
    keep: wire.keep,
    fetch: ((path: string, init?: RequestInit) => {
      if (!path.startsWith("/api/log-of/log")) return wire.fetch(path, init);
      asked.push(path);
      const query = new URL(path, "http://x").searchParams;
      const some = (is: (n: number) => boolean) => written.filter(is).map((n) => ({ n }));
      const [after, before] = [query.get("after"), query.get("before")];
      const page = after !== null ? some((n) => n > Number(after)).slice(0, 2) : some((n) => n < Number(before ?? Infinity)).slice(-2);
      return Promise.resolve(Response.json(page));
    }) as typeof fetch,
  });
  await host.open();
  await settle();
  const path = "/api/log-of/log" as Read<LogLine[]>;
  host.watch(path);
  await settle();
  assert.deepEqual(asked, ["/api/log-of/log", "/api/log-of/log?after=5"]);
  const lines = () => host.peek(path).value?.map((l) => l.n);
  assert.deepEqual(lines(), [4, 5]);
  written = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
  wire.streams[0]!.send('data: {"tasks":[],"projects":[]}\n\n');
  await settle();
  assert.deepEqual(lines(), [4, 5, 6, 7, 8, 9, 10], "more than one page came at once");
  assert.equal(host.peek(path).behind, undefined);
  await host.older(path);
  await host.older(path);
  await host.older(path);
  assert.deepEqual(lines(), written);
  assert.equal(asked.filter((one) => one.includes("before")).length, 2, "nothing comes before line 1");
});

test("a ping counts as life and loads nothing", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const { wire, host } = await open({ silence: 60 });
  host.watch(THING);
  await settle();
  const before = wire.reads().length;
  for (let i = 0; i < 12; i++) {
    t.mock.timers.tick(59);
    wire.streams[0]!.send("event: ping\ndata: {}\n\n");
    await settle();
  }
  assert.equal(host.status().online, true);
  assert.equal(wire.streams.length, 1);
  assert.equal(wire.reads().length, before);
});

test("silence means offline, and a new stream is opened", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const { wire, host } = await open({ silence: 40 });
  const seen: boolean[] = [];
  host.subscribe(() => seen.push(host.status().online));
  t.mock.timers.tick(39);
  await settle();
  assert.equal(host.status().online, true);
  assert.equal(wire.streams.length, 1);
  t.mock.timers.tick(1);
  await settle();
  assert.ok(seen.includes(false));
  assert.equal(wire.streams.length, 2);
});

/** A page that shows a thing whose first answer is not here yet, so it was never online. */
async function halfLoaded({ deaf = false, ...more }: ConstructorParameters<typeof Host>[0] & { deaf?: boolean } = {}) {
  const wire = Object.assign(new Wire(), { deaf });
  const host = new Host({ tabs: tab(), keep: wire.keep, ...more, fetch: wire.fetch, wait: () => new Promise((done) => setImmediate(done)) });
  wire.held.add(`GET ${THING}`);
  host.subscribe(() => { if (host.status().phase.kind === "signed_in" && !wire.reads().length) host.watch(THING); });
  await host.open();
  await settle();
  assert.equal(host.status().online, false);
  assert.equal(host.status().failedAt, undefined, "loading for long is no failure");
  assert.equal(wire.streams.length, 1);
  return { wire, host };
}

for (const how of ["drop", "close"] as const) {
  test(`a Host that goes away before everything has loaded is found out, if its stream does ${how}`, async () => {
    const { wire, host } = await halfLoaded();
    // The end comes behind something that nobody has looked at yet.
    wire.streams[0]!.send('id: 7\ndata: {"tasks":[],"projects":[]}\n\n');
    await settle();
    assert.equal(wire.reads().length, 1, "what the stream says waits until everything is here");
    wire.up = false;
    wire.streams[0]![how]();
    await settle();
    assert.ok(host.status().failedAt);
    assert.equal(host.status().heardAt, undefined, "nothing was here as a whole at any time");
    wire.held.clear();
    wire.up = true;
    await settle();
    await settle();
    assert.equal(host.status().online, true);
    assert.deepEqual(host.peek(THING).value, { n: 1 });
  });
}

test("what changes while everything loads for the first time is loaded once it is here", async () => {
  const { wire, host } = await halfLoaded();
  wire.streams[0]!.send('id: 7\ndata: {"tasks":[],"proj');
  wire.streams[0]!.send('ects":[]}\n\n');
  await settle();
  wire.reads()[0]!.answer(200, { n: 1 });
  await settle();
  assert.equal(wire.reads().length, 2, "it was asked for before the stream was open, so once more");
  assert.equal(host.status().online, false);
  wire.held.clear();
  wire.thing = 2;
  wire.reads()[1]!.answer(200, { n: 1 });
  await settle();
  assert.equal(host.status().online, true);
  assert.deepEqual(host.peek(THING).value, { n: 2 });
  assert.equal(wire.reads().length, 3);
  wire.streams[0]!.drop();
  await settle();
  assert.equal(wire.streams.at(-1)!.cursor, "7");
});

test("a Host that stays silent when the page asks who is signed in counts as away", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const wire = new Wire();
  wire.held.add("GET /api/session");
  const host = new Host({ tabs: tab(), keep: wire.keep, fetch: wire.fetch, silence: 40, wait: () => new Promise((done) => setImmediate(done)) });
  const opened = host.open();
  t.mock.timers.tick(39);
  await settle();
  assert.equal(host.status().phase.kind, "opening");
  t.mock.timers.tick(1);
  await settle();
  assert.equal(host.status().phase.kind, "unreachable");
  wire.held.clear();
  t.mock.timers.tick(40);
  await opened;
  await settle();
  assert.equal(host.status().phase.kind, "signed_in");
});

test("a Host that falls silent while a link signs in leaves no page that waits for ever", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  for (const signedOut of [false, true]) {
    const wire = new Wire();
    wire.signedOut = signedOut;
    wire.held.add("POST /api/session");
    const host = new Host({ tabs: tab(), keep: wire.keep, fetch: wire.fetch, silence: 40, wait: () => new Promise((done) => setImmediate(done)) });
    const opened = host.open("code");
    await settle();
    assert.equal(wire.posts().length, 1);
    assert.equal(host.status().phase.kind, signedOut ? "signed_out" : "signed_in");
    t.mock.timers.tick(40);
    assert.equal((await opened).kind, signedOut ? "unknown" : "done");
    const { phase } = host.status();
    if (phase.kind === "signed_out") assert.match(phase.problem ?? "", /^Orchard did not answer\./);
    else assert.equal(phase.kind, "signed_in");
    void host.signIn("next");
    await settle();
    assert.equal(wire.posts().length, 2, "the next code goes out");
  }
});

test("signs of life make the first load wait no longer for an answer", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const { wire, host } = await halfLoaded({ silence: 40 });
  for (const ms of [15, 15, 9]) {
    t.mock.timers.tick(ms);
    wire.streams[0]!.send("event: ping\ndata: {}\n\n");
    await settle();
  }
  assert.equal(host.status().failedAt, undefined);
  t.mock.timers.tick(1);
  await settle();
  assert.ok(host.status().failedAt);
});

test("a stream of an earlier try changes nothing for the next one, also if it stays open", async () => {
  const { wire } = await halfLoaded({ deaf: true });
  wire.reads()[0]!.drop();
  await settle();
  assert.equal(wire.streams.length, 2);
  const before = wire.reads().length;
  wire.streams[0]!.send('id: 6\ndata: {"tasks":[],"projects":[]}\n\n');
  await settle();
  assert.equal(wire.reads().length, before);
  wire.streams[1]!.drop();
  await settle();
  assert.equal(wire.streams.length, 3);
  assert.equal(wire.streams[2]!.cursor, undefined);
});

test("a change that never gets an answer becomes unknown", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const { wire, host } = await open({ silence: 40 });
  wire.held.add("POST /api/act");
  const change = host.change("/api/act", {});
  for (let i = 0; i < 4; i++) {
    assert.equal(host.isBusy("/api/act"), true);
    wire.streams[0]!.send(": hello\n\n");
    await settle();
    t.mock.timers.tick(10);
  }
  assert.deepEqual(await change, { kind: "unknown" });
  assert.equal(host.isBusy("/api/act"), false);
  assert.equal(host.isUnsure("/api/act"), true);
});

test("a change that asks GitHub may take longer, and says nothing about the Host", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  for (const path of ["/api/tasks/t/pull-request", "/api/tasks/t/pull-request/finish"]) {
    const { wire, host } = await open({ silence: 40, patience: 100 });
    wire.held.add(`POST ${path}`);
    const wait = async (rounds: number) => {
      for (let i = 0; i < rounds; i++) {
        wire.streams[0]!.send(": hello\n\n");
        await settle();
        t.mock.timers.tick(10);
      }
    };
    const late = host.change(path, {});
    await wait(9);
    wire.posts()[0]!.answer(200, { n: 2 });
    assert.deepEqual(await late, { kind: "done", value: { n: 2 } });
    const never = host.change(path, {});
    await wait(10);
    assert.deepEqual(await never, { kind: "unknown" });
    assert.equal(host.isUnsure(path), true);
    assert.equal(host.status().online, true);
    assert.equal(wire.streams.length, 1);
  }
});

test("a change that copies a repository may take longer still", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const { wire, host } = await open({ silence: 40, patience: 60, copying: 100 });
  wire.held.add("POST /api/act");
  const late = host.change("/api/act", {}, undefined, undefined, true);
  for (let i = 0; i < 9; i++) {
    wire.streams[0]!.send(": hello\n\n");
    await settle();
    t.mock.timers.tick(10);
  }
  wire.posts()[0]!.answer(200, { n: 2 });
  assert.deepEqual(await late, { kind: "done", value: { n: 2 } });
  assert.equal(host.status().online, true);
});

for (const how of ["drop", "close"] as const) {
  test(`offline starts at once when the stream ends (${how}) and lasts until everything is loaded`, async () => {
    const { wire, host } = await open();
    host.watch(THING);
    await settle();
    wire.held.add(`GET ${THING}`);
    wire.thing = 5;
    const before = wire.reads().length;
    wire.streams[0]![how]();
    await new Promise((done) => setTimeout(done, 0));
    assert.equal(host.status().online, false);
    await settle();
    await settle();
    assert.equal(wire.streams.length, 2, "the stream is back");
    assert.equal(host.status().online, false, "but what is on screen is not");
    assert.deepEqual(await host.change("/api/act", {}), { kind: "ignored" });
    wire.held.clear();
    for (const call of wire.reads().slice(before)) call.answer(200, { n: 5 });
    await settle();
    await settle();
    assert.equal(host.status().online, true);
    assert.deepEqual(host.peek(THING).value, { n: 5 });
  });
}

test("a new session behind this one's back takes nothing over", async () => {
  const { wire, host } = await open();
  host.watch(THING);
  host.setDraft("note", "private");
  await settle();
  const first = host.status().phase;
  elsewhere(wire);
  wire.streams[0]!.drop();
  await settle();
  await settle();
  const second = host.status().phase;
  assert.ok(first.kind === "signed_in" && second.kind === "signed_in" && first.session !== second.session);
  assert.equal(host.draft("note"), "private", "it is the same owner");
  assert.equal(host.peek(THING).value, undefined);
  assert.equal(wire.streams.at(-1)!.cursor, undefined, "it starts from the beginning");
  await host.change("/api/act", {});
  assert.equal(wire.posts().at(-1)!.headers["x-orchard-page-key"], "another");
});

for (const how of ["signs in here", "signs in in another tab", "is signed in before this page hears"] as const) {
  test(`when the session ended by itself and the owner ${how}, the page is loaded again, once`, async () => {
    const tabs = tab();
    let renewed = 0;
    const { wire, host } = await open({ tabs, renew: () => void renewed++ });
    assert.equal(renewed, 0, "a page that was just loaded is new");
    if (how !== "is signed in before this page hears") {
      wire.signedOut = true;
      wire.streams[0]!.drop();
      await settle();
      await settle();
      assert.equal(host.status().phase.kind, "signed_out");
    }
    wire.signedOut = false;
    if (how === "signs in here") wire.key = "another";
    else elsewhere(wire);
    if (how === "signs in here") await host.signIn("code");
    else if (how === "signs in in another tab") tabs.onmessage!({ data: "began" } as MessageEvent);
    else wire.streams[0]!.drop();
    await settle();
    await settle();
    assert.equal(renewed, 1);
  });
}

/**
 * A tab beside another one in which the owner signs in. `key` lets it read the key of the session that the Host knows, and `news`
 * is what the other one says. Either can come first.
 */
function beside(kept?: string, wait = () => new Promise<void>((done) => setImmediate(done))) {
  const wire = new Wire(), tabs = tab();
  const said: unknown[] = [];
  let renewed = 0, hears = () => {};
  tabs.postMessage = (data) => said.push(data);
  wire.keep = { ...inMemory(kept), follow: (comes) => { hears = comes; } };
  const host = new Host({ keep: wire.keep, fetch: wire.fetch, tabs, renew: () => void renewed++, wait });
  /** That it can read a key now, whichever that is. */
  const tells = async () => { hears(); await settle(); };
  const key = () => { wire.keep.write(wire.key); return tells(); };
  const news = async (data: unknown = "began") => { tabs.onmessage!({ data } as MessageEvent); await settle(); };
  /** Holds back the answers to who is signed in, and gives the one to the last question. */
  const holds = (what = "GET /api/session") => {
    wire.held.add(what);
    return async (body: unknown) => {
      wire.held.clear();
      wire.calls.filter(({ method, path }) => `${method} ${path}` === what).at(-1)!.answer(200, body);
      await settle();
      await settle();
    };
  };
  return { wire, host, key, tells, news, holds, said, renewed: () => renewed, kind: () => host.status().phase.kind };
}

for (const order of ["the news, then the key", "the key, then the news"] as const) {
  test(`a signed-out page comes back when the owner signs in in another tab: ${order}`, async () => {
    const { host, key, news, renewed, kind } = beside();
    await host.open();
    assert.equal(kind(), "signed_out");
    await (order === "the news, then the key" ? news : key)();
    assert.deepEqual([kind(), renewed()], ["signed_out", 0], "it needs both");
    await (order === "the news, then the key" ? key : news)();
    assert.equal(renewed(), 1);
  });
}

test("a page that still asks who is signed in hears of a sign-in in another tab, and asks once more", async () => {
  const { wire, host, key, news, holds, renewed, kind } = beside();
  const answer = holds();
  void host.open();
  await settle();
  await news();
  await key();
  assert.equal(wire.calls.length, 1, "of two questions the older answer could sign out again");
  await answer({ signedIn: false });
  assert.deepEqual([kind(), renewed()], ["signed_in", 0], "a page that was just loaded is new");
  assert.equal(wire.calls.at(-1)!.headers["x-orchard-page-key"], "token");
});

for (const late of ["before the answer", "after it"] as const) {
  test(`a page that still asks with the key of a session that ended goes on with the one that began meanwhile, its key ${late}`, async () => {
    const { wire, host, key, news, holds, renewed, kind } = beside("old");
    const answer = holds();
    void host.open();
    await settle();
    await news();
    if (late === "before the answer") await key();
    await answer({ signedIn: true, owner: "Drew" });
    if (late === "after it") {
      assert.equal(kind(), "signed_out", "that answer was from before the news");
      await key();
    }
    assert.deepEqual([kind(), renewed()], late === "after it" ? ["signed_out", 1] : ["signed_in", 0]);
    assert.equal(wire.calls.at(-1)!.headers["x-orchard-page-key"], "token");
  });
}

test("a page that waits for a Host that is away does not begin to ask a second time beside that", async () => {
  let goesOn = () => {};
  const { wire, host, key, news, renewed, kind } = beside(undefined, () => new Promise((done) => { goesOn = done; }));
  wire.up = false;
  void host.open();
  await settle();
  assert.equal(kind(), "unreachable");
  wire.up = true;
  await news();
  await key();
  assert.equal(wire.calls.length, 0);
  goesOn();
  await settle();
  assert.deepEqual([wire.calls.length, renewed()], [1, 1]);
});

for (const late of ["before the answer", "after it"] as const) {
  test(`a page that asks with its old key comes back once it can read the new one, ${late}`, async () => {
    const { wire, host, key, news, holds, renewed, kind } = beside("token");
    await host.open();
    await settle();
    wire.key = "another";
    const answer = holds();
    await news();
    await settle();
    assert.equal(wire.calls.at(-1)!.headers["x-orchard-page-key"], "token");
    if (late === "before the answer") await key();
    await answer({ signedIn: false });
    if (late === "after it") {
      assert.equal(kind(), "signed_out");
      await key();
    }
    assert.equal(renewed(), 1);
    assert.equal(wire.keep.read(), "another");
  });
}

for (const how of ["once the news is there", "while it asks with its old key", "as its line comes back"] as const) {
  test(`a page that finds the new session ${how} keeps its key when it hears late that the old one ended`, async () => {
    const { wire, host, key, news, holds, renewed, kind } = beside("token");
    await host.open();
    await settle();
    host.setDraft("note", "half a sen");
    wire.key = "another";
    if (how === "while it asks with its old key") {
      const answer = holds();
      wire.streams[0]!.drop();
      await settle();
      await key();
      await answer({ signedIn: false });
    } else {
      if (how === "as its line comes back") wire.keep.write("another");
      wire.streams[0]!.drop();
      await settle();
      await settle();
      if (how === "once the news is there") await key();
    }
    assert.equal(kind(), how === "once the news is there" ? "signed_out" : "signed_in");
    const was = kind();
    await news(ended().data);
    assert.deepEqual([kind(), host.draft("note"), wire.keep.read()], [was, undefined, "another"], "that names the old one");
    await news();
    assert.deepEqual([kind(), renewed()], [was, was === "signed_out" ? 1 : 0]);
  });
}

test("a page that hears of a session, and then that it is over, does not go into it once its key comes, but into the next one", async () => {
  const { wire, host, key, news, renewed, kind } = beside();
  await host.open();
  await news();
  Object.assign(wire, { signedOut: true, left: true });
  await news(ended().data);
  await key();
  assert.deepEqual([kind(), renewed()], ["signed_out", 0]);
  Object.assign(wire, { signedOut: false, left: false, key: "another" });
  await news();
  await key();
  assert.equal(renewed(), 1);
});

for (const how of ["this page went into it", "this page was in it already"] as const) {
  test(`the news of a session counts for no later key if ${how}`, async () => {
    const { wire, host, key, news, renewed, kind } = beside("token");
    await host.open();
    await settle();
    host.setDraft("note", "so that the page is not loaded again");
    if (how === "this page went into it") elsewhere(wire);
    await news();
    await settle();
    assert.equal(kind(), "signed_in");
    wire.key = "a third";
    wire.streams.at(-1)!.drop();
    await settle();
    await settle();
    assert.equal(kind(), "signed_out");
    await key();
    assert.deepEqual([kind(), renewed()], ["signed_out", 0], "it needs its own news");
  });
}

test("a page that hears late that its session is over, and waits for the next one already, goes into that", async () => {
  const { wire, host, key, news, renewed, kind } = beside("token");
  await host.open();
  await settle();
  wire.key = "another";
  wire.held.add("GET /api/session");
  await news();
  await key();
  assert.deepEqual([kind(), wire.calls.at(-1)!.headers["x-orchard-page-key"]], ["signed_in", "token"], "it asked before it could read the key");
  wire.held.clear();
  await news(ended().data);
  await settle();
  assert.equal(renewed(), 1);
});

test("a page that is signed in goes on as it is when another tab keeps a key, and looks once whose session it is after the news", async () => {
  const { wire, host, key, news, renewed } = beside("token");
  await host.open();
  await settle();
  const { phase } = host.status(), asked = wire.calls.length;
  assert.equal(phase.kind, "signed_in");
  await key();
  assert.deepEqual([host.status().phase, wire.calls.length, renewed()], [phase, asked, 0]);
  await news();
  assert.deepEqual([host.status().phase, wire.calls.length, renewed()], [phase, asked + 1, 0]);
});

test("a code that is on its way is not cut off by a sign-in in another tab, and nobody forgets it", async () => {
  const { wire, host, news, holds } = beside("token");
  const answer = holds();
  void host.open("code");
  await settle();
  await news();
  await answer({ signedIn: true, owner: "Drew" });
  assert.equal(wire.posts().length, 1, "it asked once more and still used the code up");
  const other = beside("token"), used = other.holds("POST /api/session");
  void other.host.open("code");
  await settle();
  await other.news();
  assert.equal(other.wire.calls.length, 3, "signed in already, it asks once whose session this is");
  await used({ signedIn: true, owner: "Drew" });
  assert.equal(other.wire.calls.filter(({ method, path }) => method === "GET" && path === "/api/session").length, 2);
  assert.equal(other.kind(), "signed_in");
  assert.equal(other.wire.posts().length, 1, "a code works once, and the Host counts every other time as a wrong one");
});

test("the session that a link began is the one of this page, also if another tab signed in meanwhile", async () => {
  const { wire, host, news, holds, kind } = beside("token");
  const used = holds("POST /api/session");
  void host.open("code");
  await settle();
  await news();
  wire.key = "own";
  await used({ signedIn: true, owner: "Drew", pageKey: "own" });
  assert.deepEqual([kind(), wire.keep.read(), wire.posts().length], ["signed_in", "own", 1], "a code works once");
});

test("a link that begins a session tells the other tabs, and one that begins none does not", async () => {
  const { wire, host, said } = beside("token");
  await host.open("code");
  await host.signIn("code");
  assert.deepEqual(said, []);
  wire.key = "another";
  await host.signIn("code");
  assert.deepEqual(said, ["began"]);
});

test("why this page is signed out goes on standing there while it finds no new session", async () => {
  const { wire, host, news } = beside("token");
  await host.open();
  await settle();
  wire.signedOut = true;
  wire.streams[0]!.drop();
  await settle();
  await settle();
  assert.deepEqual(host.status().phase, { kind: "signed_out", ended: "itself" });
  await news();
  assert.deepEqual(host.status().phase, { kind: "signed_out", ended: "itself" });
});

test("the page waits with loading again while the owner is writing, and says so", async () => {
  let renewed = 0;
  const { wire, host } = await open({ renew: () => void renewed++ });
  assert.equal(host.status().old, undefined);
  host.setDraft("note", "half a sen");
  elsewhere(wire);
  wire.streams[0]!.drop();
  await settle();
  await settle();
  assert.equal(renewed, 0);
  assert.equal(host.status().online, true);
  assert.equal(host.status().old, true);
  assert.equal(host.draft("note"), "half a sen");
});

/** What one browser keeps of the owner's words. */
function words(): Kept & { all: Map<string, string> } {
  const box = storage();
  return { ...keptIn(() => box), all: box.all };
}

/** What a page that is loaded now finds there. */
const foundIn = (box: ReturnType<typeof storage>) => Object.fromEntries([...keptIn(() => box).read({ owner: "Drew", demo: false })].map(([key, { value }]) => [key, value]));

test("task notes and requests for changes survive a reload but hold the tab open", async (t) => {
  t.mock.timers.enable({ apis: ["Date", "setTimeout"] });
  const answers = words();
  const { host } = await open({ answers });
  for (const what of ["back", "reopen", "tested", "note", "say"]) {
    const key = `${what} result-1`;
    host.setDraft(key, "Leave the bell alone");
    assert.equal(host.hasDrafts(), true, what);
    const next = await open({ answers });
    assert.equal(next.host.draft(key), "Leave the bell alone");
    assert.equal(next.host.hasDrafts(), true);
    host.setDraft(key, undefined);
    assert.equal(host.hasDrafts(), false);
  }
});

test("a preference and a note keep their own drafts and retry receipts", async (t) => {
  t.mock.timers.enable({ apis: ["Date", "setTimeout"] });
  const answers = words();
  const { host, wire } = await open({ answers });
  const preference = "preference p1 name", note = "note p1";
  const first = { was: "Old", value: "New" };
  host.setDraft(preference, first);
  host.setDraft(note, "New");
  const rename = () => host.change("/api/projects/p1/name", { name: first.value, was: first.was }, undefined, preference);
  wire.held.add("POST /api/projects/p1/name");
  const lost = rename();
  assert.equal((await rename()).kind, "ignored");
  wire.posts()[0]!.drop();
  assert.equal((await lost).kind, "unknown");
  await settle();
  wire.held.clear();
  const reloaded = await open({ answers });
  assert.deepEqual(reloaded.host.draft(preference), first);
  assert.equal(reloaded.host.draft(note), "New");
  const ids: string[] = [];
  await host.change("/api/phases/p1/note", { text: "New" }, undefined, note, false, (id) => ids.push(id));
  host.dropDraft(note, "New");
  assert.equal(host.hasDrafts(), true);
  assert.equal(host.isUnsure(preference), true);
  wire.held.add("POST /api/projects/p1/name");
  const retry = rename();
  const newer = { ...first, value: "Newer" };
  host.setDraft(preference, newer);
  wire.posts()[2]!.answer(200, { name: "New" });
  assert.equal((await retry).kind, "done");
  host.dropDraft(preference, first);
  assert.deepEqual(ids, ["tap-2"]);
  assert.deepEqual(wire.posts().map((call) => call.body!.requestId), ["tap-1", "tap-2", "tap-1"]);
  assert.deepEqual(host.draft(preference), newer);
  assert.equal(host.draft(note), undefined);
  assert.equal(host.hasDrafts(), true);
});

test("words for a new task are there for the next page, so nothing waits for them", async () => {
  let renewed = 0;
  const kept = words();
  const { wire, host } = await open({ renew: () => void renewed++, words: kept });
  host.setDraft("new task", "Ring only by day");
  assert.equal(host.hasDrafts(), false);
  assert.equal(host.stillHas(), true);
  elsewhere(wire);
  wire.streams[0]!.drop();
  await settle();
  await settle();
  assert.equal(renewed, 1);
  const next = await open({ words: kept });
  assert.equal(next.host.draft("new task"), "Ring only by day");
  next.host.setDraft("new task", undefined);
  assert.equal(kept.all.size, 0);
});

test("other words are kept by the page alone, and it waits for them", async () => {
  const kept = words();
  const { host } = await open({ words: kept });
  host.setDraft("note", "half a sen");
  assert.equal(kept.all.size, 0);
  assert.equal(host.hasDrafts(), true);
});

test("words that the browser does not take count as ones that would be lost", async () => {
  const { host } = await open({ words: { ...words(), holds: () => false } });
  host.setDraft("new task", "Ring only by day");
  assert.equal(host.hasDrafts(), true);
});

test("a page goes on with what another window wrote there, unless that is gone or its own words are only here", async () => {
  let room = true;
  const box = storage(() => room);
  const { host } = await open({ words: keptIn(() => box) });
  const other = keptIn(() => box), whose = { owner: "Drew", demo: false };
  const writes = (value: string) => {
    other.read(whose);
    other.write(whose, "new task", new Map([["new task", { value, began: 1, mark: value }], ["new task start", { value: { name: value }, began: 1, mark: value }]]));
  };
  host.setDraft("new task", "Ring");
  host.setDraft("new task way", "interrupt");
  host.setDraft("new task sent", { text: "Ring" });
  writes("Fewer bells");
  assert.equal(host.draft("new task"), "Ring");
  host.catchUp("new task");
  assert.deepEqual([host.draft("new task"), host.draft("new task start"), host.draft("new task way")], ["Fewer bells", { name: "Fewer bells" }, undefined]);
  assert.deepEqual(host.draft("new task sent"), { text: "Ring" }, "the tap is its own");
  host.setDraft("new task sent", undefined);
  assert.equal(host.hasDrafts(), false);

  other.read(whose);
  other.write(whose, "new task", new Map());
  host.catchUp("new task");
  assert.equal(host.draft("new task"), "Fewer bells", "it is still here");

  host.setDraft("new task", "Ring");
  room = false;
  host.setDraft("new task", "Ring only by day");
  room = true;
  writes("Later");
  host.catchUp("new task");
  assert.equal(host.draft("new task"), "Ring only by day", "it stands nowhere else");
  host.setDraft("note", "half a sen");
  host.catchUp("note");
  assert.equal(host.draft("note"), "half a sen");
});

test("signing out takes the kept words along", async () => {
  const kept = words();
  const { host } = await open({ words: kept });
  host.setDraft("new task", "Ring only by day");
  await host.signOut();
  assert.equal(kept.all.size, 0);
  assert.equal(host.draft("new task"), undefined);
});

test("what the owner began to answer is there after a reload of the tab, and nothing else is", async () => {
  const [kept, elsewhere] = [words(), words()];
  const { host } = await open({ words: elsewhere, answers: kept });
  host.setDraft("answer q-1", { about: "x", text: "At ten.", choice: -1 });
  assert.equal(host.hasDrafts(), false);
  host.setDraft("note", "half a sen");
  assert.equal(host.hasDrafts(), true);
  assert.deepEqual([...kept.all.keys()], ["orchard.words.2 answer q-1"]);
  assert.equal(elsewhere.all.size, 0, "another tab may answer it differently");

  const { host: next } = await open({ answers: kept });
  assert.deepEqual(next.draft("answer q-1"), { about: "x", text: "At ten.", choice: -1 });
  assert.equal(next.draft("note"), undefined);
  assert.equal(next.hasDrafts(), false);
  next.dropDraft("answer q-1", next.draft("answer q-1"));
  assert.equal(kept.all.size, 0, "what was sent does not come back");

  next.setDraft("answer q-2", { about: "x", text: "Private." });
  await next.signOut();
  assert.equal(kept.all.size, 0);
});

test("begun answers of this tab go when another tab signs out", async () => {
  const kept = words();
  const tabs = tab();
  const { host } = await open({ answers: kept, tabs });
  host.setDraft("answer q-1", { about: "x", text: "At ten." });
  assert.equal(kept.all.size, 1);
  tabs.onmessage!(ended());
  assert.equal(kept.all.size, 0);
});

test("they also go if this tab does not know yet who is signed in, and only those of that session", async () => {
  const [mine, tried] = [{ owner: "Drew", demo: false }, { owner: "Drew", demo: true }];
  const box = storage();
  const kept = keptIn(() => box);
  const tabs = tab();
  for (const whose of [mine, tried]) kept.write(whose, "answer q-1", new Map([["answer q-1", { value: { about: "x", text: "Private." }, began: 1 }]]));
  const host = new Host({ silence: 1, fetch: () => new Promise(() => {}), answers: kept, tabs });
  void host.open();
  tabs.onmessage!(ended("tried", true));
  assert.deepEqual([kept.read(mine).size, kept.read(tried).size], [1, 0]);
  tabs.onmessage!(ended());
  assert.deepEqual([kept.read(mine).size, kept.read(tried).size], [0, 0]);
});

test("a browser that keeps no answers asks before the page is left", async () => {
  const { host } = await open({ answers: { ...words(), holds: () => false } });
  host.setDraft("answer q-1", { about: "x", text: "At ten." });
  assert.equal(host.hasDrafts(), true);
});

/** Two windows of one browser. They share the words for a new task, and each has its own answers. */
async function twoWindows() {
  const [wire, shared, own] = [new Wire(), storage(), [storage(), storage()]];
  const tabs = [tab(), tab()];
  const said: { to: number; data: unknown }[] = [];
  /** Delivers what the windows said to each other. */
  const hear = () => { for (const { to, data } of said.splice(0)) tabs[to]!.onmessage!({ data } as MessageEvent); };
  tabs.forEach((one, i) => (one.postMessage = (data) => void said.push({ to: 1 - i, data })));
  const another = (tabs = tab(), i = 0) => new Host({ keep: wire.keep, fetch: wire.fetch, wait: () => new Promise((done) => setImmediate(done)), tabs, words: keptIn(() => shared), answers: keptIn(() => own[i]!) });
  const hosts = tabs.map(another);
  for (const host of hosts) await host.open();
  await settle();
  const kept = () => [shared, ...own].map(({ all }) => all.size);
  /** The Host ends the session, and every stream with it. */
  const over = (left: boolean) => {
    Object.assign(wire, { signedOut: true, left });
    for (const one of wire.streams) try { one.drop(); } catch { /* it is over already */ }
  };
  const write = () => {
    for (const key of ["new task", "answer q-1", "note"]) hosts[0]!.setDraft(key, "Private.");
    hosts[1]!.setDraft("answer q-2", "Private.");
    assert.deepEqual(kept(), [1, 1, 1]);
  };
  return { wire, shared, hosts: hosts as [Host, Host], kept, said, hear, over, write, another };
}
const settled = async () => { await settle(); await settle(); };

test("signing out takes everything along, whether the answer or the end of the stream comes first", async () => {
  for (const first of ["the answer", "the end"]) {
    const { wire, hosts: [here, there], kept, hear, over, write } = await twoWindows();
    write();
    wire.held.add("DELETE /api/session");
    const leaving = here.signOut();
    const answer = wire.calls.at(-1)!;
    // The answer took the cookie along, so nobody can ask any more how it ended.
    if (first === "the end") { over(false); await settled(); }
    answer.answer(200);
    assert.equal((await leaving).kind, "done");
    if (first === "the answer") over(false);
    await settled();
    hear();
    await settled();
    assert.deepEqual([kept(), here.stillHas(), there.stillHas()], [[0, 0, 0], false, false], first);
    assert.deepEqual(here.status().phase, { kind: "signed_out" });
    assert.equal(there.status().phase.kind, "signed_out");
  }
});

for (const arrived of [true, false]) {
  test(`when the answer to signing out gets lost, the owner's words ${arrived ? "go, because the Host says that they signed out" : "stay, because it never heard of it"}`, async () => {
    const { wire, hosts: [here, there], kept, over, write, said } = await twoWindows();
    write();
    wire.held.add("DELETE /api/session");
    const leaving = here.signOut();
    const lost = wire.calls.at(-1)!;
    if (arrived) over(true);
    lost.drop();
    assert.deepEqual(await leaving, { kind: "unknown" });
    await settled();
    assert.deepEqual(here.status().phase, arrived ? { kind: "signed_out" } : { kind: "signed_in", owner: "Drew", session: 1, demo: false });
    assert.deepEqual([kept(), here.stillHas(), there.stillHas()], arrived ? [[0, 0, 0], false, false] : [[1, 1, 1], true, true], "each window hears it from the Host");
    if (arrived) return;
    assert.deepEqual(said, []);

    // It ends by itself later, or Orchard starts again before anybody asked how it ended.
    over(false);
    await settled();
    assert.deepEqual(here.status().phase, { kind: "signed_out", ended: "itself" });
    assert.deepEqual([kept(), here.draft("note")], [[1, 1, 1], "Private."]);
  });
}

test("a page that was not there when the owner signed out hears it from the Host, and tells the others", async () => {
  const { wire, shared, kept, write, another, hosts: [here] } = await twoWindows();
  write();
  shared.setItem("orchard.words.1 new task in", '{"owner":"Drew","value":"from before the update"}');
  shared.setItem("orchard.words.2 new initiative", '{"owner":"Drew","value":"from a session that ended by itself","began":0.5}');
  Object.assign(wire, { signedOut: true, left: true });
  const [tabs, said] = [tab(), [] as unknown[]];
  tabs.postMessage = (data) => said.push(data);
  const late = another(tabs);
  await late.open();
  assert.deepEqual([kept(), late.stillHas()], [[0, 0, 1], false]);
  assert.deepEqual(said, [{ left: "token", began: 1, demo: false }, "ended"], "the word is for a page from before the update");
  assert.equal(here.status().phase.kind, "signed_in", "this one hears it next");
});

for (const [what, ask] of Object.entries({
  "a change": (host) => host.change("/api/act", {}),
  "a read": (host) => host.watch(THING),
  "a page of history": (host) => host.before(THING as unknown as Read<unknown[]>, 5),
  "an older page of a log": (host) => host.older(LOG),
  "a file": (host) => host.file(1),
} satisfies Record<string, (host: Host) => unknown>)) {
  test(`${what} that finds the session over asks how it ended`, async () => {
    for (const left of [true, false]) {
      const { wire, hosts: [, there], kept, write } = await twoWindows();
      if (what === "an older page of a log") {
        wire.held.add(`GET ${LOG}`);
        there.watch(LOG);
        wire.calls.at(-1)!.answer(200, [{ n: 9 }]);
        await settled();
      }
      write();
      Object.assign(wire, { signedOut: true, left });
      void ask(there);
      await settled();
      assert.deepEqual(there.status().phase, { kind: "signed_out", ...(!left && { ended: "itself" }) });
      assert.deepEqual([kept(), there.stillHas()], left ? [[0, 1, 0], false] : [[1, 1, 1], true]);
    }
  });
}

test("a page whose first stream finds the session over asks how it ended", async () => {
  const { wire, kept, write, another } = await twoWindows();
  write();
  const late = another();
  wire.held.add("GET /api/session");
  const opening = late.open();
  wire.held.clear();
  Object.assign(wire, { signedOut: true, left: true });
  wire.calls.at(-1)!.answer(200, { signedIn: true, owner: "Drew" });
  await opening;
  await settled();
  assert.deepEqual([kept(), late.status().phase], [[0, 0, 1], { kind: "signed_out" }]);
});

for (const says of [{ error: "failed", message: "No" }, { error: "bad_gateway", message: "Bad Gateway" }, {}]) {
  test(`what fails on the way with ${JSON.stringify(says)} does not decide what becomes of the words`, async () => {
    for (const did of [true, false]) {
      const { wire, hosts: [here], kept, over, write } = await twoWindows();
      write();
      wire.held.add("DELETE /api/session");
      const leaving = here.signOut();
      const answer = wire.calls.at(-1)!;
      if (did) over(true);
      answer.answer(502, says);
      await leaving;
      await settled();
      assert.deepEqual([here.status().phase.kind, kept()[0]], did ? ["signed_out", 0] : ["signed_in", 1]);
    }
  });
}

test("what one window says about an older session changes nothing in a newer one, and takes no newer words", async () => {
  const { wire, hosts: [here, there], kept, hear, said, over, another } = await twoWindows();
  here.setDraft("new task", "Older.");
  await here.signOut();
  over(false);
  await settled();
  Object.assign(wire, { signedOut: false, key: "another" });
  const newer = another();
  await newer.signIn("code");
  await settled();
  newer.setDraft("new task", "Newer.");
  newer.setDraft("answer q-1", "Newer.");
  assert.equal(said.length, 2);
  hear();
  await settled();
  assert.deepEqual([kept(), newer.status().phase.kind, there.stillHas()], [[1, 1, 0], "signed_in", false]);
  assert.equal(newer.draft("new task"), "Newer.");
});

test("what the Host says of an older session takes nothing that was written in one that began meanwhile", async () => {
  const { wire, hosts: [here], kept, over, another } = await twoWindows();
  here.setDraft("new task", "Older.");
  wire.held.add("GET /api/session");
  const opening = another(tab(), 1).open();
  const asked = wire.calls.at(-1)!;
  wire.held.clear();
  over(false);
  await settled();
  Object.assign(wire, { signedOut: false, key: "another" });
  const newer = another();
  await newer.signIn("code");
  await settled();
  newer.setDraft("new task", "Newer.");
  asked.answer(200, { signedIn: false, left: true, began: 1 });
  await opening;
  await settled();
  assert.deepEqual([kept()[0], newer.draft("new task"), wire.keep.read()], [1, "Newer.", "another"]);
});

test("signing out also takes along what another window wrote in the session that it began meanwhile", async () => {
  const { wire, hosts: [here], kept, another, said } = await twoWindows();
  here.setDraft("new task", "Older.");
  wire.held.add("DELETE /api/session");
  const leaving = here.signOut();
  const answer = wire.calls.at(-1)!;
  Object.assign(wire, { key: "another" });
  const tabs = tab();
  const newer = another(tabs);
  await newer.signIn("code");
  await settled();
  newer.setDraft("new task", "Newer.");
  newer.setDraft("note", "Newer.");
  wire.held.clear();
  answer.answer(200);
  assert.equal((await leaving).kind, "done");
  assert.deepEqual(wire.calls.filter(({ method }) => method === "DELETE").map(({ headers }) => headers["x-orchard-page-key"]), ["token", "another"]);
  for (const { data } of said) tabs.onmessage!({ data } as MessageEvent);
  assert.deepEqual([kept()[0], newer.draft("new task"), newer.draft("note"), newer.status().phase], [0, undefined, undefined, { kind: "signed_out", ended: "elsewhere" }]);
});

test("another window that is in the next session already keeps nothing once the owner has left both", async () => {
  const { wire, hosts: [here, there], kept, hear, over } = await twoWindows();
  there.setDraft("new task", "Private.");
  there.setDraft("answer q-2", "Private.");
  there.setDraft("note", "Private.");
  wire.held.add("DELETE /api/session");
  const leaving = here.signOut();
  const answer = wire.calls.at(-1)!;
  over(false); // The cookie went with the answer that `here` has not read yet.
  await settled();
  assert.deepEqual(there.status().phase, { kind: "signed_out", ended: "itself" });
  Object.assign(wire, { signedOut: false, key: "another" });
  await there.signIn("code");
  await settled();
  there.setDraft("answer q-3", "New.");
  assert.equal(there.draft("note"), "Private.");
  wire.held.clear();
  answer.answer(200);
  await leaving;
  hear();
  await settled();
  assert.deepEqual([kept(), here.status().phase, there.status().phase], [[0, 0, 0], { kind: "signed_out" }, { kind: "signed_out", ended: "elsewhere" }]);
  assert.deepEqual(["new task", "answer q-2", "note", "answer q-3"].map((key) => there.draft(key)), [undefined, undefined, undefined, undefined]);
});

test("a page stays in its session until it knows what became of signing out, and the next one has nothing of the older words", async () => {
  const { wire, hosts: [here], kept, over } = await twoWindows();
  for (const key of ["new task", "note"]) here.setDraft(key, "Private.");
  wire.held.add("DELETE /api/session");
  const leaving = here.signOut();
  const answer = wire.calls.at(-1)!;
  over(false);
  await settled();
  assert.deepEqual([here.status().phase.kind, here.isLeaving(), here.draft("note")], ["signed_in", true, "Private."]);
  answer.answer(200);
  await leaving;
  assert.deepEqual([kept(), here.status().phase], [[0, 0, 0], { kind: "signed_out" }]);
  Object.assign(wire, { signedOut: false, key: "another" });
  await here.signIn("code");
  await settled();
  here.setDraft("answer q-1", "New.");
  assert.deepEqual([kept(), here.draft("note"), here.draft("answer q-1"), here.status().phase.kind], [[0, 1, 0], undefined, "New.", "signed_in"]);
});

test("words from a session that ended by itself belong to the next one too, whichever of the two the owner left", async () => {
  for (const left of ["token", "another"]) {
    const { wire, hosts: [here], shared, over, another } = await twoWindows();
    here.setDraft("new task", "Private.");
    here.setDraft("note", "Private.");
    over(false);
    await settled();
    Object.assign(wire, { signedOut: false, key: "another" });
    const tabs = tab();
    const loaded = another(tabs);
    for (const one of [here, loaded]) await one.signIn("code");
    await settled();
    assert.deepEqual([here.draft("note"), loaded.draft("new task")], ["Private.", "Private."]);
    // Neither hears it from what is kept.
    shared.all.clear();
    if (left === "another") await here.signOut();
    tabs.onmessage!(ended(left, false, left === "another" ? 2 : 1));
    assert.deepEqual([here.stillHas(), loaded.stillHas()], [left === "token", false], left);
  }
});

for (const how of ["with a code", "through a link"]) {
  test(`a window that slept while the owner signed in ${how} and out again keeps nothing from before`, async () => {
    for (const demo of [false, true]) {
      const { wire, hosts: [, there], said, hear, over, another } = await twoWindows();
      there.setDraft("note", "Private.");
      there.setDraft("answer q-2", "Private.");
      over(false);
      await settled();
      Object.assign(wire, { signedOut: false, key: "another", demo });
      const tabs = tab();
      tabs.postMessage = (data) => void said.push({ to: 1, data });
      const next = another(tabs);
      await (how === "with a code" ? next.signIn("code") : next.open("code"));
      await settled();
      assert.equal(next.status().phase.kind, "signed_in");
      await next.signOut();
      over(false);
      const [began, ...rest] = said.splice(0);
      said.push(began!);
      hear();
      there.setDraft("new task", "Late."); // The page has not asked yet who is signed in.
      said.push(...rest);
      hear();
      await settled();
      assert.deepEqual(["note", "answer q-2", "new task"].map((key) => there.draft(key)), demo ? ["Private.", "Private.", "Late."] : [undefined, undefined, undefined], "a demo says it of its own");
    }
  });
}

test("a demo that the owner tries in another window leaves what is kept of the real one", async () => {
  const { wire, hosts: [here], kept, over, write } = await twoWindows();
  write();
  over(false);
  await settled();
  Object.assign(wire, { signedOut: false, key: "tried", demo: true });
  await here.signIn("code");
  await settled();
  assert.deepEqual([kept(), here.stillHas()], [[1, 1, 1], false]);
  over(false);
  await settled();
  Object.assign(wire, { signedOut: false, key: "another", demo: false });
  await here.signIn("code");
  await settled();
  assert.deepEqual([here.draft("new task"), here.draft("answer q-1")], ["Private.", "Private."]);
});

test("what one window sends leaves what was chosen for the words that another one wrote since, and brings back no tap", async () => {
  const { hosts: [here], shared, another } = await twoWindows();
  const sent = { "new task": "Paint", "new task in": "prj-1", "new task start": { name: "Tower" }, "new task begun": { requestId: "tap-1" } };
  for (const [key, value] of Object.entries(sent)) here.setDraft(key, value);
  const there = another();
  await there.open();
  await settled();
  there.setDraft("new task", "Paint the bells");
  for (const key of Object.keys(sent)) here.setDraft(key, undefined);
  const { "new task begun": _, ...others } = { ...sent, "new task": "Paint the bells" };
  assert.deepEqual(foundIn(shared), others);
  // It showed the tap too, so it also finds out that it arrived.
  sentAway(there, "new task", tappedOf("new task"));
  assert.deepEqual(foundIn(shared), others);
  assert.equal(there.hasDrafts(), false);
});

test("a window that only looks at another project keeps nobody from writing on", async () => {
  const { hosts: [here], another, shared } = await twoWindows();
  here.setDraft("new task in", "prj-1");
  here.setDraft("new task", "Paint");
  const there = another();
  await there.open();
  await settled();
  there.setDraft("new task in", "prj-2");
  here.setDraft("new task", "Paint the bells");
  assert.equal(here.hasDrafts(), false);
  const kept = () => foundIn(shared);
  assert.deepEqual(kept(), { "new task": "Paint the bells", "new task in": "prj-1" });
  // Whose words are not kept does not say where the others go either.
  there.setDraft("new task", "Ring");
  assert.deepEqual(kept(), { "new task": "Paint the bells", "new task in": "prj-1" });
});

test("the project that is chosen last for words that are kept is kept too, whoever opened them meanwhile", async () => {
  const { hosts: [here], another, shared } = await twoWindows();
  const goesFor = () => foundIn(shared)["new task in"];
  const show = (host: Host, project: string) => host.setDraft("new task in", project); // As the page does it by itself too.
  here.setDraft("new task", "Paint");
  show(here, "prj-1");
  const there = another();
  await there.open();
  await settled();
  show(there, "prj-1");
  show(here, "prj-2");
  assert.deepEqual([goesFor(), here.hasDrafts()], ["prj-2", false]);
  here.setDraft("new task", "Paint the bells");
  show(there, "prj-3");
  assert.deepEqual([goesFor(), here.hasDrafts()], ["prj-2", false], "that one still shows the older words");
  // What is chosen there for the older words does not get to the newer ones.
  there.setDraft("new task start", { name: "Bells" });
  assert.deepEqual([foundIn(shared)["new task start"], there.hasDrafts()], [undefined, true]);
  here.setDraft("new task start", { name: "Tower" });
  assert.deepEqual([foundIn(shared)["new task start"], here.hasDrafts()], [{ name: "Tower" }, false]);
});

test("what found no room is told as lost until there is some again, or nothing of it is left", async () => {
  let room = true;
  const box = storage(() => room);
  const { host } = await open({ words: keptIn(() => box) });
  host.setDraft("new task", "Paint");
  room = false;
  host.setDraft("new task in", "prj-1");
  assert.equal(host.hasDrafts(), true);
  room = true;
  host.setDraft("new task", "Paint the bells");
  assert.deepEqual([host.hasDrafts(), box.all.size], [false, 1]);
  room = false;
  for (const end of [() => host.setDraft("new task", undefined), () => host.signOut()]) {
    host.setDraft("new task", "Paint it");
    host.setDraft("new task in", "prj-2");
    assert.equal(host.hasDrafts(), true);
    await end();
    assert.deepEqual([host.hasDrafts(), box.all.size], [false, 0]);
  }
});

for (const [words, place, at] of [["new task", "new task in", (project: string) => project], ["new task of thread h1", "new task of thread h1 turn", (project: string) => ({ project })]] as const) {
  test(`a tap is kept with its words and its project or not at all, whichever window made room for it: ${words}`, async () => {
    const { hosts: [here, there], another, shared } = await twoWindows();
    const of = (text: string, project: string) => ({ [words]: text, [place]: at(project), [`${words} start`]: { name: text } });
    for (const [host, all] of [[here, of("Paint", "prj-1")], [there, of("Ring", "prj-2")]] as const) for (const [key, value] of Object.entries(all)) host.setDraft(key, value);
    const tap = { body: { text: "Ring", project: { name: "Ring", folder: "/ring" } } };
    there.setDraft(tappedOf(words), tap);
    assert.deepEqual([foundIn(shared), there.hasDrafts()], [of("Paint", "prj-1"), true]);
    there.setDraft(tappedOf(words), undefined);
    for (const key of Object.keys(of("", ""))) here.setDraft(key, undefined);
    there.setDraft(tappedOf(words), tap);
    assert.deepEqual([foundIn(shared), there.hasDrafts()], [{ ...of("Ring", "prj-2"), [tappedOf(words)]: tap }, false]);
    const later = another();
    await later.open();
    await settled();
    for (const key of [toldOf(words), tappedOf(words)]) sentAway(later, words, key);
    if (place.endsWith("turn")) later.setDraft(place, undefined); // The panel does it.
    assert.equal(shared.all.size, 0);
  });
}

test("a window that sends again what it only found there is told if that is not kept, and one that takes nothing away is not", async () => {
  const { hosts: [here], another, shared } = await twoWindows();
  const tap = { body: { text: "Paint" } };
  here.setDraft("new task", "Paint");
  here.setDraft(tappedOf("new task"), tap);
  const [there, looks] = [another(), another()];
  for (const host of [there, looks]) await host.open();
  await settled();
  here.setDraft(tappedOf("new task"), undefined); // The Host refused it.
  assert.deepEqual(foundIn(shared), { "new task": "Paint" });
  looks.setDraft("new task start", undefined);
  there.setDraft(tappedOf("new task"), { ...tap });
  assert.deepEqual([foundIn(shared), there.hasDrafts(), looks.hasDrafts()], [{ "new task": "Paint", "new task begun": tap }, false, false]);
  there.setDraft(tappedOf("new task"), undefined);
  here.setDraft("new task", "Ring");
  there.setDraft(tappedOf("new task"), { ...tap });
  assert.deepEqual([foundIn(shared), there.hasDrafts(), looks.hasDrafts()], [{ "new task": "Ring" }, true, false]);
  here.setDraft("new task", undefined);
  there.setDraft(tappedOf("new task"), { ...tap });
  assert.deepEqual([foundIn(shared), there.hasDrafts()], [{ "new task": "Paint", "new task begun": tap }, false]);
  // Another window lets it arrive, and then this one sends the very same again.
  const last = another();
  await last.open();
  await settled();
  sentAway(last, "new task", tappedOf("new task"));
  assert.deepEqual(foundIn(shared), {});
  there.setDraft(tappedOf("new task"), { ...tap });
  assert.deepEqual([foundIn(shared), there.hasDrafts()], [{ "new task": "Paint", "new task begun": tap }, false]);
});

for (const [how, end] of [["the owner changes it", tappedOf], ["Orchard refuses it", toldOf]] as const) test(`the words of a tap that did not arrive come back below what another window wrote since, and what it chose stays, if ${how}`, async () => {
  const { hosts: [here], another, shared } = await twoWindows();
  const there = another();
  await there.open();
  await settled();
  const body = { text: "Paint", project: { name: "Tower", folder: "/tower" } };
  here.setDraft("new task", "Paint");
  here.setDraft("new task start", { name: "Tower" });
  here.setDraft(end("new task"), end === tappedOf ? { body } : body);
  there.setDraft("new task", "Ring");
  there.setDraft("new task start", { name: "Bells", folder: "/bells" });
  assert.deepEqual([here, there].map((host) => host.hasDrafts()), [false, false]);
  if (end === tappedOf) letGo(here, "new task");
  else {
    giveBack(here, "new task", body);
    here.setDraft(end("new task"), undefined);
  }
  assert.deepEqual(foundIn(shared), { "new task": "Ring\n\nPaint", "new task start": { name: "Bells", folder: "/bells" } });
  assert.deepEqual([here, there].map((host) => host.hasDrafts()), [false, true]);
});

for (const after of ["first", "reload", "retry"]) for (const change of [false, true]) test(`a tap that ${change ? "the owner changes" : "Orchard refuses"} keeps its choices beside another window's words${after === "first" ? "" : after === "reload" ? " after a reload" : " after a reload and retry"}`, async () => {
  const { hosts: [here, there], another, shared } = await twoWindows();
  const project = { name: "Tower", folder: "/tower" };
  const start = { agent: { accountId: "a" }, aim: { goal: "Nobody wakes up at night" } };
  const body = { text: "Ring", project };
  here.setDraft("new task", body.text);
  here.setDraft("new task start", start);
  here.setDraft("new task begun", { body, requestId: "first" });
  there.setDraft("new task", "Paint");
  const owner = after === "first" ? here : another();
  if (owner !== here) {
    await owner.open();
    await settled();
    if (after === "retry") owner.setDraft("new task begun", { body, requestId: "first" });
  }
  if (change) letGo(owner, "new task");
  else {
    giveBack(owner, "new task", body);
    owner.setDraft("new task begun", undefined);
  }
  const expected = change ? { ...start, ...project } : start;
  assert.deepEqual(owner.draft("new task start"), expected);
  assert.deepEqual(foundIn(shared), { "new task": "Paint\n\nRing", "new task start": expected });
  assert.equal(owner.hasDrafts(), false);
});

test("a refused tap for a thread keeps its project and initiative when the other window chose neither", async () => {
  const { hosts: [here], shared, another } = await twoWindows();
  const key = "new task of thread 1";
  const turn = { project: "prj-1", initiatives: { "prj-1": { id: "i", name: "Rest" } } };
  here.setDraft(key, "Ring");
  here.setDraft(`${key} turn`, turn);
  here.setDraft(toldOf(key), { text: "Ring", requestId: "first" });
  const there = another();
  await there.open();
  await settled();
  there.setDraft(`${key} turn`, undefined);
  there.setDraft(key, "Paint");
  giveBack(here, key, { text: "Ring" });
  here.setDraft(toldOf(key), undefined);
  assert.deepEqual(foundIn(shared), { [key]: "Paint\n\nRing", [`${key} turn`]: turn });
});

test("a page that goes on with the words of another window leaves it its tap", async () => {
  const { hosts: [here], another, shared } = await twoWindows();
  here.setDraft("new task", "Paint");
  const there = another();
  await there.open();
  await settled();
  there.setDraft(toldOf("new task"), { text: "Paint" });
  here.catchUp("new task");
  assert.equal(here.draft(toldOf("new task")), undefined);
  here.setDraft("new task", "Ring");
  assert.deepEqual(foundIn(shared), { "new task": "Ring", "new task sent": { text: "Paint" } });
});

test("a tap or letting go of it that finds no room leaves what was there before whole, and is told", async () => {
  let most = Infinity;
  const box = storage((name, value) => name.length + value.length <= most);
  const { host } = await open({ words: keptIn(() => box) });
  const full = () => { most = [...box.all].flat().join("").length; };
  host.setDraft("new task", "Paint");
  const words = foundIn(box);
  full();
  const tap = { body: { text: "Paint", project: { name: "Tower", folder: `/${"tower/".repeat(40)}` } } };
  host.setDraft("new task begun", tap);
  assert.deepEqual([foundIn(box), host.hasDrafts()], [words, true]);
  most = Infinity;
  host.setDraft("new task begun", { ...tap });
  assert.deepEqual([foundIn(box), host.hasDrafts()], [{ ...words, "new task begun": tap }, false]);
  most = 100;
  letGo(host, "new task");
  assert.deepEqual([foundIn(box), host.hasDrafts()], [{ ...words, "new task begun": tap }, true]);
});

test("a new project that one window began before there were words is not sent with those of another", async () => {
  const { hosts: [here, there], shared } = await twoWindows();
  const project = { name: "Tower", folder: "/tower" };
  there.setDraft("new task start", project);
  here.setDraft("new task", "Paint");
  assert.deepEqual([here.hasDrafts(), there.hasDrafts()], [true, false]);
  here.setDraft(toldOf("new task"), { project: "prj-1", told: { text: "Paint" } });
  sentAway(here, "new task", toldOf("new task"));
  assert.deepEqual([foundIn(shared), here.hasDrafts()], [{ "new task start": project }, false]);
});

test("words that are thrown away take their project along, also if another window that shows them said it", async () => {
  const { hosts: [here], another, shared } = await twoWindows();
  here.setDraft("new task", "Paint");
  here.setDraft("new task in", "prj-1");
  const there = another();
  await there.open();
  await settled();
  there.setDraft("new task in", "prj-2");
  here.setDraft("new task", undefined);
  assert.equal(shared.all.size, 0);
});

test("words that found no room stay those of their session, whatever is chosen in the next one", async () => {
  const { wire, hosts: [here], over, another, kept } = await twoWindows();
  const tabs = tab(), there = another(tabs);
  await there.open();
  await settled();
  here.setDraft("new task", "First.");
  there.setDraft("new task", "Private.");
  over(false);
  await settled();
  Object.assign(wire, { signedOut: false, key: "another" });
  await there.signIn("code");
  await settled();
  there.setDraft("new task in", "prj-1");
  tabs.onmessage!(ended()); // Only now it hears that the owner left the first one.
  there.setDraft("new task in", "prj-2");
  assert.deepEqual([there.draft("new task"), kept()[0], there.status().phase.kind], [undefined, 0, "signed_in"]);
});

test("a page that has a project without words finds the words of another window when the owner is back", async () => {
  const { wire, hosts: [here, there], over } = await twoWindows();
  here.setDraft("new task in", "prj-1");
  there.setDraft("new task", "Paint");
  there.setDraft("new task in", "prj-2");
  over(false);
  await settled();
  Object.assign(wire, { signedOut: false, key: "another" });
  await here.signIn("code");
  await settled();
  assert.deepEqual([here.draft("new task"), here.draft("new task in")], ["Paint", "prj-2"]);
});

test("whoever goes on with words in the next session, or chooses something for them there, keeps all of it", async () => {
  for (const [key, value] of [["new task", "Paint it"], ["new task start", { name: "Bells" }]] as const) {
    const { wire, hosts: [here], over, shared } = await twoWindows();
    const all = { "new task": "Paint", "new task start": { name: "Tower" }, "new task begun": { requestId: "tap-1" } };
    for (const [key, value] of Object.entries(all)) here.setDraft(key, value);
    over(false);
    await settled();
    Object.assign(wire, { signedOut: false, key: "another" });
    const tabs = tab();
    const next = new Host({ keep: wire.keep, fetch: wire.fetch, wait: () => new Promise((done) => setImmediate(done)), tabs, words: keptIn(() => shared) });
    await next.signIn("code");
    await settled();
    next.setDraft(key, value);
    tabs.onmessage!(ended());
    assert.deepEqual(foundIn(shared), { ...all, [key]: value });
    assert.deepEqual(Object.keys(all).map((key) => next.draft(key)), Object.values({ ...all, [key]: value }));
  }
});

for (const said of [{ signedIn: false, left: true }, { signedIn: true, owner: "Drew" }]) {
  test(`an answer about an older session (${JSON.stringify(said)}) that comes after a newer question decides nothing about the newer one`, async () => {
    const { wire, hosts: [here, there], over, another, said: told } = await twoWindows();
    over(false);
    await settled();
    Object.assign(wire, { signedOut: false, key: "another" });
    await here.signIn("code");
    await settled();
    wire.held.add("GET /api/session");
    const older = there.open(); // As it does when it hears that a session began.
    const asked = wire.calls.at(-1)!;
    assert.equal(asked.headers["x-orchard-page-key"], "another");
    over(false);
    await settled();
    Object.assign(wire, { signedOut: false, key: "newer" });
    const newer = another();
    await newer.signIn("code");
    await settled();
    for (const key of ["new task", "answer q-1"]) newer.setDraft(key, "Newer.");
    const next = there.open();
    const askedAgain = wire.calls.at(-1)!;
    wire.held.clear();
    asked.answer(200, said);
    assert.deepEqual(await older, { kind: "ignored" });
    assert.deepEqual([newer.draft("new task"), wire.keep.read()], ["Newer.", "newer"]);
    assert.equal(told.some(({ data }) => (data as { left?: string }).left === "newer"), false, "nobody hears that the newer one is over");
    askedAgain.answer(200, { signedIn: true, owner: "Drew" });
    await next;
    await settled();
    assert.deepEqual([there.status().phase.kind, there.draft("new task"), newer.draft("answer q-1"), wire.keep.read()], ["signed_in", "Newer.", "Newer.", "newer"]);
  });
}

test("a question from before the owner signed in here does not sign them out again", async () => {
  const { wire, hosts: [here], over } = await twoWindows();
  over(false);
  await settled();
  Object.assign(wire, { signedOut: false, key: "another" });
  // A code waits for an open question. Put it on the wire first, then let another tab ask.
  wire.held.add("POST /api/session");
  const signing = here.signIn("code");
  const signingIn = wire.posts().at(-1)!;
  wire.held.add("GET /api/session");
  const older = here.open();
  const asked = wire.calls.at(-1)!;
  wire.held.clear();
  signingIn.answer(200, { signedIn: true, owner: "Drew", pageKey: wire.key, began: wire.numberOf(wire.key) });
  await signing;
  await settled();
  asked.answer(200, { signedIn: false });
  assert.deepEqual(await older, { kind: "ignored" });
  assert.deepEqual([here.status().phase.kind, wire.keep.read()], ["signed_in", "another"]);
});

test("a word about a sign-out takes what is older, however many sessions lie between, and nothing newer", async () => {
  const { wire, shared, hosts: [here, there], said, hear, over } = await twoWindows();
  // This window sleeps from now on, and no other one ever heard of what it holds.
  there.setDraft("note", "Private.");
  there.setDraft("answer q-2", "Private.");
  over(false);
  await settled();
  const next = async (n: number) => {
    Object.assign(wire, { signedOut: false, key: `next-${n}` });
    await here.signIn("code");
    await settled();
  };
  for (let n = 0; n < 12; n++) { await next(n); over(false); await settled(); }
  await next(12);
  said.splice(0);
  await here.signOut();
  over(false);
  await settled();
  const late = said.splice(0);
  for (let n = 13; n < 25; n++) { await next(n); over(false); await settled(); }
  await next(25);
  here.setDraft("new task", "Newer.");
  assert.equal(there.draft("note"), "Private.");
  said.splice(0, said.length, ...late);
  hear();
  assert.deepEqual([foundIn(shared)["new task"], there.draft("note"), there.draft("answer q-2")], ["Newer.", undefined, undefined]);
  over(false);
  await settled();
});

test("words for a new initiative are kept, sent and taken away as those for a task", async () => {
  const { hosts: [here, there], shared, another, hear } = await twoWindows();
  const write = (host: Host, goal: string) => {
    host.setDraft("new initiative start", { name: goal });
    host.setDraft("new initiative", { goal });
  };
  write(here, "Calm nights");
  write(there, "Fewer bells");
  assert.deepEqual([here.hasDrafts(), there.hasDrafts(), shared.all.size], [false, true, 1]);
  here.setDraft(toldOf("new initiative"), { project: "prj-1", told: { text: "Calm nights" } });
  const later = another();
  await later.open();
  await settled();
  assert.deepEqual(later.draft("new initiative"), { goal: "Calm nights" });
  sentAway(later, "new initiative", toldOf("new initiative"));
  assert.equal(shared.all.size, 0);
  write(there, "Fewer bells");
  assert.deepEqual([there.hasDrafts(), shared.all.size], [false, 1]);
  await here.signOut();
  hear();
  assert.deepEqual([there.stillHas(), shared.all.size], [false, 0]);
});

test("coming back to a new task brings nothing back that another window threw away", async () => {
  const { hosts: [here], another, shared } = await twoWindows();
  here.setDraft("new task", "Thrown away.");
  here.setDraft("new task in", "prj-1");
  const there = another();
  await there.open();
  await settled();
  for (const key of ["new task", "new task in"]) there.setDraft(key, undefined);
  here.setDraft("new task in", "prj-1"); // As the page does it by itself.
  assert.equal(shared.all.size, 0);
});

test("a page that finds a tap whose end was unknown takes away what it sent, and not the same words that another window wrote", async () => {
  for (const first of ["the tap", "the other words"]) {
    const { hosts: [here], another } = await twoWindows();
    const write = (host: Host, words: string, project: string) => {
      host.setDraft("new task", words);
      host.setDraft("new task in", project);
      host.setDraft("new task start", { name: project });
    };
    write(here, "Run tests", "prj-1");
    const there = another();
    await there.open();
    await settled();
    const tap = () => here.setDraft(toldOf("new task"), { project: "prj-1", told: { text: "Run tests" } });
    if (first === "the tap") tap();
    write(there, "Run tests\n", "prj-2");
    there.setDraft("new task", "Run tests");
    if (first !== "the tap") tap();
    assert.equal(there.hasDrafts(), false);
    const later = another();
    await later.open();
    await settled();
    sentAway(later, "new task", toldOf("new task"));
    assert.deepEqual(["new task", "new task in", "new task start"].map((key) => later.draft(key)), ["Run tests", "prj-2", { name: "prj-2" }]);
    assert.equal(later.draft(toldOf("new task")), undefined);
  }
});

test("a tap from before the update takes along what was there then", async () => {
  for (const go of [(host: Host) => sentAway(host, "new task", tappedOf("new task")), (host: Host) => letGo(host, "new task")]) {
    const { another, shared } = await twoWindows();
    const project = { name: "Tower", folder: "/tower" };
    for (const [key, value] of [["new task", "Paint"], ["new task start", { agent: 1 }], ["new task begun", { body: { text: "Paint", project } }]]) shared.setItem(`orchard.words.1 ${key}`, JSON.stringify({ owner: "Drew", value }));
    const host = another();
    await host.open();
    await settled();
    go(host);
    assert.deepEqual([host.draft("new task"), host.draft("new task start")], go.toString().includes("sentAway") ? [undefined, undefined] : ["Paint", { agent: 1, ...project }]);
  }
});

test("a tap from before the update leaves other words alone, which another window wrote then", async () => {
  const taps = { "to a Lead that is there": ["sent", (text: string) => ({ project: "prj-1", told: { text } })], "in a thread": ["sent", (text: string) => ({ text })], "to begin with a Lead": ["begun", (text: string) => ({ body: { text } })] } as const;
  for (const [what, words] of [["new task", (text: string) => text], ["new initiative", (goal: string) => ({ goal })]] as const) for (const [how, [end, tapped]] of Object.entries(taps)) for (const [there, sent] of [["Fewer bells", "Calm nights"], [" Calm nights\n", "Calm nights"]] as const) {
    const { another, shared } = await twoWindows();
    const left = { [what]: words(there), [`${what} start`]: { agent: 1 } };
    for (const [key, value] of Object.entries({ ...left, [`${what} ${end}`]: tapped(sent) })) shared.setItem(`orchard.words.1 ${key}`, JSON.stringify({ owner: "Drew", value }));
    const host = another();
    await host.open();
    await settled();
    sentAway(host, what, `${what} ${end}`);
    assert.deepEqual(foundIn(shared), there === "Fewer bells" ? left : {}, `${what} ${how}`);
  }
});

test("a session whose key found no room takes the words from before it along too", async () => {
  const { wire, hosts: [here], over, write, kept } = await twoWindows();
  write();
  over(false);
  await settled();
  Object.assign(wire, { signedOut: false, key: "another", full: true });
  await here.signIn("code");
  await settled();
  assert.equal(wire.keep.read(), undefined);
  wire.held.add("DELETE /api/session");
  const leaving = here.signOut();
  const answer = wire.calls.at(-1)!;
  wire.leftOf.key = "another";
  over(true);
  answer.drop();
  await leaving;
  await settled();
  assert.deepEqual([here.status().phase.kind, here.stillHas(), kept()], ["signed_out", false, [0, 0, 1]]);
});

test("what another window threw away does not come back when this one writes something else", async () => {
  const { hosts: [here], shared, another } = await twoWindows();
  here.setDraft("new task", "Thrown away.");
  here.setDraft("new task in", "prj-1");
  const there = another();
  await there.open();
  await settled();
  assert.equal(there.draft("new task"), "Thrown away.");
  for (const key of ["new task", "new task in"]) here.setDraft(key, undefined);
  there.setDraft("new task with draft 3", "Another one");
  assert.deepEqual([...shared.all.keys()], ["orchard.words.2 new task with draft 3"]);
});

test("what is not waited for, and says again and again that the page is signed out, is asked for less and less often", async () => {
  const [wire, waited] = [new Wire(), [] as number[]];
  const host = new Host({ keep: wire.keep, fetch: wire.fetch, tabs: tab(), wait: (ms) => new Promise((done) => { waited.push(ms); if (waited.length < 5) setImmediate(done); }) });
  await host.open();
  await settle();
  const slow = "/api/accounts/a/models" as Read<{ n: number }>;
  host.watch(slow);
  await settle();
  wire.held.add(`GET ${slow}`);
  wire.streams[0]!.drop();
  const refuse = () => { if (host.status().online) wire.calls.filter(({ path }) => path === slow).forEach((one) => one.answer(401, { error: "signed_out", message: "Bye" })); };
  while (waited.length < 5) { await settle(); refuse(); }
  assert.deepEqual(waited, [250, 500, 1000, 2000, 4000]);
});

test("a lost first tap gets a quick look even on a new page, and repeated losses back off", async () => {
  const [wire, waited] = [new Wire(), [] as number[]];
  const host = new Host({ keep: wire.keep, fetch: wire.fetch, tabs: tab(), now: () => new Date(0), wait: async (ms) => { waited.push(ms); } });
  wire.held.add("POST /api/act");
  await host.open();
  await settle();
  for (let i = 0; i < 3; i++) {
    const lost = host.change("/api/act", { i });
    wire.calls.at(-1)!.drop();
    assert.deepEqual(await lost, { kind: "unknown" });
    await settle();
  }
  assert.deepEqual(waited, [250, 500, 1000]);
});

test("a healthy stream between lost taps brings the short wait back", async () => {
  let now = 0;
  const [wire, waited] = [new Wire(), [] as number[]];
  const host = new Host({ keep: wire.keep, fetch: wire.fetch, tabs: tab(), now: () => new Date(now), wait: async (ms) => { waited.push(ms); } });
  wire.held.add("POST /api/act");
  await host.open();
  await settle();
  for (let i = 0; i < 3; i++) {
    now += 30_000;
    const lost = host.change("/api/act", { i });
    wire.calls.at(-1)!.drop();
    assert.deepEqual(await lost, { kind: "unknown" });
    await settle();
  }
  assert.deepEqual(waited, [250, 250, 250]);
});

test("a page that is told again and again that it is signed out asks less and less often", async () => {
  const [wire, waited] = [new Wire(), [] as number[]];
  const host = new Host({ keep: wire.keep, fetch: wire.fetch, tabs: tab(), wait: (ms) => new Promise((done) => { waited.push(ms); if (waited.length < 5) setImmediate(done); }) });
  await host.open();
  await settle();
  host.watch(THING);
  await settle();
  wire.held.add(`GET ${THING}`);
  const wrong = setInterval(() => wire.reads().forEach((one) => one.answer(401, { error: "signed_out", message: "Bye" })));
  wire.streams[0]!.drop();
  while (waited.length < 5) await settle();
  clearInterval(wrong);
  assert.deepEqual(waited, [250, 500, 1000, 2000, 4000]);
});

test("once another window made room, the next letter keeps the whole task, also where it is for", async () => {
  const { hosts: [here, there], shared } = await twoWindows();
  for (const [host, project] of [[here, "prj-1"], [there, "prj-2"]] as const) {
    host.setDraft("new task", project);
    host.setDraft("new task in", project);
    host.setDraft("new task start", { name: project });
  }
  for (const key of ["new task", "new task in", "new task start"]) here.setDraft(key, undefined);
  assert.equal(shared.all.size, 0);
  there.setDraft("new task", "prj-2!");
  assert.deepEqual(foundIn(shared), { "new task": "prj-2!", "new task in": "prj-2", "new task start": { name: "prj-2" } });
  assert.equal(there.hasDrafts(), false);
});

test("a late word about an older session takes nothing that was written in a newer one, also when that one is over", async () => {
  const { wire, hosts: [here], kept, over, another, said } = await twoWindows();
  await here.signOut();
  over(false);
  await settled();
  Object.assign(wire, { signedOut: false, key: "another" });
  const tabs = tab();
  const newer = another(tabs);
  await newer.signIn("code");
  await settled();
  for (const key of ["new task", "answer q-1", "note"]) newer.setDraft(key, "Newer.");
  over(false);
  await settled();
  assert.deepEqual(newer.status().phase, { kind: "signed_out", ended: "itself" });
  for (const { data } of said) tabs.onmessage!({ data } as MessageEvent);
  assert.deepEqual([kept(), newer.draft("note")], [[1, 1, 0], "Newer."]);
});

test("signing out of a demo takes nothing from a page of the real one, and its own words", async () => {
  const { wire, hosts: [here], shared, kept, said, write, over } = await twoWindows();
  write();
  keptIn(() => shared).write({ owner: "Drew", demo: true }, "new task", new Map([["new task", { value: "Tried.", began: 2 }]]));
  assert.equal(kept()[0], 2);
  // Another program runs at the same address now, and another window signed in and out there.
  wire.keep.write("tried");
  Object.assign(wire, { left: true, leftOf: { key: "tried", demo: true }, key: "tried" });
  over(true);
  await settled();
  assert.deepEqual([kept(), here.draft("new task"), here.draft("answer q-1"), here.draft("note")], [[1, 1, 1], "Private.", "Private.", "Private."]);
  assert.deepEqual(here.status().phase, { kind: "signed_out", ended: "itself" });
  assert.deepEqual(said.filter(({ to, data }) => to === 1 && typeof data === "object").map(({ data }) => data), [{ left: "tried", began: 2, demo: true }]);
});

test("one answer that says signed out by mistake costs nothing, and the page can decide again", async () => {
  const { wire, host } = await open();
  host.watch(THING);
  await settle();
  wire.held.add(`GET ${THING}`);
  await host.change("/api/act", {});
  assert.equal(host.isRenewing(), true);
  wire.held.clear();
  wire.reads().at(-1)!.answer(401, { error: "signed_out", message: "Bye" });
  await settled();
  assert.deepEqual([host.isRenewing(), host.status().online, host.status().phase.kind], [false, true, "signed_in"]);
});

test("a refusal of signing out decides nothing, and the page asks what became of it", async () => {
  for (const did of [true, false]) {
    const { wire, hosts: [here], kept, write } = await twoWindows();
    write();
    wire.held.add("DELETE /api/session");
    const leaving = here.signOut();
    // No stream ends, so only this answer can make the page ask.
    if (did) Object.assign(wire, { signedOut: true, left: true });
    wire.calls.at(-1)!.answer(502, { error: "bad_gateway", message: "Bad Gateway" });
    assert.equal((await leaving).kind, "refused");
    await settled();
    assert.deepEqual([here.status().phase.kind, kept()[0]], did ? ["signed_out", 0] : ["signed_in", 1]);
  }
});

test("what a window writes before it hears that the owner signed out goes too", async () => {
  const { hosts: [here, there], kept, hear } = await twoWindows();
  await here.signOut();
  there.setDraft("new task", "Late.");
  assert.equal(kept()[0], 1);
  hear();
  assert.deepEqual([kept(), there.stillHas()], [[0, 0, 0], false]);
});

test("a page whose words another window keeps out waits with loading again, and the project alone is no words", async () => {
  let renewed = 0;
  const box = storage();
  const { wire, host } = await open({ words: keptIn(() => box), renew: () => void renewed++ });
  const other = keptIn(() => box);
  other.write({ owner: "Drew", demo: false }, "new task", new Map([["new task", { value: "First" }], ["new task in", { value: "prj-1" }]]));
  host.setDraft("new task in", "prj-2");
  assert.equal(host.hasDrafts(), false);
  host.setDraft("new task", "Second");
  assert.equal(host.hasDrafts(), true);
  elsewhere(wire);
  wire.streams[0]!.drop();
  await settle();
  await settle();
  assert.deepEqual([renewed, host.status().old, host.draft("new task")], [0, true, "Second"]);
  let told = 0;
  host.subscribe(() => void told++);
  other.forget({ demo: false }, () => true);
  host.keptChanged();
  assert.equal(told, 1);
});

test("signing out here ends the session in every tab", async () => {
  const wire = new Wire();
  const tabs = [tab(), tab()];
  tabs.forEach((tab, i) => (tab.postMessage = (data) => tabs[1 - i]!.onmessage?.({ data } as MessageEvent)));
  const hosts = tabs.map((tabs) => new Host({ keep: wire.keep, fetch: wire.fetch, wait: () => new Promise((done) => setImmediate(done)), tabs }));
  for (const host of hosts) await host.open();
  await settle();
  hosts[1]!.setDraft("note", "private");
  await hosts[0]!.signOut();
  assert.equal(hosts[1]!.status().phase.kind, "signed_out");
  assert.equal(hosts[1]!.hasDrafts(), false);
  wire.key = "another";
  wire.held.clear();
  await hosts[0]!.signIn("code");
  await settle();
  await settle();
  assert.equal(hosts[1]!.status().phase.kind, "signed_in");
  await hosts[1]!.change("/api/act", {});
  assert.equal(wire.posts().at(-1)!.headers["x-orchard-page-key"], "another");
});

test("every request carries the page's key, and no answer but the one to signing in gives it", async () => {
  const wire = new Wire();
  wire.keep.drop("token");
  const host = new Host({ keep: wire.keep, fetch: wire.fetch, tabs: tab(), wait: () => new Promise((done) => setImmediate(done)) });
  await host.open();
  assert.equal(host.status().phase.kind, "signed_out", "the cookie alone signs nobody in");
  assert.equal(wire.calls[0]!.headers["x-orchard-page-key"], "", "it says that it knows about the key");
  await host.signIn("code");
  await settle();
  assert.equal(wire.keep.read(), "token");
  host.watch(THING);
  await host.change("/api/act", {});
  await settle();
  const after = wire.calls.slice(2);
  assert.ok(after.length >= 2 && after.every((call) => call.headers["x-orchard-page-key"] === "token"));
});

test("a page that loads again stays signed in, and signing out leaves no key", async () => {
  const { wire, host } = await open();
  await host.signOut();
  assert.equal(wire.keep.read(), undefined);
  assert.equal(host.status().phase.kind, "signed_out");
});

/** A page that is signed in and still loads something, with words of the owner in it. `comes` is how long it waits for the key of another tab. */
async function loading({ kept = words() as Kept, answers = words() as Kept, comes = Promise.resolve(), demo = false } = {}) {
  const told: unknown[] = [];
  const wire = new Wire(), tabs = tab();
  tabs.postMessage = (news) => void told.push(news);
  let hears = () => {};
  wire.keep = { ...wire.keep, follow: (key) => { hears = key; } };
  wire.held.add(`GET ${THING}`);
  const host = new Host({
    tabs, keep: wire.keep, words: kept, answers, wait: async (ms) => { await (ms === 1000 ? comes : undefined); await new Promise((done) => setImmediate(done)); },
    fetch: async (input, init) => {
      const answer = await wire.fetch(input, init);
      return demo && input === "/api/session" && init?.method === "GET" ? Response.json({ ...(await answer.json()) as object, demo }) : answer;
    },
  });
  await host.open();
  host.watch(THING);
  await settle();
  host.setDraft("new task", "Ring only by day");
  assert.deepEqual([host.status().phase.kind, host.status().online, host.isLeaving()], ["signed_in", false, false]);
  const isGone = (tells = ["ended"]) => assert.deepEqual([host.status().phase, wire.keep.read(), kept.read({ owner: "Drew", demo }).size, host.draft("new task"), [...new Set(told.filter((one) => typeof one === "string"))]], [{ kind: "signed_out" }, undefined, 0, undefined, tells]);
  /** Another tab says it, and "ended" about the session that this page is in. */
  const news = (data: "began" | "ended") => tabs.onmessage!(data === "ended" ? ended("token", demo) : { data } as MessageEvent);
  const asked = () => wire.calls.filter((one) => one.method === "DELETE");
  return { wire, host, isGone, news, asked, keys: () => asked().map((one) => one.headers["x-orchard-page-key"]), hears: () => hears() };
}
const OVER = { error: "signed_out", message: "Bye" };

test("signing out counts while the page still loads", async () => {
  const { host, isGone } = await loading();
  assert.deepEqual(await host.signOut(), { kind: "done", value: undefined });
  isGone();
});

test("signing out is the owner's own, also if what was loading hears of it first", async () => {
  const { wire, host, isGone, asked } = await loading();
  wire.held.add("DELETE /api/session");
  const out = host.signOut();
  wire.reads()[0]!.answer(401, OVER);
  await settle();
  assert.equal(host.status().phase.kind, "signed_in", "ending here would take the request back");
  asked()[0]!.answer(401, OVER);
  assert.deepEqual(await out, { kind: "done", value: undefined });
  isGone();
});

test("a page that heard that its session ended says so if Orchard refuses to sign out", async () => {
  const { wire, host, asked } = await loading();
  wire.held.add("DELETE /api/session");
  const out = host.signOut();
  wire.signedOut = true;
  wire.reads()[0]!.answer(401, OVER);
  await settle();
  asked()[0]!.answer(403, { error: "failed", message: "Not from here." });
  assert.equal((await out).kind, "refused");
  await settle();
  assert.deepEqual(host.status().phase, { kind: "signed_out", ended: "itself" });
});

test("what was still going out is known no more once the owner signed out", async () => {
  const { wire, host } = await open();
  wire.held.add("POST /api/act");
  const body = { note: "for this session" };
  const tap = host.change("/api/act", body);
  assert.equal(host.tappedAt("/api/act"), body);
  assert.deepEqual(await host.signOut(), { kind: "done", value: undefined });
  assert.deepEqual(await tap, { kind: "ignored" });
  assert.equal(host.tappedAt("/api/act"), undefined);
});

test("a page that signs out while another tab does is out, and the next session can be signed out of", async () => {
  const { wire, host, news, asked } = await loading();
  wire.held.add("DELETE /api/session");
  const out = host.signOut();
  assert.equal(host.isLeaving(), true);
  news("ended");
  assert.deepEqual(await out, { kind: "done", value: undefined });
  assert.deepEqual([host.status().phase, host.isLeaving()], [{ kind: "signed_out", ended: "elsewhere" }, false]);
  wire.held.clear();
  wire.key = "another";
  await host.signIn("code");
  assert.deepEqual(await host.signOut(), { kind: "done", value: undefined });
  assert.equal(asked().length, 2);
});

test("signing out ends the session that another tab began before", async () => {
  const { wire, host, isGone, keys } = await loading();
  elsewhere(wire);
  assert.deepEqual(await host.signOut(), { kind: "done", value: undefined });
  assert.deepEqual(keys(), ["another"]);
  isGone();
});

for (const [said, status] of [["signed it out", 200], ["knew it no more", 401]] as const) for (const order of ["the key", "both", "the news, then the key"] as const) {
  test(`signing out also ends the session that another tab begins meanwhile, if Orchard ${said} and this page hears ${order}`, async () => {
    const { wire, host, isGone, news, asked, keys, hears } = await loading({ comes: new Promise(() => {}) });
    wire.held.add("DELETE /api/session");
    const out = host.signOut();
    wire.key = "another";
    if (order !== "the news, then the key") wire.keep.write("another");
    if (order !== "the key") news("began");
    wire.held.clear();
    asked()[0]!.answer(status, OVER);
    await settle();
    if (order === "the news, then the key") {
      assert.deepEqual([host.status().phase.kind, host.isLeaving(), keys()], ["signed_in", true, ["token"]], "it does not say yet that the owner is out");
      wire.keep.write("another");
      hears();
    }
    assert.deepEqual(await out, { kind: "done", value: undefined });
    assert.deepEqual(keys(), ["token", "another"]);
    isGone();
  });
}

test("signing out waits only a moment for the key of a session that no other page can read either", async () => {
  const { wire, host, isGone, news, asked } = await loading();
  wire.held.add("DELETE /api/session");
  const out = host.signOut();
  news("began");
  asked()[0]!.answer(200);
  assert.deepEqual(await out, { kind: "done", value: undefined });
  isGone();
});

test("a page that waits for that key and hears that the other tab signed out says nothing more", async () => {
  let comes = () => {};
  const { wire, host, news, asked } = await loading({ comes: new Promise((done) => { comes = done; }) });
  const said = [] as string[];
  wire.held.add("DELETE /api/session");
  const out = host.signOut();
  news("began");
  asked()[0]!.answer(200);
  await settle();
  wire.signedOut = true;
  news("ended");
  await settle();
  host.subscribe(() => said.push(host.status().phase.kind));
  comes();
  assert.deepEqual(await out, { kind: "done", value: undefined });
  assert.deepEqual([host.status().phase, said], [{ kind: "signed_out", ended: "elsewhere" }, []]);
});

test("signing out waits for no key if the news was about the one that it went out with", async () => {
  const { wire, host, isGone, news, keys } = await loading({ comes: new Promise(() => {}) });
  elsewhere(wire);
  news("began");
  assert.deepEqual(await host.signOut(), { kind: "done", value: undefined });
  assert.deepEqual(keys(), ["another"]);
  isGone();
});

test("signing out goes out again with the page's own key if the kept one opens nothing", async () => {
  const { wire, host, isGone, keys } = await loading();
  wire.keep.write("another");
  assert.deepEqual(await host.signOut(), { kind: "done", value: undefined });
  assert.deepEqual(keys(), ["another", "token"]);
  wire.keep.drop("another"); // The one that opened nothing.
  isGone();
});

test("a page whose line comes back into a newer session does not take back that the owner signs out", async () => {
  const { wire, host, isGone, asked } = await loading();
  elsewhere(wire);
  wire.held.add("DELETE /api/session");
  const out = host.signOut();
  wire.streams[0]!.drop();
  await settle();
  await settle();
  assert.equal(wire.calls.at(-1)!.path, "/api/session");
  asked()[0]!.answer(200);
  assert.deepEqual(await out, { kind: "done", value: undefined });
  await settle();
  isGone();
});

test("whoever signs out of a real session on the page of a demo leaves no words of either", async () => {
  const kept = keptIn(() => all), all = storage(), answers = keptIn(() => begun), begun = storage(), real = { owner: "Drew", demo: false };
  const { wire, host, isGone } = await loading({ kept, answers, demo: true });
  kept.write(real, "new task", new Map([["new task", { value: "What the owner really wants", began: 2 }]]));
  answers.write(real, "answer 1", new Map([["answer 1", { value: "What the worker asked", began: 2 }]]));
  elsewhere(wire);
  assert.deepEqual(await host.signOut(), { kind: "done", value: undefined });
  isGone();
  assert.deepEqual([kept.read(real).size, answers.read(real).size], [0, 0]);
});

test("whoever signs out of a demo leaves the words of the real one", async () => {
  const kept = keptIn(() => all), all = storage(), real = { owner: "Drew", demo: false };
  const { host } = await loading({ kept, demo: true });
  kept.write(real, "new task", new Map([["new task", { value: "What the owner really wants", began: 1 }]]));
  await host.signOut();
  assert.equal(kept.read(real).size, 1);
});

test("signing out says that Orchard did not answer or why it refused, and the next tap goes out again", async () => {
  const { wire, host, isGone, asked } = await loading();
  wire.held.add("DELETE /api/session");
  const refused = host.signOut();
  assert.deepEqual(await host.signOut(), { kind: "ignored" }, "a double tap sends one request");
  asked()[0]!.answer(503, { error: "failed", message: "Not now." });
  assert.deepEqual(await refused, { kind: "refused", refusal: { error: "failed", message: "Not now." } });
  const lost = host.signOut();
  asked()[1]!.drop();
  assert.deepEqual(await lost, { kind: "unknown" });
  assert.equal(host.status().phase.kind, "signed_in");
  assert.equal(host.draft("new task"), "Ring only by day");
  wire.held.delete("DELETE /api/session");
  await host.signOut();
  isGone();
  assert.equal(asked().length, 3);
});

test("a page that never heard the answer counts as signed out by the owner once it learns that the session is over", async () => {
  const { wire, host, isGone, asked } = await loading();
  wire.held.add("DELETE /api/session");
  const lost = host.signOut();
  wire.signedOut = true;
  asked()[0]!.drop();
  assert.deepEqual(await lost, { kind: "unknown" });
  await settle();
  await settle();
  isGone(["forgot"]);
});

test("what a page asked before it lost the answer to signing out does not say that the session is still there", async () => {
  const { wire, host, isGone, asked } = await loading();
  wire.held.add("GET /api/session");
  wire.streams[0]!.drop();
  await settle();
  await settle();
  const before = wire.calls.at(-1)!;
  assert.deepEqual([before.method, before.path], ["GET", "/api/session"]);
  wire.held.clear();
  wire.held.add("DELETE /api/session");
  const lost = host.signOut();
  before.answer(200, { signedIn: true, owner: "Drew" });
  await settle();
  wire.signedOut = true;
  asked()[0]!.drop();
  assert.deepEqual(await lost, { kind: "unknown" });
  await settle();
  await settle();
  isGone(["forgot"]);
});

test("a lost answer to signing out says nothing about the next session", async () => {
  const { wire, host, news, asked } = await loading();
  wire.held.add("DELETE /api/session");
  const lost = host.signOut();
  asked()[0]!.drop();
  await lost;
  news("ended");
  wire.key = "another";
  await host.signIn("code");
  await settle();
  host.setDraft("note", "half a sen");
  wire.keep.drop("another");
  wire.signedOut = true;
  wire.streams.at(-1)!.drop();
  await settle();
  await settle();
  assert.deepEqual([host.status().phase, host.draft("note")], [{ kind: "signed_out", ended: "itself" }, "half a sen"]);
});

test("a lost answer to signing out of a newer session is not confirmed by the end of the page's own", async () => {
  const { wire, host, asked } = await loading();
  elsewhere(wire);
  wire.held.add("DELETE /api/session");
  const lost = host.signOut();
  wire.reads()[0]!.answer(401, OVER);
  await settle();
  asked()[0]!.drop();
  assert.deepEqual(await lost, { kind: "unknown" });
  await settle();
  await settle();
  assert.deepEqual([host.status().phase.kind, wire.keep.read(), host.draft("new task")], ["signed_in", "another", "Ring only by day"]);
  // It is this page's own session now. When that ends some day, it was not that tap.
  wire.signedOut = true;
  wire.streams.at(-1)!.drop();
  await settle();
  await settle();
  assert.deepEqual([host.status().phase, host.draft("new task")], [{ kind: "signed_out", ended: "itself" }, "Ring only by day"]);
});

test("a lost answer to signing out says nothing about the end of a session that began since", async () => {
  for (const asks of ["after its key came", "before its key came"] as const) {
    const { wire, host, asked } = await loading();
    wire.held.add("DELETE /api/session");
    if (asks === "before its key came") wire.held.add("GET /api/session");
    const lost = host.signOut();
    if (asks === "after its key came") wire.keep.write("another");
    wire.signedOut = true;
    asked()[0]!.drop();
    assert.deepEqual(await lost, { kind: "unknown" });
    await settle();
    if (asks === "before its key came") {
      wire.keep.write("another");
      wire.held.clear();
      wire.calls.filter(({ method, path }) => method === "GET" && path === "/api/session").at(-1)!.answer(200, { signedIn: false });
    }
    await settle();
    await settle();
    assert.deepEqual([host.status().phase, host.draft("new task")], [{ kind: "signed_out", ended: "itself" }, "Ring only by day"], asks);
  }
});

test("Orchard says that the owner signed out of a newer session whose answer was lost, so its key goes too", async () => {
  const { wire, host, asked } = await loading();
  elsewhere(wire);
  wire.held.add("DELETE /api/session");
  const lost = host.signOut();
  Object.assign(wire, { signedOut: true, left: true, leftOf: { key: "another", demo: false } });
  asked()[0]!.drop();
  assert.deepEqual(await lost, { kind: "unknown" });
  await settle();
  await settle();
  assert.deepEqual([host.status().phase, wire.keep.read()], [{ kind: "signed_out" }, undefined]);
});

test("a lost answer to signing out of a newer session is confirmed by the end of that one", async () => {
  const { wire, host, isGone, asked } = await loading();
  elsewhere(wire);
  wire.held.add("DELETE /api/session");
  const lost = host.signOut();
  wire.signedOut = true;
  asked()[0]!.drop();
  assert.deepEqual(await lost, { kind: "unknown" });
  await settle();
  await settle();
  isGone(["forgot"]);
});

test("a lost answer to signing out confirms nothing once the owner signed in again in another tab", async () => {
  for (const first of ["the news", "the key"] as const) {
    const { wire, host, asked, news, hears } = await loading();
    wire.held.add("DELETE /api/session");
    if (first === "the key") wire.held.add("GET /api/session");
    const lost = host.signOut();
    asked()[0]!.drop();
    assert.deepEqual(await lost, { kind: "unknown" });
    wire.key = "another";
    if (first === "the news") news("began");
    else {
      wire.keep.write("another");
      wire.held.clear();
      await host.file(1); // Something of this page hears that its own session is over.
    }
    await settle();
    await settle();
    if (first === "the news") {
      assert.deepEqual(host.status().phase, { kind: "signed_out", ended: "itself" });
      wire.keep.write("another");
      hears();
      await settle();
    }
    assert.deepEqual([host.status().phase.kind, host.draft("new task"), wire.keep.read()], ["signed_in", "Ring only by day", "another"], first);
  }
});

for (const [how, news] of [["signed out and learned of it late", "forgot"], ["sent or cleared them", undefined]] as const) test(`words for something new that another tab took out of the browser, because the owner ${how}, ${news ? "stay in the tab that still has them" : "do not come back into the browser"}`, async () => {
  let renewed = 0;
  const box = storage(), tabs = tab(), real = { owner: "Drew", demo: false };
  const other = keptIn(() => box), text = new Map([["new task", { value: "Ring only by day", began: 1, mark: "1" }]]);
  other.write(real, "new task", text);
  // This page only read them there.
  const { wire, host } = await open({ tabs, words: keptIn(() => box), answers: words(), renew: () => void renewed++ });
  host.setDraft("answer 1", "By night too");
  assert.equal(host.hasDrafts(), false);
  other.write(real, "new task", new Map());
  if (news) tabs.onmessage!({ data: news } as MessageEvent);
  wire.signedOut = true;
  wire.streams[0]!.drop();
  await settle();
  await settle();
  assert.deepEqual([host.status().phase, host.draft("new task")], [{ kind: "signed_out", ended: "itself" }, "Ring only by day"]);
  wire.signedOut = false;
  wire.key = "another";
  await host.signIn("code");
  assert.deepEqual([renewed, box.all.size], [news ? 0 : 1, 0]);
  if (!news) return;
  assert.equal(host.draft("new task"), "Ring only by day", "the page waits with loading again");
  host.setDraft("new task", undefined);
  assert.equal(host.hasDrafts(), false, "a begun answer stands in its own tab and is still kept there");
});

test("a page that never heard the answer takes the words along everywhere once Orchard says that the owner signed out", async () => {
  const { wire, host, isGone, asked } = await loading();
  wire.held.add("DELETE /api/session");
  const lost = host.signOut();
  Object.assign(wire, { signedOut: true, left: true });
  asked()[0]!.drop();
  assert.deepEqual(await lost, { kind: "unknown" });
  await settle();
  await settle();
  isGone();
});

for (const first of ["this page", "another tab"] as const) test(`what the owner writes on after a lost answer stays on the page but not in the browser if they are signed out after all, and ${first} learns it first`, async () => {
  const kept = words();
  const { wire, host, news, asked } = await loading({ kept });
  wire.held.add("DELETE /api/session");
  wire.held.add("GET /api/session");
  const lost = host.signOut();
  asked()[0]!.drop();
  await lost;
  host.setDraft("new task", "Ring only by day, and");
  if (first === "another tab") news("ended");
  Object.assign(wire, { signedOut: true, left: true });
  wire.held.clear();
  await settle();
  if (first === "this page") {
    wire.calls.filter(({ method, path }) => method === "GET" && path === "/api/session").at(-1)!.answer(200, { signedIn: false, left: true, began: 1 });
    await settle();
    news("ended"); // The other tab learned it too.
  }
  assert.deepEqual([host.status().phase.kind, host.draft("new task"), kept.all.size], ["signed_out", "Ring only by day, and", 0]);
  Object.assign(wire, { signedOut: false, left: false, key: "another" });
  await host.signIn("code");
  assert.deepEqual([host.draft("new task"), host.hasDrafts()], ["Ring only by day, and", true]);
  await host.signOut();
  assert.equal(host.draft("new task"), undefined, "that was for the lost one");
});

test("what the owner wrote on after a lost answer goes with the next time that they sign out", async () => {
  for (const next of ["its session is there", "it is in the next one", "the owner taps again"] as const) {
    const { wire, host, asked, news } = await loading();
    wire.held.add("DELETE /api/session");
    if (next === "the owner taps again") wire.held.add("GET /api/session");
    const lost = host.signOut();
    asked()[0]!.drop();
    await lost;
    host.setDraft("new task", "Ring only by day, and");
    if (next === "it is in the next one") {
      Object.assign(wire, { signedOut: true, left: true });
      wire.streams.at(-1)!.drop();
      await settle();
      await settle();
      assert.deepEqual([host.status().phase.kind, host.draft("new task")], ["signed_out", "Ring only by day, and"]);
      Object.assign(wire, { signedOut: false, left: false });
      await host.signIn("code");
    }
    if (next === "the owner taps again") {
      wire.held.delete("DELETE /api/session");
      await host.signOut();
    } else {
      wire.held.clear();
      await settle();
      await settle();
      news("ended");
    }
    assert.deepEqual([host.status().phase.kind, host.draft("new task")], ["signed_out", undefined], next);
  }
});

test("a lost answer to signing out counts no more once the owner writes on", async () => {
  const { wire, host, asked } = await loading();
  wire.held.add("DELETE /api/session");
  wire.held.add("GET /api/session");
  const lost = host.signOut();
  asked()[0]!.drop();
  assert.deepEqual(await lost, { kind: "unknown" });
  host.setDraft("note", "half a sen");
  wire.signedOut = true;
  wire.held.clear();
  await settle();
  wire.calls.filter(({ method, path }) => method === "GET" && path === "/api/session").at(-1)!.answer(200, { signedIn: false });
  await settle();
  assert.deepEqual([host.status().phase, host.draft("note"), host.draft("new task")], [{ kind: "signed_out", ended: "itself" }, "half a sen", "Ring only by day"]);
});

test("a page that finds its session there after a lost answer keeps the words when that one ends by itself later", async () => {
  const { wire, host, asked } = await loading();
  wire.held.clear();
  wire.reads()[0]!.answer(200, { n: 1 });
  await settle();
  assert.equal(host.status().online, true);
  wire.held.add("DELETE /api/session");
  const lost = host.signOut();
  asked()[0]!.drop();
  await lost;
  assert.equal(host.status().online, false, "it looks first");
  await settle();
  await settle();
  assert.equal(host.status().online, true);
  wire.signedOut = true;
  wire.streams.at(-1)!.drop();
  await settle();
  await settle();
  assert.deepEqual([host.status().phase, host.draft("new task")], [{ kind: "signed_out", ended: "itself" }, "Ring only by day"]);
});

for (const how of ["stays silent", "begins to refuse and never ends"] as const) {
  test(`signing out has an end if the Host ${how}`, async (t) => {
    t.mock.timers.enable({ apis: ["setTimeout"] });
    const { wire, host } = await loading();
    wire.fetch = ((_: string, init: RequestInit) => new Promise((answer, reject) => {
      const gone = () => new DOMException("aborted", "AbortError");
      init.signal!.addEventListener("abort", () => reject(gone()));
      if (how === "begins to refuse and never ends") answer(new Response(new ReadableStream({ start: (body) => init.signal!.addEventListener("abort", () => body.error(gone())) }), { status: 403 }));
    })) as typeof fetch;
    const out = host.signOut();
    await settle();
    assert.equal(host.isLeaving(), true);
    t.mock.timers.tick(40_000);
    assert.equal((await out).kind, how === "stays silent" ? "unknown" : "refused");
    assert.equal(host.isLeaving(), false);
  });
}

/** A tab in which the key that another one kept comes late. What it drops meanwhile is gone in all of them, as in a browser. */
async function readsLate() {
  const here = beside("token"), { wire, host } = here;
  const { read, write, drop } = wire.keep;
  let seen: string | undefined;
  wire.keep.read = () => seen ?? read();
  wire.keep.drop = (key) => {
    if (key === undefined || key !== wire.keep.read()) return;
    seen = undefined;
    drop(read());
  };
  await host.open();
  await settle();
  /** Another tab signs in. From `comes` on this one reads its key too. */
  const signsIn = () => {
    write(wire.key = "another");
    seen = "token";
    return () => { seen = undefined; return here.tells(); };
  };
  return { ...here, signsIn };
}

for (const left of [false, true]) for (const how of ["it heard of the end and of the sign-in", "it heard only of the sign-in", "it was refused before it heard anything"] as const) {
  test(`a tab that still reads the old key leaves the new one to the others: ${how}${left ? ", and the Host knows that the owner signed out" : ""}`, async () => {
    const { wire, news, signsIn, renewed, kind } = await readsLate();
    wire.left = left;
    if (how === "it heard of the end and of the sign-in") await news(ended().data);
    const comes = signsIn();
    if (how === "it was refused before it heard anything") wire.streams[0]!.drop();
    else await news();
    await settle();
    await settle();
    if (how === "it was refused before it heard anything") await news();
    assert.equal(kind(), "signed_out");
    assert.equal(renewed(), 0);
    await comes();
    assert.equal(wire.keep.read(), "another");
    assert.equal(renewed(), 1);
  });
}

test("a key that no longer fits opens nothing, is asked with once, and the next one takes its place", async () => {
  const wire = new Wire();
  wire.key = "another";
  const host = new Host({ keep: wire.keep, fetch: wire.fetch, tabs: tab(), wait: () => new Promise((done) => setImmediate(done)) });
  await host.open();
  await settle();
  assert.equal(host.status().phase.kind, "signed_out");
  assert.equal(wire.calls.length, 1);
  await host.signIn("code");
  assert.equal(wire.keep.read(), "another");
  await settle();
  wire.streams[0]!.drop();
  wire.signedOut = true;
  await settle();
  await settle();
  assert.equal(host.status().phase.kind, "signed_out");
  assert.equal(wire.calls.filter(({ method, path }) => method === "GET" && path === "/api/session").length, 2, "it asks no second time with the same key");
});

test("a browser that stores nothing signs in once and does not load the page in a circle", async () => {
  let renewed = 0;
  const nothing = { read: () => undefined, write: () => {}, drop: () => {}, works: () => false, follow: () => {} };
  const wire = new Wire();
  const host = new Host({ keep: nothing, fetch: wire.fetch, tabs: tab(), renew: () => void renewed++, wait: () => new Promise((done) => setImmediate(done)) });
  await host.open();
  assert.equal(host.status().phase.kind, "signed_out");
  assert.equal(host.staysSignedIn(), false);
  await host.signIn("code");
  await settle();
  assert.equal(host.status().phase.kind, "signed_in");
  assert.equal(host.status().online, true);
  assert.equal(host.status().old, undefined);
  wire.streams[0]!.drop();
  await settle();
  await settle();
  assert.equal(host.status().phase.kind, "signed_in", "it goes on with the key it has");
  assert.equal(host.status().online, true);
  assert.equal(renewed, 0);
});

test("emptied storage takes nothing from an open page", async () => {
  const { wire, host } = await open();
  wire.keep.drop("token");
  wire.streams[0]!.drop();
  await settle();
  await settle();
  assert.equal(host.status().phase.kind, "signed_in");
  assert.equal(host.status().online, true);
});

test("a sent text is dropped only if nothing was written since", async () => {
  const { host } = await open();
  const sent = { text: "one" };
  host.setDraft("a", sent);
  host.dropDraft("a", sent);
  assert.equal(host.draft("a"), undefined);
  host.setDraft("a", { text: "one two" });
  host.dropDraft("a", sent);
  assert.deepEqual(host.draft("a"), { text: "one two" });
});

test("a link opened while signed in is used up, and the session goes on", async () => {
  const { host, wire } = await open();
  assert.equal(wire.posts().length, 0);
  await host.open("code");
  await settle();
  assert.deepEqual(wire.posts().map((c) => [c.path, c.body]), [["/api/session", { code: "code" }]]);
  assert.equal(host.status().phase.kind, "signed_in");
});

test("a link opened while signed in costs no session, also when the first request failed and the page loads again", async () => {
  const wire = new Wire();
  let renewed = 0;
  wire.up = false;
  // The tunnel is back at the second try.
  const host = new Host({ keep: wire.keep, fetch: wire.fetch, tabs: tab(), renew: () => void renewed++, wait: async () => { wire.up = true; } });
  await host.open("code");
  assert.deepEqual(wire.posts().map((call) => call.headers["x-orchard-page-key"]), ["token"], "with its key the Host leaves the session as it is");
  assert.equal(renewed, 1);
  assert.equal(wire.keep.read(), "token");
});

test("a link opened before the page knows that its session ended signs in", async () => {
  let renewed = 0;
  const { host, wire } = await open({ renew: () => void renewed++ });
  // Orchard started again, and the page still waits to ask.
  wire.key = "another";
  await host.signIn("code");
  assert.equal(wire.keep.read(), "another");
  assert.equal(renewed, 1);
});

test("a link that does not sign in says why", async () => {
  const wire = new Wire();
  wire.signedOut = true;
  wire.held.add("POST /api/session");
  const host = new Host({ keep: wire.keep, fetch: wire.fetch, tabs: tab(), wait: () => new Promise((done) => setImmediate(done)) });
  const problem = () => {
    const { phase } = host.status();
    return phase.kind === "signed_out" ? phase.problem : phase.kind;
  };
  let opening = host.open("used");
  await settle();
  assert.equal(problem(), undefined);
  wire.posts()[0]!.answer(401, { error: "signed_out", message: "This code does not work." });
  await opening;
  assert.equal(problem(), "This code does not work.");
  opening = host.open("lost");
  await settle();
  assert.equal(problem(), undefined, "a new try starts without the old words");
  wire.posts()[1]!.drop();
  await opening;
  assert.match(problem()!, /^Orchard did not answer/);
});

/** A page that is signed out, whose codes the test answers one by one. */
async function signedOut() {
  const { wire, host, kind, renewed, news } = beside();
  wire.held.add("POST /api/session");
  const codes = () => wire.posts().map(({ body }) => body!["code"]);
  const says = () => {
    const { phase } = host.status();
    return phase.kind === "signed_out" ? phase.problem : phase.kind;
  };
  const answers = async (nth: number, status: number, body?: unknown) => { wire.posts()[nth]!.answer(status, body); await settle(); };
  return { wire, host, kind, renewed, news, codes, says, answers };
}
const USED = { error: "forbidden", message: "That code does not work." };

test("a code that is opened while an earlier one is on its way goes out after it, and the page says only what became of the last one", async () => {
  const { wire, host, codes, says, answers } = await signedOut();
  await host.open();
  void host.signIn("first");
  void host.signIn("second");
  await settle();
  assert.deepEqual(codes(), ["first"], "each waits for the one before");
  const heard: unknown[] = [];
  host.subscribe(() => void heard.push(says()));
  await answers(0, 403, USED);
  assert.deepEqual([codes(), says()], [["first", "second"], undefined]);
  wire.posts()[1]!.drop();
  await settle();
  assert.match(says()!, /^Orchard did not answer/);
  assert.equal(heard.includes(USED.message), false, "the words about the first one never stood there");
});

test("a code that is opened while an earlier one signs in is used up before the page loads again", async () => {
  const { wire, host, codes, answers, renewed } = await signedOut();
  await host.open();
  void host.signIn("first");
  void host.signIn("second");
  await settle();
  await answers(0, 200, { signedIn: true, owner: "Drew", pageKey: "token" });
  assert.deepEqual([codes(), renewed(), wire.keep.read()], [["first", "second"], 0, "token"]);
  assert.equal(wire.posts()[1]!.headers["x-orchard-page-key"], "token", "so the Host begins no second session");
  await answers(1, 200, { signedIn: true, owner: "Drew" });
  assert.deepEqual([wire.keep.read(), renewed()], ["token", 1]);
});

test("a link that is opened twice while its code is on its way or waits goes out once", async () => {
  const { host, codes, answers } = await signedOut();
  await host.open();
  for (const code of ["first", "first", "second", "second"]) void host.signIn(code);
  await settle();
  await answers(0, 403, USED);
  await answers(1, 403, USED);
  assert.deepEqual(codes(), ["first", "second"]);
  void host.signIn("second");
  await settle();
  assert.deepEqual(codes(), ["first", "second", "second"], "after its answer the owner may try it again");
  await answers(2, 403, USED);
});

test("a session that another tab begins while a later code is used up stays", async () => {
  const { wire, host, codes, answers, news } = await signedOut();
  await host.open();
  void host.signIn("first");
  void host.signIn("second");
  await settle();
  await answers(0, 200, { signedIn: true, owner: "Drew", pageKey: "token" });
  assert.deepEqual(codes(), ["first", "second"]);
  wire.key = "another";
  wire.keep.write("another");
  await news();
  await answers(1, 200, { signedIn: true, owner: "Drew" });
  assert.equal(wire.keep.read(), "another");
});

test("another tab that signs in sends no code out of its turn", async () => {
  const { wire, host, kind, codes, answers, news } = await signedOut();
  await host.open();
  wire.held.add("GET /api/session");
  void host.signIn("first");
  await settle();
  wire.key = "another";
  wire.keep.write("another");
  await news();
  void host.signIn("second");
  await settle();
  assert.deepEqual(codes(), ["first"]);
  await answers(0, 403, USED);
  assert.deepEqual(codes(), ["first"], "the second waits until the page knows who is signed in");
  wire.calls.at(-1)!.answer(200, { signedIn: true, owner: "Drew" });
  await settle();
  assert.deepEqual([codes(), wire.posts()[1]!.headers["x-orchard-page-key"], kind()], [["first", "second"], "another", "signed_in"]);
});

test("a page that enters another tab's session loads again only once its own code has an answer", async () => {
  const { wire, host, renewed, answers, news } = await signedOut();
  await host.open();
  void host.signIn("first");
  await settle();
  wire.key = "another";
  wire.keep.write("another");
  await news();
  assert.deepEqual([host.status().phase.kind, renewed()], ["signed_in", 0]);
  await answers(0, 403, USED);
  assert.equal(renewed(), 1);
});

test("the words about a code go as soon as the next one is opened, also while the page asks who is signed in", async () => {
  const { wire, host, says, answers, news } = await signedOut();
  await host.open();
  void host.signIn("first");
  await settle();
  await answers(0, 403, USED);
  assert.equal(says(), USED.message);
  wire.held.add("GET /api/session");
  await news();
  void host.signIn("second");
  assert.equal(says(), undefined);
  wire.calls.at(-1)!.answer(200, { signedIn: false });
  await settle();
  await answers(1, 403, USED);
  assert.equal(says(), USED.message);
});

test("two links opened before the page knows that its session ended go out one after the other, and the page loads again after both", async () => {
  let renewed = 0;
  const { host, wire } = await open({ renew: () => void renewed++ });
  wire.key = "another";
  wire.held.add("POST /api/session");
  void host.signIn("first");
  void host.signIn("second");
  await settle();
  assert.equal(wire.posts().length, 1);
  wire.posts()[0]!.answer(200, { signedIn: true, owner: "Drew", pageKey: "another" });
  await settle();
  assert.deepEqual([wire.posts()[1]!.headers["x-orchard-page-key"], wire.keep.read(), renewed], ["another", "another", 0]);
  wire.posts()[1]!.answer(200, { signedIn: true, owner: "Drew" });
  await settle();
  assert.equal(renewed, 1);
});

test("a code on its way signs in although the page finds meanwhile that its session ended", async () => {
  const { host, wire } = await open();
  wire.held.add("POST /api/session");
  void host.signIn("code");
  wire.key = "another";
  wire.streams[0]!.drop();
  await settle();
  assert.equal(host.status().phase.kind, "signed_out");
  wire.posts()[0]!.answer(200, { signedIn: true, owner: "Drew", pageKey: "another" });
  await settle();
  assert.deepEqual([host.status().phase.kind, wire.keep.read()], ["signed_in", "another"]);
});

test("signing out takes back the codes that were opened before, and says nothing of them", async () => {
  const { host, wire } = await open();
  wire.held.add("POST /api/session");
  void host.signIn("first");
  void host.signIn("second");
  await settle();
  await host.signOut();
  wire.posts()[0]!.answer(200, { signedIn: true, owner: "Drew", pageKey: "another" });
  await settle();
  assert.deepEqual([host.status().phase, wire.posts().length, wire.keep.read()], [{ kind: "signed_out" }, 1, undefined]);
});

test("a link that is opened again while another one waits is the last one, and the page speaks of it", async () => {
  const { host, wire, codes, says, answers } = await signedOut();
  await host.open();
  for (const code of ["first", "second", "first"]) void host.signIn(code);
  await settle();
  wire.posts()[0]!.drop();
  await settle();
  await answers(1, 403, USED);
  assert.deepEqual(codes(), ["first", "second"]);
  assert.match(says()!, /^Orchard did not answer/);
  for (const code of ["third", "fourth", "fifth", "fourth"]) void host.signIn(code);
  await settle();
  for (const nth of [2, 3, 4]) await answers(nth, 403, USED);
  assert.deepEqual(codes().slice(2), ["third", "fifth", "fourth"]);
});

for (const why of ["Orchard did not answer the last code", "a change is on its way", "nobody knows whether a change happened"]) test(`a page that signed in does not load again after its codes while ${why}`, async () => {
  const { host, wire, renewed, answers } = await signedOut();
  await host.open();
  void host.signIn("first");
  void host.signIn("second");
  await settle();
  await answers(0, 200, { signedIn: true, owner: "Drew", pageKey: "token" });
  if (why.startsWith("Orchard")) wire.posts()[1]!.drop();
  else {
    wire.held.add("POST /api/act");
    void host.change("/api/act", {});
    await settle();
    if (why.startsWith("nobody")) wire.posts()[2]!.drop();
    await settle();
    wire.posts()[1]!.answer(200, { signedIn: true, owner: "Drew" });
  }
  await settle();
  const { phase, old } = host.status();
  assert.deepEqual([renewed(), phase.kind, old], [0, "signed_in", true], "it says that it is old");
  if (why.startsWith("nobody")) assert.equal(host.isUnsure("/api/act"), true);
  if (why.startsWith("a change")) wire.posts()[2]!.answer(200, {});
  await settle();
});

for (const lost of [false, true]) test(`a code that was opened before "Sign out" begins no session${lost ? ", also if the answer to that tap was lost" : ""}`, async () => {
  const { host, wire } = await open();
  wire.held.add("POST /api/session").add("DELETE /api/session");
  void host.signIn("code");
  await settle();
  const out = host.signOut();
  wire.key = "another";
  wire.posts()[0]!.answer(200, { signedIn: true, owner: "Drew", pageKey: "another" });
  await settle();
  assert.equal(host.isLeaving(), true, "the tap is not cut off");
  const tap = wire.calls.find(({ method }) => method === "DELETE")!;
  if (lost) tap.drop();
  else tap.answer(401, { error: "signed_out", message: "Bye" });
  wire.held.delete("DELETE /api/session");
  await out;
  await settle();
  await settle();
  assert.deepEqual([host.status().phase, wire.keep.read()], [{ kind: "signed_out" }, undefined]);
});

test("a link that is opened after the tap at \"Sign out\" goes out once that is done, and signs in", async () => {
  const { host, wire } = await open();
  wire.held.add("DELETE /api/session");
  const out = host.signOut();
  const signs = host.signIn("code");
  await settle();
  assert.equal(wire.posts().length, 0);
  wire.key = "another";
  wire.calls.find(({ method }) => method === "DELETE")!.answer(200, {});
  await out;
  await signs;
  await settle();
  assert.deepEqual([host.status().phase.kind, wire.keep.read(), wire.posts().length], ["signed_in", "another", 1]);
});

test("a link that is opened after the tap at \"Sign out\" signs in, also if the answer to that tap was lost", async () => {
  const { host, wire } = await open();
  wire.held.add("DELETE /api/session").add("POST /api/session");
  const out = host.signOut();
  void host.signIn("code");
  wire.key = "another";
  wire.calls.find(({ method }) => method === "DELETE")!.drop();
  await out;
  await settle();
  await settle();
  assert.deepEqual([host.status().phase.kind, wire.posts().length], ["signed_out", 1]);
  wire.posts()[0]!.answer(200, { signedIn: true, owner: "Drew", pageKey: "another" });
  await settle();
  assert.deepEqual([host.status().phase.kind, wire.keep.read()], ["signed_in", "another"]);
});

for (const began of [true, false]) test(`the same link opened before and after the tap at "Sign out" ${began ? "signs in" : "says that it did not work, if Orchard took it before the tap"}`, async () => {
  const { host, wire } = await open();
  wire.held.add("DELETE /api/session").add("POST /api/session");
  void host.signIn("code");
  const out = host.signOut();
  void host.signIn("code");
  await settle();
  wire.key = "another";
  wire.calls.find(({ method }) => method === "DELETE")!.answer(200, {});
  await out;
  wire.posts()[0]!.answer(200, { signedIn: true, owner: "Drew", ...(began && { pageKey: "another" }) });
  await settle();
  const { phase } = host.status();
  assert.equal(phase.kind === "signed_out" ? phase.problem : phase.kind, began ? "signed_in" : "That code did not work.");
  assert.equal(wire.posts().length, 1);
});

test("after signing out the page speaks of no code from before", async () => {
  const { host, wire } = await open();
  wire.held.add("POST /api/session");
  for (const code of ["first", "second", "first"]) void host.signIn(code);
  await settle();
  wire.posts()[0]!.drop();
  await settle();
  assert.equal(wire.posts().length, 2);
  await host.signOut();
  await settle();
  assert.deepEqual(host.status().phase, { kind: "signed_out" });
});

for (const away of [false, true]) test(`a code that is opened while the page ${away ? "cannot reach Orchard" : "still asks who is signed in"} goes out after the one it was loaded with`, async () => {
  const { wire, host, kind, codes, says, answers } = await signedOut();
  wire.up = !away;
  wire.held.add("GET /api/session");
  void host.open("first");
  await settle();
  void host.signIn("second");
  await settle();
  assert.deepEqual([kind(), codes()], [away ? "unreachable" : "opening", []]);
  wire.held.delete("GET /api/session");
  if (away) wire.up = true;
  else wire.calls[0]!.answer(200, { signedIn: false });
  await settle();
  await settle();
  await answers(0, 403, USED);
  assert.deepEqual([codes(), says()], [["first", "second"], undefined]);
  await answers(1, 200, { signedIn: true, owner: "Drew", pageKey: "token" });
  assert.equal(wire.keep.read(), "token");
});

test("the time is the Host's, and nobody knows it while the Host may be gone", async () => {
  const at = Date.parse("2026-12-23T12:00:00Z");
  // This device is two hours ahead.
  let here = at + 2 * 3600_000;
  const { wire, host } = await open({ now: () => new Date(here) });
  assert.equal(host.time(), undefined, "this Host has not said its time");
  host.watch(THING);
  await settle();
  wire.date = new Date(at);
  host.again(THING);
  await settle();
  wire.streams[0]!.send("event: ping\ndata: {}\n\n");
  await settle();
  assert.equal(host.time(), at);
  here += 30_000;
  assert.equal(host.time(), at + 30_000);
  // The device slept. The page has not noticed yet that nothing came meanwhile.
  here += 3 * 3600_000;
  assert.equal(host.status().online, true);
  assert.equal(host.time(), undefined);
  wire.streams[0]!.send("event: ping\ndata: {}\n\n");
  await settle();
  assert.equal(host.time(), at + 30_000 + 3 * 3600_000);
});

test("an answer with a state that the page does not know counts as none, from a read and from a change, until the page knows it again", async () => {
  let renewed = 0;
  const { wire, host } = await open({ renew: () => void renewed++ });
  const task = "/api/tasks/t1" as Read<{ stage: string }>;
  const last = () => wire.calls.filter((call) => call.path === task).at(-1)!;
  wire.held.add(`GET ${task}`).add("POST /api/act");
  host.watch(task);
  last().answer(200, { stage: "open" });
  await settle();
  assert.deepEqual(host.peek(task), { value: { stage: "open" } });
  assert.equal(host.status().old, undefined);

  wire.streams[0]!.send('id: 1\nevent: changed\ndata: {}\n\n');
  await settle();
  last().answer(200, { stage: "unheard_of" });
  await settle();
  assert.equal(host.peek(task).value, undefined);
  assert.match(host.peek(task).refusal!.message, /^This page is out of date\./);
  assert.equal(host.status().old, true);
  assert.equal(host.status().online, true, "the Host is there");
  assert.equal(renewed, 0, "loading may not help, so it never happens in a circle");

  const change = host.change("/api/act", {}, task);
  await settle();
  wire.posts().at(-1)!.answer(200, { stage: "open" });
  await change;
  assert.deepEqual(host.peek(task), { value: { stage: "open" } });
  const another = host.change("/api/act", {}, task);
  await settle();
  wire.posts().at(-1)!.answer(200, { stage: "unheard_of" });
  assert.equal((await another).kind, "done", "what the owner sent has happened");
  assert.equal(host.peek(task).value, undefined);
});

test("an open review waits for the reading after an action before requesting a new diff", async () => {
  const { host, wire } = await open();
  const item = read.artifact("item");
  const path = (reading: number) => host.comparisonPath({ id: "item", reading }, "link");
  const before = read.artifactDiff("item", "link", 2);
  const close = host.watch(before);
  const stop = host.watch(item);
  await settle();
  wire.held.add(`GET ${item}`);
  wire.held.add(`POST ${item}/act`);
  const action = host.change(`${item}/act`, {});
  await settle();
  assert.equal(path(2), before);
  assert.equal(path(3), undefined);
  wire.posts().at(-1)!.answer(200, {});
  await action;
  await settle();
  assert.equal(path(3), undefined);
  wire.calls.filter((one) => one.path === item).at(-1)!.answer(200, { reading: 4 });
  await settle();
  assert.equal(path(3), undefined);
  assert.equal(path(4), read.artifactDiff("item", "link", 4));
  wire.held.add(`POST ${item}/look`);
  const look = host.change(`${item}/look`, {});
  await settle();
  assert.equal(path(4), undefined);
  wire.posts().at(-1)!.answer(200, {});
  await look;
  wire.calls.filter((one) => one.path === item).at(-1)!.answer(200, { reading: 5 });
  await settle();
  assert.equal(path(5), read.artifactDiff("item", "link", 5));
  close();
  stop();
});

test("one open review shares a diff and never polls it or shows it after closing", async () => {
  const { host, wire } = await open();
  const path = read.artifactDiff("item", "link", 2);
  wire.held.add(`GET ${path}`);
  const first = host.watch(path);
  const second = host.watch(path);
  const requests = () => wire.calls.filter((call) => call.path === path);
  await settle();
  const part = JSON.stringify({ status: "complete", items: [{ patch: "text" }] });
  requests()[0]!.answer(200, { part });
  await settle();
  first();
  wire.streams[0]!.send('id: 1\ndata: {"tasks":[],"projects":[]}\n\n');
  await settle();
  assert.equal(requests().length, 1);
  assert.equal(host.peek(path).value?.part, part);
  second();
  assert.equal(host.peek(path).value, undefined);
  const close = host.watch(path);
  await settle();
  assert.equal(requests().length, 2);
  requests()[1]!.answer(409, { error: "outdated", message: "Try again" });
  await settle();
  assert.equal(host.peek(path).value, undefined);
  const fresh = { id: "item", reading: 2, state: "known" } as const;
  host.retryOutdatedDiff({ ...fresh, reading: 3 }, "link");
  host.retryOutdatedDiff({ ...fresh, state: "unknown" }, "link");
  assert.equal(requests().length, 2);
  host.retryOutdatedDiff(fresh, "link");
  await settle();
  assert.equal(requests().length, 3);
  requests()[2]!.answer(200, { part: JSON.stringify({ status: "unknown" }) });
  await settle();
  host.retryOutdatedDiff(fresh, "link");
  assert.equal(requests().length, 3);
  void host.again(path);
  await settle();
  requests()[3]!.answer(200, { part });
  await settle();
  assert.equal(host.peek(path).value?.part, part);
  close();
});

test("review access loss hides the previous reading, task, list and patch together", async () => {
  const { host, wire } = await open();
  const item = read.artifact("item"), task = read.task("task"), diff = read.artifactDiff("item", "link", 2);
  const artifact = { id: "item", kindId: "sample/proposal", reading: 2, title: "Private title", data: "Private data", details: "Private comments",
    links: [{ taskId: "task" }], entries: [{ text: "Private entry" }], state: "known" };
  for (const [path, body] of [
    [item, artifact], [read.artifacts, [artifact]], [task, { artifacts: [{ artifact, held: ["Private news"], waiting: ["Private event"], conversations: [{ text: "Private conversation" }], conversationCount: 5, conversationsUnread: false }] }],
    [diff, { part: "Private patch" }],
  ] as const) {
    wire.held.add(`GET ${path}`);
    host.watch(path);
    await settle();
    wire.calls.find((call) => call.path === path)!.answer(200, body);
    await settle();
    assert.match(JSON.stringify(host.peek(path as Read<unknown>)), /Private/);
  }
  const slow = host.again(item);
  await settle();
  host.withholdReview(host.peek(item).value!);
  wire.calls.filter((call) => call.path === item).at(-1)!.answer(200, artifact);
  await slow;
  for (const path of [item, task, diff, read.artifacts]) {
    assert.doesNotMatch(JSON.stringify(host.peek(path as Read<unknown>)), /Private/);
  }
  assert.equal(host.peek(item).value?.state, "unknown");
  const row = host.peek(task).value?.artifacts[0];
  assert.equal(row?.conversationsUnread, true);
  assert.equal(row?.conversations, undefined);
  assert.equal(row?.conversationCount, undefined);
});

test("a mixed comparison keeps its patch but withholds refused sections from cached tasks", async () => {
  const { host, wire } = await open();
  const item = read.artifact("item"), task = read.task("task"), diff = read.artifactDiff("item", "link", 2);
  const entry = { id: "note", text: "Private comment" };
  const artifact = { id: "item", kindId: "sample/proposal", reading: 2, title: "Proposal",
    details: JSON.stringify({ parts: { discussion: { status: "complete", items: [{ entry: "note" }] },
      targets: { status: "complete", items: [{ summary: "Private target" }] }, checks: { status: "complete", items: [] } } }),
    links: [{ taskId: "task", id: "link" }], entries: [entry], news: [{ entry }], reviewEntries: ["note"], state: "known" };
  const part = JSON.stringify({ status: "complete", items: [{ patch: "+Allowed" }], withheld: ["discussion", "targets"] });
  const row = { artifact: { id: "item", reading: 2 }, held: [{ entry }], waiting: [{ entry }], conversations: [{ text: "Private" }], conversationCount: 5 };
  for (const [path, body] of [[item, artifact], [task, { artifacts: [row] }], [diff, { part }]] as const) {
    wire.held.add(`GET ${path}`);
    host.watch(path);
    await settle();
    wire.calls.find((call) => call.path === path)!.answer(200, body);
    await settle();
  }
  const slow = host.again(task);
  await settle();
  host.withholdReview(host.peek(item).value!, ["discussion", "targets"]);
  wire.calls.filter((call) => call.path === task).at(-1)!.answer(200, { artifacts: [row] });
  await slow;
  assert.equal(host.peek(diff).value?.part, part);
  assert.equal(host.peek(item).value?.state, "known");
  assert.deepEqual(JSON.parse(host.peek(item).value!.details!).parts, {
    discussion: { status: "denied" }, targets: { status: "denied" }, checks: { status: "complete", items: [] },
  });
  assert.deepEqual(host.peek(item).value?.reviewEntries, []);
  assert.doesNotMatch(JSON.stringify(host.peek(item)), /Private/);
  assert.doesNotMatch(JSON.stringify(host.peek(task)), /Private/);
  assert.equal(host.peek(task).value?.artifacts[0]?.conversationsUnread, true);
});
