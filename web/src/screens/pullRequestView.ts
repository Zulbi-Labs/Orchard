import type { Artifact, ArtifactAction, ArtifactSummary, Changes, Finding, PhaseResult, ReviewPart } from "../api/types.ts";
import { count, list } from "../ui/words.ts";

/** One line of code around a review finding, parsed from a unified diff patch. */
export interface SnippetLine {
  oldNum?: number;
  newNum?: number;
  kind: "add" | "del" | "ctx";
  text: string;
  target: boolean;
}

/**
 * Extracts a small window of lines around `targetLine` (new-file line number) from a unified diff patch.
 * Returns undefined when the file has no patch or the target line does not appear in any hunk.
 */
/** The lines of a patch as Git counts them, without the headers of its files. */
export function linesOf(patch: string): (SnippetLine | { hunk: string })[] {
  const lines: (SnippetLine | { hunk: string })[] = [];
  let [oldNum, newNum, inHunk] = [0, 0, false];
  for (const row of patch.replace(/\n$/, "").split("\n")) {
    const hunk = /^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@/.exec(row);
    if (hunk) {
      [oldNum, newNum, inHunk] = [Number(hunk[1]), Number(hunk[2]), true];
      lines.push({ hunk: row });
    } else if (!inHunk || row.startsWith("\\")) continue;
    else if (row.startsWith("+")) lines.push({ newNum: newNum++, kind: "add", text: row.slice(1), target: false });
    else if (row.startsWith("-")) lines.push({ oldNum: oldNum++, kind: "del", text: row.slice(1), target: false });
    else lines.push({ oldNum: oldNum++, newNum: newNum++, kind: "ctx", text: row.startsWith(" ") ? row.slice(1) : row, target: false });
  }
  return lines;
}

export function diffSnippet(changes: Changes | undefined, file: string, targetLine: number, radius = 3): SnippetLine[] | undefined {
  const patch = changes?.files.find((one) => one.path === file)?.patch;
  const lines = linesOf(patch ?? "").flatMap((one) => ("hunk" in one ? [] : [{ ...one, target: one.newNum === targetLine }]));
  const index = lines.findIndex((one) => one.target);
  return index === -1 ? undefined : lines.slice(Math.max(0, index - radius), index + radius + 1);
}

/** Matches a complete pull request URL for this project's GitHub repository. */
export function projectPullLink(text: string, host: string, repository: string): string | undefined {
  const trimmed = text.trim();
  const prefix = `https://${host}/${repository}/pull/`;
  if (!trimmed.startsWith(prefix)) return undefined;
  const rest = trimmed.slice(prefix.length);
  return /^\d+$/.test(rest) ? trimmed : undefined;
}

/** Pairs each part of `ReviewText` with its underlying finding when one matches. */
export type CommentPart =
  | { kind: "summary"; part: ReviewPart; index: number }
  | { kind: "finding"; part: ReviewPart; finding: Finding; index: number }
  | { kind: "gaps"; part: ReviewPart; index: number };

export function reviewCommentParts(result: PhaseResult | undefined, parts: ReviewPart[]): CommentPart[] {
  const findings = result?.findings ?? [];
  const hasGaps = (result?.gaps.length ?? 0) > 0;
  return parts.map((part, index) => {
    if (index === 0) return { kind: "summary", part, index };
    const finding = findings[index - 1];
    if (finding) return { kind: "finding", part, finding, index };
    if (hasGaps && index === parts.length - 1) return { kind: "gaps", part, index };
    return { kind: "summary", part, index };
  });
}

export interface PrCheck {
  name: string;
  state: "passed" | "failed" | "running" | "missing" | "skipped";
  required: boolean;
  app?: string | undefined;
  workflow?: string | undefined;
  on?: string | undefined;
  link?: string | undefined;
  started?: string | undefined;
  finished?: string | null | undefined;
}

