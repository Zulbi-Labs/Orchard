import type { Read } from "./host.ts";
import type * as T from "./types.ts";

/** One segment of an address. IDs can come from a link, so they may not climb out of theirs. */
function segment(id: T.Id): string {
  return encodeURIComponent(/^\.*$/.test(id) ? "_" : id);
}

export const saveWorkflow = (scope: string) => `/api/workflow-copies/${segment(scope)}`;
export const task = (id: T.Id) => `/api/tasks/${segment(id)}`;
export const phase = (id: T.Id) => `/api/phases/${segment(id)}`;
export const request = (id: T.Id) => `/api/requests/${segment(id)}`;
export const project = (id: T.Id) => `/api/projects/${segment(id)}`;
export const leadTalk = (id: T.Id) => `${project(id)}/lead/messages`;
export const threads = "/api/threads";
export const thread = (id: T.Id) => `${threads}/${segment(id)}`;
export const initiative = (id: T.Id) => `/api/initiatives/${segment(id)}`;
export const account = (id: T.Id) => `/api/accounts/${segment(id)}`;
export const leftRuns = "/api/left-runs";
export const leftRun = (phase: T.Id) => `${leftRuns}/${segment(phase)}`;

export const clearStorage = "/api/storage/clear";

export const readers = "/api/readers";
export const reader = (id: T.Id) => `${readers}/${segment(id)}`;

export const drafts = "/api/drafts";
export const draft = (number: number) => `${drafts}/${segment(String(number))}`;

export const beginnings = "/api/beginnings";

export const artifacts = "/api/artifacts";
export const artifact = (id: T.Id) => `${artifacts}/${segment(id)}`;
export const earlier = "/api/links/earlier";
export const link = (id: T.Id) => `/api/links/${segment(id)}`;
export const action = (id: T.Id) => `/api/actions/${segment(id)}`;
export const rollout = (id: T.Id) => `/api/rollouts/${segment(id)}`;
export const kinds = "/api/kinds";
export const kind = (id: T.Id) => `/api/kinds/${segment(id)}`;

