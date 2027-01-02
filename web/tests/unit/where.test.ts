// Guards nothing
import assert from "node:assert/strict";
import { test } from "node:test";
import { wayComes, whereIs } from "../../src/frame/where.ts";

const work = {
  projects: [{ id: "p", name: "Tide" }], tasks: [{ id: "t", title: "Ring twice", projectId: "p", initiativeId: "i" }, { id: "alone", title: "Rest", projectId: "p" }],
  threads: [{ id: "h", begins: "Why?" }], initiatives: { value: [{ id: "i", name: "Bells", projectId: "p" }] },
} as never;
const names = (path: string, of = work, kinds?: { id: string; title: string }[]) => whereIs(path.split("/"), of, kinds as never).map(({ name }) => name).join(" / ");

test("the bar on top names the way to each page, and only somebody's own words are drawn as such", () => {
  for (const [path, way] of [
    ["", "Home"], ["answers", "Home / The Lead’s answers"], ["tasks/t", "Tide / Bells"], ["tasks/alone", "Tide"], ["initiatives/i", "Tide / Bells"], ["initiatives/i/change", "Tide / Bells / Change"],
    ["projects/p", "Tide"], ["projects/p/new", "Tide / New task"], ["new", "New task"], ["projects/new", "Projects / New project"], ["threads/h", "Why?"], ["threads", "New thread"], ["threads/new", "New thread"], ["packs", "Settings / Workflows"],
    ["artifact-types", "Settings / Artifact types"], ["kinds", "Settings / Artifact types"],
    // An address that leads nowhere, or whose name has not loaded, promises no way.
    ["tasks", ""], ["tasks/gone", ""], ["projects/gone/lead", ""], ["projects/p/constructor", "Tide"], ["constructor", ""], ["nowhere", ""],
  ] as const) assert.equal(names(path), way, path);
  assert.equal(names("tasks/t", { initiatives: {} } as never), "");
  // A task says itself what it is, right below.
  assert.deepEqual(whereIs(["tasks", "t"], work).map(({ above }) => above), [true, true]);
  assert.deepEqual(whereIs(["projects", "p", "new"], work).map(({ own }) => own ?? false), [false, true]);
  for (const address of ["artifact-types", "kinds"]) {
    const steps = whereIs([address, "orchard/pull-request"], work, [{ id: "orchard/pull-request", title: "Pull request" }] as never);
    assert.equal(steps.map(({ name }) => name).join(" / "), "Settings / Artifact types / Pull request");
    assert.deepEqual(steps.map(({ own }) => own ?? false), [true, true, false]);
    assert.deepEqual(steps.slice(1).map(({ to }) => to), ["#/artifact-types", "#/artifact-types/orchard%2Fpull-request"]);
  }
  const flows = [{ id: "own/ship", name: "Ship it" }] as never;
  assert.deepEqual(whereIs(["packs", "own/ship"], work, undefined, flows).map(({ name, own }) => [name, own ?? false]), [["Settings", true], ["Workflows", true], ["Ship it", false]]);
  assert.equal(names("packs/gone"), "Settings / Workflows");
});

test("a way that is still loading is awaited, and one that nobody will name is not", () => {
  const none = { initiatives: {} } as never;
  assert.equal(wayComes(["tasks", "t"], none), false, "a task says itself what it is");
  for (const path of ["initiatives/i", "projects/p", "projects/p/new", "threads/h"]) {
    assert.equal(wayComes(path.split("/"), none), true, path);
    assert.equal(wayComes(path.split("/"), work), false, path);
  }
  for (const path of ["", "new", "work", "projects", "projects/new", "threads/new", "packs", "nowhere/x"]) assert.equal(wayComes(path.split("/"), none), false, path);
  assert.equal(wayComes(["initiatives", "i"], { projects: [], initiatives: { refusal: {} } } as never), false);
});
