# 005 · What happens in which order

Decided while joining the MVP Host, not yet accepted by Drew. What the parts promise together, and the order that keeps the promise when the Host dies in between.

**The promise.** The owner approves one exact design and accepts one exact commit. Any process can die at any point without losing a message, repeating an action or widening what was approved. It is broken if a worker approves, accepts or starts anything, if a stopped worker still saves, if a tap applies to something that was not on screen, or if edits are lost or included in silence.

- **The status of a phase is worked out from facts** in `core`. Nothing stores it.
- **A worker never shares git with the owner.** The Host reads its files through a repository and index of its own, with hooks and filters off, because the worker could have replaced its `.git`.
- **The Host makes each commit.** Edits after the last save are kept under `refs/orchard/aside/<phase>/<run>` once the worker is surely stopped. The next one starts from the last save.
- **Asking or finishing ends the run,** in one transaction with the save.
- **A new approval stops work on the old design** and outdates results that nobody decided. A finished phase stays done and says for which revision. A reopened one holds the later ones until it is accepted again.

## The database decides, git and processes follow

Each step leaves something that the next start can recognize and finish.

| Step | Order |
|---|---|
| Start or continue | Worker in the store, private copy, guard, the guard's process group in the store, then the agent |
| Save, ask, finish | Commit object, then the save with its receipt, then the branch in Orchard's copy |
| End | Ending in the store, which cuts the run off. Then the process is confirmed gone, its edits are set aside, that is recorded, and the folder goes. |
| Accept | Decision in the store, then the branch in the owner's repository, then a record that it is there. Orchard tries again every minute until it is. |
| Check | Attempt in the store, then new folders and a fresh copy, then everything it started is ended and the folders go, then the result. A new start first ends what an unfinished one left, and then runs it again. |

A start of the Host finishes these for the last one before it listens or starts any agent. A lock on the data folder keeps a second Host away. The [journey](../../journeys/killed-host.rs) kills the Host between all of these.

## A tap means what was on screen

Every tap of the owner carries what it rests on, and the store compares that with the present in the transaction that makes the change. If any of it differs, nothing happens and the page says so. Three councils found a tap without this, so the rule is a table. A test compares it with the router and with the body of each route, and [a journey](../../journeys/what-is-told.rs) sends every field of the second column wrong once.

