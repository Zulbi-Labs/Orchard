# 009 · What a step waits for

Drew accepted the points under Agreed on 2026-12-22, in issue old-12. The rest is a proposal. The formats and rules are in [waits](../../contracts/waits/README.md) and [initiative](../../contracts/initiative/README.md).

## Agreed

- One step of a task waits for one point of another task. Without anything said, building waits until the other task is merged and designing waits for nothing.
- The Lead sets this with a reason and may make it stricter. Making it looser needs the owner. Circles are refused, also if one of the waits is already reached, because that can be undone.
- A wait also holds back the steps after its own, and Continue.
- A design that has to be read again holds back the next start of its task.
- Only the owner drops a task or completes an initiative. An initiative belongs to one project and asks once nothing in it is open. Completing it cancels what is still open.

## What Orchard can know

Orchard approves designs and accepts results. It hears about merges and flags from a source: the project's repository or the owner. A flag has only the owner so far.

- **Git can prove a merge but not its absence.** A squash or a rebase makes another commit, so a missing one means unknown, and the owner confirms by hand. Of a pull request that Orchard opened, GitHub names the new commit ([publishing](014-publishing.md)). A reverted merge still contains the commit, so only the owner can say that it was taken back.
- **The Host looks once a minute, and again right before each start,** for ten seconds at most. It also looks at once when the artifact of a pull request is different, so a merge through Orchard frees what waits for it. Until the base branch has it, the page says what GitHub or Orchard knows, and nothing starts. A repository that cannot be read holds the start. If one always takes longer, the next try counts what was read since the last one, or nothing there could ever start. Such a start can miss a merge that was taken back meanwhile.
- **Every word is about one accepted result.** If another is accepted, the old merge says nothing about it.
- **Unknown never starts anything.** After a restart everything outside is unknown until somebody looked again.
- **A no is stronger than a yes.** The owner can overrule a no that was there when they spoke, and none that came later. A source that cannot be read any more loses its yes and keeps its no. Otherwise a flag that was turned off would count as on as soon as its source fails.
- **One tap of the owner is a yes to every point before it.** The alternative asks them three times about a thing that they know.
- **What was announced is stored and not guessed.** “It was reached and its source failed” and “its source failed and then it was reached” look the same afterwards, but only the second is news.

## One rule for starting, two for undoing

**A step starts when everything before it is reached,** inside a task and between tasks. `core` has one place for that and one search for circles. [Where an agent designs](022-design-phase.md), its phase comes before the approved design, so two such phases that wait for each other's design are refused. The owner could still end that by writing a design by hand, but nothing may count on it. Undoing differs: taking back a result discards the later phases of the same task, while another task keeps what it has and is only told.

**No wait ever stops a worker.** If a wait becomes stricter or a reached point is undone while a step runs, it goes on, and the task says that it went ahead. Its result can be accepted, and the next step waits.

**Merging waits only in words.** The owner merges outside Orchard, and if they do it anyway, that is recorded as it is.

## A task that others wait for is dropped

A dropped task stands still until the owner takes it up. That brings back its design, its work, its questions and its news. It brings back no yes that let something start without a tap: what an agent waited for, an approved start, the choice at a limit and what no Lead has read yet all ask the owner now. The next agent that they start reads the news, and [the owner's rules ask first](003-dispatch.md#work-that-comes-back). The same holds for a phase that the owner went on without and brings back. A dropped task frees nothing, because nothing will come of its design and result. What was merged stays merged. Whoever waits for the rest is told once, and the Lead proposes another wait or none, which the owner decides. The tap names the workers it stops and the tasks that wait for it.

## When a design has to be read again

Each revision of a design remembers which revision of the designs it waits for it was written against. If another one is approved there, the design is marked until the Lead or the owner says that it still fits, or writes a new one. No phase of a marked task starts. The tap for it is [not there yet](../../contracts/waits/README.md#the-taps-that-a-page-needs).

## What is kept

- **A change and what follows from it are saved together,** so a crash loses no news and says none twice.
- **One clock orders everything.** It never goes back and never gives the same time twice.
- **Every start of the Host marks what it read before as unread.** A word of the owner stays.
- **One guard keeps a dropped task and a complete initiative still.** A test goes through every method that writes.
- **The data has a number, and the upgrade is one transaction.** An Orchard that finds a higher number than its own changes nothing.

## What this costs

- A squash merge needs a tap, unless Orchard opened the pull request itself.
- **A later phase does not get the code of a merge that it waited for,** because it starts from the work before it. The page says so and nothing starts by itself. Bringing the merge in is not decided, see issue old-100.
- A result that is taken back after its merge holds up every task that waited for the merge, until the new one is merged.
- The rules in `core` write the sentences of the news themselves, because the contract tests their exact words.

## Next: a plan change

The [first contract](../../contracts/proposal/README.md) only adds tasks. Drew wants to let the Lead clean up many tasks at once. As a proposal: the Lead lists the tasks to add, change, split, move or drop, and the waits that change. One tap accepts exactly that list at that version, after the owner saw the workers that would stop. There is no standing permission.

## Not built: a step that waits for something outside

An [artifact type](018-artifacts.md) can say that a flag is on or that the tests of a build farm passed. An agent can wait for that, and a step of a task cannot. Whoever builds it keeps to this:

- **Only a yes about the accepted commit counts,** and only while the thing outside still stands at it.
- **The wait names the word and who gives it.** Otherwise anybody who may write there, also an agent, could report "Tests" of their own.
- **What was skipped or cancelled is no yes and no no.** The step waits, and the owner's tap ends that.
- **It frees a step and decides nothing.** An approval in another tool never accepts a result here, and never stands for `checks_passed` or `independent_review` of [decision 012](012-who-decides.md), because Orchard saw neither happen.
