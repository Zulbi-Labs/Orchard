# Pack, format 1

A pack hands out text: skills and workflows. It runs nothing, sets nothing and grants nothing. [`crates/packs`](../../crates/packs/src/pack.rs) reads it. The [example](example/pack.json) is fictional.

```text
example/
  pack.json                                   what the pack contains
  skills/write-changelog/SKILL.md             one method
  workflows/describe-a-release/workflow.json  one recipe
  workflows/describe-a-release/design.md      the text a new design starts from
```

**[pack.json](pack.schema.json)** lists the folders of its `skills` and `workflows` by name, never by path. Only what is listed is loaded. `leadSkill` names the listed skill meant for a project's Lead.

**SKILL.md** starts with `name`, equal to its folder, and a quoted one-line `description`. It is the only file in its folder, because a worker receives this text and nothing beside it.

**[workflow.json](workflow.schema.json)** has ordered `phases`, and each has a `name` and ordered `steps`. A design is approved before the first step starts, except in a phase that designs.

```json
"phases": [
  { "name": "Build", "steps": [
    { "name": "Implement", "purpose": "…", "readOnly": false, "skills": [], "proof": "…" },
    { "name": "Verify", "purpose": "…", "readOnly": true, "skills": [], "proof": "…", "ownAgent": true },
    { "name": "Repair", "purpose": "…", "readOnly": false, "skills": [], "proof": "…" }
  ] }
]
```

