// Guards leaves: a panel gets its artifact and nothing about Orchard
import assert from "node:assert/strict";
import { test } from "node:test";
import type { Artifact } from "../../src/api/types.ts";
import { hear, knowsLink, shown } from "../../src/ui/panel.ts";

const say = (method: string, params?: unknown, id: unknown = 1) => hear({ jsonrpc: "2.0", id, method, ...(params !== undefined && { params }) });
const nothing = (heard: unknown) => assert.equal((heard as { what?: string } | undefined)?.what, "nothing");

test("the page hears the words of the contract and no others", () => {
  assert.deepEqual(say("ui/initialize", {}), { what: "start", id: 1 });
  assert.deepEqual(say("orchard/suggest", { action: "set", input: { percent: 25, note: null } }), { what: "suggest", id: 1, action: "set", input: [{ name: "percent", value: 25 }], proposal: undefined });
  assert.deepEqual(say("ui/open-link", { url: "https://a.example" }), { what: "link", id: 1, url: "https://a.example" });
  assert.deepEqual(hear({ jsonrpc: "2.0", method: "ui/notifications/initialized" }), { what: "ready" });
  for (const no of [null, "text", 5, [], {}, { method: "ping" }, { jsonrpc: "2.0", id: 1, result: {} }]) assert.equal(hear(no), undefined);
  // Nothing that means yes, and nothing of MCP Apps that Orchard leaves out.
  for (const method of ["orchard/approve", "tools/call", "ui/message", "ui/request-display-mode", "toString", "__proto__"]) nothing(say(method, {}));
});

test("a strange message is refused before anything reads it", () => {
  nothing(say("orchard/suggest", { action: "set", input: { a: { b: 1 } } }));
  nothing(say("orchard/suggest", { action: 5 }));
  nothing(say("orchard/suggest", { action: "set", input: [], draft: 1 }));
  nothing(say("orchard/suggest", JSON.parse('{"action":"set","input":{"__proto__":1}}')));
  nothing(say("orchard/suggest", { action: "set", input: { text: "x".repeat(70_000) } }));
  nothing(say("ui/open-link", { url: 5 }));
  let deep: unknown = 1;
  for (let i = 0; i < 20; i++) deep = { deep };
  nothing(say("ui/initialize", deep));
  // Nobody waits for a word about it, and a suggestion without an ID is none.
  nothing(hear({ jsonrpc: "2.0", method: "orchard/suggest", params: { action: "set" } }));
});

const artifact = {
  reviewFiles: "secret-files", details: '{"parts":{"targets":{"status":"complete","items":[{"id":"secret-target"}]}}}',
  id: "a-secret", title: "Menu", link: "https://a.example/1", version: "v7", state: "known", taskId: "t-secret",
  fields: [{ name: "percent", title: "New", type: "number", value: 10 }, { name: "owner", title: "Owner", type: "text" }, { name: "page", title: "Page", type: "link", value: "https://a.example/page" }, { name: "ways", title: "Ways", type: "text", value: "b" }],
  entries: [{ id: "c1", recipient: '{"type":"team","id":"secret-team"}', sort: "Comment", text: "See https://evil.example/x", link: "https://a.example/c1", edited: false, ours: false }],
  news: Array.from({ length: 30 }, (_, i) => ({ event: "changed", says: `${i}`, at: "2026-12-25T09:00:00Z" })),
  actions: [{ id: "d1", action: "set", input: [{ name: "percent", value: 25 }], state: "asks", why: "Quiet." }, { id: "d2", action: "set", input: [], state: "did", by: "lead" }],
  can: [{ name: "set", from: { "starts.way": "place", who: "place" }, fixed: [{ name: "reason", title: "Reason", value: "a-secret-reason" }], starts: [{ name: "way", value: "slowly" }], input: [
    { name: "percent", type: "number", values: [], entries: [], startsWith: "percent" }, { name: "way", type: "choice", values: ["at_once", "slowly"], entries: [] }, { name: "how", type: "choice", values: ["a", "b"], valuesFrom: "ways", entries: [] }, { name: "note", type: "text", values: [], entries: [] },
  ] }],
  dataLinks: ["https://a.example/file"],
  rules: [{ number: 1 }], data: '{"files":[{"url":"https://a.example/file"}],"note":"at https://b.example/in-a-text"}',
} as unknown as Artifact;

test("a panel gets its artifact and nothing about Orchard", () => {
  const got = shown(artifact);
  assert.deepEqual(got.fields, { percent: 10, page: "https://a.example/page", ways: "b" });
  // What the question of Orchard begins with here, and neither who may trigger it nor what is fixed.
  assert.deepEqual(got.actions, { set: { input: { percent: 10, way: "slowly", how: "b" } } });
  assert.deepEqual(got.drafts, [{ id: "d1", action: "set", input: { percent: 25 }, why: "Quiet." }]);
  assert.equal(got.news.length, 20);
  assert.deepEqual(Object.keys(got).sort(), ["actions", "data", "drafts", "entries", "fields", "link", "news", "state", "title", "version"]);
  assert.ok(!JSON.stringify(got).includes("secret"));
  assert.equal(shown({ ...artifact, data: "{" } as Artifact).data, null);
});

test("a panel opens only a whole address that stands in the artifact", () => {
  assert.ok(!knowsLink({ ...artifact, dataLinks: [] }, "https://a.example/file"));
  for (const known of ["https://a.example/1", "https://a.example/page", "https://a.example/c1", "https://a.example/file"]) assert.ok(knowsLink(artifact, known), known);
  for (const no of ["https://a.example/1?took=this", "https://b.example/in-a-text", "https://evil.example/x", "javascript:alert(1)", "file:///etc/hosts", ""]) assert.ok(!knowsLink(artifact, no), no);
});
