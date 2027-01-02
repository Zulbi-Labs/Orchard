# What a task waits for, format 1

**One step of a task waits for one point of another task,** never a task for a task. The two can be in different projects. The reasons are in [decision 009](../../docs/decisions/009-waiting.md). The owner sets waits with the taps below. The Lead sends them only for new tasks, in [its list](../proposal/README.md).

| Step that waits | |
|---|---|
| `designing` | Writing the design and approving it |
| `phase` | One phase of the workflow, by its name |
| `merging` | Merging the accepted result |

| Point, in this order | Who can say so |
|---|---|
| `design_approved` | Orchard |
| `accepted`: every phase has an accepted result, or [the owner left it out](../../docs/decisions/012-who-decides.md#going-on-without-a-phase) | Orchard |
| `merged` | The project's repository or the owner |
| `flag_some`, `flag_everyone` | The owner |
| `done`: merged, and on for everyone if there is a flag. This wait ends there. The task itself is done only when each flag that the design takes out is also [gone or kept](../rollout/README.md#the-end-of-a-flag). | Worked out from the others |

A point is reached only if every point before it is reached too. A wait counts for its step and for every step after it.

## The plan of a task

The [plan](plan.schema.json) with an [example](example.json) is the whole list of a task. `{ "on": "migrate", "why": "…" }` alone means that the first phase waits until `migrate` is merged. `flag` names the feature flag behind which the change ships.

- A stricter list counts at once.
- A looser one, or another flag, needs the owner. Before the owner approved the plan for the first time, the Lead may rewrite its own waits and its own flag, but never what the owner set.
- Refused as a whole: a circle, a wait for itself or for something that does not exist, a wait that another one covers, a flag point of a task without a flag, and taking away a flag that another task waits for.

## Who said that a point is reached

Each word about a point outside Orchard is kept with its source, its number, the accepted result and the flag's name. A word about another result or another flag counts for nothing.

1. Only the newest word of each source counts.
2. A no holds, unless the owner said yes after it.
3. A yes counts only while its source can still be read. An old no goes on counting.
4. If nobody who can be read says yes, the point is **unknown**, and a step waits for it just the same.
5. If one of the points before it has a no, that counts before one that is unknown.

**The number says when the answer changed, not when it was read.** Otherwise the next look at an unchanged no would undo what the owner said about it. Only the owner's words get a new number each time.

**The owner's yes is a yes to every point before it,** and their no takes every later point with it. Before the tap, the page shows each point that it sets and each no that it overrules.

**A program is no source yet.** The data has a place for one, `connector`, and nothing writes it. An [artifact type](../artifact/README.md) that reads a flag does not move a wait. If it ever does, it adds a source and changes no rule.

**A merge brings its code only to a step that starts from the base branch,** which is the first phase of a task. A later phase starts from the accepted work before it, and Continue from its last save. So the Host asks git whether that commit contains each accepted commit that the task waited for. If one is missing, or nobody can tell, as after a squash, `startsWithout` names it, nothing starts by itself (`asksFirst`), and the owner can start it all the same. If the merge is clearly missing, they are asked at every phase, otherwise once. Orchard does not bring the merge in.

## News

When a point is reached, the news says what that frees. When one is undone, it says what waits again and what goes on, because it has begun.

> “Open older data” is merged. That frees Implement of “Update now”.

A point **stands** if somebody said yes to it and nobody a no that counts, also while they cannot be read. So a source that fails, and a restart, say nothing. For that the store remembers for each task the furthest point that was announced, whether its step was last called free, and since when it is done. All three belong to its result and its flag, and begin anew when one of them changes.

- The owner reads all of it at `GET /api/news`. A Lead gets what names a task of its project with `take_messages`, at most 30 at once. News never starts a Lead.
- Dropping a task is news for whoever waits for it in vain.
- A dropped task is not done. If its merge is confirmed later, that frees others, and the task stays dropped.

## The taps that a page needs

Each carries what was on screen, as in [decision 005](../../docs/decisions/005-join.md). If any of it differs, nothing happens.

| Tap | Compared | The owner's own words and choices |
|---|---|---|
| `POST /api/projects/:id/initiatives` | | `name`, and `goal` `reachedWhen` `wantedBy`, which can be empty. The page guesses the name from the words. A message to the Lead can make one too, as `newInitiative` with the same fields: both or neither. |
| `POST /api/initiatives/:id` | `version` | `name` `goal` `reachedWhen` `wantedBy` |
| `POST /api/initiatives/:id/complete` | `version` `results` `open` `unchecked` `waitedForBy` | |
| `POST /api/initiatives/:id/reopen` | `version` | |
| `POST /api/tasks/:id/initiative` | `was` | `initiativeId` |
| `POST /api/tasks/:id/waits` | `version` | `flag` `waits` |
| `POST /api/tasks/:id/waits/looser`, not there yet | `version` `proposal` | `decision` |
| `POST /api/tasks/:id/points` | `resultId` `flag` `newest` | `point` `reached` `note` |
| `POST /api/tasks/:id/read-again`, not there yet | `revision` `designs` | `note` |
| `POST /api/tasks/:id/drop` | `publication` `resultId` `stops` `waitedForBy` | `note` |
| `POST /api/tasks/:id/take-up` | `publication` `resultId` `opens` | |
| `POST /api/tasks/:id/let-rules-act` | `tasks` | also at `/api/initiatives/:id/let-rules-act`, see [003](../../docs/decisions/003-dispatch.md#work-that-comes-back) |

`open` holds the whole state of each open task, so the page asks again if 10% became 50%. `unchecked` lists what is done and cannot be read now. `newest` is the highest number on screen. `stops` are the workers that the tap stops, and `opens` is a completed initiative that it opens again, also when a phase is reopened. Approving a design and starting also compare `plan`, the version of the flag and the waits. A later change of it [ends a start by itself](../../docs/decisions/003-dispatch.md#what-the-owner-approved-beforehand).

## Checks

[refused.json](refused.json) lists changes that make the example invalid. [cases.json](cases.json) holds the rules above as cases. The [rules in Rust](../../crates/core/src/cases.rs) are tested against them, and [a journey](../../journeys/wait-for-others.rs) plays those about news on real tasks, with a restart before each event.
