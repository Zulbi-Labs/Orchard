# The Lead's list of new tasks, format 1

A running Lead proposes a list with `propose_tasks`. The owner accepts exactly the list on screen with one tap, without the tasks that they leave out, or declines it. **Until the tap no task exists and nothing starts.** Format 1 only adds tasks: a change to one that exists is refused. The reasons are in decisions [009](../../docs/decisions/009-waiting.md#next-a-plan-change) and [012](../../docs/decisions/012-who-decides.md).

## What the Lead sends

[The list](tasks.schema.json), with an [example](example.json) of two tasks. [refused.json](refused.json) has changes that make it invalid.

| Field | Meaning |
|---|---|
| `message` | The owner's message that the list is for, by its `n` in `take_messages`. A run that read what the owner wrote has to name one, also one that an earlier run answered. |
| `askMe` | Optional. Up to two entries, each naming a `step` and up to two `actions` to keep for a person on this task. For example, `[{"step":"Implement","actions":["answer","merge"]}]` keeps replies and merges with the owner. This cannot grant an action or change a review. |
| `fingerprint` | When `read_plan` gives one with the workflow, send it unchanged. If the copy changed, read the plan again and send a new list. |
| `key`, `onNew` | A name inside this list, so that one new task can wait for another |
| `design.accept` | `true` for a small task: the tap approves this design too. `false`: it stays a draft and is approved later. |
| `design.draft` | In place of `design.text`: the number of a [draft of a connected tool](../reader/README.md) that the owner gave the Lead. The design is then exactly that text, which the Host fills in. |
| `brief` | `text` or `draft` and `accept`, instead of `design`, exactly if [an agent designs](../../docs/decisions/022-design-phase.md) in the workflow. With `accept: true` the tap lets that agent begin. It approves no design, and `starts` can name only phases that design. `false` is only for a `draft`, or for a task that still waits for another one. |
| `design.optional` | For each phase or step that the workflow marks as [optional](../../docs/decisions/003-dispatch.md#optional-phases-and-steps): whether the design wants it, and why. It only recommends. |
| `starts` | What the Lead suggests: these phases start by themselves on this account. Only together with `accept: true`. Without it the owner can still let the task start, see below. |
| `waits`, `flag` | As in [waits](../waits/README.md). Always include `waits`. Send `"waits": []` if the task is independent. |
| `priority` | `urgent`, `high`, `normal` or `low`, only if the owner said how important the task is. Without it, the task has that of its initiative or project. The page shows it beside the title, and the tap accepts it with the list. |
| `thread` | The [thread that the task comes from](../../docs/decisions/017-threads.md#turning-it-into-a-task), by the `threadId` that `take_messages` gave |

The Host refuses the whole list, and says which line and why, if

- it does not say which message it is for, or no Lead of the project has read that one,
- something it names does not exist, was dropped, or is not open to this project or this run, such as a draft that the owner gave to no Lead of it, or one without a design,
- the waits break a rule of [waits](../waits/README.md), for example with a circle,
- a Small change asks to approve a tool’s draft or asks for approval without a written Outcome, Approach, Scope or Acceptance check. Ask what is missing or offer Build a change,
- `design.accept` is `true` and designing still waits for something that the same tap does not settle,
- `design.optional` names something that the workflow does not have or does not mark as optional, names one twice, or leaves one out,
- `starts` names a step that `design.optional` leaves off, or with a `brief` one that comes after the design,
- it brings a `design` where an agent designs, or a `brief` where nobody does,
- it leaves a `brief` as a draft although nothing is in its way, because the owner would then be asked a second time for the same thing.

A missing budget or a signed-out tool is no reason to refuse it. The owner sees both beside the line and can repair them.

`starts.agents` can suggest exceptions to the task agent for up to 12 steps. Leave out the workflow’s own model on the task account. Each names a `step` in `starts.phases`, an `account` and a `model`. Suggest once per conversation. A suggestion gives no permission. In the tap on a list the owner names the step by its workflow name in `phaseId`, since the step gets an ID only as the task is created.

**Each message of the owner has at most one open list, and a newer one for the same message replaces it.** So a second wish never erases the first, and the owner decides about each alone. `read_plan` names the message of each open list, and a Lead that changes a list names that one again. Lists without a message, such as those from before data number 46, replace each other in the same way. A list waits under Needs you, also after its Lead's run ended. It keeps the workflows and the project's checks as they were when it was made.

**If the owner gave a draft with that message, the list says what became of it.** For Small change, take an unchanged draft by number with `accept: false`. Pasting the same text would lose its origin, so the owner cannot take that line. The Host compares the texts and never asks the Lead. Where a line has the design word for word, it says so. Where none has, each line shows what differs from the draft, open and above the button. A Lead can ask back first and send its list for the next message, so a draft that came with an earlier one is named too, with the difference one tap away, until the owner accepts a list that showed it.

## What the owner taps

```json
{ "requestId": "r1", "proposal": 4, "base": "main", "flags": [],
  "starts": [{ "key": "format", "accountId": "claude", "artifactType": "claude", "signedIn": "4f1c" }],
  "usual": { "agent": { "accountId": "claude" } } }
```

**The list stands in the picture of what waits for what,** the same as on the project's page, with a dashed card for each new task. Its whole brief unfolds in its place below. The briefs of designs that the tap approves are open at first, because the tap counts only for what was on screen. A narrow page has only the words.

**“Accept and start when ready”** has a start for each line whose design this tap approves, also where the Lead suggested none. **“Accept, start later”** has none. It pauses nothing: each task waits under Needs you once its design is approved and nothing holds it ([003](../../docs/decisions/003-dispatch.md#what-the-owner-approved-beforehand)).

`signedIn` is a mark of who is signed in and shows nobody. `starts` has each line that starts by itself. One that is not in it asks the owner first. The account is the one that the owner chose for the line, or else the Lead's suggestion, or else the usual agent, as on the page of a task. `usual` is there if a line took that last one, with the project's agent on screen. `pause` has the number of the project's pause on screen, if it is paused and something starts. The owner can take another account or “Ask me first” without a new list, because that is no part of the work.

`optional` has the owner's choice for each line with `accept: true` that they do not leave out and whose workflow leaves them one: `[{ "key": "format", "chosen": [{ "part": "phase", "name": "Rollout", "on": true }] }]`. Each optional part has to be there once, also one that is off.

Which phases start is no part of the tap. The Host takes those that the Lead named, or else all of them, as far as they are on, and shows them in the list. Texts and waits change only with a new list, and phases also with `optional`.

**The owner can leave out single tasks,** since 2026-12-27. `leaves` has the `key` of each, and is absent if they take all. No task is made of such a line, nothing of it is approved, and it starts nothing. Everything else about the tap is as before, so this gives nobody a right.

- **What waits for a task that is left out goes too.** Without that wait it could start too early, and the owner never read a list like that. The page leaves both out and says why. The Host refuses a tap that keeps one of them.
- **One line that does not fit any more,** such as one whose initiative is complete, holds back the others only until it is left out.
- **At least one is left.** To take none is to decline.
- **The whole list is kept.** In an accepted one, a line without a `taskId` was left out. `read_plan` names those in `leftOut`, so that the Lead waits for none of them.

**The tap also approves which checks will test each line with `accept: true`,** because a task keeps the [checks from its approval](../../docs/decisions/011-changing-checks.md). The page names them with their commands under “Details”.

**In front stands only what the owner decides,** corrected on 2026-12-26 after the owner found the pages “really clunky and over engineered and not easy” (old-566): how many tasks start, with which agent and plan, which designs the tap approves, which stay drafts, and what is unusual, such as a pack from somebody else, only some of the phases, or no checks. One line for each task says its phases and the model, and opens to every step with the workflow. Flag, initiative, branch, checks and what the agent can reach are one tap away. The tap rests on them as before, and if one of them changes, the page names it and holds the tap back.

In one step the Host then

1. looks whether this proposal is the newest for its message, is open and still passes every check above, and whether the workflows, the checks, the base branch, the awaited flags, the tool of each chosen account, with `usual` the project's agent and, if something starts, the project's pause are the ones shown,
2. looks at each start as at [any other approval beforehand](../../docs/decisions/003-dispatch.md): the account can be used, and a tool that says who is signed in names somebody. A missing or spent budget only lets it wait,
3. creates the tasks with their designs, waits, flags and initiatives, and approves the designs with `accept: true`, with their starts. It accepts the briefs with `accept: true` in the same way, each with the agent that designs from it.

Nothing starts inside the tap. The same tap twice works once. The waits count as the owner's from then on.

**What is stored:** the Lead's run and account, the whole list as shown, the account chosen for each line, who decided (`owner`) and under which permission (`own_tap`). The last two come from the session, never from the request.

## When the tap is refused

Nothing is created, not even a line that starts nothing, and the list stays open unless a newer one replaced it. The page shows the sentence as it comes.

| Problem | When | What the owner can do |
|---|---|---|
| `outdated` | A newer list, a decision elsewhere, or another base branch, flag, tool, usual agent, pause or person signed in, or `optional` that does not fit the list | Look at the page again and tap |
| `not_found`, `invalid` | A list, account or line that Orchard does not have, a line named twice, or a start of one that is left out | |
| `blocked`, about a start | The account cannot be used now, or does not say who is signed in | Repair it, or choose “Ask me first” |
| `blocked`, about what is left out | Another task waits for it, or none is left | Leave out both or neither, or decline |
| `blocked`, about the list | A workflow or the project's checks changed, an initiative was completed, an awaited task was dropped, or the waits no longer fit | Ask the Lead for a new one, or leave out the task that it is about |

After declining, the Lead sees with `read_plan` what became of its list, among the last ten. What should be different goes to it as a message.
