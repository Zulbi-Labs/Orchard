import { KNOWN } from "./generated.ts";

/**
 * Which type stands at an address, where a star is one ID. `paths.ts` says the same to the type check, and a unit test
 * compares the two. Logs are left out: nobody decides on a line, and a new kind of line must not hide the others.
 */
const ANSWERS: Record<string, string> = {
  "/api/inbox": "Inbox",
  "/api/projects": "Project",
  "/api/repository": "Repository",
  "/api/folders": "Folders",
  "/api/new-folder": "NewFolder",
  "/api/tasks/*/approval-plan": "ApprovalPlan",
  "/api/step-plan": "StepPlan",
  "/api/accounts": "Account",
  "/api/favorites": "Favorite",
  "/api/accounts/*/models": "Models",
  "/api/accounts/*/left": "WhatIsLeft",
  "/api/accounts/*/budget": "Allowing",
  "/api/left-runs": "LeftRun",
  "/api/readers": "Reader",
  "/api/drafts": "Draft",
  "/api/drafts/*": "Draft",
  "/api/packs": "Pack",
  "/api/packs/*/skills/*": "SkillText",
  "/api/bundles": "Bundles",
  "/api/workflow-copies": "WorkflowCopy",
  "/api/workflow-uses": "WorkflowUse",
  "/api/projects/*/tasks": "TaskSummary",
  "/api/tasks": "TaskSummary",
  "/api/tasks/*": "Task",
  "/api/tasks/*/waits": "CouldWait",
  "/api/tasks/*/review-text": "ReviewText",
  "/api/tasks/*/pull-request": "PullRequest",
  "/api/projects/*/pull-request": "Incoming",
  "/api/initiatives": "InitiativeSummary",
  "/api/initiatives/*": "Initiative",
  "/api/task-names/*": "FoundTask",
  "/api/projects/*/trials": "Trial",
  "/api/projects/*/downloads": "Downloads",
  "/api/previews": "Preview",
  "/api/storage": "Storage",
  "/api/news": "NewsLine",
  "/api/tasks/*/design/*": "DesignRevision",
  "/api/phases/*/changes": "Changes",
  "/api/phases/*/newer-base": "WouldBring",
  "/api/projects/*/accepts": "WhoAccepts",
  "/api/projects/*/feedback": "Feedback",
  "/api/projects/*/lead/messages": "LeadMessage",
  "/api/threads": "Thread",
  "/api/threads/*": "Thread",
  "/api/threads/*/messages": "ThreadMessage",
  "/api/projects/*/proposals": "Proposal",
  "/api/projects/*/pause": "Pausing",
  "/api/needs-person": "NeedsPerson",
  "/api/projects/*/needs-person": "NeedsPerson",
  "/api/initiatives/*/needs-person": "NeedsPerson",
  "/api/needs-person/*/goes-on": "WouldGoOn",
  "/api/projects/*/archive": "Archiving",
  "/api/archived-projects": "ArchivedProject",
  "/api/projects/*/lead/notes": "Changes",
  "/api/kinds": "Kinds",
  "/api/artifacts": "ArtifactSummary",
  "/api/artifacts/find": "Found",
  "/api/artifacts/would": "WouldAct",
  "/api/artifacts/*/rule": "RuleLook",
  "/api/artifacts/*": "Artifact",
  "/api/artifacts/*/diff": "ArtifactDiff",
  "/api/artifacts/*/review-merge": "MergeReview",
  "/api/projects/*/rules": "Rules",
  "/api/projects/*/may-create": "MayCreate",
  "/api/projects/*/may-draft": "MayDraft",
  "/api/tasks/*/may-draft": "MayDraft",
};

/** An address that stands there as it is comes before one with a star, so no ID can be taken for a word. */
const PATTERNS = Object.entries(ANSWERS)
  .sort(([a], [b]) => a.split("*").length - b.split("*").length)
  .map(([address, type]) => [new RegExp(`^${address.replaceAll("*", "[^/]+")}$`), type] as const);

/** The type of what the Host answers at this address, if a decision can rest on it. */
export const typeAt = (path: string): string | undefined => PATTERNS.find(([pattern]) => pattern.test(path.split("?")[0]!))?.[1];

/** Whether this page knows every word for a state in an answer. A newer Host can say others. */
export function knowsAll(type: string | undefined, value: unknown): boolean {
  const known = type === undefined ? undefined : KNOWN[type];
  if (known === undefined || value === undefined || value === null) return true;
  if (Array.isArray(value)) return value.every((one) => knowsAll(type, one));
  if (Array.isArray(known)) return known.includes(value);
  return Object.entries(known).every(([field, of]) => knowsAll(of as string, (value as Record<string, unknown>)[field]));
}
