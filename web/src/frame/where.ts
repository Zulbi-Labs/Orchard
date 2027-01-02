import type { Kind, Project, Workflow } from "../api/types.ts";
import { href, initiativeAt, NEEDS_YOU, NEW, promptAt } from "../ui/route.ts";
import type { Work } from "./Sidebar.tsx";

/** One step on the way to a page. The last one is the page itself. `own` are Orchard's words, all others are somebody's text. */
export interface Step {
  name: string;
  to: string;
  /** It is this project. */
  project?: Project;
  own?: true;
  /** It lies above a page that says itself what it is, right below. */
  above?: true;
}

const own = (name: string, to: string): Step => ({ name, to, own: true });

const SETTINGS = own("Settings", href(["settings"]));
const OF_SETTINGS: Record<string, string> = { accounts: "Agents and plans", packs: "Workflows", "artifact-types": "Artifact types", kinds: "Artifact types", "connected-tools": "Connected tools" };
/** Those whose address begins with it. */
const IN_SETTINGS: Record<string, string> = { appearance: "Appearance", notifications: "Notifications", projects: "Projects", storage: "Storage" };
const OF_PROJECT: Record<string, string> = { new: "New task", review: "Review a pull request", "new-initiative": "New initiative", lead: "The Lead", proposal: "New tasks from the Lead", settings: "Settings", accepts: "Who accepts results" };

type Known = Pick<Work, "projects" | "tasks" | "threads" | "initiatives">;

/** Whether something above this page is still loading, so that nobody can name it yet. A task says itself what it is. */
export function wayComes([first, id]: string[], { projects, threads, initiatives }: Known): boolean {
  if (id === undefined || id === "new") return false;
  if (first === "initiatives") return (!initiatives.value && !initiatives.refusal) || !projects;
  return (first === "projects" && !projects) || (first === "threads" && !threads);
}

/** Where an address is, from the top down. What has not loaded yet is left out, and an address that leads nowhere has no way. */
export function whereIs([first = "", id, more]: string[], { projects, tasks, threads, initiatives }: Known, kinds?: Kind[], flows?: Workflow[]): Step[] {
  const project = (of: string | undefined) => (projects ?? []).filter((one) => one.id === of).map((one): Step => ({ name: one.name, to: href(["projects", one.id]), project: one }));
  const initiative = (of: string | undefined) => (initiatives.value ?? []).filter((one) => one.id === of).map((one): Step => ({ name: one.name, to: href(["initiatives", one.id]) }));
  const home = own("Home", NEEDS_YOU);
  if (["", "home", "inbox", "needs-you"].includes(first)) return [home];
  if (first === "answers") return [home, own("The Lead’s answers", href(["answers"]))];
  if (first === "work") return [own("All work", href(["work"]))];
  if (first === "tasks") {
    const task = tasks?.find((one) => one.id === id);
    return task ? [...project(task.projectId), ...initiative(task.initiativeId)].map((step) => ({ ...step, above: true })) : [];
  }
  if (first === "initiatives") {
    const its = initiative(id);
    return its.length ? [...project(initiatives.value?.find((one) => one.id === id)?.projectId), ...its, ...(more === "change" ? [own("Change", href(["initiatives", id!, "change"]))] : [])] : [];
  }
  if (first === "threads") {
    // All of them stand in the sidebar, so there is no page above one.
    return id === undefined || id === "new" ? [own("New thread", href(["threads", "new"]))]
      : (threads ?? []).filter((one) => one.id === id).map((one): Step => ({ name: one.begins, to: href(["threads", one.id]) }));
  }
  if (first === NEW) return [own("New task", promptAt(NEW))];
  if (first === "new-initiative") return [own("New initiative", initiativeAt(NEW))];
  if (first === "projects") {
    const all = own("Projects", href(["projects"]));
    if (id === undefined) return [all];
    if (id === "new") return [all, own("New project", href(["projects", "new"]))];
    const its = project(id);
    return its.length ? [...its, ...(more !== undefined && Object.hasOwn(OF_PROJECT, more) ? [own(OF_PROJECT[more]!, href(["projects", id, more]))] : [])] : [];
  }
  if (first === "kinds" || first === "artifact-types") {
    const all = own("Artifact types", href(["artifact-types"]));
    if (id === undefined) return [SETTINGS, all];
    const one = kinds?.find((kind) => kind.id === id);
    return one ? [SETTINGS, all, { name: one.title, to: href(["artifact-types", one.id]) }] : [SETTINGS, all];
  }
  if (first === "packs" && id !== undefined) {
    const all = own("Workflows", href(["packs"]));
    const one = flows?.find((flow) => flow.id === id);
    return one ? [SETTINGS, all, { name: one.name, to: href(["packs", one.id]) }] : [SETTINGS, all];
  }
  if (first === "settings") return id !== undefined && Object.hasOwn(IN_SETTINGS, id) ? [SETTINGS, own(IN_SETTINGS[id]!, href(["settings", id]))] : [SETTINGS];
  return Object.hasOwn(OF_SETTINGS, first) ? [SETTINGS, own(OF_SETTINGS[first]!, href([first]))] : [];
}
