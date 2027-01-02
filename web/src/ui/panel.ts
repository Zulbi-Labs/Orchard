import type { Artifact, InputValue } from "../api/types.ts";
import { possible, starts } from "./kinds.ts";

// What the page and the panel of an artifact type say to each other: a small part of MCP Apps 2026-01-26, and two words of
// Orchard's own. contracts/artifact has the list. Everything that a panel says is a stranger's, so nothing in here
// decides: it only says what the page is asked for.

export const PROTOCOL = "2026-01-26";
/** Characters of one message, and how deep it may go. */
const LONGEST = 64 * 1024;
const DEEPEST = 10;

type Json = null | boolean | number | string | Json[] | { [name: string]: Json };
type Id = string | number;

/** What a panel asks for. `id` is there if it waits for an answer. */
export type Asked =
  | { what: "start" | "look" | "ping"; id: Id }
  | { what: "ready" }
  | { what: "size"; height: number }
  | { what: "link"; id: Id; url: string }
  | { what: "suggest"; id: Id; action: string; input: InputValue[]; proposal: string | undefined }
  /** Nothing the page does. `id` is absent if nobody waits for a word about it. */
  | { what: "nothing"; id: Id | undefined; why: string; code: number };

function plain(value: unknown, deep = 0): value is Json {
  if (value === null || typeof value === "boolean" || typeof value === "string") return true;
  if (typeof value === "number") return Number.isFinite(value);
  if (typeof value !== "object" || deep >= DEEPEST) return false;
  if (Array.isArray(value)) return value.every((one) => plain(one, deep + 1));
  return Object.entries(value).every(([name, one]) => !["__proto__", "constructor", "prototype"].includes(name) && plain(one, deep + 1));
}

const object = (value: unknown): value is Record<string, Json> => typeof value === "object" && value !== null && !Array.isArray(value);

/** Reads one message. Nothing for what is no message at all. */
export function hear(data: unknown): Asked | undefined {
  if (!object(data) || data.jsonrpc !== "2.0" || typeof data.method !== "string") return undefined;
  const { method } = data;
  const id = typeof data.id === "string" || typeof data.id === "number" ? data.id : undefined;
  if (!plain(data) || JSON.stringify(data).length > LONGEST) return { what: "nothing", id, why: "This message is too large.", code: -32600 };
  if (method === "ui/notifications/initialized") return { what: "ready" };
  const params = object(data.params) ? data.params : {};
  if (method === "ui/notifications/size-changed" && typeof params.height === "number" && Number.isFinite(params.height)) return { what: "size", height: params.height };
  const no = (why: string, code = -32602): Asked => ({ what: "nothing", id, why, code });
  if (id === undefined) return no("Orchard does nothing with this.", -32601);
  switch (method) {
    case "ui/initialize": return { what: "start", id };
    case "ping": return { what: "ping", id };
    case "orchard/look": return { what: "look", id };
    case "ui/open-link": return typeof params.url === "string" ? { what: "link", id, url: params.url } : no("Say which address.");
    case "orchard/suggest": {
      const { action, input = {}, draft } = params;
      if (typeof action !== "string" || !object(input)) return no("Say which action, and its input as an object.");
      if (draft !== undefined && typeof draft !== "string") return no("A draft has a text as its ID.");
      const values = Object.entries(input).filter(([, value]) => value !== null);
      if (values.some(([, value]) => typeof value === "object")) return no("Each input is a text, a number, or yes or no.");
      return { what: "suggest", id, action, input: values.map(([name, value]) => ({ name, value: value as string | number | boolean })), proposal: draft };
    }
    default: return no("Orchard does not do this for a panel.", -32601);
  }
}

export const answer = (id: Id, result: object = {}) => ({ jsonrpc: "2.0", id, result });
export const refuse = (id: Id, message: string, code = -32000) => ({ jsonrpc: "2.0", id, error: { code, message } });