**A phase has one agent and one conversation.** Its first step begins it, and the agent goes on with each further one. Here one agent does Implement and Repair, and another one does Verify. For another agent from some step on, begin a new phase. Each step still needs its own start and its own yes to the result. [Decision 003](../../docs/decisions/003-dispatch.md#the-same-agent-goes-on) says when Orchard begins a new agent anyway, for example because the owner chose another model.

**Reviews together.** A phase after a change can say `"parallel": true`. Give it two to four steps, each with `review` and `readOnly` true and its own purpose. Leave out `optional`, `designs` and `ownAgent`. The owner chooses at least one of them at approval. All read the same commit, and `earlierResults` cannot name a review in the same group. The next phase waits for all the results.

**A phase or a step can be optional.** Then `optional` says in one sentence when it is worth having:

```json
{ "name": "Rollout", "optional": "When members get the change behind a feature flag.", "steps": [
  { "name": "Watch", "purpose": "…", "readOnly": true, "skills": [], "proof": "…" },
  { "name": "Log check", "optional": "When a change can fail without anybody seeing it.", "purpose": "…", "readOnly": true, "skills": [], "proof": "…" }
] }
```

It is off for every task until the owner switches it on in the approval of the design, and that sentence never does. [Decision 003](../../docs/decisions/003-dispatch.md#optional-phases-and-steps) has the rules. While it is off, no agent gets it and nothing waits for it. An optional step inside an optional phase needs both. So that every choice leaves work that makes sense, a workflow needs a phase that is not optional, each phase a step that is not, and a review a change before it that is on whenever the review is. `accept` cannot ask for a review that could be off.

**The first phase can be the one in which an agent designs.** Then it has `"designs": true`:

```json
{ "name": "Design", "designs": true, "steps": [
  { "name": "Draft", "purpose": "…", "readOnly": true, "skills": ["design"], "proof": "…" },
  { "name": "Read the design", "purpose": "…", "readOnly": true, "skills": [], "proof": "…", "review": true }
] }
```

It starts once the brief has the owner's yes, and the next phase once they approved the design. [Decision 022](../../docs/decisions/022-design-phase.md) has the rules. Each of its steps only reads. None is optional or has `accept`, because only the owner's yes to a design ends the phase. Its first step writes the design, so one review can come after it, and that one reviews the design. The approval waits for it, unless the owner says that they want none. For later phases it counts as no review of a change. A phase that is not optional has to follow, with a step that is not optional either, because a design alone is no finished work.

What the names of a step's fields do not say:

| Field | Meaning |
|---|---|
| `purpose` | What to do, clear enough for a worker who has only the brief |
| `model` | Suggested model for this conversation. Shared steps can name only the same model. The owner sees the account and model before approving. A pack names no account. |
| `ownAgent` | Another agent does this step, with nothing but its brief. After it, the agent of the phase goes on. Not for the first step of a phase. |
| `readOnly` | True if the step reports findings and must not change files |
| `skills` | Skills of this pack to read first |
| `proof` | What must be shown before the step can end |
| `earlierResults` | The earlier steps whose results the worker gets, of whatever phase. Left out, it gets all of them. `[]` gives it none. One that is off has none to give. A step that goes on with the agent of its phase cannot leave out what this agent knows already. |
| `review` | This step is the [independent review](../../docs/decisions/012-who-decides.md#what-makes-a-review-independent) of what earlier ones changed. It always has an agent of its own, without `ownAgent`, and no step goes on from it. It has to be `readOnly` and come after one that may change files. Its result ends with [one word](../../docs/decisions/012-who-decides.md#the-word-of-a-review), `clear` or `findings`. Orchard itself also asks it [whether the change stayed inside the design](../../docs/decisions/012-who-decides.md#whether-the-change-stayed-inside-the-design), so no pack has to. |
| `accept` | [Who should accept its result](#who-decides) |

**A flat list still works.** Then `phases` holds the steps themselves, without `steps`, and each has an agent of its own. It means what it always meant, and a task keeps the same text. One file has one form.

A workflow has at most 12 steps in all. No two have the same name, and no two phases. The tools of a worker and Orchard's own data call a step a phase, as in `finish_phase`, because that was its name before.

**brief.md** is there exactly if a phase designs. The text of a new task starts from it, and `design.md` is then the form that the designing agent fills in. It needs only the heading `## Outcome`, and otherwise follows the same rules.

**design.md** needs the headings `## Outcome`, `## Acceptance` and `## Scope`. It may add `## Money`, `## Permissions`, `## Personal data` and `## Release`. These seven are protected: the client says when an edit touches one. So each is written exactly like this, once, and whatever could hide or repeat one is refused: the same heading in another form, code blocks, HTML, a first line `---`, and text directly above a line of `-` or `=`. Other headings are allowed.

Write the template as hints for whoever fills it in. While a section still says exactly what the template said, the page names it beside the approval. That refuses nothing.

## Who decides

A workflow can suggest who approves the design and who accepts each result:

```json
"design": { "decides": "owner" }
"accept": { "decides": "lead_when_sure", "needs": ["checks_passed"] }
```

**It is only a suggestion.** For results it counts once the owner chose it for a project, on the page "Who accepts results". For the design nothing acts on it yet, so the owner approves every design. [Decision 012](../../docs/decisions/012-who-decides.md) has the rules.

| `decides` | |
|---|---|
| `owner` | The owner. Leaving out `design` or `accept` means the same. |
| `lead_when_sure` | The project's Lead, and the owner if something hints at a doubt |
| `lead` | The project's Lead |

`needs` says what has to hold for exactly the result's commit before the Lead may accept. It is required for a Lead, and `[]` says on purpose that nothing is needed beyond the rules that always hold.

| `needs` | |
|---|---|
| `checks_passed` | The project has checks, and all of them passed |
| `independent_review` | The step with `review` ended with `clear`. That step can name it for itself, and so can a later one, until a step may change files again. |

A step is accepted before the next one starts, so the step that makes a change can only ask for checks.

## Rules

- A task keeps a snapshot of its workflow and the text of the skills it names. Changing or removing the pack does not change the task.
- A pack is refused as a whole, with the file and the reason. Other packs still load. If two have the same name, the first folder given to Orchard keeps it.
- Refused: an unknown field, `null` for a field that is not there, a file over 64 KiB, a control or hidden character, a link on the way to a file that Orchard reads, and an extra file beside a listed `SKILL.md` or `workflow.json`. Names in one list must differ by more than capitals. Hidden files and folders the pack does not list are ignored.

[refused.json](refused.json) lists changes to the example that both the schema and the loader must refuse. The [loader's tests](../../crates/packs/tests/packs.rs) add what a schema cannot see.

### Actions that need a person

A step can list actions in `askMe`. The names are in the [workflow schema](workflow.schema.json). A start or acceptance belongs to that step. Outside actions affect the whole task, even when several steps work on it. Opening a draft also checks pushing. A reply that orders a merge checks both. Making a draft ready always requires the owner.

The owner can approve additional restrictions for one task. Neither leaving an action out nor restoring a workflow gives permission. The account, project, initiative, artifact and each operation still need their own approvals.