export const read = {
  inbox: "/api/inbox" as Read<T.Inbox>,
  projects: "/api/projects" as Read<T.Project[]>,
  /** What a folder belongs to, before it is connected. */
  repository: (folder: string) => `/api/repository?folder=${encodeURIComponent(folder)}` as Read<T.Repository>,
  /** The folders in one, to choose a repository from. Without one, those where the owner has others. */
  folders: (at: string) => `/api/folders${at && `?at=${encodeURIComponent(at)}`}` as Read<T.Folders>,
  /** A path where nothing is, for a new project with this name. Asking makes nothing. */
  newFolder: (name: string) => `/api/new-folder?name=${encodeURIComponent(name)}` as Read<T.NewFolder>,
  accounts: "/api/accounts" as Read<T.Account[]>,
  favorites: "/api/favorites" as Read<T.Favorite[]>,
  /** What an account's tool offers. The Host may ask the tool for it, so read it only where it is shown. */
  stepPlan: (one: T.StepChoice) => `/api/step-plan?${new URLSearchParams({ ...one })}` as Read<T.StepPlan>,
  models: (id: T.Id) => `${account(id)}/models` as Read<T.Models>,
  left: (id: T.Id) => `${account(id)}/left` as Read<T.WhatIsLeft>,
  leftRuns: leftRuns as Read<T.LeftRun[]>,
  /** What allowing it without a limit would let start now. */
  allowing: (id: T.Id) => `${account(id)}/budget` as Read<T.Allowing>,
  /** The connected tools, oldest first. */
  readers: readers as Read<T.Reader[]>,
  /** What they wrote down for the owner, oldest first. */
  drafts: drafts as Read<T.Draft[]>,
  /** One of them, also after the owner gave it to a Lead. */
  oneDraft: (number: number) => draft(number) as Read<T.Draft>,
  packs: "/api/packs" as Read<T.Pack[]>,
  skill: (pack: string, name: string) => `/api/packs/${segment(pack)}/skills/${segment(name)}` as Read<T.SkillText>,
  bundles: "/api/bundles" as Read<T.Bundles>,
  /** One that no open task uses is not among them. */
  workflowCopies: "/api/workflow-copies" as Read<T.WorkflowCopy[]>,
  workflowUses: "/api/workflow-uses" as Read<T.WorkflowUse[]>,
  tasks: (id: T.Id) => `${project(id)}/tasks` as Read<T.TaskSummary[]>,
  allTasks: "/api/tasks" as Read<T.TaskSummary[]>,
  task: (id: T.Id) => task(id) as Read<T.Task>,
  /** The task with a short name such as `RGW-14`, also with a key that its project had before. */
  taskNamed: (name: string) => `/api/task-names/${segment(name)}` as Read<T.FoundTask>,
  approvalPlan: (id: T.Id, choices: Pick<T.Approval, "revision" | "optional" | "access"> & { rollouts?: T.ReadPlan["reader"][] }, ...off: T.Id[]) => `${task(id)}/approval-plan?${new URLSearchParams({ ...(off.length && { off: off.join(",") }), choices: JSON.stringify(choices) })}` as Read<T.ApprovalPlan>,
  couldWait: (id: T.Id) => `${task(id)}/waits` as Read<T.CouldWait>,
  /** What would be sent of a finished task. The Host asks GitHub for it. */
  reviewText: (id: T.Id) => `${task(id)}/review-text` as Read<T.ReviewText>,
  /** With `accepting`, what would be sent once this result is accepted. */
  pullRequest: (id: T.Id, accepting?: T.Id, change?: T.Id) => `${task(id)}/pull-request${accepting !== undefined ? `?result=${encodeURIComponent(accepting)}` : change === undefined ? "" : `?change=${encodeURIComponent(change)}`}` as Read<T.PullRequest>,
  /** What a pull request of others would change. The Host reads it at GitHub now, and every answer is a new look. */
  incoming: (id: T.Id, link: string) => `${project(id)}/pull-request?link=${encodeURIComponent(link)}` as Read<T.Incoming>,
  initiatives: "/api/initiatives" as Read<T.InitiativeSummary[]>,
  initiative: (id: T.Id) => initiative(id) as Read<T.Initiative>,
  /** Commands the owner tried before saving them, newest first. */
  trials: (id: T.Id) => `${project(id)}/trials` as Read<T.Trial[]>,
  /** How the owner prepares what its checks download. */
  downloads: (id: T.Id) => `${project(id)}/downloads` as Read<T.Downloads>,
  /** The result that the owner tries, or the last one. One at most, of any project. */
  previews: "/api/previews" as Read<T.Preview[]>,
  /** What takes room on the disk. Reading it lets the Host measure again if that was some minutes ago. */
  storage: "/api/storage" as Read<T.Storage>,
  /** The newest ones, oldest first. */
  news: "/api/news" as Read<T.NewsLine[]>,
  revision: (id: T.Id, n: number) => `${task(id)}/design/${n}` as Read<T.DesignRevision>,
  log: (id: T.Id) => `${phase(id)}/log` as Read<T.LogLine[]>,
  /** What one line of a log holds of a step, with all its texts. */
  step: (log: Read<T.LogLine[]>, n: number) => `${log}/${n}` as Read<T.AgentStep>,
  /** `of` is one exact commit or set-aside ref, so an answer can never belong to another one. With `since` only what one try changed. */
  changes: (id: T.Id, of: string, since?: string) => `${phase(id)}/changes?of=${encodeURIComponent(of)}${since === undefined ? "" : `&since=${encodeURIComponent(since)}`}` as Read<T.Changes>,
  /** What Continue would bring in. `of` is `Phase.newerBase` and `save` the number of the newest one, or 0. */
  newerBase: (id: T.Id, of: string, save: number) => `${phase(id)}/newer-base?of=${encodeURIComponent(of)}&save=${save}` as Read<T.WouldBring>,
  /** Who accepts the results of each workflow. The Host reads the packs for it each time. */
  accepts: (id: T.Id) => `${project(id)}/accepts` as Read<T.WhoAccepts>,
  leadLog: (id: T.Id) => `${project(id)}/lead/log` as Read<T.LogLine[]>,
  /** Newest first. */
  feedback: (id: T.Id) => `${project(id)}/feedback` as Read<T.Feedback[]>,
  /** What the owner and the Lead wrote to each other: the newest 100, oldest first. */
  leadTalk: (id: T.Id) => leadTalk(id) as Read<T.LeadMessage[]>,
  threads: threads as Read<T.Thread[]>,
  thread: (id: T.Id) => thread(id) as Read<T.Thread>,
  /** The newest 100, oldest first. The owner's words go to the same address. */
  threadTalk: (id: T.Id) => `${thread(id)}/messages` as Read<T.ThreadMessage[]>,
  /** Of all its runs. */
  threadLog: (id: T.Id) => `${thread(id)}/log` as Read<T.LogLine[]>,
  /** The newest list of tasks that the Lead proposed, or none. */
  proposals: (id: T.Id) => `${project(id)}/proposals` as Read<T.Proposal[]>,
  /** What pausing it, or going on, would be about now. */
  pausing: (id: T.Id) => `${project(id)}/pause` as Read<T.Pausing>,
  /** What always needs a person, everywhere or at one place. */
  needsPerson: "/api/needs-person" as Read<T.NeedsPerson[]>,
  needsPersonInProject: (id: T.Id) => `${project(id)}/needs-person` as Read<T.NeedsPerson[]>,
  needsPersonInInitiative: (id: T.Id) => `${initiative(id)}/needs-person` as Read<T.NeedsPerson[]>,
  /** What would go on by itself without the setting with this number. */
  goesOnWithout: (number: number) => `/api/needs-person/${encodeURIComponent(number)}/goes-on` as Read<T.WouldGoOn[]>,
  /** What archiving it would be about now. */
  archiving: (id: T.Id) => `${project(id)}/archive` as Read<T.Archiving>,
  /** Those that the owner can bring back, the newest first. */
  archived: "/api/archived-projects" as Read<T.ArchivedProject[]>,
  leadNotes: (id: T.Id) => `${project(id)}/lead/notes` as Read<T.Changes>,
  kinds: kinds as Read<T.Kinds>,
  /** Of all tasks. */
  artifacts: artifacts as Read<T.ArtifactSummary[]>,
  /** Asks the artifact types about a pasted text, which can take a minute. */
  find: (text: string) => `${artifacts}/find?text=${encodeURIComponent(text)}` as Read<T.Found>,
  /** What the owner's rules do by themselves at one that an artifact type found, once it is linked to this task. Can take a minute too. */
  would: (taskId: T.Id, { kindId, theirs, place }: Pick<T.FoundArtifact, "kindId" | "theirs" | "place">) => `${artifacts}/would?${new URLSearchParams({ task: taskId, kind: kindId, theirs, ...(place !== undefined && { place }) })}` as Read<T.WouldAct>,
  artifactDiff: (id: T.Id, link: string, reading: number) => `${artifact(id)}/diff?link=${encodeURIComponent(link)}&reading=${reading}` as Read<T.ArtifactDiff>,
  mergeReview: (id: T.Id) => `${artifact(id)}/review-merge` as Read<T.MergeReview>,
  artifact: (id: T.Id) => artifact(id) as Read<T.Artifact>,
  /** Who may trigger which action in a project. */
  mayCreate: (id: T.Id) => `${project(id)}/may-create` as Read<T.MayCreate>,
  /** What the owner can allow with the approval of a design, or of all designs in a list. */
  mayDraft: (id: T.Id) => `${task(id)}/may-draft` as Read<T.MayDraft>,
  mayDraftList: (id: T.Id) => `${project(id)}/may-draft` as Read<T.MayDraft>,
  rules: (id: T.Id) => `${project(id)}/rules` as Read<T.Rules>,
};