/** The names of MCP Apps for the colors that a panel may use. None of them means anything: green and amber are Orchard's. */
const COLORS = {
  "--color-background-primary": "--popover", "--color-background-secondary": "--muted", "--color-background-tertiary": "--hover",
  "--color-text-primary": "--foreground", "--color-text-secondary": "--muted-foreground", "--color-border-primary": "--border", "--color-border-secondary": "--input", "--color-ring-primary": "--foreground",
} as const;

export interface Look { theme: "light" | "dark"; variables: Record<string, string> }

/** How Orchard looks now. The colors come from the page, so a panel fits to every theme. */
export function lookOf(page: Element = document.documentElement): Look {
  const style = getComputedStyle(page);
  const chosen = page.getAttribute("data-scheme");
  const theme = (chosen ?? (matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light")) as Look["theme"];
  return {
    theme,
    variables: {
      ...Object.fromEntries(Object.entries(COLORS).map(([name, own]) => [name, style.getPropertyValue(own).trim()])),
      "--font-sans": style.getPropertyValue("--font-sans").trim(), "--font-mono": style.getPropertyValue("--font-mono").trim(),
      "--border-radius-sm": "6px", "--border-radius-md": "8px", "--border-radius-lg": "12px",
    },
  };
}

const context = ({ theme, variables }: Look, box: { width: number; height: number }) => ({ theme, styles: { variables }, displayMode: "inline", availableDisplayModes: ["inline"], containerDimensions: box, platform: "web" });

/** The answer to `ui/initialize`. */
export const begin = (id: Id, look: Look, box: { width: number; height: number }, locale: string) => answer(id, {
  protocolVersion: PROTOCOL, hostInfo: { name: "orchard", version: "1" },
  hostCapabilities: { openLinks: {}, experimental: { "orchard/suggest": {}, "orchard/look": {} } },
  hostContext: { ...context(look, box), locale },
});
export const looksNow = (look: Look, box: { width: number; height: number }) => ({ jsonrpc: "2.0", method: "ui/notifications/host-context-changed", params: context(look, box) });

/** So much of what happened, the newest first. */
const NEWS = 20;

const byName = (input: InputValue[]) => Object.fromEntries(input.map(({ name, value }) => [name, value]));

/** All that a panel gets to know: its own artifact, and what a question about it begins with here. Nothing about the task, the owner's rules or any other artifact. */
export function shown({ title, link, version, state, readAt, fields, entries, actions, can, news, data }: Artifact) {
  let own: unknown;
  try { own = JSON.parse(data || "null"); } catch { own = null; }
  return {
    title, ...(link !== undefined && { link }), ...(version !== undefined && { version }), state, ...(readAt !== undefined && { readAt }),
    fields: Object.fromEntries(fields.flatMap(({ name, value }) => (value === undefined ? [] : [[name, value]]))),
    entries: entries.map(({ id, sort, text, by, at, link, place, replyTo, edited, ours, olderVersion }) => ({ id, sort, text, by, at, link, place, replyTo, edited, ours, olderVersion })),
    // The entry itself stands above.
    news: news.slice(0, NEWS).map(({ event, says, at, version, was, is, entry }) => ({ event, says, at, version, was, is, entry: entry?.id })),
    drafts: actions.filter((one) => one.state === "asks").map(({ id, action, input, why }) => ({ id, action, input: byName(input), why })),
    actions: Object.fromEntries(can.map((one) => [one.name, { input: byName(starts(possible(one, fields), fields)) }])),
    data: own,
  };
}
export const input = { jsonrpc: "2.0", method: "ui/notifications/tool-input", params: { arguments: {} } };
export const result = (artifact: Artifact) => ({ jsonrpc: "2.0", method: "ui/notifications/tool-result", params: { content: [{ type: "text", text: artifact.title }], structuredContent: shown(artifact) } });

/** Whether this address stands somewhere in the artifact, so that its panel may ask to open it. */
export function knowsLink({ link, fields, entries, dataLinks }: Artifact, url: string): boolean {
  if (!/^https?:\/\//.test(url)) return false;
  if ([link, ...fields.filter(({ type }) => type === "link").map(({ value }) => value), ...entries.map((one) => one.link)].includes(url)) return true;
  return dataLinks?.includes(url) ?? false;
}
