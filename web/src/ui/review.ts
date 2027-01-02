import type { Artifact, ArtifactEntry, ArtifactSummary } from "../api/types.ts";

export type Section = "diff" | "checks" | "reviewers" | "votes" | "discussion" | "targets";
export type Subject = { type: "team" | "person"; id: string };
export type Item = {
  id?: string; version?: string; testMerge?: boolean; required?: string; title?: string; result?: string;
  subject?: Subject; requested?: boolean; vote?: string; counts?: string; voter?: string; voterType?: Subject["type"] | "app";
  entry?: string; effects?: string[]; summary?: string; application?: string; patch?: string; path?: string;
};
export type Part = { added?: number; removed?: number; source?: boolean; withheld?: string[]; status: "complete" | "partial" | "unknown" | "unsupported" | "denied"; items?: Item[] };
export type Parts = Partial<Record<Section, Part>>;

export function decoded<T>(text: string | undefined): T | undefined {
  if (!text) return undefined;
  try { return JSON.parse(text) as T; } catch { return undefined; }
}

export function postingAs({ kindId, actsAs, data }: Pick<Artifact, "kindId" | "actsAs" | "data">) {
  if (kindId !== "orchard/pull-request" || !actsAs) return actsAs;
  const name = decoded<{ postingName?: unknown }>(data)?.postingName;
  return typeof name === "string" && name.trim() ? name : actsAs;
}

export function partNotice(name: Section, part: Part | undefined) {
  const label = name === "discussion" ? "comments" : name;
  switch (part?.status) {
    case "unsupported": return name === "diff" ? "This source doesn’t report a diff." : undefined;
    case "denied": return `This account can’t read ${label}.`;
    case "partial": return name === "diff" ? "Only part of the diff is shown." : `Only some ${label} are shown.`;
    case "complete": return undefined;
    default: return `Couldn’t read ${label}.`;
  }
}

export type Outcome = { label: string; count: number; bad?: boolean };

export function outcomes(artifact: Pick<ArtifactSummary, "state" | "reviewCounts">, field: string | undefined): Outcome[] {
  const totals = artifact.reviewCounts;
  if (!totals || artifact.state !== "known") return [];
  const counts: Outcome[] = [];
  if (field === "checks") {
    if (totals.failed) counts.push({ label: "failed", count: totals.failed, bad: true });
    if (totals.stopped) counts.push({ label: "stopped", count: totals.stopped });
    if (totals.waiting) counts.push({ label: "waiting", count: totals.waiting });
    if (totals.running) counts.push({ label: "running", count: totals.running });
    if (totals.passed) counts.push({ label: "passed", count: totals.passed });
  } else if (field === "review" && totals.opposed) {
    counts.push({ label: totals.opposed === 1 ? "asks for changes" : "ask for changes", count: totals.opposed, bad: true });
    if (totals.approved) counts.push({ label: "approved", count: totals.approved });
  }
  return counts;
}

export function checksOf(items: Item[]) {
  const passed = items.filter((item) => item.result === "passed");
  const fold = passed.length > 5 || items.some((item) => item.result === "failed");
  const visible = items.filter((item) => !fold || item.result !== "passed");
  visible.sort((a, b) => Number(b.result === "failed") - Number(a.result === "failed"));
  return { visible, folded: fold ? passed : [] };
}

export type Review = { name: string; type?: Item["voterType"]; waiting?: boolean | undefined; pending?: Item; votes: Item[]; requests: ArtifactEntry[] };

/** Only a matching source ID joins a request to a vote. Equal display names never do. */
export function reviewsOf(parts: Parts, entries: ArtifactEntry[], names: Map<string, string>, approval = new Map<string, boolean>()) {
  const rows = new Map<string, Review>();
  const row = (subject?: { type: Item["voterType"]; id: string }) => {
    const key = subject ? `${subject.type}/${subject.id}` : `unknown/${rows.size}`;
    const found = rows.get(key);
    if (found) return found;
    const name = (subject?.type && names.get(key)) ?? subject?.id ?? "Unknown reviewer";
    const made: Review = { name, type: subject?.type, waiting: subject?.type && approval.get(key), votes: [], requests: [] };
    rows.set(key, made);
    return made;
  };
  for (const item of parts.reviewers?.items ?? []) row(item.subject).pending = item;
  for (const item of parts.votes?.items ?? []) row(item.voter ? { type: item.voterType, id: item.voter } : undefined).votes.push(item);
  for (const entry of entries) {
    if (entry.reviewRequested) row(decoded<Subject>(entry.recipient)).requests.push(entry);
  }
  return [...rows.values()];
}

export function waiting(item: Item | undefined, approval?: boolean) {
  const facts = [];
  if (item?.required === "yes") facts.push("required");
  if (item?.requested) facts.push("waiting");
  if (approval) facts.push("approval owed");
  return facts.join(" · ") || undefined;
}

export function currentVote(item: Item, version: string | undefined, github: boolean) {
  return item.counts === "yes" && ((github && item.vote === "opposed") || (item.version !== undefined && item.version === version));
}

/** Keep requests and disputed votes visible when folding approvals. */
export function reviewGroups(rows: Review[], version: string | undefined, github = false) {
  const opposed: Review[] = [], other: Review[] = [], approved: Review[] = [];
  for (const row of rows) {
    const current = row.votes.filter((item) => currentVote(item, version, github));
    if (current.some((item) => item.vote === "opposed")) opposed.push(row);
    else if (current.length && current.every((item) => item.vote === "approved") && !row.requests.length && !waiting(row.pending, row.waiting)) approved.push(row);
    else other.push(row);
  }
  return { visible: [...opposed, ...other], folded: approved };
}
