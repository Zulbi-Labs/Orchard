import { Activity, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { Shell } from "./app.tsx";
import { panelBox } from "./frame/PanelBody.tsx";
import { Walk } from "./frame/Walk.tsx";
import { PanelPage, useRoomForPanel, type Panel } from "./frame/SidePanel.tsx";
import { leadPanel, readLeadPanel } from "./screens/about.ts";
import { ArtifactPanel } from "./screens/Artifact.tsx";
import { AcceptsPage, AcceptsPanel } from "./screens/Accepts.tsx";
import { AnswersPage } from "./screens/Answers.tsx";
import { NewProjectPage, NewTaskPage, ToPrompt } from "./screens/Ask.tsx";
import { DraftPage } from "./screens/Drafts.tsx";
import { DesignPanel } from "./screens/DesignPanel.tsx";
import { ToTurn, TurnPanel } from "./screens/HandOver.tsx";
import { InitiativePage } from "./screens/Initiative.tsx";
import { NewInitiativePage } from "./screens/AskInitiative.tsx";
import { ChangeInitiativePage } from "./screens/InitiativeForm.tsx";
import { KindActionPanel, KindPage } from "./screens/Kinds.tsx";
import { LeadPanel, ToLeadPanel } from "./screens/LeadTalk.tsx";
import { HomePage } from "./screens/Home.tsx";
import { DoPanel } from "./screens/OnTask.tsx";
import { useOpenTabs } from "./screens/OpenTabs.tsx";
import { PhasePanel } from "./screens/PhasePanel.tsx";
import { ProposalPage } from "./screens/Proposal.tsx";
import { ProjectPage } from "./screens/Project.tsx";
import { ProjectSettingsPage } from "./screens/ProjectSettings.tsx";
import { ReviewPage } from "./screens/Review.tsx";
import { SettingsPage } from "./screens/Settings.tsx";
import { MadePanel } from "./screens/Shown.tsx";
import { KeepsTask, NamedTask, TaskPage } from "./screens/Task.tsx";
import { TaskPanel } from "./screens/TaskFacts.tsx";
import { LogPanel, NewThreadPage, ThreadPage, ThreadPanel } from "./screens/Threads.tsx";
import { WorkPage } from "./screens/Work.tsx";
import { FlowPanel, WorkflowPage } from "./screens/Workflow.tsx";
import { readFlowPanel } from "./ui/flow.ts";
import { Missing } from "./ui/parts.tsx";
import { isGroup } from "./ui/groups.ts";
import { taskName } from "./ui/identity.ts";
import { isFull, NEW, returnToSpot, showsItself, usePlace, withPanel, type Place } from "./ui/route.ts";

type Names<Path extends string> = Path extends `${infer One}/${infer Rest}` ? Names<One> | Names<Rest> : Path extends `:${infer Name}` ? Name : never;
type Draw<Name extends string> = (names: Record<Name, string>, query: URLSearchParams) => ReactNode;

/** A part that starts with ":" stands for any name, and `draw` gets it. */
const route = <Path extends string>(path: Path, draw: Draw<Names<Path>>) => ({ parts: path.split("/").filter(Boolean), draw: draw as Draw<string> });

// Every address of the page, and the first that fits counts. An address is a promise: people keep it in
// notes and in bookmarks. Do not take one away.
const ROUTES = [
  route("home", () => <HomePage />),
  // The names that it had before.
  route("", () => <HomePage />),
  route("inbox", () => <HomePage />),
  route("needs-you", () => <HomePage />),
  route("new", (_, query) => <NewTaskPage draft={query.get("draft")} />),
  route("new-initiative", () => <NewInitiativePage />),
  route("answers", () => <AnswersPage />),
  route("work", (_, query) => <WorkPage params={query} />),
  route("projects", () => <SettingsPage section="projects" />),
  route("projects/new", (_, query) => (query.get("thread") ? <ToTurn thread={query.get("thread")!} project={NEW} /> : <NewProjectPage />)),
  route("projects/:project", ({ project }) => <ProjectPage key={project} id={project} />),
  route("projects/:project/new", ({ project }, query) => (query.get("thread") && query.get("draft") === null ? <ToTurn thread={query.get("thread")!} project={project} /> : <NewTaskPage projectId={project} draft={query.get("draft")} />)),
  route("projects/:project/write", ({ project }) => <ToPrompt projectId={project} />),
  route("drafts/:draft", ({ draft }) => <DraftPage key={draft} number={Number(draft)} />),
  route("projects/:project/review", ({ project }, query) => <ReviewPage key={project} projectId={project} link={query.get("link") || undefined} />),
  route("projects/:project/new-initiative", ({ project }) => <NewInitiativePage projectId={project} />),
  route("projects/:project/lead", ({ project }) => <ToLeadPanel id={project} />),
  route("projects/:project/proposal", ({ project }, query) => <ProposalPage key={`${project} ${query.get("message")}`} id={project} message={Number(query.get("message")) || undefined} />),
  route("projects/:project/settings", ({ project }, query) => <ProjectSettingsPage key={project} id={project} at={query.get("at")} />),
  route("projects/:project/settings/:group", ({ project, group }, query) => (isGroup(group) ? <ProjectSettingsPage key={project} id={project} group={group} at={query.get("at")} /> : <Missing title={NOWHERE} />)),
  route("projects/:project/accepts", ({ project }, query) => <AcceptsPage key={project} id={project} params={query} />),
  route("tasks/:task", ({ task }, query) => (taskName(task) ? <NamedTask key={task} name={task} params={query} /> : <TaskPage key={task} id={task} params={query} />)),
  route("initiatives/:initiative", ({ initiative }) => <InitiativePage key={initiative} id={initiative} />),
  route("initiatives/:initiative/change", ({ initiative }, query) => <ChangeInitiativePage key={initiative} id={initiative} at={query.get("at")} />),
  // All threads stand in the sidebar.
  route("threads", () => <NewThreadPage />),
  route("threads/new", () => <NewThreadPage />),
  route("threads/:thread/task", ({ thread }, query) => <ToTurn key={thread} thread={thread} project={query.get("project") ?? undefined} />),
  route("threads/:thread", ({ thread }) => <ThreadPage key={thread} id={thread} />),
  route("accounts", () => <SettingsPage section="accounts" />),
  route("connected-tools", () => <SettingsPage section="connected-tools" />),
  route("packs", (_, query) => <SettingsPage section="packs" params={query} />),
  route("packs/:flow", ({ flow }) => <WorkflowPage key={flow} id={flow} />),
  route("artifact-types", () => <SettingsPage section="kinds" />),
  route("artifact-types/:id", ({ id }) => <KindPage key={id} id={id} />),
  route("settings/artifact-types", () => <SettingsPage section="kinds" />),
  route("kinds", () => <SettingsPage section="kinds" />),
  route("kinds/:kind", ({ kind }) => <KindPage key={kind} id={kind} />),
  route("settings", () => <SettingsPage />),
  route("settings/appearance", () => <SettingsPage section="appearance" />),
  route("settings/notifications", () => <SettingsPage section="notifications" />),
  route("settings/connected-tools", () => <SettingsPage section="connected-tools" />),
  route("settings/kinds", () => <SettingsPage section="kinds" />),
  route("settings/person", (_, query) => <SettingsPage section="person" params={query} />),
  route("settings/projects", () => <SettingsPage section="projects" />),
  route("settings/storage", () => <SettingsPage section="storage" />),
];

/** What can stand at the right beside a page: `panel=lead.prj-1` in its address draws the Lead of that project. These addresses are promises too. `same` leaves out what does not make it another panel. A page `spreads` that needs the room of the sidebar beside it. Without room beside it, the page that `unfolds` it shows it itself. */
const PANELS: Record<string, { name?: string; fills?: true; spreads?: true; same?: (of: string) => string; unfolds?: (of: string, path: string[]) => boolean; draw: (of: string) => ReactNode }> = {
  lead: {
    name: "The Lead", fills: true, same: (of) => leadPanel(readLeadPanel(of).project),
    draw: (of) => { const { project, about } = readLeadPanel(of); return <LeadPanel key={project} id={project} about={about} />; },
  },
  task: { name: "This task", draw: (task) => <TaskPanel key={task} id={task} /> },
  action: { name: "Action", draw: (of) => <KindActionPanel key={of} of={of} /> },
  turn: { name: "Turn into a task", draw: (thread) => <TurnPanel key={thread} id={thread} /> },
  do: { name: "Change this task", draw: (of) => <DoPanel key={of} of={of} /> },
  log: { name: "The log of its runs", fills: true, draw: (thread) => <LogPanel key={thread} id={thread} /> },
  phase: { name: "Your decision", draw: (of) => <PhasePanel key={of} of={of} /> },
  talk: { name: "Thread", fills: true, draw: (of) => <MadePanel key={of} what="talk" of={of} /> },
  changes: { name: "Changes", fills: true, draw: (of) => <MadePanel key={of} what="changes" of={of} /> },
  checks: { name: "Checks", fills: true, draw: (of) => <MadePanel key={of} what="checks" of={of} /> },
  accepts: { name: "Who accepts results", draw: (of) => <AcceptsPanel key={of} of={of} /> },
  flow: { name: "A part of a workflow", spreads: true, unfolds: (of, [first, id]) => first === "packs" && id !== undefined && readFlowPanel(of)?.id === id, draw: (of) => <FlowPanel key={of} of={of} /> },
  artifact: { name: "Artifact", fills: true, draw: (of) => <ArtifactPanel key={of} of={of} /> },
  brief: { name: "Brief", fills: true, draw: (of) => <DesignPanel key={of} at="brief" of={of} /> },
  // It can be the brief of a task where no agent designs, which only its tab knows.
  design: { fills: true, draw: (of) => <DesignPanel key={of} at="design" of={of} /> },
  thread: { name: "Thread", fills: true, draw: (thread) => <ThreadPanel key={thread} id={thread} /> },
};

const partsOf = (at: string) => { const [, kind = "", of = ""] = /^([a-z-]+)\.(.+)$/.exec(at) ?? []; return { kind, of }; };
/** Whether this names a panel. One that was kept can be from another version of the page. */
const isPanel = (at: string): boolean => Object.hasOwn(PANELS, partsOf(at).kind);

function panelIn(place: Place): Omit<Panel, "tabs" | "box"> | undefined {
  const { hash, query } = place;
  const at = query.get("panel");
  if (at === null || !fits(hash, query) || !isPanel(at)) return undefined;
  const { kind, of } = partsOf(at);
  const { name, fills, spreads, same, draw } = PANELS[kind]!;
  const isOther = kind === "task" && !(place.path[0] === "tasks" && place.path[1] === of);
  const shown = isOther ? "Another task" : name;
  return { at: same?.(of) ?? at, link: at, ...(shown !== undefined && { name: shown }), body: draw(of), ...(fills && { full: isFull(place) }), ...(spreads && { spreads }) };
}

/** Whether the page of this address shows what the panel would, once there is no room for it. */
function unfolds({ path, query }: Place): boolean {
  const at = query.get("panel");
  if (at === null || !isPanel(at)) return false;
  const { kind, of } = partsOf(at);
  return PANELS[kind]!.unfolds?.(of, path) === true;
}

const NOWHERE = "There is nothing at this address";

/** Orchard's own addresses are shorter, also with the name of a step in it, in which one letter can take 20. A longer one is not worth asking the Host about. */
const LONGEST = 2000;

// An exact file address can also hold a percent-encoded path.
function fits(hash: string, query: URLSearchParams) {
  if (hash.length <= LONGEST) return true;
  const panel = query.get("panel");
  return hash.length <= 32_768 && panel?.startsWith("changes.") && panel.includes("~") && hash.split("?")[0]!.length <= LONGEST;
}

function draw({ hash, path, query }: Place): ReactNode {
  const found = fits(hash, query) && ROUTES.find(({ parts }) =>
    parts.length === path.length && parts.every((part, i) => part.startsWith(":") || part === path[i]));
  if (!found) return <Missing title={NOWHERE} />;
  return found.draw(Object.fromEntries(found.parts.map((part, i) => [part.slice(1), path[i]!])), query);
}

/** The page that belongs to the address, inside the frame. */
export function Pages() {
  const place = usePlace();
  const [beside, room] = [panelIn(place), useRoomForPanel()];
  const tabs = useOpenTabs(place, beside?.link, isPanel);
  const [box] = useState(panelBox);
  // It has a tab also where the page shows it itself, for the row of tabs over whatever opens next.
  const panel = beside && tabs && (room || !unfolds(place)) ? { ...beside, tabs, box } : undefined;
  useLayoutEffect(() => showsItself((at) => !room && unfolds(at)), [room]);
  const [last, seen] = [useRef<{ page: string; instead: boolean }>(undefined), useRef<string>(undefined)];
  const instead = panel !== undefined && !room;
  // Runs after the new page took the focus, so a row the owner comes back to gets it.
  useEffect(() => {
    const page = withPanel(place.hash);
    const stayed = !instead && last.current?.page === page && !last.current.instead;
    last.current = { page, instead };
    return returnToSpot(stayed);
  }, [place]);
  const at = fits(place.hash, place.query) && place.path[0] === "tasks" ? place.path[1] : undefined;
  const task = at !== undefined && taskName(at) ? undefined : at;
  // The window can also get narrow while the page is there.
  useEffect(() => { if (!instead) seen.current = task; });
  // A task that was there stays behind it, unseen. What the owner decides there rests on what they read before they looked something up, and would
  // begin again with a new page. The panel stands first, so that whatever looks for the title finds the one that is seen.
  // The frame hears of the room from here. Heard by itself it came first, and for a moment a panel that goes had the title of the page.
  return (
    <Shell panel={panel} room={room}>
      {task !== undefined && <KeepsTask key={task} id={task} />}
      {instead && <PanelPage panel={panel} walk={<Walk brief />} />}
      {(!instead || task !== undefined && seen.current === task) && <Activity mode={instead ? "hidden" : "visible"}>{draw(place)}</Activity>}
    </Shell>
  );
}