export interface PrReview {
  id: string;
  by: string;
  app: boolean;
  state: string;
  current: boolean;
  at?: string | undefined;
  link?: string | undefined;
}

export interface PrAwaited {
  name: string;
  code_owner?: boolean | undefined;
}

export interface PrData {
  checks: PrCheck[];
  reviews: PrReview[];
  awaited: PrAwaited[];
  unapproved: string[];
  /** Lists that are not whole, so nobody can count them. */
  cut: string[];
  queue?: { position: number };
}

const objects = <T>(of: unknown, texts: (keyof T & string)[]): T[] => (Array.isArray(of)
  ? of.filter((one) => typeof one === "object" && one !== null && texts.every((name) => typeof (one as Record<string, unknown>)[name] === "string")) as T[] : []);
const number = (of: unknown): number | undefined => (typeof of === "number" ? of : undefined);

/** What the artifact type's program handed in. It is a stranger's text, so whatever has another shape is left out. */
export function parsePrData(raw: string | undefined, dataLinks?: string[]): PrData | undefined {
  if (!raw) return undefined;
  try {
    const allowed = new Set(dataLinks);
    const parsed = JSON.parse(raw, (key, value: unknown) =>
      key !== "link" || (typeof value === "string" && allowed.has(value)) ? value : undefined) as Partial<PrData> | null;
    if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) return undefined;
    const position = number(parsed.queue?.position);
    return {
      checks: objects<PrCheck>(parsed.checks, ["name", "state"]),
      reviews: objects<PrReview>(parsed.reviews, ["by", "state"]),
      awaited: objects<PrAwaited>(parsed.awaited, ["name"]),
      unapproved: Array.isArray(parsed.unapproved) ? parsed.unapproved.filter((one) => typeof one === "string") : [],
      cut: Array.isArray(parsed.cut) ? parsed.cut.filter((one) => typeof one === "string") : [],
      ...(position !== undefined && { queue: { position } }),
    };
  } catch {
    return undefined;
  }
}

export type PrState = "draft" | "open" | "merged" | "closed";

const fieldOf = (artifact: Pick<Artifact, "fields">, name: string) =>
  artifact.fields.find((one) => one.name === name)?.value;

/** Pull request state from Host fields. Absent when the Host has not read the state yet. */
export function prState(artifact: Pick<Artifact, "fields">): PrState | undefined {
  const state = fieldOf(artifact, "state");
  if (state === "merged") return "merged";
  if (state === "closed") return "closed";
  if (state === "open") return fieldOf(artifact, "draft") === true ? "draft" : "open";
  return undefined;
}

export const activeBot = (actions: ArtifactAction[]): ArtifactAction | undefined =>
  actions.find((one) => one.state === "asked" && one.request && ["sending", "asked", "running"].includes(one.request.state));

/** Whether something stands in red: a check failed, required or not, or somebody wants changes. */
export function prWrong(artifact: Pick<Artifact, "fields">, data: PrData | undefined): boolean {
  const changes = fieldOf(artifact, "changes_requested");
  return fieldOf(artifact, "checks") === "failed" || (typeof changes === "number" && changes > 0) || data?.checks.some((one) => one.state === "failed") === true;
}

/** Whether `prNextStep` names something that stands in red. For a draft, in the queue and with a conflict it says something else. */
export const nextIsWrong = (artifact: Pick<Artifact, "fields">, data: PrData | undefined): boolean =>
  prState(artifact) === "open" && fieldOf(artifact, "in_queue") !== true && fieldOf(artifact, "conflicts") !== true && prWrong(artifact, data);

/** Whether a merge is what helps next. GitHub may take one also while a check is red or somebody wants changes, and then other work helps first. */
export const mergeHelps = (artifact: Pick<Artifact, "fields">, data: PrData | undefined): boolean =>
  prState(artifact) === "open" && fieldOf(artifact, "merge") === "ready" && !prWrong(artifact, data);

