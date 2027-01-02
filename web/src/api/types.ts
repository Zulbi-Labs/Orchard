// The contract between the Host and the page. The Host decides. The page shows and asks.
// The types come from the Host. Change them there, in crates/host/src/types.rs. Times are ISO 8601
// in UTC.

import type { Note, Start } from "./generated.ts";

export type * from "./generated.ts";

/** The Host made it. */
export type Id = string;

/** In every POST body except the sign-in. */
export type Command = Pick<Start, "requestId">;

/** Who gets the owner's words, as shown. Refused if someone else would get them now. */
export type Receiver = Omit<Note, "text" | "publication">;

/**
 * GET    /api/session                      Session
 * POST   /api/session            {code}    Session
 * DELETE /api/session
 * GET    /api/inbox                        Inbox
 * POST   /api/inbox/sorted       SortInbox → Inbox  On every device
 * POST   /api/inbox/looked-at    LookedAt → Inbox  The owner looked at these answers of the Lead. Decides nothing
 * GET    /api/projects                     Project[]
 * POST   /api/projects           NewProject → Project
 * GET    /api/repository?folder=x          Repository  To look at before connecting that folder or letting a thread read it
 *                                                      `not_found` only if the folder is there, and neither it nor one above it has Git
 *                                                      Also the checks and the way to try a result that fit to what is there. It runs nothing
 * GET    /api/folders?at=x                 Folders     Those in this folder, to choose one from. Without `at`, where the owner has others
 * GET    /api/new-folder?name=x            NewFolder   A path where nothing is, for a new project with this name. Makes nothing
 * POST   /api/new-folder         CreateFolder → Project   Empty local repository. Starts nothing
 * POST   /api/beginnings         BeginWithLead → Begun   The first words to a Lead. The same tap makes it the Lead, and the project too if that is new. Starts it
 * GET    /api/projects/:id/tasks           TaskSummary[]
 * GET    /api/evidence/:id                 The bytes of an `EvidenceFile`, but not those of a page. Any text comes as plain text
 * POST   /api/projects/:id/tasks NewTask → Task
 * POST   /api/projects/:id/reviews StartReview → Task  Makes the task for the pull request that was read last, approves its design and starts it
 * POST   /api/projects/:id/name RenameProject → Project
 * POST   /api/projects/:id/settings ChangeProject → Project
 * POST   /api/projects/:id/identity SetIdentity → Project  How it looks, and the key of its tasks. The old key still finds them
 * POST   /api/projects/:id/priority SetPriority → Project  Starts nothing, like the next two
 * POST   /api/projects/:id/upstream SetUpstream → Project
 * GET    /api/projects/:id/pause           Pausing     What a tap on one of the next two would be about now
 * POST   /api/projects/:id/pause PauseProject → Project  From then on only the owner's taps start anything in it
 * POST   /api/projects/:id/go-on GoOn → Project  Starts what was approved to start by itself and is ready
 * GET    /api/needs-person                 NeedsPerson[]  What Orchard never does without a tap, for every project. In the order of the page
 * GET    /api/projects/:id/needs-person    NeedsPerson[]  The same for one project, with what the space keeps already
 * GET    /api/initiatives/:id/needs-person NeedsPerson[]
 * GET    /api/needs-person/:id/goes-on     WouldGoOn[]  What would go on by itself without that setting
 * POST   /api/needs-person       AlwaysNeedsPerson → NeedsPerson[]  Only takes away, and what runs goes on
 * POST   /api/needs-person/end   NeedsNoPerson → NeedsPerson[]  Only what the owner chose goes on
 * POST   /api/projects/:id/needs-person AlwaysNeedsPerson → NeedsPerson[]
 * POST   /api/projects/:id/needs-person/end NeedsNoPerson → NeedsPerson[]
 * POST   /api/initiatives/:id/needs-person AlwaysNeedsPerson → NeedsPerson[]
 * POST   /api/initiatives/:id/needs-person/end NeedsNoPerson → NeedsPerson[]
 * GET    /api/projects/:id/archive          Archiving    What archiving it would be about now
 * POST   /api/projects/:id/archive ArchiveProject → ArchivedProject[]  Deletes nothing. It takes no tap until it is back
 * POST   /api/projects/:id/bring-back BringProjectBack → Project  It comes back paused
 * GET    /api/storage                      Storage     What takes room on the disk. Measures again if that is older than five minutes, and answers before
 * POST   /api/storage/clear ClearStorage → Storage  Clears what can be made again, and answers before it is gone
 * GET    /api/archived-projects             ArchivedProject[]  The newest first
 * POST   /api/projects/:id/delete DeleteProject → ArchivedProject[]  For good, and only an archived one of which nothing runs. The repository stays
 * POST   /api/tasks/:id/go-on    InPause → Task  This one goes on while its project stays paused
 * POST   /api/tasks/:id/hold     InPause → Task  Takes that back. What runs goes on
 * POST   /api/projects/:id/how-to-try SetHowToTry → Project  Starts nothing
 * GET    /api/projects/:id/accepts         WhoAccepts  Who accepts the results of each workflow, and why the Lead gets none by itself
 * POST   /api/projects/:id/accepts SetAccepts → WhoAccepts  For results that come after it. Starts nothing
 * POST   /api/projects/:id/accepts/take-back TakeBackAccepts → WhoAccepts  The owner accepts everything again, also what is with the Lead now
 * GET    /api/projects/:id/trials          Trial[], newest first. The event stream names the project when one changes.
 * POST   /api/projects/:id/trials TryCheck → Trial[]  Runs that command as a check would, and answers before it ends
 * POST   /api/projects/:id/trials/stop {trialId} → Trial[]
 * GET    /api/projects/:id/downloads       Downloads  Commands for the owner's terminal. Reads the lock files on the base branch, and runs nothing
 * GET    /api/projects/:id/pull-request?link=x  Incoming  Reads that open pull request at GitHub now, which can take a minute. Makes no task and runs nothing
 * GET    /api/previews                     Preview[]  The result that the owner tries, or the last one. One at most. The event stream names its project
 * POST   /api/phases/:id/preview StartPreview → Preview[]  Starts the project's program from this result, and answers before its page is there
 * POST   /api/previews/stop {previewId} → Preview[]
 * GET    /api/tasks                        TaskSummary[]   Those of every project
 * GET    /api/tasks/:id                    Task
 * GET    /api/task-names/:id               FoundTask   By a name such as `RGW-14`, also with a key that its project had before
 * GET    /api/tasks/:id/approval-plan    ApprovalPlan Steps that can start when the design is approved, with switched-off step IDs in off.
 * GET    /api/tasks/:id/waits              CouldWait   What one more wait would be about now, and the tasks it cannot wait for, with the reason
 * GET    /api/tasks/:id/review-text        ReviewText  For the owner to copy from an accepted review. Asks nobody and sends nothing
 * GET    /api/tasks/:id/pull-request       PullRequest  What would be sent. Asks GitHub, and sends nothing
 * GET    /api/initiatives                  InitiativeSummary[], oldest first
 * GET    /api/initiatives/:id              Initiative  Also what completing it now would mean
 * POST   /api/projects/:id/initiatives NewInitiative → Initiative
 * POST   /api/initiatives/:id ChangeInitiative → Initiative
 * POST   /api/initiatives/:id/complete Complete → Initiative  Drops the open tasks and stops their workers
 * POST   /api/initiatives/:id/reopen OpenInitiative → Initiative
 * POST   /api/initiatives/:id/let-rules-act LetRulesAct → Initiative  Rules act again for its tasks that came back
 * POST   /api/initiatives/:id/priority SetPriority → Initiative
 * POST   /api/tasks/:id/priority SetPriority → Task
 * POST   /api/tasks/:id/initiative MoveTask → Task
 * POST   /api/tasks/:id/waits SetPlan → Task  The flag and all waits
 * POST   /api/tasks/:id/points SayPoint → Task  The owner says by hand that it is merged, for example
 * POST   /api/tasks/:id/drop  DropTask → Task  Stops its workers and keeps its work
 * POST   /api/tasks/:id/take-up TakeUpTask → Task
 * POST   /api/tasks/:id/let-rules-act LetRulesAct → Task  The same for this one
 * POST   /api/tasks/:id/leave-out LeaveOut → Task  Goes on without its last phases, if those only read
 * POST   /api/tasks/:id/bring-back BringBack → Task
 * POST   /api/tasks/:id/pull-request SendPullRequest → Task  Sends it to GitHub, after the answer
 * POST   /api/tasks/:id/pull-request/finish FinishPullRequest → Task  Goes on with one that is half there
 * POST   /api/tasks/:id/wish/decline DeclineWish → Task  Opens nothing that somebody asked for, and no right opens anything for the task any more
 * POST   /api/tasks/:id/wish/put-away PutWishAway → Task  Takes one off the page that is out of date
 * POST   /api/tasks/:id/rollouts LetMove → Task      Orchard moves the flags of the approved design from now on
 * POST   /api/tasks/:id/log-readers LetLogsGo → Task  Lets the provider of an account have the words of a log, or takes that back
 * POST   /api/rollouts/:id       MoveRollout → Task    Pause, go on, yes, off or leave. Off answers once that was tried
 * POST   /api/rollouts/:id/end   EndFlag → Task      Take it out of the code, keep it, say that this is live, or delete it for good
 * POST   /api/tasks/:id/wish/let-rule-count LetRuleCount → Task  The right counts for the task again, after a no
 * POST   /api/tasks/:id/pull-request/leave LeavePullRequest → Task  Leaves that one as it is
 * GET    /api/news                         NewsLine[]   The newest 100, oldest first. See below.
 * GET    /api/tasks/:id/design/:revision   DesignRevision
 * POST   /api/tasks/:id/design   NewRevision → Task
 * POST   /api/tasks/:id/accept-brief AcceptBrief → Task  Lets its agents design, and approves nothing
 * POST   /api/tasks/:id/approve  Approval → Task
 * POST   /api/tasks/:id/start-by-itself StartByItself → Task  Its phases then start without another tap
 * POST   /api/tasks/:id/ask-first AskFirst → Task  Takes that back
 * GET    /api/tasks/:id/may-draft          MayDraft    What the owner can allow with the approval: a draft of the work by itself. Asks GitHub
 * GET    /api/projects/:id/may-draft       MayDraft    The same for each task of a list
 * POST   /api/tasks/:id/end-drafts EndDrafts → Task  Nothing more of it goes there without a tap
 * POST   /api/tasks/:id/leave-repair LeaveRepair → Task  Offer the earlier result again
 * POST   /api/tasks/:id/checks   RenewChecks → Task    The project's present checks count for it from now on
 * POST   /api/phases/:id/start   Start → Task
 * POST   /api/phases/:id/continue Continue → Task
 * POST   /api/phases/:id/stop    {generation} → Task
 * POST   /api/phases/:id/notes   Note → Task
 * POST   /api/phases/:id/ask-at-limit {generation} → Task   After this run the owner is asked, whatever they chose for the limit
 * POST   /api/phases/:id/notes/change ChangeNote → Task   Another wording for the owner's note, or none, until an agent got it. Starts nothing, like the others that end in `change`
 * POST   /api/phases/:id/notes/interrupt InterruptWithNote → Task   Ends the agent at work, which goes on once with this note that waits. So do the others of this name
 * POST   /api/phases/:id/result  ResultDecision → Task
 * POST   /api/phases/:id/result/take {resultId} → Task  The owner decides that result, which is with the Lead
 * POST   /api/phases/:id/reopen  Reopen → Task
 * POST   /api/phases/:id/checks  RunChecks → Task    Runs the checks again on that commit
 * POST   /api/phases/:id/checks/stop StopCheck → Task   Stops one that runs. It ends a moment later.
 * POST   /api/phases/:id/branch  AddBranch → Task     Tries again now to add that accepted result, and no other
 * GET    /api/phases/:id/log               LogLine[]   The newest 500, oldest first. See below.
 * GET    /api/phases/:id/log/:n            AgentStep   The step of line n with all its texts
 * GET    /api/phases/:id/changes?of=x      Changes     x is one exact commit or set-aside ref. Never "the latest".
 * GET    /api/phases/:id/newer-base?of=x&save=n WouldBring   What Continue would bring into save n with this `newerBase`
 * POST   /api/requests/:id/answer Answer → Task        Also corrects the Lead's interpretation
 * POST   /api/requests/:id/take  {version} → Task    The owner takes it over from the Lead
 * POST   /api/requests/:id/ask-lead AskLead → Task     Starts the Lead for it, on the owner's tap
 * POST   /api/projects/:id/agent SetAgent → Project   Who does new work, unless the owner chooses another one there
 * POST   /api/projects/:id/lead  SetLead → Project
 * POST   /api/projects/:id/lead/stop {generation} → Project
 * GET    /api/projects/:id/lead/log        LogLine[]   The same for the Lead
 * GET    /api/projects/:id/lead/log/:n     AgentStep
 * GET    /api/projects/:id/lead/notes      Changes
 * GET    /api/projects/:id/lead/messages?before=n LeadMessage[]   The newest 100, or the 100 before message n, oldest first. See below.
 * POST   /api/projects/:id/lead/refresh RefreshLead → LeadMessage[]  The Lead begins anew. Starts nothing
 * POST   /api/projects/:id/lead/messages WriteToLead → LeadMessage[]  Also starts the Lead, unless it is at work. `newInitiative` is made with it, or nothing happens
 * POST   /api/projects/:id/lead/messages/change ChangeWords → LeadMessage[]
 * POST   /api/projects/:id/lead/messages/interrupt InterruptWith → LeadMessage[]
 * GET    /api/projects/:id/proposals      Proposal[]   The Lead's open lists of new tasks, one for each message, and the last decided ones
 * POST   /api/projects/:id/proposals/accept AcceptProposal → Proposal[]  Creates all of its tasks but those that the owner leaves out, or none
 * POST   /api/projects/:id/proposals/decline DeclineProposal → Proposal[]
 * GET    /api/projects/:id/feedback        Feedback[], newest first
 * GET    /api/accounts                     Account[]
 * GET    /api/step-plan?phaseId=x&source=owner&accountId=x StepPlan    Who would start this step, with which model.
 * GET    /api/accounts/:id/models          Models      What its tool offers. May ask it, which takes some seconds.
 * GET    /api/accounts/:id/left            WhatIsLeft  What is left of its limits. Asks its tool at most once a minute, which takes some seconds.
 * GET    /api/favorites                  Favorite[]  The models that the owner marked, in that order
 * POST   /api/accounts/:id/favorite SetFavorite → Favorite[]  Marks a model or takes the mark away. It permits nothing
 * GET    /api/accounts/:id/budget          Allowing    What the next one would let start now, if it allows the account without a limit
 * POST   /api/accounts/:id/budget SetBudget → Account
 * POST   /api/accounts/:id/starts SetStarts → Account   Only one that is paid by use
 * POST   /api/accounts/:id/at-limit SetAtLimit → Account   What follows once a run on a task ended at its limit
 * POST   /api/accounts/:id/keeps SetKeeps → Account   How much of its limit you keep. Below it nothing new starts by itself
 * POST   /api/accounts/:id/ask   AskTool → ToolAnswer  Asks the tool now. Takes up to half a minute.
 * GET    /api/packs                        Pack[]      Also those of bundles
 * GET    /api/packs/:pack/skills/:skill   SkillText
 * GET    /api/bundles                      Bundles     Also packs that were refused
 * GET    /api/left-runs                    LeftRun[]   Runs that a plugin started, whose end nobody saw
 * POST   /api/left-runs/:id/looked Looked → LeftRun[]   The owner looked, and that one does not work any more
 * GET    /api/workflow-copies              WorkflowCopy[]  Current copies of Build a change
 * POST   /api/workflow-copies/:id SaveWorkflow → WorkflowCopy[]  A project or all projects
 * GET    /api/workflow-uses                WorkflowUse[]  How many tasks that are not over use each workflow
 * GET    /api/kinds                        Kinds       Sorts of artifacts, each from one folder. Runs nothing. In `:kind` its slash is escaped, as `%2F`
 * POST   /api/kinds              BringKind → Kinds   Copies the folder of an artifact type. It then waits for a yes, and an update waits beside the one in force
 * POST   /api/kinds/:kind/take-out TakeOutKind → Kinds   Deletes Orchard's copy, or only the one that waits. Also takes back the yes
 * POST   /api/kinds/:kind/agree AgreeToKind → Kinds   Orchard may run its program from now on
 * POST   /api/kinds/:kind/take-back TakeBackKind → Kinds   It never runs again before the next yes. Its artifacts stay as they were read last
 * POST   /api/artifacts/:id/rule LookAtRule → RuleLook   Reads one choice. Keeps nothing
 * POST   /api/kinds/:kind/override/look LookAtOverride → OverrideLook   What this text would change. Keeps nothing
 * POST   /api/kinds/:kind/override SetOverride → Kinds   This is different for the owner from now on
 * POST   /api/kinds/:kind/override/remove RemoveOverride → Kinds   The artifact type is as its maker made it again
 * POST   /api/kinds/:kind/people ChoosePerson → Kinds   What this person writes goes to agents without a tap, or not any more
 * GET    /api/artifacts                    ArtifactSummary[]   The one that changed last comes first
 * GET    /api/artifacts/find?text=x        Found       Asks the artifact types about a pasted link or path, which can take a minute. Keeps nothing
 * GET    /api/artifacts/would?task=x&kind=x&theirs=x&place=x WouldAct   What the owner's rules let happen by itself at it once it is linked to this task
 * POST   /api/artifacts          LinkArtifact → Artifact   Links it to a task, and reads it for the first time
 * GET    /api/artifacts/:id                Artifact
 * GET    /api/artifacts/:id/diff?link=x&reading=n ArtifactDiff   Only for an open review at this exact reading
 * POST   /api/artifacts/:id/seen SeeNews → Artifact   The page showed its news up to this one
 * POST   /api/artifacts/:id/look LookAgain → Artifact   Reads it now
 * POST   /api/artifacts/:id/place ConfirmPlace → Artifact   What is different at its new place counts from now on, and rules can act there at once
 * POST   /api/artifacts/:id/after-draft YesAfterDraft → Artifact   It was a draft, and the owner's rules act at exactly this version from now on
 * GET    /api/artifacts/:id/review-merge    MergeReview   Proof and comparison of one open pull request
 * POST   /api/tasks/:id/decide-changes DecideChanges → ChangeDecisions   Preview or accept selected changes together
 * POST   /api/artifacts/:id/confirm-merge ConfirmMerge → Artifact   Accepts this work and approves one merge
 * POST   /api/artifacts/:id/withdraw-merge WithdrawMerge → Artifact   Ends this pending confirmation
 * POST   /api/artifacts/:id/hold HoldMerge → Artifact   Nothing merges it from then on, also no tap
 * POST   /api/artifacts/:id/hold/end EndHold → Artifact   Takes the owner's own hold away. This merges nothing
 * POST   /api/artifacts/:id/act  ActOnArtifact → ArtifactAction   The owner's yes, from Orchard's own question. Answers once the program has ended
 * POST   /api/links/earlier      AllowEarlier → AccessResult
 * POST   /api/links/:id/access   SetTaskAccess → Artifact
 * POST   /api/links/:id          ChangeLink → Artifact   What the task wants to hear. Also confirms a link of an agent
 * POST   /api/links/:id/unlink   Unlink → Artifact
 * POST   /api/links/:id/news     HandleNews → Artifact   Held news goes to the next agent, or to nobody
 * POST   /api/actions/:id/decline DeclineAction → ArtifactAction   No to a proposal
 * POST   /api/actions/:id/settle SettleAction → ArtifactAction   Whether an unsure one happened
 * GET    /api/projects/:id/rules           Rules       Who may trigger which action. Without a rule only the owner
 * POST   /api/projects/:id/rules SetRule → Rules   For the project, or an exception for one task or one artifact
 * GET    /api/projects/:id/may-create      MayCreate   Who may open a pull request besides the owner, and a sentence for each choice. Asks GitHub
 * POST   /api/projects/:id/may-create SetMayCreate → MayCreate  Gives that right, or takes it back
 * POST   /api/projects/:id/rules/end EndRules → Rules   Only the owner may again, for all actions
 * GET    /api/threads                      Thread[]    Talks that belong to no project. The one with the newest message comes first
 * POST   /api/threads            StartThread → Thread  Also starts its agent
 * GET    /api/threads/:id                  Thread
 * GET    /api/threads/:id/messages?before=n ThreadMessage[]   The newest 100, or the 100 before message n, oldest first. See below.
 * POST   /api/threads/:id/messages WriteInThread → Thread   Also starts an agent, unless one is at work
 * POST   /api/threads/:id/messages/change ChangeWords → Thread
 * POST   /api/threads/:id/messages/interrupt InterruptWith → Thread
 * POST   /api/threads/:id/stop   {generation} → Thread
 * POST   /api/threads/:id/seen   SeeThread → Thread  The page showed the thread up to this message
 * POST   /api/threads/:id/away   PutAway → Thread    Settled, snoozed until a time, or back. A new message brings it back too
 * GET    /api/threads/:id/log              LogLine[]   The same for all runs in a thread
 * GET    /api/threads/:id/log/:n           AgentStep
 * GET    /api/readers                      Reader[]    Connected tools, which only read. Oldest first
 * POST   /api/readers            AllowReader → Reader[]   Makes a credential that can only read
 * POST   /api/readers/:id/take-back TakeBackReader → Reader[]   Its next question is refused, and its drafts are gone
 * POST   /api/readers/:id/drafts LetDraft → Reader[]   It may leave drafts of new tasks, or not any more
 * GET    /api/drafts                       Draft[]     What connected tools wrote down for the owner. Oldest first
 * GET    /api/drafts/:id                   Draft       Also one that the owner gave to a Lead
 * POST   /api/drafts/:id/opened OpenedDraft → Draft[]   It is on screen, so its 30 days begin again
 * POST   /api/drafts/:id/throw-away ThrowAwayDraft → Draft[]
 * GET    /api/events                       Server-sent events: `id` is a cursor, `data` is Changed
 *
 * Every POST body except the sign-in also carries `requestId`, made by the client for one tap.
 * A repeat with the same ID changes nothing and answers with the current state. Otherwise a
 * POST is refused with "outdated" (HTTP 409) if the expected values no longer hold. The table in
 * docs/decisions/005-join.md names them for every route.
 *
 * `outdates` names a result that waits for the owner and that the change makes outdated. `waiting`
 * names the messages that the next worker or the Lead gets. A result of a check never refuses a tap.
 *
 * A log answers with at most 500 lines at a time. `?after=n` asks for the ones after line n, and
 * `?before=n` for the ones right before it. Line 1 is the first one. The news and the messages
 * of a Lead and in a thread work the same, with at most 100 at a time.
 *
 * The event stream without a cursor first sends an empty `Changed`, which means load everything.
 * It also sends an event named "ping" every 15 seconds. A client that hears nothing for 40 seconds
 * counts as offline.
 */
