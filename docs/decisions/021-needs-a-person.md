# 021 · What always needs a person

**Decided by the owner on 2026-12-26** ([many changes](../proposals/many-changes.md#who-allows-what)): for the space, a project or an initiative they can say of each action that it always needs a person. It only ever takes away. No workflow, task or Lead can give it back. It had to be there before anything merges by itself. How it is built, where they left it open, stands below.

## The rule

One rule in [core](../../crates/core/src/needs_person.rs): any level is enough, so the strictest wins. The [store](../../crates/store/src/needs_person.rs) answers it in one function, `held`, from one table. Every way by itself asks it in the transaction that writes the action down, and once more before its program starts. So a setting that comes in between still stops it, also a start that waited for hours, such as for room on the disk. What the owner tapped for begins. A Lead begins if anything that it could start for is left, or if they gave it something meanwhile. Otherwise it does not, and its questions go to the owner. A task in no initiative follows its project, and something outside that several tasks have follows all of them.

| Action | Who asks |
|---|---|
| Start an agent | A start that was approved before, one after an answer, one after news, one after a usage limit, a try, a log reader before a flag opens further, and the Lead for a question or a result |
| Accept a result | The Lead's yes, giving it a result at all, and [accepting a step by its checks](012-who-decides.md#the-checks-accept-a-step) |
| Push a commit, open a pull request | The right to open something new, before it is written down, before the push and before the opening. It pushes first, so either of the two is enough. |
| Answer on a pull request, merge it, anything else outside | Rules for artifacts, for themselves, the Lead and a worker. See [what counts as a merge](#what-counts-as-a-merge-and-as-a-flag). |
| Open a flag for more people | Each step of a schedule, also the first, and a rule for any artifact type with a `share` |

**A new way by itself is noticed.** [A test](../../journeys/always-needs-a-person.rs) reads which methods of the store write without a tap. Whoever adds one says there which action it asks for, or why nothing happens by it. It cannot see a new action inside a method that it knows already. In core, every reason to start names whether it is a tap.

## What counts as a merge, and as a flag

**What nobody can be sure about is more of them, never less.** Any switch that fits keeps it.

- **A merge** has "merge" in its name or in what its program is told, stands in for one that does, or proves itself by a part or a field with "merge" or "queue" in its name or by the state `merged`. So do words that tell a bot to merge, such as `/merge`, `@bot ship it` or `bors r+`, or that are done once it is not open any more. On a pull request those are an answer as well, and at an artifact type that Orchard does not know something outside.
- **Orchard cannot know every word that a bot takes for a merge.** The page says so at the switch: keep "Answer on a pull request" too, and for an artifact type of their own "Change anything else outside Orchard".
- **A flag** is every artifact type that gives something to a share of the people. The exact way in which its artifact type turns it off is none of the eight, so no switch holds it.

## What does not ask

- **The owner's own tap,** also an answer with which the agent goes on, if it is newer than the setting. An [interrupt](003-dispatch.md#the-owner-interrupts-an-agent) is a tap for the same agent once more. A newer setting ends it, also one of an initiative that the task moves into before the agent goes on, and the words wait. A comment that they pick for an agent that runs starts nobody.
- **Turning a flag off** after a crossed limit. It is the direction that harms nobody more, as with a pause ([020](020-rollout.md)). The setting says so.
- **The project's checks, looking at what is outside, and the branch of accepted work in the owner's repository.** The first two change nothing for anybody, and the third belongs to the yes to the result.

An agent that runs goes on. The setting is about what happens next, and to stop somebody is another tap.

## What was allowed before

It does not end, it rests, and the page says in one sentence which setting keeps it, with the way there.

- **What has an owner's question of its own becomes one, and stays one.** A step whose log reader needs a person, a question for the Lead, a result, a pull request and what a rule would do wait under "Needs you", with the exact words that would have gone out. Loosening takes nothing back from there, because the owner may be reading it. A rule asks once for each version, and its question goes away if the rule does not want it any more. If it wants the same version again, it asks again, also without the setting. What an agent proposed stays with the owner as well, however often the agent asks, also if it went there because nobody could look. A draft says which of the eight it is, so a setting about something else does not touch it.
- **An approved start, the news that an agent waited for and what they chose for a usage limit** rest where they are. After a limit the page has the agent ready that they chose.
- **A flag does not stand still.** It is still watched, and asks before each step. One yes is for one step, and only until the owner turns on another setting that holds it.

## Taking away is easy, giving back is not

- **Turning it on always works,** also from an old page, because it only takes away.
- **Turning it off names the setting by its number.** Said anew it has another one, so an old page loosens nothing newer.
- **It starts nothing at once.** The page first names what would go on by itself: approved starts, agents with news, agents that reached a limit, and flags. **They are named also if something else is in their way at that moment** that passes by itself, such as a limit, a budget that nobody set, a pause, an archived project or a flag that nobody can read. **A start and an agent with news are named also if their turn went away** after they rested, such as when the phase before was opened again. One whose turn never came did not wait for this, and is not. Neither is an agent whose news came a moment ago, because it goes on only once it was quiet for a while, up to five minutes, so the setting did not hold it yet. What a paused project would start is named once more before the owner ends the pause, and what only a budget holds before they allow the account. While a setting holds it too, neither of these starts it, so "Allow without a limit" does not name it. A task that is dropped and a phase that the owner went on without are not named, because nothing goes on by itself when they come back. None is chosen beforehand. The tap carries that list, and if anything else is in it by then, nothing changes. What the owner leaves out needs its own tap: the approval is taken back, Orchard asks after that limit, and the flag is paused.
- **A right to open covers only what is accepted after that,** as a new right does ([014](014-publishing.md)). A design can publish a draft before acceptance. Its right ends when either setting is lifted or the task leaves it, so neither the draft nor a later commit goes out on the old approval.
- **Moving a task out of an initiative that held it starts nothing either,** and neither does taking something outside from a task or deleting a project that shares it. It is no way around the list. That counts for the flag of another task too, if it rested only because of this one, and for a pull request that stopped half-way.
- **Only the owner, by a tap.** No tool of an agent or a Lead reaches it.
- **Going back to an older Orchard** ends all that was allowed once, as before. So nothing that was held goes, although the older one does not know the setting.

## Where the next things go

- **What a workflow allows** is asked before this and never instead: an action happens only if the workflow lets it and `held` says nothing.
- **A hold on one merge** ([many changes](../proposals/many-changes.md#the-way-of-one-change)), as a button or a label, is a row for one change in the same table. It is no level of this, because it stops the owner's own tap too, see [023](023-hold-a-merge.md).
- **Orchard's own answers to reviewers, later commits and drafts by itself** are `Answer`, `Push` and `Open`. They need no new switch.