/**
 * One-line summary of what happens next on a pull request.
 * Leaves out anything the Host has not provided.
 */
export function prNextStep(artifact: Pick<Artifact, "fields" | "actions" | "rules" | "hold">, data: PrData | undefined): string | undefined {
  const state = prState(artifact);
  if (!state) return undefined;
  const base = typeof fieldOf(artifact, "base") === "string" ? String(fieldOf(artifact, "base")) : undefined;
  if (state === "merged") return base ? `Into ${base}.` : undefined;
  if (state === "closed") return "Not merged.";

  const bot = activeBot(artifact.actions);
  if (bot) return `Waiting for “${bot.title}” to happen.`;

  if (fieldOf(artifact, "in_queue") === true) {
    const pos = data?.queue?.position;
    return pos !== undefined ? `In merge queue (#${pos}).` : "In merge queue.";
  }
  if (artifact.hold?.underWay && (artifact.hold.own || artifact.hold.there !== undefined)) return "It can still be merged outside Orchard.";
  if (state === "draft") return "Not ready for review yet.";
  if (fieldOf(artifact, "conflicts") === true) return base ? `Conflicts with ${base}.` : "Has merge conflicts.";

  const parts: string[] = artifact.hold?.own || artifact.hold?.there !== undefined ? ["On hold"] : [];

  if (data && data.checks.length > 0 && !data.cut.includes("checks")) {
    const reqFailed = data.checks.filter((c) => c.state === "failed" && c.required);
    const optFailed = data.checks.filter((c) => c.state === "failed" && !c.required);
    const running = data.checks.filter((c) => c.state === "running");
    const missing = data.checks.filter((c) => c.state === "missing");
    if (reqFailed.length > 0) parts.push(`${count(reqFailed.length, "required check")} failed`);
    if (optFailed.length > 0) parts.push(`${count(optFailed.length, "optional check")} failed`);
    if (running.length > 0) parts.push(`${count(running.length, "check")} running`);
    if (missing.length > 0) parts.push(`${count(missing.length, "required check")} did not start`);
  } else {
    const checks = fieldOf(artifact, "checks");
    if (checks === "failed") parts.push("A check failed");
    else if (checks === "waiting") parts.push(Number(fieldOf(artifact, "checks_running")) > 0 ? "Checks running" : "Checks pending");
  }

  const changesRequested = typeof fieldOf(artifact, "changes_requested") === "number" ? Number(fieldOf(artifact, "changes_requested")) : 0;
  if (changesRequested > 0) {
    const names = data?.reviews.filter((r) => r.state === "changes_requested").map((r) => r.by) ?? [];
    parts.push(names.length > 0 ? `Changes requested by ${list(names)}` : `${count(changesRequested, "reviewer")} requested changes`);
  }

  const awaitingNames = [
    ...(data?.awaited.map((a) => a.name) ?? []),
    ...(data?.unapproved.filter((name) => !(data?.awaited.some((a) => a.name === name))) ?? []),
  ];
  const reviewsAwaited = typeof fieldOf(artifact, "reviews_awaited") === "number" ? Number(fieldOf(artifact, "reviews_awaited")) : 0;
  const askedWithout = typeof fieldOf(artifact, "asked_without_approval") === "number" ? Number(fieldOf(artifact, "asked_without_approval")) : 0;
  const reviewState = fieldOf(artifact, "review");
  if (awaitingNames.length > 0 && (reviewState === "needed" || askedWithout > 0 || reviewsAwaited > 0)) {
    parts.push(awaitingNames.length === 1 ? `Waiting for ${awaitingNames[0]}'s approval` : `Waiting for ${list(awaitingNames)}`);
  } else if (reviewState === "needed" || askedWithout > 0 || reviewsAwaited > 0) {
    parts.push("Waiting for approval");
  }

  const openConversations = typeof fieldOf(artifact, "open_conversations") === "number" ? Number(fieldOf(artifact, "open_conversations")) : 0;
  if (openConversations > 0) parts.push(count(openConversations, "open conversation"));

  const behind = typeof fieldOf(artifact, "behind") === "number" ? Number(fieldOf(artifact, "behind")) : 0;
  if (fieldOf(artifact, "merge") === "needs_update" && behind > 0) {
    parts.push(base ? `Behind ${base} by ${count(behind, "commit")}` : `Behind base by ${count(behind, "commit")}`);
  }
  if (fieldOf(artifact, "stacked") === true) parts.push("Builds on another open pull request");

  if (parts.length > 0) return `${parts.join(" · ")}.`;

  // What a rule of the owner does next stands in its own line, with what it waits for.
  if (fieldOf(artifact, "merge") === "ready") {
    return base ? `Ready to merge into ${base}.` : "Ready to merge.";
  }
  return undefined;
}

