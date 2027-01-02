import type { ArtifactField, ArtifactSummary, TaskSummary, Thread } from "../api/types.ts";
import { inName, seen } from "../text/inert.ts";
import { taskName } from "./identity.ts";
import { fieldSaid, thingWord } from "./kinds.ts";
import { parse } from "./route.ts";
import { artifactPanel, numberOf } from "./tabs.ts";

// What a chip says of a thing, out of what Orchard read itself. An address that somebody wrote only says which thing that is.

/**
 * An address outside that Orchard can show unchanged and open as it stands. Rejects anything with
 * hidden or reordering signs, whitespace, backslashes, credentials before the host, or any scheme
 * other than http and https.
 */
export function openableAddress(address: string | undefined): string | undefined {
  if (address === undefined || address === "" || /[\s\\]/.test(address) || inName(address).some((one) => one.kind === "mark")) return undefined;
  if (/^https?:\/*[^/?#]*%/i.test(address) || !URL.canParse(address)) return undefined;
  const { protocol, username, password } = new URL(address);
  if (!["http:", "https:"].includes(protocol) || username || password) return undefined;
  return address;
}

/** Only an exact built-in destination matching the repository and object can omit the inline address. */
export function verifiedAddress({ kindId, theirs, place, link }: Pick<ArtifactSummary, "kindId" | "theirs" | "place" | "link">): string | undefined {
  if (!place || !link || !openableAddress(link) || !link.startsWith(`https://${place}/`)) return;
  const path = link.slice(place.length + 9);
  if (kindId === "orchard/pull-request" && /^pull\/[1-9]\d*$/.test(path) && theirs === place.slice(place.indexOf("/") + 1) + "#" + path.slice(5)) return link;
  if (kindId === "orchard/deployment" && /^deployments\/[a-zA-Z0-9_-]+$/.test(path) && theirs === place + "/" + path.slice(12)) return link;
}

/** Two addresses with the same answer lead to the same place. One with a name or a password in it is never taken for one without. */
function placeOf(address: string): string | undefined {
  if (!URL.canParse(address)) return undefined;
  const { protocol, username, password, href, search, hash } = new URL(address);
  if (!["http:", "https:"].includes(protocol) || username || password) return undefined;
  return search || hash ? href : href.replace(/\/$/, "");
}

/** What has exactly this address. One that leads further, such as to a comment, is another place. What Orchard still reads comes before what is gone. */
export function artifactAt(address: string, all: ArtifactSummary[]): ArtifactSummary | undefined {
  const place = openableAddress(address) && placeOf(address);
  if (place === undefined) return undefined;
  const there = all.filter(({ link }) => link !== undefined && openableAddress(link) && placeOf(link) === place);
  const known = there.filter(({ state }) => state === "known");
  const candidates = known.length ? known : there;
  return candidates.length === 1 ? candidates[0] : undefined;
}

export type Own = { is: "task" | "thread"; id: string };

/** A task or a thread of this Orchard, which stands at `here`. Another one can have the same IDs. */
export function ownAt(address: string, here: string): Own | undefined {
  if (!URL.canParse(address) || placeOf(address) === undefined) return undefined;
  const url = new URL(address), { hash } = url;
  url.hash = "";
  if (url.href !== here) return undefined;
  const { path: [first, id, more], query } = parse(hash);
  if (id === undefined || more !== undefined || query.size) return undefined;
  return first === "tasks" ? { is: "task", id } : first === "threads" ? { is: "thread", id } : undefined;
}

/** By its ID or by its short name. */
export function taskAt(id: string, all: TaskSummary[]): TaskSummary | undefined {
  const name = taskName(id);
  return all.find((one) => one.id === id) ?? (name && all.find(({ shortName }) => shortName === `${name.key}-${name.number}`));
}

/** What a chip shows. `address` is where it leads outside, or in this Orchard. */
export interface ChipWords {
  /** What it is, for a screen reader. */
  thing: string;
  /** Short, such as "WEB-142". */
  name: string;
  /** Somebody else's words. Absent if the name says it all. */
  title?: string;
  state?: { word: string; tone?: "good" | "bad" | "working" };
  address?: string;
}

/** A tracker calls its things like that. Anything longer or with other signs is no name that fits into a chip. */
const KEY = /^[\p{L}\p{N}][\p{L}\p{N}_-]{0,23}$/u;
const fieldOf = (fields: ArtifactField[], name: string) => fields.find((one) => one.name === name && one.value !== undefined);

/** What a team calls a ticket, such as "WEB-142". */
export function keyOf({ icon, fields }: Pick<ArtifactSummary, "icon" | "fields">): string | undefined {
  const key = icon === "ticket" ? fieldOf(fields, "key")?.value : undefined;
  return typeof key === "string" && KEY.test(key) ? key : undefined;
}

/** How it stood when Orchard read it last. What cannot be read now is not said as if it still held. */
function stateOf({ state, icon, fields }: ArtifactSummary): ChipWords["state"] {
  if (state === "gone") return { word: "Gone" };
  if (state === "new") return { word: "Not read yet" };
  if (state === "unknown") return { word: "Cannot be read now" };
  const at = fieldOf(fields, "state");
  if (icon === "pull_request") {
    if (at?.value === "open") return fieldOf(fields, "draft")?.value === true ? { word: "Draft" } : { word: "Open", tone: "working" };
    if (at?.value === "merged") return { word: "Merged", tone: "good" };
    if (at?.value === "closed") return { word: "Closed", tone: "bad" };
  }
  // A tracker has its own words for it, and the artifact type says what they mean.
  const field = fieldOf(fields, "status") ?? at;
  if (!field) return undefined;
  const tone = field.tone ?? at?.tone;
  return { word: seen(fieldSaid(field)).slice(0, 40), ...(tone === "good" || tone === "bad" ? { tone } : {}) };
}

export function ofArtifact(one: ArtifactSummary): ChipWords {
  const { link, title } = one;
  const thing = thingWord(one), key = keyOf(one);
  const name = key ?? (one.icon === "pull_request" ? numberOf(link) : undefined) ?? thing;
  const rest = key !== undefined && title.startsWith(key) ? title.slice(key.length).replace(/^[\s:–-]+/, "") : title;
  const state = stateOf(one);
  const address = openableAddress(link);
  return { thing, name, ...(rest && rest !== name && { title: rest }), ...(state && { state }), ...(address !== undefined && { address }) };
}

export const ofTask = ({ shortName, title }: Pick<TaskSummary, "shortName" | "title">, address: string): ChipWords => ({ thing: "Task", name: shortName, title, address });
/** A thread is called by its first line, of which the beginning is enough. */
export function ofThread({ begins }: Pick<Thread, "begins">, address: string): ChipWords {
  const signs = [...begins];
  return { thing: "Thread", address, ...(signs.length > SHORT ? { name: signs.slice(0, SHORT).join("").trimEnd() + "…", title: begins } : { name: begins }) };
}
const SHORT = 36;

/** All of it in one line. The title comes last, so nothing in it can pass for how the thing stands. */
export const inOneLine = ({ thing, name, title, state }: ChipWords): string =>
  [thing === name || name.startsWith(thing) ? name : `${thing} ${name}`, state?.word].filter(Boolean).join(", ") + (title === undefined ? "" : `: ${title}`);

/** Beside which task it opens: the one that is asked for, or else one that the owner linked it to. */
export function besideTask({ id, links }: Pick<ArtifactSummary, "id" | "links">, near?: string): string | undefined {
  if (near && links.some(({ taskId }) => taskId === near)) return artifactPanel(near, id);
  const confirmed = links.filter((link) => link.confirmed);
  const tasks = new Set((confirmed.length ? confirmed : links).map(({ taskId }) => taskId));
  return tasks.size === 1 ? artifactPanel([...tasks][0]!, id) : undefined;
}

/** The ticket that a task follows. Only a link that the owner knows of counts. */
export const ticketOf = (taskId: string | undefined, all: ArtifactSummary[] | undefined): ArtifactSummary | undefined =>
  (taskId === undefined ? undefined : all?.find((one) => keyOf(one) !== undefined && one.links.some((link) => link.taskId === taskId && link.confirmed)));
