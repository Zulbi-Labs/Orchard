import type { InitiativeSummary, Project, TaskSummary, Thread } from "../api/types.ts";
import { taskName } from "../ui/identity.ts";
import { toSettings } from "../ui/groups.ts";
import { href, NEW, promptAt } from "../ui/route.ts";
import { byUrgency, isQuiet, type State } from "./state.ts";

export interface Hit {
  /** Where it leads. */
  to: string;
  name: string;
  /** It is this project, or a page of it that its name stands in. */
  of?: Project;
  /** The project of a task or an initiative. */
  beside?: Project;
  /** Of a task, such as `RGW-14`. */
  short?: string;
  state?: State;
  starts?: boolean;
}

export interface Hits {
  label: string;
  hits: Hit[];
}

/** So many of a kind are shown. The label says how many there are. */
const MOST = 20;

/** Accents and capitals make no difference. */
const fold = (text: string) => text.normalize("NFKD").replace(/\p{M}/gu, "").toLowerCase();

const PLACES: [name: string, page: string, words: string][] = [
  ["Light or dark", "settings", "settings look theme color mode"],
  ["Time in 12 or 24 hours", "settings", "settings clock"],
  ["Sign out", "settings", "settings log out leave"],
  ["Agents and plans", "accounts", "accounts settings budget limit agent"],
  ["Workflows", "packs", "settings skills packs bundles"],
  ["Artifact types", "artifact-types", "settings artifact pull request flag panel program folder"],
  ["Connected tools", "connected-tools", "settings read mcp claude code codex conversation thread disconnect"],
  ["Storage", "settings/storage", "settings disk space room free full clear clean cache gigabytes"],
  ["All projects", "projects", "settings list repositories"],
];

function group(label: string, all: Hit[], most = MOST): Hits[] {
  if (!all.length) return [];
  return [{ label: all.length > most ? `${label}, the first ${most} of ${all.length}` : label, hits: all.slice(0, most) }];
}

const wordsOf = (query: string) => fold(query).split(/\s+/).filter(Boolean);

/** 0 fits best: the name starts with what was typed. Undefined does not fit. */
function rankFor(words: string[], name: string, more = ""): number | undefined {
  const [own, all] = [fold(name), fold(`${name} ${more}`)];
  if (!words.every((word) => all.includes(word))) return undefined;
  return own.startsWith(words.join(" ")) ? 0 : words.every((word) => own.includes(word)) ? 1 : 2;
}

/** By its title, its project and its short name. A whole name such as `RGW-14` stands first, also with a key that the project had before. */
function rankTask(query: string, words: string[], task: TaskSummary, project: Project | undefined): number | undefined {
  const typed = taskName(query);
  if (typed && task.shortName.endsWith(`-${typed.number}`) && (task.shortName === `${typed.key}-${typed.number}` || project?.earlierKeys.includes(typed.key))) return -1;
  return rankFor(words, task.title, `${task.shortName} ${project?.name ?? ""}`);
}

const best = <T>(all: T[], rankOf: (one: T) => number | undefined): T[] => all
  .flatMap((one) => { const at = rankOf(one); return at === undefined ? [] : [{ one, at }]; })
  .sort((a, b) => a.at - b.at).map(({ one }) => one);

/** Of these alone, by their names. Without words it is all of them, in the order they come. */
export const findNamed = <T extends { name: string }>(query: string, all: T[]): T[] => { const words = wordsOf(query); return best(all, ({ name }) => rankFor(words, name)); };

/** Of these tasks alone, to choose one of them. Without words it is all of them, in the order they come. */
export function findTasks(query: string, projects: Project[], tasks: TaskSummary[]): { label: string; tasks: { task: TaskSummary; beside: Project | undefined }[] }[] {
  const of = new Map(projects.map((project) => [project.id, project]));
  const words = wordsOf(query);
  const fits = best(tasks, (task) => rankTask(query, words, task, of.get(task.projectId)));
  return fits.length === 0 ? [] : [{
    label: fits.length > MOST ? `Tasks, the first ${MOST} of ${fits.length}` : "Tasks",
    tasks: fits.slice(0, MOST).map((task) => ({ task, beside: of.get(task.projectId) })),
  }];
}