| Tap | Compared | The owner's own words and choices |
|---|---|---|
| `POST /api/new-folder` | The folder must still be free. | `name` `folder` |
| `POST /api/projects` | `git` | `name` `repo` `base` `checks` `howToTry` |
| `POST /api/projects/:id/name` | `was` | `name` |
| `POST /api/projects/:id/settings` | `was` | `name` `base` `checks` |
| `POST /api/projects/:id/priority` | `was` | `priority` |
| `POST /api/projects/:id/identity` | `was` | `identity` |
| `POST /api/projects/:id/upstream` | `was` | `upstream` |
| `POST /api/projects/:id/how-to-try` | `was` | `howToTry` |
| `POST /api/workflow-copies/:id` | `base` `compared` `restore` | `steps` |
| `POST /api/projects/:id/accepts` | `was` `fingerprint` `leadAccountId` | `workflow` `phases` |
| `POST /api/projects/:id/accepts/take-back` | `numbers` | |
| `POST /api/projects/:id/rules` | `number` `shown` | `kindId` `action` `taskId` `artifactId` `who` `conditions` `when` `again` `input` `everyHours` |
| `POST /api/projects/:id/rules/end` | | |
| `POST /api/projects/:id/may-create` | `number` `says` `shown` | `who` `draft` `words` |
| `POST /api/projects/:id/pause` | `newest` | `stops` names every worker that runs. In its absence `waits` names those shown waiting for room. If one began and is still active the tap is refused. |
| `POST /api/projects/:id/go-on` | `pause` `starts` | |
| `POST /api/projects/:id/archive` | `newest` `openTasks` `pullRequests` `waitedForBy` | `stops`, which has to name every worker that runs |
| `POST /api/projects/:id/bring-back` | `pause` | |
| `POST /api/projects/:id/delete` | `pause` `name` `onlyHere` | |
| `POST /api/needs-person` | | `action` |
| `POST /api/needs-person/end` | `number` `shown` | `lets`, of those that were shown |
| `POST /api/projects/:id/needs-person` | | `action` |
| `POST /api/projects/:id/needs-person/end` | `number` `shown` | `lets`, of those that were shown |
| `POST /api/tasks/:id/go-on` | `pause` `pace` | `waits` belongs to the shared request type and has no effect when resuming. |
| `POST /api/tasks/:id/hold` | `pause` `pace` | `waits` names those shown waiting for room. If one began and is still active the tap is refused. |
| `POST /api/projects/:id/trials` | `newest` | `check` `base` |
| `POST /api/projects/:id/trials/stop` | `trialId` | |
| `POST /api/projects/:id/tasks` | `fingerprint` | `title` `outcome` `workflow` `design`, `initiative` if it belongs to one, which has to be an open one of this project, and `draft` or `thread` if they began with one. A draft still has to wait then, and a thread stays. |
| `POST /api/projects/:id/reviews` | `warning` `look` `id` `version` `design` `signedIn` `pause` | `checks`, of those that the look offered, `accountId` `asks` |
| `POST /api/projects/:id/limits` | `was` | `field` `value` |
| `POST /api/projects/:id/agent` | `was` | `agent` |
| `POST /api/projects/:id/lead` | `was` `working` | `accountId` `startsItself` `asks` |
| `POST /api/projects/:id/lead/stop` | `generation` | |
| `POST /api/projects/:id/lead/refresh` | `generation` `working` `newest` `mark` | |
| `POST /api/projects/:id/lead/messages` | `warning` `accountId` `generation` `working` `newest` `mark` `about` | `text`, `thread` with the last message of it on screen, `draft` of a connected tool, which still has to wait, `initiative` that the wish is for, which has to be an open one of this project, or `newInitiative`, which the same tap makes for it, `interrupt`, which only ends an agent that was at work on screen and still is, `steer`, which only tells an agent that was at work on screen and still is, and `signedIn` and `pause`, which are compared only if the Lead was not at work |
| `POST /api/beginnings` | `warning` `accountId` `signedIn` `pause`, and that a project named by `projectId` has no Lead | `projectId`, or `project` with the name and the folder of a new one. `text` `thread` `draft` `initiative` as above, `newInitiative` and `asks` |
| `POST /api/projects/:id/lead/messages/change` | `message` `was` | `text` |
| `POST /api/projects/:id/lead/messages/interrupt` | `warning` `message` `was` `generation` | |
| `POST /api/projects/:id/proposals/accept` | `limits` `proposal` `base` `flags` `startsFrom` `usual` `pause` `optional` `drafts` `checksAccept` | `requestChecks` `tries`, `leaves` for the tasks left out of the list that is compared already, and `starts`, which also carries the tool of each account on screen and who was signed in |
| `POST /api/projects/:id/proposals/decline` | `proposal` | |
| `POST /api/tasks/:id/design` | `after`, and `accepted` for a design | `text` `isDesign` |
| `POST /api/tasks/:id/accept-brief` | `limits` `revision` `newest` `accepted` `plan` `closes` `stops` `undoes` `startsItself` | `text` |
| `POST /api/tasks/:id/approve` | `limits` `newest` `publication` `accepted` `plan` `closes` `stops` `outdates` `leftOut` `startsItself` `optional` `rollouts` `drafts` `reviews` `review` `access` `changes` `behind` `effects` | `revision` `withoutReview` |
| `POST /api/tasks/:id/rollouts` | `publication` `revision` `rollouts` | |
| `POST /api/rollouts/:id` | `asks` `shown` | `does`. A pause and "off" carry neither and count from an old page as well. |
| `POST /api/rollouts/:id/end` | `shown`, after the Host looked again | `does`, and `why` to keep the flag |
| `POST /api/tasks/:id/log-readers` | `artifactId` | `accountId` `yes` |
| `POST /api/tasks/:id/start-by-itself` | `publication` `newest` `plan` `phases` `before` `signedIn` `pause` `pace` `startsFrom` `choices` `agents` `checksShown` | `accountId` `asks` `tries` `checksAccept` `requestChecks` `keep` |
| `POST /api/tasks/:id/ask-first` | `number` | |
| `POST /api/tasks/:id/end-drafts` | `number` | `reviewsOnly` |
| `POST /api/tasks/:id/leave-repair` | `resultId`, `generation`, `save` | |
| `POST /api/tasks/:id/checks` | `checks` `was` `acceptUnder` | |
| `POST /api/phases/:id/start` | `warning` `signedIn` `commandWarning` `publication` `design` `plan` `generation` `baseCommit` `earlier` `waiting` `pause` `pace` | `accountId` `asks` `keep` |
| `POST /api/phases/:id/continue` | `warning` `signedIn` `commandWarning` `publication` `design` `plan` `generation` `baseCommit` `earlier` `waiting` `save` `setAside` `newerBase` `pause` `pace` | `accountId` `asks` |
| `POST /api/phases/:id/stop` | `generation` | |
| `POST /api/phases/:id/ask-at-limit` | `generation` | |
| `POST /api/phases/:id/notes` | `warning` `publication` `generation` `working` `outdates` | `text`, `interrupt`, which only ends an agent that was at work on screen and still is, and `steer`, which only tells an agent that was at work on screen and still is |
| `POST /api/phases/:id/notes/change` | `message` `was` `publication` | `text` |
| `POST /api/phases/:id/notes/interrupt` | `warning` `message` `was` `generation` `publication` | |
| `POST /api/phases/:id/result` | `resultId` `commit` `publication` `checks` `finishes` (whether this acceptance finishes the change) `effects` (the whole list for this choice, including what can follow) `continues` `sends` `findings` (the review and which findings it has) | `decision` `despiteChecks` `note` |
| `POST /api/phases/:id/result/take` | `resultId` | |
| `POST /api/phases/:id/preview` | `resultId` `commit` `howToTry` `newest` | |
| `POST /api/previews/stop` | `previewId` | |
| `POST /api/phases/:id/reopen` | `resultId` `publication` `design` `undoes` `closes` `saves` `opens` `leftOut` `findings` `continues` | `note` |
| `POST /api/phases/:id/branch` | `resultId` `branch` | |
| `POST /api/phases/:id/checks` | `commit` `checks` | |
| `POST /api/phases/:id/checks/stop` | `commit` `name` `attempt` | |
| `POST /api/requests/:id/answer` | `version` `publication` `generation` `working` `outdates` `continues` `more` | `wording` `responseId` `note` |
| `POST /api/requests/:id/take` | `version` | |
| `POST /api/requests/:id/ask-lead` | `warning` `version` `accountId` `signedIn` `generation` `working` `waiting` | `pause`, which is compared only if the Lead was not at work |
| `POST /api/accounts/:id/budget` | `was` `starts` `goesOn` `later` | `budget` |
| `POST /api/accounts/:id/starts` | `byUse` | `starts` |
| `POST /api/accounts/:id/at-limit` | `number` `holds`, and in `then` who is signed in to the account and to the one that goes on | the rest of `then` |
| `POST /api/accounts/:id/keeps` | `was` | `percent` |
| `POST /api/accounts/:id/favorite` | | `model` `isFavorite` |
| `POST /api/left-runs/:id/looked` | `generation` | |
| `POST /api/kinds` | | `folder` |
| `POST /api/kinds/:kind/take-out` | `shown` `uses` | |
| `POST /api/kinds/:kind/agree` | `shown` `override` | |
| `POST /api/kinds/:kind/take-back` | `at` | |
| `POST /api/artifacts/:id/rule` | `shown` | `taskId` `action` `scope` `who` `conditions` `input` `everyHours` `when` `again` |
| `POST /api/kinds/:kind/override/look` | | `text` |
| `POST /api/kinds/:kind/override` | `after` `files` | `text` |
| `POST /api/kinds/:kind/override/remove` | `after` `files` | |
| `POST /api/kinds/:kind/people` | | `person` `name` `choose` |
| `POST /api/artifacts` | `byItself` `lead` `worker` `endsYes` | `kindId` `theirs` `taskId` `role` `wants` `phaseId`, and `place`, which the first reading is compared with |
| `POST /api/artifacts/:id/seen` | | `newest`, which only ever goes up |
| `POST /api/artifacts/:id/look` | | |
| `POST /api/artifacts/:id/place` | `place` `byItself` | |
| `POST /api/artifacts/:id/after-draft` | `version` `reading` `again` `byItself` | |
| `POST /api/artifacts/:id/hold` | | A hold only takes away permission. |
| `POST /api/tasks/:id/decide-changes` | `picks`, `shown` | The same changes, commits and choices in the preview. Each still has its review and adds no unshown effect after earlier changes. |
| `POST /api/artifacts/:id/confirm-merge` | `shown` | The accepted design, work, review, checks, comparison and terms still stand for this sending. |
| `POST /api/artifacts/:id/withdraw-merge` | `taskId` `number` | Only this task's pending confirmation can end, and only before the merge is sent. |
| `POST /api/artifacts/:id/hold/end` | `number` `afterHold` | A new hold has another number. |
| `POST /api/artifacts/:id/act` | `version` `reading` `shown` `proposal` `againOf` `retryOf` | `action` `input`, and `byItself`, which is compared only if the action ends a draft |
| `POST /api/actions/:id/decline` | | |
| `POST /api/actions/:id/settle` | | `happened` |
| `POST /api/links/earlier` | `links` with the permission shown for each | |
| `POST /api/links/:id/access` | `number` `shown` | `action` `allow` |
| `POST /api/links/:id` | `number` `byItself` `lead` `worker` `endsYes` | `role` `wants` `phaseId` |
| `POST /api/links/:id/unlink` | `number` `endsYes` | |
| `POST /api/links/:id/news` | | `news`, each by its ID, and what is left out goes on waiting. `send` |
| `POST /api/threads` | `signedIn` `git` `commit` | `text` `accountId` `asks` `folder` |
| `POST /api/threads/:id/messages` | `generation` `working` `newest` | `text` `asks`, `accountId`, which has to be the one of the agent at work if there is one, `interrupt`, which only ends an agent that was at work on screen and still is, `steer`, which only tells an agent that was at work on screen and still is, and `signedIn`, which is compared only if no agent was at work |
| `POST /api/threads/:id/messages/change` | `message` `was` | `text` |
| `POST /api/threads/:id/messages/interrupt` | `warning` `message` `was` `generation` | |
| `POST /api/threads/:id/stop` | `generation` | |
| `POST /api/threads/:id/seen` | | `newest`, which only ever goes up, and `back`, the end of the snooze whose reminder was on screen: the reminder of any other one stays |
| `POST /api/threads/:id/away` | `generation` `working` `newest` | `away`, and `until` if it shall come back by itself |
| `POST /api/storage/clear` | `of`, which can name less than there is | |
| `POST /api/readers` | | `name` |
| `POST /api/readers/:id/take-back` | | |
| `POST /api/readers/:id/drafts` | `choice` | `allow` |
| `POST /api/drafts/:id/opened` | | |
| `POST /api/drafts/:id/throw-away` | | |
| `POST /api/inbox/sorted` | | `sorted` |
| `POST /api/inbox/looked-at` | | `questions`, and the Lead has to have answered each of them |
| `POST /api/accounts/:id/ask` | | |
| `POST /api/projects/:id/initiatives` | | `name` `goal` `reachedWhen` `wantedBy` |
| `POST /api/initiatives/:id` | `version` | `name` `goal` `reachedWhen` `wantedBy` |
| `POST /api/initiatives/:id/complete` | `version` `results` `open` `unchecked` `waitedForBy` | |
| `POST /api/initiatives/:id/reopen` | `version` | |
| `POST /api/initiatives/:id/priority` | `was` | `priority` |
| `POST /api/initiatives/:id/needs-person` | | `action` |
| `POST /api/initiatives/:id/needs-person/end` | `number` `shown` | `lets`, of those that were shown |
| `POST /api/tasks/:id/initiative` | `was` | `initiativeId` |
| `POST /api/tasks/:id/priority` | `was` | `priority` |
| `POST /api/tasks/:id/waits` | `version` | `flag` `waits` |
| `POST /api/tasks/:id/points` | `resultId` `flag` `newest` | `point` `reached` `note` |
| `POST /api/tasks/:id/drop` | `publication` `resultId` `stops` `waitedForBy` | `note` |
| `POST /api/tasks/:id/take-up` | `publication` `resultId` `opens` | |
| `POST /api/tasks/:id/let-rules-act` | `tasks`, each with when it came back and every question that stands there | |
| `POST /api/initiatives/:id/let-rules-act` | `tasks`, the same | |
| `POST /api/tasks/:id/leave-out` | `rest` `effects` | |
| `POST /api/tasks/:id/bring-back` | `leftOut` `access` | |
| `POST /api/tasks/:id/pull-request` | `sends` `instead` `wish` | `title` `text` `draft` |
| `POST /api/tasks/:id/wish/decline` | `wish` | |
| `POST /api/tasks/:id/wish/put-away` | `wish` | |
| `POST /api/tasks/:id/wish/let-rule-count` | `no` `rule` | |
| `POST /api/tasks/:id/pull-request/finish` | `shown` | `byItself`, which is compared only if rules of an artifact type count for it once it is there |
| `POST /api/tasks/:id/pull-request/leave` | `shown` `problem` | |