/** Concise one-line status for a feature flag artifact. */
export function flagSummary(artifact: Pick<Artifact, "fields" | "news" | "rules">): string | undefined {
  const state = fieldOf(artifact, "state");
  if (state === "off") return "Off";
  if (state !== "on") return undefined;
  const targeting = fieldOf(artifact, "targeting");
  const percent = fieldOf(artifact, "percent");
  const variant = fieldOf(artifact, "variant");
  const fallback = fieldOf(artifact, "default_variant");
  if (targeting === "fractional" && typeof percent === "number") {
    const latest = artifact.news.find((one) => one.event === "split_changed" && typeof one.was === "number" && one.is === percent);
    const delta = latest && typeof latest.was === "number"
      ? ` · ${percent > latest.was ? "up" : "down"} from ${latest.was}%`
      : "";
    return `${percent}% live${delta}`;
  }
  if (targeting === "static" && typeof fallback === "string") return `100% live (${fallback})`;
  if (typeof variant === "string") return `On (${variant})`;
  return "On";
}

/** The facts of a flag that its line has. */
export const saidOfFlag = (artifact: Pick<Artifact, "fields">, name: string): boolean =>
  name === "state" || (name === "percent" && fieldOf(artifact, "targeting") === "fractional");

/**
 * One-line live status for an accepted task that is not finished yet, using `prNextStep` and `flagSummary` as the single source of wording.
 * Nothing where one line could say something false: with several of an artifact type, one that cannot be read, or one that nobody confirmed.
 */
export function onItsWay(taskId: string, artifacts: ArtifactSummary[] | undefined): { says: string; wrong?: true } | undefined {
  const linked = artifacts?.filter((one) => one.links.some((link) => link.taskId === taskId && link.confirmed)) ?? [];
  const [pr, ...others] = linked.filter((one) => one.kindId === "orchard/pull-request");
  if (others.length > 0) return undefined;
  const state = pr?.state === "known" ? prState(pr) : undefined;
  if (state === "closed") return { says: "Closed without merging" };
  if (pr && state !== "merged") {
    if (state === undefined) return undefined;
    // A summary has no actions, so a merge can be under way already.
    const ready = pr.fields.some(({ name, value }) => name === "merge" && value === "ready");
    const step = prNextStep({ fields: ready ? pr.fields.filter(({ name }) => name !== "merge") : pr.fields, actions: [], rules: [] }, undefined);
    const passed = fieldOf(pr, "checks") !== "none" &&
      (!pr.reviewFiles || pr.steps.some((step) => step.shows === "checks" && step.reached));
    return { says: step?.replace(/\.$/, "") ?? (ready && passed ? "Checks passed, not merged" : "Open pull request"), ...(nextIsWrong(pr, undefined) && { wrong: true }) };
  }
  const [flag, ...more] = linked.filter((one) => one.kindId === "orchard/flag-file");
  const live = flag?.state === "known" && more.length === 0 ? flagSummary({ fields: flag.fields, news: [], rules: [] }) : undefined;
  return live === undefined ? undefined : { says: live };
}
