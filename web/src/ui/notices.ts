import type { Inbox, InboxItem, InitiativeSummary, Project, Thread } from "../api/types.ts";
import { plain } from "../text/inert.ts";
import { updateWords } from "./kinds.ts";
import { href, NEEDS_YOU } from "./route.ts";
import { artifactPanel } from "./tabs.ts";
import { itemWord } from "./words.ts";

// What a notification says, which thing it belongs to and where it leads. frame/Notices.tsx shows them.

/** What a notification may say: everything, or for a shared screen only that something waits. */
export type Notify = "all" | "bare";

export interface Notice {
  title: string;
  body: string;
  /** Its place on the page. */
  to: string;
}

/** Something that needs the owner, with what a notification says about it. */
export interface Need extends Notice {
  /** The same for as long as the same thing waits. */
  thing: string;
  /** What to say of it where nobody else shall read what it is. */
  bare?: string;
}

/** Where one can decide about an item. */
export function placeOf(item: InboxItem): string {
  if (item.artifactId !== undefined) return href(["tasks", item.taskId], { panel: artifactPanel(item.taskId, item.artifactId) });
  return href(["tasks", item.taskId], {
    phase: item.phaseId,
    question: item.requestId,
    // A phase says it already.
    change: item.phaseId === undefined ? item.changeId : undefined,
    show: item.kind === "approve_design" ? "design" : item.kind === "accept_brief" ? "brief" : undefined,
  });
}

/**
 * The Host's ID stays when a phase needs something else. A second result, stop, time out of sight or design can take the place
 * of the first while this page hears nothing, so their time counts too, or the text that names the revision. The ID of
 * a pull request has the try in it. Of several questions one can be answered first, and the others are nothing new, so for
 * a question its time counts and not which one it is.
 */
function thingOf({ id, kind, taskId, phaseId, requestId, artifactId, actionId, at, detail }: InboxItem): string {
  const which = kind === "question" || kind === "result" || kind === "stopped" ? at : kind === "approve_design" || kind === "accept_brief" ? detail : kind === "pull_request" || kind === "wish" ? id : kind === "news" || kind === "to_open" || kind === "to_merge" || kind === "to_settle" ? at : kind === "rollout" ? `${id} ${detail}` : "";
  return JSON.stringify([kind, taskId, phaseId ?? "", (kind === "question" ? undefined : requestId) ?? actionId ?? artifactId ?? "", which]);
}

/** Systems show a few lines, and a text without an end should not fill the screen. */
const LONGEST = 200;

const line = (text: string) => {
  const all = [...plain(text.replace(/\s+/g, " ").trim())];
  return all.length > LONGEST ? `${all.slice(0, LONGEST - 1).join("")}…` : all.join("");
};

/** Everything that needs the owner now. */
export function needsOf({ items, leads, proposals, drafts, asks, threads, kinds }: Pick<Inbox, "items" | "leads" | "proposals" | "drafts" | "asks" | "threads" | "kinds">, initiatives: InitiativeSummary[], projects: Project[]): Need[] {
  const inProject = (what: string, id: string) => [what, ...projects.filter((one) => one.id === id).map((one) => line(one.name))].join(" · ");
  return [
    ...items.filter(({ section }) => section === "needs_you").map((item) => ({
      thing: thingOf(item),
      title: `${itemWord(item)} · ${line(item.project)}`,
      // The words of a question are a worker's, or the Lead's. They stand in quotes and never in the title.
      body: item.kind === "question" ? `${line(item.detail)}\n${item.questions === undefined ? "Asked" : `${item.questions} questions, the first`}: “${line(item.title)}”` : line(item.kind === "news" ? updateWords(item.title) : item.title),
      to: placeOf(item),
    })),
    ...proposals.map(({ projectId, message }) => ({
      thing: JSON.stringify(["list", projectId, message]),
      title: inProject("New tasks", projectId),
      body: "The Lead proposes a list of new tasks",
      to: href(["projects", projectId, "proposal"], { message }),
    })),
    ...drafts.map((number) => ({
      thing: JSON.stringify(["draft", number]),
      title: "Draft of a task",
      // Its words are those of a tool that reads what workers write, so they wait for the page.
      body: "A connected tool wrote down a new task for you",
      to: NEEDS_YOU,
    })),
    ...leads.map((id) => ({
      thing: JSON.stringify(["lead", id]),
      title: inProject("Lead", id),
      body: "Your message waits until you start the Lead",
      to: NEEDS_YOU,
    })),
    ...threads.map((id) => ({
      thing: JSON.stringify(["thread", id]),
      title: "Thread",
      body: "Your message waits until you start an agent",
      to: href(["threads", id]),
    })),
    ...kinds.map((id) => ({
      thing: JSON.stringify(["kind", id]),
      title: "Artifact type",
      body: "Its files changed, so its program waits for your yes",
      to: href(["artifact-types", id]),
    })),
    ...initiatives.filter(({ id }) => asks.includes(id)).map(({ id, name, projectId }) => ({
      thing: JSON.stringify(["initiative", id]),
      title: inProject("Initiative", projectId),
      body: `Is it complete? ${line(name)}`,
      to: href(["initiatives", id]),
    })),
  ];
}

/** An answer that the owner did not have on screen yet. It needs nothing from them, but they wait for it. */
export const answersIn = (threads: Thread[]): Need[] => threads.filter(({ unread, place }) => unread && (place === "yours" || place === "working")).map(({ id, begins, newest }) => ({
  thing: JSON.stringify(["answer", id, newest]),
  title: "New answer",
  bare: "There is a new answer",
  // These are the owner's own words.
  body: line(begins),
  to: href(["threads", id]),
}));

/** For what waits: one thing by its name, several as a number. Nothing for nothing. */
export function noticeOf(needs: Need[], notify: Notify): Notice | undefined {
  const [need] = needs;
  if (!need) return undefined;
  if (needs.length > 1) return { title: "Orchard", body: `${needs.length} new things need you`, to: NEEDS_YOU };
  const { title, body, to, bare = "Something needs you" } = need;
  return notify === "bare" ? { title: "Orchard", body: bare, to } : { title, body, to };
}