- **The Host compares what the store cannot see:** `signedIn`, `sends`, `problem`, `git`, `fingerprint`, `branch` and the first phase's `baseCommit`.
- **`optional` is one choice for each phase and step that the workflow leaves to the owner.** One too few, one too many and one that is over by now are refused, so an old page switches nothing on or off, and neither does one that says nothing about them.
- **`rollouts` is what the owner read of each flag that Orchard shall move:** its sentence, a mark of what its artifact type does, and `before`, a mark of the last right for this flag in the task with how it ended, what the flag rests on and how the program of its last move stands. The store compares `before` in the transaction of the approval. An approval without it gives no right for a flag, whatever the design asks for. One of the version that counts already is refused with it, because [that yes stays](020-rollout.md#the-right). `shown` in a tap on such a flag is a mark of the pause, of the newest step, of who has the flag and of whether it has to be off.
- **`plan` is the version of a task's flag and waits,** and `open` and `unchecked` carry [everything known about each task](../../contracts/initiative/README.md#completing-with-open-tasks). `earlier` are the IDs of the accepted results that this phase may know, because a review leaves no files and a replaced result can have the same commit.
- **`signedIn` is a mark of a person and shows nobody.** The Host asks the tool first and then compares, so a tap is for whoever was signed in on that screen. It is absent if the tool does not say. Two people whom a tool names in no way, such as by an address or a team, look the same. For older runs through a plugin it marks the owner's confirmation.
- **`sends` in a decision about a result is the whole tap of a pull request,** compared before anything is accepted. `GET /api/tasks/:id/pull-request?result=` says what it would be while the result still waits. If anything differs, nothing is accepted and nothing is sent.
- **Not compared, because nobody decides them:** how the checks of an earlier result ended, which commands this computer has, and what an account may spend, which the store applies to every start.
- **What only the owner can change does not take back their approval.** If they change the base branch or a flag that a list waits for, the approval to start by itself stays, because that is a later choice of the same person.

## Branches

**A branch of somebody else stays as it is.** Orchard makes its branch if there is none, and moves it only from the commit that Orchard left there. If something is in the way, the owner can clear it, or have the commit added under `orchard-<task>-<phase>-<result>`. From then on that branch holds the phase's work.

**One result never gets two branches, also if the Host dies.** The chosen name is stored with the tap, before git is touched. Before a tap changes the name, the Host looks whether git has the commit under the last one.

**A project is one repository, not one folder.** A `.git` file or link can lead to any repository on the computer. The owner sees the real path before connecting it, and Orchard compares it before every read and every branch.

## Runs

- **The guard ends last,** because after it nobody can tell the run's programs from strangers. On Linux only the guard ends a run. If something killed it, the Host names what may be left, ends none of it, and starts no other worker for that phase until it is gone or the computer started again. Ending all could close the owner's own programs, and going on could put two workers in one folder.
- **Orchard ends after its own short commands,** such as git, a question to a tool or the owner's command for a token. Each has a guard of its own, and before Orchard closes it tells them all to end and waits for at most 10 seconds. If one is left, it says so and closes all the same, because a service manager would soon use force. Orchard can also be killed. So the guards still end everything by themselves once it is gone, and the next Orchard uses the data only after that, because an old command could change the same files. Each start of Orchard writes a word of its own into the lock that its guards share, and a guard acts only as long as it finds the word that it was started with. That Orchard is still its parent would say too little, because Linux frees the locks of a process that ends before its children notice. After two seconds it says what it waits for, and after a minute it refuses to start and names the process. A person ends that one. Orchard never ends a process that it did not start itself. On a Mac a guard ends its command only after it could list all processes, because afterwards nobody can tell what the command had started in a session of its own ([412](https://github.com/Zulbi-Labs/Orchard/issues/412)). Until 2026-12-29 Orchard could be gone first, and the next one waited without a word ([372](https://github.com/Zulbi-Labs/Orchard/issues/372)).
- **A worker cannot finish past a message it never got.** Saving is never refused for this.
- **Orchard starts no worker by itself, unless the owner [approved exactly that](003-dispatch.md#what-the-owner-approved-beforehand)** or [chose it for a limit](003-dispatch.md#when-the-limit-of-a-plan-is-reached).
- **A brief holds only what the workflow lets its phase know,** as `earlierResults` says. If the task's copy of it cannot be read, nothing starts, because half of one could show the second reviewer the first review.
- **Evidence counts for one attempt.** An attempt ends when its result no longer stands. What was attached before says nothing about the next result, even at the same commit. `attempt_saves` in the [store](../../crates/store/src/schema.sql) is the only place with this rule.
- **A run that never read its brief ends as failed,** with "The agent never reached Orchard."
- **At a usage limit only the owner starts something anyway,** or [what they chose for it](003-dispatch.md#when-the-limit-of-a-plan-is-reached). An account counts as at its limit until the time that the tool named, or for an hour, which is a guess, or until a later run on it finishes, unless that one had the lighter model. A Lead does not start by itself then, and its questions go to the owner.

**Whoever changes something waits in one line.** SQLite has no line to wait in, so on a busy computer a run could lose its result (old-149). The [store](../../crates/store/src/lib.rs) has one connection for writing. A request waits up to 45 seconds, then hears that Orchard is too busy, and `orchard mcp` makes the same call again, with the same ID.

## Checks

- **No check reaches the next one.** Every try gets folders of its own, so a check builds from nothing each time. The code in it comes from an agent, and one that can leave something for the next check can decide its result. If nobody can say that everything a check started has ended, it has no result.
- **A stopped check is cancelled,** also if it passed at that very moment. The end of its output says how far it came and never makes a result. Accepting without it needs the same extra word as after a failure.

**The demo is the real thing with another agent.** `--demo` plays [the story](../../crates/host/demo/story.json) of Ridgeline, a made-up company, through the Host's own operations, in a folder of its own. Local programs stand in for GitHub, Jira and Slack. Its accounts have the names and plans of real tools, because "Stand-in" told the owner nothing (2026-12-25). Behind each is a [script](../../crates/host/demo/agents), and only the banner says so. The browser tests begin with [a part of the same story](../../crates/host/examples/prepare.rs) and one account "Stand-in".

## Where a test runs

**Linux runs every test, and a Mac only those that can differ there.** The owner decided this on 2026-12-26, because a second whole run on the Mac took 22 minutes and mostly repeated the first.

- **Of `main` both count,** the whole on Linux and the Mac's part. The owner's own Orchard and each demo come only from a commit that passed both. That need not be the newest one, because the Mac's part also runs at an older state of `main`. Before a merge only [a strict change](#one-change-at-a-time) of what starts an agent needs the Mac's part. Each result carries the name of what ran, so a part never counts as the whole.
- **The mark stands at the test,** because a list elsewhere is forgotten. [`on-a-mac.mjs`](../../scripts/on-a-mac.mjs) reads it. A test that would run nowhere without it fails the repository check. At first it stood mostly for whole files, and by 2026-12-29 a Mac repeated 879 tests, of which most only checked rules, pages and records. So now it belongs to one test, and what a Mac does in another way has at least two of them where there are two.
- **Two files of the scripts' tests are split: `check.test.mjs` and `merge.test.mjs`.** They start hundreds of programs of Node and Git to see what a script decides, and that is the same on both systems. They were the longest of a Mac's part: the step with the first took more than nine minutes on a busy one, and all tests of Rust less. A Mac plays those of them that reach what differs there: how a process and all it began are ended, what a program says while it still runs, the ports of the page's tests, a push, a merge and the way to GitHub with the Mac's own Git and disk, and all of `merge.mjs mac`, which plays on a Mac. They stay whole on Linux at every change of these scripts, or of one that they are made of. Each other file of the scripts' tests runs whole or not at all. Those that a Mac plays need seconds, or reach the disk, the lock or the processes in most of their tests.
- **The price:** a fault that only a Mac shows in a test without the mark is seen by the whole run on a Mac, once a night, and not before the merge. One in a test with the mark is seen when a Mac next runs its part of `main`.

## One change at a time

**Each change normally goes into `main` by itself, after a review and a green quick check, and the whole suite always runs on the newest `main`.** The owner decided this on 2026-12-28. Changes that build on each other may go in together only if separate merges would just repeat joins and checks, each part has its own review, the top pull request targets `main` and is read and tried as a whole, and the lower ones are closed with “Goes in with #…”. Before, finished pull requests were joined and checked whole together. One fault, or one test that failed by chance, held up all of them for hours. [First tasks](../first-tasks/README.md#merge-a-change) says how to use it.

- **`merge.mjs` decides by what is written down, never by a judgment.** It wants a green quick check and a review of exactly the last commit, and no conflict. It asks for nothing anew because `main` moved. So only a pull request that conflicts takes in `main`, and its review and [the Mac's part](#one-change-at-a-time) still count if that needed no hand. The commits have to prove it: each one since then merges `main`, and holds what Git makes of both by itself, to the last file. A Mac's no at any commit of the change counts until a later commit passed, whatever came between them. Else whoever repairs a remark of a review would lose it. Once somebody pushed over the branch, GitHub still names the commits that are gone. A no at one of them counts too, and then a yes counts only at the last commit. If GitHub does not name them all, only such a yes merges the change. Once a test failed on a Mac, that commit stays red, whatever a second run says or whoever stopped the first one, or a plain second try would turn chance into a yes. No change merges with a red one, also one that needs no Mac. A run that only broke, such as without room on the disk or without the network, is no result and may run again. Two changes that passed alone may also merge one after the other, and `main` gets a whole run and a Mac's part of its own.
- **The code of somebody who may not write here neither merges nor runs on somebody's own computer.** Everybody can open a pull request in a public repository, and `merge.mjs mac` ran what its number named, with all the rights of whoever typed it. So it asks GitHub for the origin and the author before it fetches anything, and of the environment it hands the checks only what a short list names, so no token and no agent that holds keys. That is no wall around the code: it still reaches the files of whoever runs it. Who may write here is trusted with that.
- **After an hour of a red `main` only a repair merges.** Until then the others go on, because most faults are found and repaired sooner. The repair has to contain the commit where the fault began, or its check says nothing about it.
- **A red Mac's part of `main` stops no merge by itself yet,** because nobody knows how often it fails by chance. `status` begins with it and names the tests. If one of them guards something, whoever keeps `main` lets nothing merge but its repair. The script does that itself once it can read [what a test guards](https://github.com/Zulbi-Labs/Orchard/issues/161).
- **Whoever made the change repairs its fault.** That agent gets the failed tests, their output and the proof. If it is not quick, the change is taken out of `main`, and the same agent brings it again with a new review and quick check. A separate fixer repairs only what no change made.
- **A change of the data, of who may do what, or of what starts an agent is strict.** It needs a strict review and every test that guards its area, also the slow ones and those inside of its files, however long that takes. If it can alter how an agent starts, a Mac has to run its part too. There a fault costs the most: lost data, or a yes that nobody gave.
- **[`strict.mjs`](../../scripts/strict.mjs) names the files that hold these rules,** and not all that can reach one, because then half of all changes were strict and nobody would read them more closely. Of 44 changes before that day 28 would have been, 14 of them because they changed the data, and three only because of scripts, which have no guards but their own tests. Comments do not count, and of the owner's desk and the page's buttons only the functions that decide do. Something new in `core` or the store that only reads does not count either until a rule uses it, or another changed file names it. What decides a merge or says that a check passed is one of these files, with the table itself.
- **The table can only be widened.** A line in the text of a pull request or in a review makes a change strict that the files do not, and no other line takes that back. Each reviewer has to answer whether a change alters what may start, who may do what or how data is kept. A file in `crates/` that is new or that nobody gave a place counts as all three. Only a short list there decides nothing, and a test refuses a file in it that has the words of a decision. The scripts, the artifact types and the extensions are listed the same way round, because four readings in a row found a file that decided and that nobody had named. Of the page's own files the table still names those that decide, and a test looks for the words of the others.
- **A "no" is never overlooked.** It holds until the same reader says "nothing open" of that commit or a later one. It counts wherever it stands in a comment, and a yes only in the first line. What somebody quotes counts as neither. Every other comment of somebody who may write stops the merge, because it may say no, and each list of words that say so had a gap. Whoever says nothing against the merge begins with "Answer".
- **The branch is `main`.** In the repository before this one every change went into `next`, and `main` waited for the owner's review of everything so far. Nothing is deployed from either, and only green checks count, so the owner decided for one branch. This repository begins with the last state of `next` there and with every single commit until then. The first whole run is the one on `main` here. Each merge keeps the commits of its change too, and none is a squash. [`trunk.mjs`](../../scripts/trunk.mjs) has the name.
- **Nobody can prove who read it.** All agents write to GitHub with one account, so a script cannot see that the reader is not the author.
- **Whoever takes a test of these areas away, or lets it ask for less, is strict too.** The scripts see that a test is gone or no longer runs. Whether one that is still there asks for less only a reviewer sees, who then writes the area into the review.
- **Each file of tests says in its first lines what it guards,** in one of the five words of [`guards.mjs`](../../scripts/guards.mjs) or with "Guards nothing". To take a word away is strict. The repository check refuses a file without such a line and a word it does not know. The marks only add to the table: a test that the table names counts, whatever its own line says. They do not choose what a strict check runs either. That would have made the check of a change of the data more than twice as long, and tests that GitHub's computers cannot try would have stopped such changes.
- **The number of the data has the name of its change behind it,** on the same line. So two changes that took the same number conflict in Git, and nobody has to remember it. The repository check refuses a changed schema with an old number.
- **Two run the whole of `main`: one computer of the owner and those of GitHub.** Each writes a status of its own at the commit, `Linux` and `Linux at GitHub`. `main` is red if either of them is, and only a later pass by the same one ends that. Each finds what the other cannot: a loaded computer brings out faults that quiet ones hide, and GitHub's are done sooner. So a pass of one beside a red of the other says nothing against that red. A run that was cut, or that lost a part, neither passes nor ends a red (2026-12-28).
- **The price:** two changes that are good alone can break `main` together, and it is red until somebody repairs that. A failure far from a change shows after its merge. Nobody uses a commit of `main` that did not pass everything.

## A test that failed once

**A test that failed in a whole check runs again, beside itself, once everything else has ended.** One of the page also runs once more with its whole file in one process, because the test before it can be the cause. Drew asked for this on 2026-12-27, after six joint checks in a row had failed, mostly from tests that were old or failed by chance. If one try fails, hangs or does not run, the failure is real, and the report says so first. If all pass, `main` is red by chance only, which stops no merge. The test gets an issue with its first error. [First tasks](../first-tasks/README.md#a-test-that-failed-once) says how to use it.

**Why this weakens no test.** Each test asks for what it asked for before, and its failure is never lost: it stands in the report and in an issue with two days to repair it. A test is repaired or designed anew. It is removed only if another one covers the same rule, and the text names that one.

- **What the tries cannot see:** a test that fails each time because of another file of tests that ran before it in the same process.
- **The tries are weaker than a busy check.** Many tests fail only under load, and the copies are all the load there is. So the report gives the load of both, and says if the tries had it easier.
- **A job of GitHub may read the issues and not write them.** That right would also let it close and change every issue. So `merge.mjs chance` writes them, with the sign-in of whoever calls it.

## The merge queue

GitHub may build two changes at once and merges one at a time. Its [queue](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/configuring-pull-request-merges/managing-a-merge-queue) keeps their order and rebuilds a later group if an earlier change drops out. Keep merge commits, one entry per merge and every entry required to pass (`ALLGREEN`). The keeper can ask `node scripts/merge.mjs queue <number>` twice, in order, once the first is in the queue. Track each group by commit, collect chance reports for each and read the queue again after a removal. Leave the second out until the first lands if it changes scripts, workflows or tool settings.

The required check `Orchard queue` asks for a review at admission. Before the tests and at the decision it reads every live entry up to this one, checks the reviews and heads and reconstructs each join from the two parents and Git's tree. At the decision, any missing prefix must have become exactly the new `main`. The last job can then answer immediately. GitHub holds a later green result until its turn. A new queue entry, another commit with the same tree or a gap in the chain cannot stand in for a parent. Each data number must agree with the SQL at every earlier use in the chain.

GitHub reads the workflow files from the joined commit. So we rely on who may write here and on the strict review of changes to those files and the tools they select. The keeper asks for that review from a copy of `main`. The plan and tests of the group run with read access. The jobs that judge their reports run the scripts and tool settings of the `main` pinned at review. The selector takes the union of the changes at each link back to that pinned base, including any that a later link undid. Repetitions compare the final tree with the same pinned base.

The group runs the selected Linux jobs beside the Mac's part when required. A broken run gets one more attempt with separate artifacts. If the first result was lost, the second attempt also reports a failure already recorded by a part of the first. A Mac failure stays red on the group. It also marks the branch once the parent is on `main`. While an earlier change can still drop out, its failure must not follow the later branch into a new group. At most three distinct named Linux failures may pass after twenty clean tries each at that commit, even for a guard. An open issue for the same test stops the merge. The keeper alone writes issues from the evidence left at the commit.

GitHub gives 56 places in all, including at most five Macs. [One group](../../scripts/places.mjs) can use 30 Linux places. Two groups share the same limit. At the observed peak of 19 Linux jobs each, five Macs leave 13 places. No whole try starts while both groups run. With four Mac jobs each at least three have to wait, up to a second wave of about twelve minutes at recent speeds. Waiting for a Mac does not spend the [job's forty minutes](https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-syntax#jobsjob_idtimeout-minutes). It does count towards the queue's 180 minutes for a result.

The scripts of the base name the division at review, so a group introducing a new division still uses the one its result job understands. The plan records that choice. The queue keeps `group` with nine page jobs and Contracts on its own. Whole tries use `pages-10` with Contracts in the small job. They used to divide the page among at most three jobs, which ran out of their 45 minutes. Ten shares still use at most four computers at a time. Both divisions have 30 Linux jobs after counting the two matrices together. A later change can select another division only after the judge on the base can read both. Host and Rust start after the build. The page tests start beside it. Tests that rely on a single Playwright worker stay together on each screen. The long demos go to different computers first, since two demos cannot run at once on one. The last job checks every name and number of copies against the list for each step.

Each push to `main` gets its own full check, even when GitHub advances it to the exact commit the queue tested. Only that check can write the full result. Keep the failure on the commit that first showed it. The same one-hour repair rule and chance records apply.

### Selecting jobs and rolling back

[The selector](../../scripts/github/affected.mjs) keeps whole jobs, including all Rust and Host shares for a Rust change. The Rust sources of the web contract also bring every screen. A deletion, a changed mode, an unknown input, a configuration change or a strict area keeps the full suite. A draft from this repository gets the same selection against its merge base. A skipped required job, a changed selection or a missing report cannot pass. When a branch leaves without landing, GitHub must rebuild the remaining group.

Set the Actions repository variable `ORCHARD_FULL` to `yes` to run every job and repeat every change on new PR checks and groups. Start fresh groups after a switch. Remove the variable to restore selection. Keep the review, Mac and main checks in both modes.

In full mode [the observer](../../scripts/github/shadow.mjs) writes a `SHADOW` JSON line and job summary after the decision. Save one JSON object per group and run `mise exec -- node scripts/github/shadow.mjs <report.json> …` after merging. It compares failures, retries, runner minutes and median time from group creation to merge. Saved runner minutes sum the omitted jobs. Estimated elapsed savings assume unchanged start times. Missing evidence gives no estimate.

### Information outside the queue

GitHub can keep the test merge of a pull request across changes to `main`. A label then starts older workflows. Before requesting admission, the keeper’s script checks that the test merge has the workflows that Git would give the current change and base, including changes to the workflows themselves.

A [whole try](../../.github/workflows/whole.yml) makes an unpublished merge while a change waits. The command and workflow check the request. Each job uses the pinned parents, Git’s merge tree and the same commit metadata, and verifies the commit ID before running the change. Two concurrency groups bound the work even if two builders see the same free place. Only one of those groups can take Macs. The report job reads the artifacts with the scripts of `main` and has no write permission. The queue always makes its own decision on its own commit.

The optional [user timer](../../scripts/orchard-nightly.timer) checks the latest `main` on Linux independently. It uses a fresh worktree in a dedicated clone, the heavy lock and the lane. An active pause file or the end of the window stops it. Only a failed run opens or renews one issue. The log stays local. No result of this timer goes to a commit.

To set it up, prepare a trusted clone at `~/.local/share/orchard-nightly` with the usual tools and signed-in GitHub CLI. Put the tool `PATH` and an absolute `ORCHARD_PAUSE_FILE` in `~/.config/orchard/nightly`. Install the matching [service](../../scripts/orchard-nightly.service) and timer as user units. The timer uses the local clock. Only enable the timer on one computer.

## A quick check on a branch

**A branch gets the tests that are likeliest to fail, and `main` gets all of them after the merge.** Drew asked for this on 2026-12-27. Until then a branch ran everything that its change could reach, which took 10 to 41 minutes that day, and the check of the joined changes ran it all again.

- **A test against a real Host plays if it expects words that a branch altered.** It stands near no file of the page. So a change of the page passed its check on 2026-12-28 with 4778 tests, and one of the 22 files that nobody had played turned `main` red. The check takes the texts of each line that went or changed on the page or in its tests, and plays every file in `web/tests/host` that expects one of them, or a longer part of one. For that change it names 4 files, that one among them. Of the 60 merges before that evening which changed the page 35 get none, nine of ten at most 14, and the largest 19. It does not see a text that begins with a small letter, nor a test that breaks without any words, such as by another order of things. The price: such a check of only the page now builds a Host too. If it is not divided and has its limit of ten minutes, these files come before the guards of the page, because they are likelier to fail, and can take their time. It then says so with `NO TIME`. The checks of pull requests at GitHub have no such limit.
- **A branch always gets the tests that guard what it touches,** however unlikely they are to fail. What nobody knows gets every guard. Six programs of guards take five to eight minutes of work each. Only a strict change of their area gets those, and the quick check says so.
- **It ends after some ten minutes,** also with a change that touches much. On 2026-12-28 five of eight took 17 to 39, one of them 28 for repeats alone. So the rest runs only as far as the time goes, by what each test took on that computer. What the change itself touched runs in any case, also if that takes longer, because a check without it would say too little about the change.
- **It never says "passed" of something that did not run.** It names what found no time, with counts, and how many new tests it repeated.
- **Of the last ten faults** that a check found by that day, this one would surely find seven where they came from, and two more if Cargo builds quickly. Only the whole suite would have found the tenth.
- **The price:** a failure of a test far from the change is found only after the merge. The report then says whether it is real, and which test it was.

**New and altered tests repeat, and no longer the whole file they stand in.** A joint check on 2026-12-27 ran 339 page tests ten times for that, in 21 of its 36 minutes. The branch repeats what it brings, as far as its time goes, and names the rest. New tests come first and those that only use something changed last, because the first are likeliest to fail now and then.

## One check at a time

**On Linux one whole check runs at a time, and builders share what it leaves.** A whole check took 22 to 27 minutes there, and agents that built beside it made tests come too late (2026-12-26). [First tasks](../first-tasks/README.md#the-lane) says how to use it.

- **A fixed part of the processors stays free.** With only a higher weight for the check, builders had nothing left while it ran.
- **A newer check of the same branch replaces the older one,** and that is neither a pass nor a failure.
- **The kernel holds the lock and systemd knows what belongs to a check.** So one that is killed leaves neither behind, and the lane never stops anything by its name.
- **The page tests against a real Host belong to no side.** They came after the Rust tests, because both sides took about as long that way (1474 and 1443 s, 2026-12-28). Each time one side got faster, its processors would have stood idle at the end. Now the side that is free first takes them, once Cargo's build has ended. If that failed, they still run and build their Host themselves, so that one test that does not compile hides no other failure.
- **The page is built once before both sides start,** because a Host reads the built page while it starts, and a second build empties that folder.
- **The price:** the page tests and the Rust tests run at the same time, so a check needs a computer with 16 processors to be fast. With 10 processors the whole took 34 minutes and not 21, because there one side waits for the other.

## GitHub starts the checks

**A push starts its check, and an agent wakes only for the result.** Agents that started checks and waited for them cost a lot of usage (2026-12). The owner agreed to a runner of GitHub on a computer of theirs. [First tasks](../first-tasks/README.md#github-starts-the-checks) says how to use it.

- **Only what somebody pushed to this repository runs there,** as the owner's user. So whoever may push can run anything on that computer, as every agent there already can. Today that is only the owner.
- **It is no sandbox.** What runs there can read what the owner can read, also their sign-ins, like a check that an agent starts there. Hiding those needs a user namespace, and then a check no longer sees the computer as Orchard does: a test of what the owner may start at once failed (2026-12-27). A second user or a virtual machine would be a wall, and needs root.
- **[`before-job.sh`](../../scripts/github/before-job.sh) looks before any code of the repository is fetched or run.** Without the list below, it refuses a public repository, a fork, another repository, another event and a full disk, and also when it cannot tell. If the repository is public, the runner stops for good. Of a workflow that names actions from elsewhere, GitHub's runner has downloaded those by then, and started none. A copy of it stands beside the runner, so no branch changes it by itself.
- **A public repository runs something there only through people on a list, and that list is on the runner itself.** The owner wants to open the repository (2026-12-28). `runner.sh let <login>...` writes the list on each computer. While there is none, a public repository stops the runner as before, so nothing opens by accident. With one, a job runs only for a push of `main`, and for a pull request from a branch of this very repository only while that is private. Whoever caused it has to be on the list, and whoever started it again too. Anything else is refused, also what nobody can read. While the repository is public, a second refusal of who or what started a job stops the runner until a person looked. Each computer counts for itself, and only `runner.sh let` begins the count again.
  - **Whoever may write to this repository may use the owner's computers.** The list does not change that: GitHub can start a single job again with a debugger, which gives a shell on the computer before `before-job.sh` looks (runner 2.339.1). In the organization, its base permission and each person's role say who may write, and an owner of the organization always may. Today the owner is its only member (2026-12-29). So somebody else belongs there only if the owner would also let them sit at these computers.
  - **GitHub advises against an own runner for a public repository,** because a pull request from a fork can bring a workflow of its own. The list refuses that one, but there is no second wall behind it. So the owner also lets only people who work here open pull requests, and sets "Require approval for all external contributors" for workflows from forks.
  - **The price:** anybody whose changed workflow reaches a runner twice stops the checks on that computer until somebody looked. By GitHub's documentation, such a workflow can also cancel a check without reaching a runner, if it names the same group. Both need an approval first where the setting above is. Somebody who works here does that too, with an ordinary branch whose workflow asks for these computers.
  - **Once the repository is public, no pull request runs on the owner's computers,** also none of the owner. GitHub's own computers shall check them (old-778), and that has to work before the opening. Without it nobody checks a pull request, and the second one stops the runner. Before that, `runner.sh install` also has to bring this version to each computer, and only then `runner.sh let` the list, because the version before it let pull requests of people on the list run in public too. A pull request can wait, or start again, from before the opening, and what GitHub says about it then is old. So `before-job.sh` also asks GitHub without signing in, and refuses if the answer is not that the repository is private. Such an old one is not counted, because it can come without anybody trying something. Whoever starts one again may write to this repository in any case.
  - **With the repository, every log of its checks becomes public,** the old ones too. GitHub's runner writes the name of the computer into each.
  - An unchanged workflow never brings a fork to these computers. It gets one of GitHub's, which only says that nothing is checked.
- **Whatever ends the look without a yes also ends the process that would run the steps,** because GitHub runs a step with `if: always()` even after the look failed. In its first version a command that failed inside of the look could end it before that. A review found it, and nobody had used it. Only if the look itself is killed, for example because memory ran out, does such a step still run.
- **[The workflow](../../.github/workflows/check.yml) reads the contents and the issues, and writes statuses and checks,** and nothing else. It has no secret and no action from elsewhere. The name of a branch is only ever one argument of a program. The lane takes the job's token out of the environment of the check.
- **The status `Linux` at the commit is what counts:** success, failure, or error for no result. GitHub counts a job that was skipped as good, so none is skipped, and a draft that nobody checked gets a status that stays open. Its job ends green even so, because a job can neither end as neutral nor cancel itself without the right to do that to every run. Somebody took that mark for a pass on 2026-12-28. So `merge.mjs` goes only by a status that names a check that ran. No status is required at GitHub, whose plan here has no such rule. A job that was refused, cancelled in the line or cut with the runner cannot write one. Then the job is failed or cancelled, and the status stays open or as an earlier check of the same commit left it.
- **It checks the commit that was pushed,** compared with where that left `main`, and not GitHub's own merge of both.
- **A second runner is in a virtual machine of its own** on the owner's server (2026-12-27), with a user who is no administrator and no sign-in to anything. [`runner.sh`](../../scripts/github/runner.sh) says how to give it a token. Both have the label `orchard-quick`, so whichever is free takes the next pull request, and one can be stopped while the other goes on. One of them also has `orchard-whole`, for `main`, and `runner.sh whole <computer>` moves that. Nothing else depends on which one it is. GitHub gives a runner one job at a time, and each computer has its own lane, so there is never more than one check on one. Pushes of the same branch still stop each other, on whatever computer they are.
- **The runner renews itself,** because GitHub gives an old one no more work. Only its first version was compared with a sum written down here.

**To stop it:** `systemctl --user disable --now orchard-checks`. That also ends a check that runs. To go on: `systemctl --user enable --now orchard-checks`. If the computer loses power during a check, GitHub gives the runner no work until it takes that job for lost, which took about ten minutes. **To remove it:** `scripts/github/runner.sh remove`, which also signs it off at GitHub. If the computer is gone, remove it in the repository's settings under Actions, Runners.

## GitHub's own computers check pull requests

**Once the repository is public, every pull request is checked on computers that GitHub throws away afterwards, and the owner's check only what is in `main`.** The owner decided this on 2026-12-28. Then a stranger's code never reaches a computer of theirs, and GitHub takes no money for it. [`github.yml`](../../.github/workflows/github.yml) has the jobs, and [`parts.mjs`](../../scripts/github/parts.mjs) decides what runs and how it ended.

- **One place switches it on:** the condition of the job `plan` asks whether the repository is private. While it is, GitHub skips every job there, and `check.yml` checks pull requests on the owner's computers. Afterwards it is the other way round. A test plays both and wants exactly one of them each time.
- **A check is divided into parts that run at once,** because such a computer has only 4 processors, and 2 in a private repository. Each part makes the same choice as the whole check and runs its share, by [how long each test takes](../../scripts/weights.json). Cargo builds once, and the others run what it built. The build and the longest part after it say how long a check takes.
- **Only the last job, `Result`, says that a check passed,** and it goes by the plan and not by the marks of the jobs. Each part puts down its commit, all the tests that it knows and those that it ran. A part that is missing, was cut, ran another commit or compared with another state of `main` is no result, and neither is a test that no part ran. GitHub itself counts a skipped job as good. The words of the status `Linux` come from the same function as on the owner's computers, so `merge.mjs` reads both alike.
- **A check that is started again starts whole.** GitHub keeps what an earlier attempt of the same run left, so a part that was good the first time and one that was good the second time could make a green of two reds. `Result` therefore reads only its own attempt. Whoever starts single jobs again gets no result.
- **A test that such a computer cannot do never counts as run.** It passes and only says "Not tried", and then the status does not say "all of start", for example, so `merge.mjs` refuses a strict change of that. Whatever a script skipped is named with its reason among what was left out. One test of [`light`](../../scripts/light) is always there, because it needs 16 processors. So only the whole suite of `main` finds a fault in that.
- **[`ready.sh`](../../scripts/github/ready.sh) switches off Ubuntu's limit for namespaces,** which the sandbox tests need. It refuses any computer that stays. The narrower way of [the guide](../start-on-linux.md#one-sandbox-inside-another) was not enough for the tests that play a network (2026-12-28).
- **Only these computers play Orchard as a service,** because its tests make units of whoever runs them, and here nobody owns the systemd. They have a part of their own, and only that one gets a systemd, so that no other test finds more here than on a computer without one. If it is missing, the part is red and says why. The whole of `main` always has it, and a pull request if it touches these tests, `docs/orchard.service`, the guard beside a worker or what else guards the data. A computer has to be one of GitHub's to begin that part. Any other names it among what it left out, and does not say that all that guards the data ran. So if the repository is private again and the owner's computers check pull requests, no strict change of the data merges by its quick check until somebody decides who plays these tests then.
- **The newest `main` gets its whole run there too,** beside the one on the owner's computer, which goes on. It runs through the same parts and the same last job. Many passes at once found three faults of tests in an hour, and one after the other would have shown one in half an hour (2026-12-28).
  - **Pull requests go first,** because GitHub gives its 56 places in the order of asking and knows no order of its own. So a whole run waits up to ten minutes while a check of a pull request finds no computer, and then takes at most 8 places. One runs at a time, and of those that wait only the newest stays.
  - **The price:** if two pull requests are checked while it runs, some of their jobs wait for it.
  - **What failed is tried again in the part where it failed,** as on the owner's computer. The last job counts those of all parts together, because more than three by chance are real. If a part is missing, nothing is red by chance only.
  - **It says less than its name in two places,** and names both among what it left out: Safari's engine does not start there, and one test of `light` needs 16 processors.
- **Each job loads its tools anew, and what does not need each other at once.** It took a sixth of the time of all jobs, 56 s for each one with the room (2026-12-29). A cache would save little more: a third of the time went to deleting files on a computer with 85 GB free, and most of the rest to waiting for one download after the other. At once it takes 13 to 21 s, and nothing has to be guarded.
- **Two actions of GitHub's own, each by its full commit,** hand files from one job to the next, because nothing else can. All else are commands. The owner's computers still use no action.
- **Only a protected push to `main` can leave Rust compiler state for another Linux Build.** In [the trial](https://github.com/Zulbi-Labs/Orchard/actions/runs/53234579716/attempts/2) a store edit took 151 s including restore instead of 426 s. The [cache](../../scripts/github/cache.mjs) uses a one-day artifact so that GitHub supplies both the producer and the digest before unpacking. This transfer has its own cost. The shared Actions cache stays off. A dispatch on `main` can run branch code, so a branch name alone would trust too much.
- A push builds from scratch. After handing on the programs it removes every workspace package and keeps dependencies and rustc incremental state. Cargo must invoke rustc again even for a backdated edit. No page, test report or list of programs carries over. Pull requests and groups can only read from a successful push in both histories, matching the attempt, compiler, image, flags, lockfile, manifests and build instructions. A missing or damaged archive or a failed cached Rust build gets a clean build. Releases never participate. Set the repository variable `ORCHARD_CACHE` to `off` to stop both reading and saving.
- **What a stranger can reach:** a computer that is thrown away, and the right to read what is public. A fork's jobs get no secret and no right to write, whatever its workflow asks for, and no comment starts anything. Our workflows skip the suite for a fork. `merge.mjs` cannot merge it. Somebody who may write here reads the change and pushes it to a branch of this repository.
- **Whoever may write here can still write any status,** with a changed workflow or without one. That was so before, and a strict review reads each change of a workflow.
- **The price:** the same tests on smaller computers, and at first 20 jobs at once for all pull requests together. The first three public checks had up to 11 at once and waited for each other, the last job up to 158 s (2026-12-28). So the parts of Rust, of the pages and of the tests with a real Host are at most 10 for one check. The short jobs beside them, such as the lint, can still make two checks wait a little, and more than two wait again.

## GitHub's Macs play the Mac's part

**`merge.mjs mac <number> --at-github` lets GitHub's own Macs play the Mac's part of a change, and it counts as one from the owner's Mac does.** The owner wanted the checks off their Mac (2026-12-29): one change after the other took 12 minutes each there, six waited, and the small jobs of 15 agents stood still meanwhile. The owner's Mac stays as the second way, for a failure that somebody has to look at there and for a day on which GitHub has no Mac. [`mac.yml`](../../.github/workflows/mac.yml) has the jobs, and [`mac.mjs`](../../scripts/github/mac.mjs) what they play and how it ended.

- **Five Macs share a change.** Three play Rust tests. Lint has its own computer so that it and the scripts can start together. The fifth Mac runs the scripts and page tests.
- **Each Mac for Rust builds by itself.** That takes about 5 minutes on every one of them. If one built for all, the others would wait that long and then load what it built. So their lists of tests can come in different orders, and [`rust-tests.mjs`](../../scripts/rust-tests.mjs) writes them down in one. A new computer has timed no test, so it begins with those that [`weights.json`](../../scripts/weights.json) calls long.
- **Whoever keeps `main` starts it, for one commit.** It is a command and no label, because a label can be set on a draft and says nothing about which commit it means. The command first asks what it asks before the owner's Mac plays: who wrote the change, where it comes from, and whether this commit is red already. It starts nothing for a commit that already plays.
- **Only the last job writes the status `Mac`,** and only to the commit that all parts say they ran. That job has the one right to write, runs the scripts of `main`, and never fetches the commit. A part that is missing, was cut or ran something else is no result, as in [a check of a pull request](#githubs-own-computers-check-pull-requests). A red one names its tests.
- **`merge.mjs` does not believe the status alone.** A changed workflow in a branch can write any status in GitHub's name. So of those that GitHub's name stands at, a yes counts only if GitHub says that the run behind it was `mac.yml` as `main` had it, was started by hand for exactly this commit, and ended well as a whole with the job that joins. A run of a tag that is called `main` would look the same, but it leaves out all jobs. A no counts whoever wrote it. An account that may write here can still write a yes by itself, as on the owner's Mac.
- **Both can be told apart:** what GitHub's Macs say has the words "on GitHub's Macs". One rule in [`macs-part.mjs`](../../scripts/macs-part.mjs) says of both how they ended, and one red of either counts more than any green.
- **A red one must not get lost on the way,** because "no result" may play again until it is green. A Mac writes down at once which test failed first, and that counts if the Mac ends before its part does. Of a test of a script it knows that only once its step has ended. If GitHub loses the whole computer, nothing of it is kept. If GitHub does not take the status, the last job tries it again for a minute and a half, and then the next step writes the same result. Only if GitHub takes nothing at all the status goes on saying that it runs, and the red stands only in the log. `merge.mjs` reads the statuses of the last commit twice, and a red in either answer counts. **A full disk stays "no result",** also beside a test that failed on that Mac if the test speaks of the disk, because nobody knows then what else it broke.
- **An attempt that is started again reads only its own parts.** So whoever starts only the failed jobs again gets no result, and whoever starts all gets one that a red before it still outweighs.
- **At most five play at once,** for everybody, and the rest waits at GitHub in the order of asking. [A try](#a-try-at-github-is-no-check) counts them among GitHub's places.
- **System Integrity Protection is off on these Macs.** Then macOS shows everybody the environment of its own programs too. Four tests of [what hides from the guard](../../crates/runner/tests/process/hidden.rs) count on it showing nothing. There they start these programs without an environment, so nothing is to be seen either, and ask for the same as before. That macOS itself hides them only an owner's Mac proves. So they say "Not tried", the status counts them with "Not tried there", and the log names them. [`mac.mjs`](../../scripts/github/mac.mjs) has their names and this one reason. Any other test that says "Not tried" there leaves no result until somebody has decided about it, or a pass would say more and more without having played it. The owner's Mac plays it meanwhile. Whoever keeps `main` plays the Mac's part on an owner's Mac if a change touches that. No script asks for it, because a list of such files would be one more to forget.
- **The price:** these Macs have 3 processors, load all tools and build everything each time, so one change takes a little longer there than on the owner's Mac. A change that needs Macs can use all five at once.

## A try at GitHub is no check

**A builder can play single tests on a computer of GitHub. A try gives no permission to merge.** The lead asked for this on 2026-12-28, when about 25 jobs of builders waited for six places while GitHub had free ones between two checks. [`try.mjs`](../../scripts/try.mjs) starts it and [`try.yml`](../../.github/workflows/try.yml) runs it.

- **Only extra copies can count.** With `--times 20`, the [review job](../../scripts/github/repetitions.mjs) looks at up to six matching runs among the latest hundred dispatches. It also checks up to three successful pull request runs with the same head and reviewed base. Only the joined result of a complete check can supply credits from a pull request. It needs a successful first attempt on the reviewed `main`, the exact branch head, the same entire Git tree as the group, and one complete report. Each Rust program and case or Playwright file, title and screen must have twenty passes without a failure, skip, retry or untried case. A missing report, mixed page commands or changed tools leave repeats in place. The full suite still runs each case and the join checks the ordinary result before accepting any missing copies. A failure there still needs its own twenty replays.
- **The mark belongs to main.** It writes no status and no comment. GitHub gives its job a mark at the commit of `main` that the workflow came from, and nobody can prevent that. So the job is called "Try, which is no check", and its mark is green whenever the try came to an end, also if a test failed. Otherwise a builder's red test would stand at `main`. The run summary and the local command say how the tests went under “Try (no check)”. The command exits with 1 if a test failed.
- **Only the scripts of `main` read what somebody asks for.** All else comes from the branch, as in a check: the tests, the build, and the `mise.toml` that chooses the tools. The order may name files of tests, plain names, how often and which project. The script looks at it before it sends it, and once more where it runs, because whoever may write here can send something else. It stands in no line for a shell, but `pnpm` hands the names of a page's tests to one, in quotes. So the list of letters that a name may have stays short.
- **It has the least rights:** it may read what is public, and GitHub lets only somebody start it who may write. No test gets its token. The step that gets the tools has it, and reads the branch's `mise.toml`, but it opens nothing that is not public. The job may use no store of GitHub (`cache-mode: none`), because it runs for `main` and could else write there what a later run of `main` reads.
- **A check goes first.** With the queue empty, four singles and two whole tries of three Linux jobs each used only ten computers. Now [the workflow](../../.github/workflows/try.yml) has 16 places for singles. Each of the two whole tries can play four parts beside the build and six more after it. These limits let a whole try start its page tests early and leave room for one group and five Macs beside both whole tries. Singles and whole tries count each other before starting. A group reserves its space even before it lists its jobs.
- **When a group arrives, several tries can give way at once.** For each Linux job still queued after 20 seconds, release a place, starting with the youngest singles. If that is too few, stop whole tries, youngest first. A place just released counts for half a minute while GitHub assigns it. Any script watching a try can do this, even if the script that started the youngest has gone. Singles ask for a place again. A cancelled whole try ends without a result because a new request might join different commits. Giving up Linux cannot free a Mac. The optional Mac jobs still yield to the queue themselves.
- **The whole of `main` is no check that needs room.** It plays four jobs of a kind at once and holds the others back, so a job of it that is "queued" lacks no computer, and a second run that waits for the first one has none. Only the computers that it has count. When tries still waited for what it held back, they waited as long as it played, beside about 12 free computers, and ones that played were stopped (2026-12-29). It can take up to seven more after its plan, so a check may need places back from tries. If `main` itself finds no computer, no try goes for it.
- **How often there was no room is counted,** because the owner can only decide about more computers with a number. Each try writes down on its own computer whether it waited because running checks may have wanted all of GitHub's, whether there was really none left, and how long it waited. `try.mjs --waits` sums it up. A computer knows only its own tries.
- **A try asks GitHub little, and leaves 500 questions for whoever merges.** All agents on all computers share 5,000 in an hour. On 2026-12-29 they were used up, and for ten minutes nobody could read a result, set a label or merge. So one script of each computer asks for a place, and the others wait behind it. On each computer, singles and whole tries waiting for their end share one list of runs every half minute and one list of jobs per active check every minute. They take turns reading the cache so that even when they wake together only one asks and confirms a shortage. Whoever starts or stops something, or says how it ended, asks GitHub anew. An answer that did not change costs nothing, because [the script](../../scripts/github/asks.mjs) says which one it knows. If the questions would not last until there are new ones, it looks up to four times less often, and at 500 it asks nothing before then. How many are left it reads from the header of each answer. `gh api rate_limit` is no help: it said 1 of 5,000 while GitHub refused everything after 5,000 of 5,000. [`wait.mjs`](../../scripts/wait.mjs) waits in the same way for a check or a run, for whoever has no T3 Code to watch it. The price: with few questions left somebody hears later how their try ended, and a check that waits gets the computer of a try later, possibly only when the try ends if the scripts have to wait for a new hour.
- **Nothing is kept from one try for the next.** With the crates of others at hand a build took 80 seconds and not 129 (2026-12-28), so of a try of four minutes that saves less than one. A try runs beside `main` at GitHub, and whatever it keeps there `main` can read. So a branch's code could put something there for `main`.
- **The price:** each try gets its tools and builds from nothing, and it says nothing about a Mac or a computer with many processors.

## Left open

- Checks have no network. On a Mac a test that opens a port needs [the owner's choice for that check](011-changing-checks.md#this-computers-own-network). A project's checks should be separate commands, so that one that cannot run here hides no other.
- Downloads that a check needs are put into `prepared/<project ID>` in the data folder by hand, laid out like `~/.cache`. [First tasks](../first-tasks/README.md) shows how.
- No test has a slow repository.
- If a Lead was running when the Host died, the owner has its questions after the next start.