/**
 * What fits the words, in any order and also in the middle of others. A task is found by its project too.
 * Without words it is what needs the owner and what they can start.
 */
export function find(query: string, { projects = [], tasks = [], initiatives, threads = [], states }: {
  projects?: Project[] | undefined;
  tasks?: TaskSummary[] | undefined;
  initiatives?: { value?: InitiativeSummary[] } | undefined;
  threads?: Thread[] | undefined;
  states?: Map<string, State> | undefined;
}, target: string | undefined): Hits[] {
  const of = new Map(projects.map((project) => [project.id, project]));
  const hit = (task: TaskSummary): Hit => {
    const [beside, state] = [of.get(task.projectId), states?.get(task.id)];
    return { to: href(["tasks", task.id]), name: task.title, short: task.shortName, ...(beside && { beside }), ...(state && { state }) };
  };
  const start: [Hit, string][] = [
    ...(target === undefined ? [] : [[{ to: promptAt(target), name: "New task", starts: true }, "create add write"] satisfies [Hit, string]]),
    ...(projects.find((project) => project.id === target)?.upstream ? [[{ to: href(["projects", target!, "review"]), name: "Review a pull request", starts: true }, "github link others look"] satisfies [Hit, string]] : []),
    [{ to: promptAt(NEW), name: "New project", starts: true }, "create add folder repository"],
    [{ to: href(["threads", "new"]), name: "New thread", starts: true }, "create ask talk think chat"],
  ];
  const words = wordsOf(query);
  if (!words.length) {
    const needs = tasks.flatMap((task) => { const state = states?.get(task.id); return state && !isQuiet(state) ? [{ task, state }] : []; })
      .sort((a, b) => byUrgency(a.state, b.state));
    return [...group("Needs you", needs.map(({ task }) => hit(task))), ...group("Start", start.map(([one]) => one))];
  }

  const rank = (name: string, more?: string) => rankFor(words, name, more);
  // Only for a project that the words name too, or "settings" alone would find those of every project.
  const settings = projects.filter(({ name }) => rank(name) === undefined && words.some((word) => fold(name).includes(word)));
  // The project one is in needs no name.
  const near = projects.filter((project) => project.id === target || settings.includes(project));
  const leads = near.filter(({ lead }) => lead);
  const done = (task: TaskSummary) => (["done", "dropped"].includes(states?.get(task.id) ?? "") ? .5 : 0);
  return [
    ...group("Start", best(start, ([one, more]) => rank(one.name, more)).map(([one]) => one)),
    ...group("Projects", best(projects, (project) => rank(project.name, project.identity.key)).map((of) => ({ to: href(["projects", of.id]), name: of.name, of })), 6),
    ...group("Settings of projects", best(settings, ({ name }) => rank(name, "settings checks branch commands")).map((of) => ({ to: toSettings(of.id, rank(of.name, "settings") === undefined ? "work" : "general"), name: `Settings of ${of.name}`, of })), 6),
    ...group("Who accepts results", best(near, ({ name }) => rank(`Who accepts results in ${name}`, "approve decide")).map((of) => ({ to: href(["projects", of.id, "accepts"]), name: `Who accepts results in ${of.name}`, of })), 6),
    ...group("Leads", best(leads, ({ name }) => rank(`The Lead of ${name}`, "write message talk ask")).map((of) => ({ to: href(["projects", of.id], { panel: `lead.${of.id}` }), name: `The Lead of ${of.name}`, of })), 6),
    ...group("Initiatives", best(initiatives?.value ?? [], (one) => rank(one.name, of.get(one.projectId)?.name)).map(({ id, name, projectId }) => {
      const beside = of.get(projectId);
      return { to: href(["initiatives", id]), name, ...(beside && { beside }) };
    }), 6),
    ...group("Tasks", best(tasks, (task) => { const at = rankTask(query, words, task, of.get(task.projectId)); return at === undefined ? at : at + done(task); }).map(hit)),
    ...group("Threads", best(threads, (one) => rank(one.begins)).map(({ id, begins }) => ({ to: href(["threads", id]), name: begins })), 6),
    ...group("Settings", best(PLACES, ([name, , more]) => rank(name, more)).map(([name, page]) => ({ to: href(page.split("/")), name }))),
  ];
}
