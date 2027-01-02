import type { ArtifactSummary, FoundArtifact, Kind, Project, Task, Upstream, WouldAct } from "../api/types.ts";
import { thingWord } from "./kinds.ts";
import { actsThen } from "./words.ts";

// Pure rules for linking an artifact: recognizing an artifact type locally from an address alone, choosing among what
// Orchard already read for this project, and turning the Host's `WouldAct` answer into plain words.

const LONGEST_ADDRESS = 1000;
const GENERIC_STARTS = new Set(["https://", "http://", "/", "~/"]);
const BUILT_IN = new Set([
  "orchard/pull-request",
  "orchard/deployment",
  "orchard/jira-ticket",
  "orchard/slack-thread",
  "orchard/flag-file",
  "orchard/number-file",
]);
const JIRA_KEY = "[a-z][a-z0-9_]*-[0-9]+(?![a-z0-9_-])";
const JIRA_PLACES = [`/browse/${JIRA_KEY}`, `[?&]selectedIssue=${JIRA_KEY}`, `/issues/${JIRA_KEY}`].map((one) => new RegExp(one, "i"));
const SLACK_PATH = /^\/archives\/([A-Z][A-Z0-9]+)\/p(\d+)(\d{6})\/?$/;
const PULL_ADDRESS = /^(?:https:\/\/)?([a-z0-9][a-z0-9.-]*)\/([^/\s]+)\/([^/\s]+)\/pull\/(\d{1,9})(?:[/?#]|$)/i;
const DEPLOY_ADDRESS = /^(?:https:\/\/)?([a-z0-9][a-z0-9.-]*)\/([^/\s]+)\/([^/\s]+)\/deployments\/(\S+)$/i;

export type AddressMatch =
  | { state: "empty"; kinds: [] }
  | { state: "matched"; kinds: Kind[] }
  | { state: "uncertain"; kinds: Kind[] }
  | { state: "none"; kinds: [] };

/** The short name shared with chips (`ui/kinds.ts`), so one artifact type never gets two names. */
export const shortKindName = (kind: Pick<Kind, "icon" | "title">): string => thingWord({ icon: kind.icon, kind: kind.title });

/** Mirrors `Kind::may_know` in `crates/packs/src/kind.rs`. */
export const mayKnow = (kind: Pick<Kind, "finds">, text: string): boolean =>
  kind.finds.some(({ starts }) => starts.some((start) => text.startsWith(start)));

/** Only plain URLs without embedded credentials count as a host match. */
function parsedUrl(text: string, schemes: readonly string[]): URL | undefined {
  if (!URL.canParse(text)) return undefined;
  const url = new URL(text);
  if (!schemes.includes(url.protocol) || url.username || url.password || !url.hostname) return undefined;
  return url;
}

const hasControl = (text: string): boolean => /[\u0000-\u001f\u007f]/.test(text);

function isCleanPath(path: string): boolean {
  if (hasControl(path)) return false;
  const rest = path.startsWith("~/") ? path.slice(2) : path.startsWith("/") ? path.slice(1) : undefined;
  if (!rest) return false;
  const parts = rest.split("/");
  return parts.some(Boolean) && !parts.includes("..");
}

function isPullRequest(text: string): boolean {
  if (text.startsWith("https://") && !parsedUrl(text, ["https:"])) return false;
  return PULL_ADDRESS.test(text);
}

function isDeployment(text: string): boolean {
  if (text.startsWith("https://") && !parsedUrl(text, ["https:"])) return false;
  const match = DEPLOY_ADDRESS.exec(text);
  if (!match) return false;
  const [rawPath = "", query = ""] = match[4]!.replace(/#.*$/, "").split("?");
  try {
    const own = decodeURIComponent(rawPath.replace(/\/$/, ""));
    if (!own) return false;
    if (own === "activity_log") {
      const params = new URLSearchParams(query);
      return Boolean(params.get("environment") ?? params.get("environments_filter"));
    }
    return true;
  } catch {
    return false;
  }
}

function isJiraTicket(text: string): boolean {
  const url = parsedUrl(text, ["https:"]);
  if (!url) return false;
  const place = url.pathname + url.search;
  return JIRA_PLACES.some((pattern) => pattern.test(place));
}

function isSlackThread(text: string): boolean {
  const url = parsedUrl(text, ["https:"]);
  if (!url) return false;
  const host = url.hostname.toLowerCase();
  if (!host.endsWith(".slack.com") || host === ".slack.com") return false;
  const match = SLACK_PATH.exec(url.pathname);
  return match !== null && !match[1]!.startsWith("D");
}

function isFlagFile(text: string): boolean {
  const hash = text.lastIndexOf("#");
  if (hash < 0) return false;
  const [file, encoded] = [text.slice(0, hash), text.slice(hash + 1)];
  if (!isCleanPath(file) || !encoded || hasControl(encoded)) return false;
  try {
    return decodeURIComponent(encoded).trim().length > 0;
  } catch {
    return false;
  }
}

function isNumberFile(text: string): boolean {
  if (text.includes("#") || !text.endsWith(".jsonl")) return false;
  const file = text.slice(0, -".jsonl".length);
  return isCleanPath(text) && file.length > 0 && !file.endsWith("/");
}

function pathExtension(path: string): string | undefined {
  const file = path.slice(path.lastIndexOf("/") + 1);
  const dot = file.indexOf(".");
  return dot > 0 && dot < file.length - 1 ? file.slice(dot) : undefined;
}

function matchesBuiltIn(kind: Pick<Kind, "id" | "finds">, text: string): boolean {
  if (!mayKnow(kind, text)) return false;
  switch (kind.id) {
    case "orchard/pull-request": return isPullRequest(text);
    case "orchard/deployment": return isDeployment(text);
    case "orchard/jira-ticket": return isJiraTicket(text);
    case "orchard/slack-thread": return isSlackThread(text);
    case "orchard/flag-file": return isFlagFile(text);
    case "orchard/number-file": return isNumberFile(text);
    default: return false;
  }
}

function classifyCustomKind(kind: Pick<Kind, "finds">, text: string): "matched" | "uncertain" | "none" {
  if (!mayKnow(kind, text)) return "none";
  let uncertain = false;
  for (const { starts, example } of kind.finds) {
    const specific = starts.filter((prefix) => !GENERIC_STARTS.has(prefix));
    for (const prefix of specific) {
      if (!text.startsWith(prefix) || text.length <= prefix.length) continue;
      if (prefix.startsWith("https://") || prefix.startsWith("http://")) {
        const expected = parsedUrl(prefix, ["https:", "http:"]);
        const actual = parsedUrl(text, [expected?.protocol ?? "https:"]);
        if (expected && actual && actual.origin === expected.origin) return "matched";
        continue;
      }
      return "matched";
    }
    const generic = starts.filter((prefix) => GENERIC_STARTS.has(prefix) && text.startsWith(prefix));
    if (generic.length === 0) continue;
    if (specific.length === 0) {
      if (example.startsWith("https://") || example.startsWith("http://")) {
        const expected = parsedUrl(example, ["https:", "http:"]);
        const actual = parsedUrl(text, [expected?.protocol ?? "https:"]);
        if (expected && actual && actual.origin === expected.origin && actual.pathname.length > 1) return "matched";
      } else if (/^~?\//.test(example)) {
        if (example.includes("#")) {
          if (isFlagFile(text)) return "matched";
        } else {
          const ext = pathExtension(example);
          if (ext !== undefined && isCleanPath(text) && !text.includes("#") && text.endsWith(ext) && text.length > ext.length && !text.slice(0, -ext.length).endsWith("/")) return "matched";
        }
      }
    }
    for (const prefix of generic) {
      if ((prefix === "https://" && parsedUrl(text, ["https:"]) !== undefined)
        || (prefix === "http://" && parsedUrl(text, ["http:"]) !== undefined)
        || ((prefix === "/" || prefix === "~/") && isCleanPath(text.split("#")[0]!))) {
        uncertain = true;
      }
    }
  }
  return uncertain ? "uncertain" : "none";
}

const orderKinds = (all: Kind[]): Kind[] => [
  ...all.filter((k) => k.agreedAt !== undefined),
  ...all.filter((k) => k.agreedAt === undefined),
];

/**
 * Classifies `address` purely locally against the artifact types this Orchard has, with no outside calls.
 * When a custom artifact type uses a generic prefix (such as `https://`) and the host differs from its example,
 * returns `"uncertain"` instead of claiming nothing fits, because the Host will still ask that artifact type.
 */
export function classifyAddress(address: string, kinds: Kind[]): AddressMatch {
  const text = address.trim();
  if (!text) return { state: "empty", kinds: [] };
  if (text.length > LONGEST_ADDRESS || /[\r\n]/.test(text) || hasControl(text)) return { state: "none", kinds: [] };
  const matched: Kind[] = [];
  const uncertain: Kind[] = [];
  for (const kind of kinds) {
    if (BUILT_IN.has(kind.id)) {
      if (matchesBuiltIn(kind, text)) matched.push(kind);
    } else {
      const fit = classifyCustomKind(kind, text);
      if (fit === "matched") matched.push(kind);
      else if (fit === "uncertain") uncertain.push(kind);
    }
  }
  if (matched.length > 0) return { state: "matched", kinds: orderKinds(matched) };
  if (uncertain.length > 0) return { state: "uncertain", kinds: orderKinds(uncertain) };
  return { state: "none", kinds: [] };
}

/** Definite local kind matches for `address`, enabled artifact types first. */
export function matchKinds(address: string, kinds: Kind[]): Kind[] {
  const result = classifyAddress(address, kinds);
  return result.state === "matched" ? result.kinds : [];
}

const inFolder = (path: string, folder: string): boolean => {
  const base = folder.replace(/\/+$/, "");
  return base.length > 0 && (path === base || path.startsWith(`${base}/`));
};

function matchesUpstream(one: Pick<ArtifactSummary, "place" | "link">, upstream: Pick<Upstream, "host" | "repository">): boolean {
  const expected = `${upstream.host}/${upstream.repository}`.toLowerCase();
  if (one.place !== undefined && one.place.toLowerCase() === expected) return true;
  if (one.link === undefined) return false;
  const url = parsedUrl(one.link, ["https:"]);
  if (!url || url.hostname.toLowerCase() !== upstream.host.toLowerCase()) return false;
  const repo = `/${upstream.repository.toLowerCase()}`;
  const path = url.pathname.toLowerCase();
  return path === repo || path.startsWith(`${repo}/`);
}

function belongsToProject(
  one: Pick<ArtifactSummary, "links" | "place" | "link">,
  project: Pick<Project, "repo" | "git" | "upstream"> | undefined,
  projectTaskIds: ReadonlySet<string>,
): boolean {
  if (one.links.some((link) => projectTaskIds.has(link.taskId))) return true;
  if (project?.upstream && matchesUpstream(one, project.upstream)) return true;
  if (project && one.place !== undefined && (inFolder(one.place, project.repo) || inFolder(one.place, project.git))) return true;
  return false;
}

/**
 * Artifacts of `kindId` that Orchard already read before for this project, split into those ready to link
 * and those already linked to `task`. Unread (`reading === 0`) and gone artifacts are excluded so no title is guessed.
 */
export function knownForProject(
  artifacts: ArtifactSummary[],
  kindId: string,
  task: Pick<Task, "id" | "artifacts">,
  project: Pick<Project, "repo" | "git" | "upstream"> | undefined,
  projectTaskIds: ReadonlySet<string>,
): { available: ArtifactSummary[]; alreadyOnTask: ArtifactSummary[] } {
  const onTask = new Set(task.artifacts.map(({ artifact }) => artifact.id));
  const ofProject = artifacts.filter((one) => one.kindId === kindId && one.reading > 0 && one.state !== "gone" && belongsToProject(one, project, projectTaskIds));
  const isHere = (one: ArtifactSummary) => onTask.has(one.id) || one.links.some(({ taskId }) => taskId === task.id);
  const alreadyOnTask = ofProject.filter(isHere);
  const available = ofProject.filter((one) => !isHere(one)).sort((a, b) => Number(b.state === "known") - Number(a.state === "known"));
  return { available, alreadyOnTask };
}

/** Turns an artifact Orchard already read into the selection used by the link confirmation step. */
export const asFound = (one: ArtifactSummary): FoundArtifact => ({
  kindId: one.kindId,
  theirs: one.theirs,
  title: one.title,
  ...(one.link !== undefined && { link: one.link }),
  ...(one.place !== undefined && { place: one.place }),
  artifactId: one.id,
});

/**
 * Plain statement of what linking allows, derived solely from the Host's `WouldAct` answer.
 * Never claims nothing more is allowed when any automatic, Lead, or worker rule counts once linked.
 */
export function linkMeaning({ kind, would }: {
  kind: Pick<Kind, "actions" | "override"> | undefined;
  would: WouldAct;
}): { summary: string; agentNotes: string[] } {
  if (!would.endsYes && would.byItself.length === 0 && would.lead.length === 0 && would.worker.length === 0) {
    return {
      summary: kind && kind.actions.length === 0 && kind.override === undefined
        ? "Orchard may read it and show updates here. Nothing more is allowed: this type changes nothing outside."
        : "Orchard may read it and show updates here. Nothing more is allowed by linking — any change outside waits for your tap.",
      agentNotes: [],
    };
  }
  const agentNotes = [actsThen(would.lead), actsThen(would.worker)].filter(Boolean);
  return {
    summary: would.endsYes ? "Linking changes the rules you approved. They need your approval again." : "Orchard may read it and show updates here.",
    agentNotes,
  };
}
