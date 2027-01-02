# 024 · One task, several changes

**Decided by the owner** ([many changes](../proposals/many-changes.md)): one task can hold several changes, each with a pull request of its own. The approval of the design approves their list. How it is built stands below.

## A change is a line

The data calls a change of a task a *line*, because "change" there is already whatever became different. A line is a row with an ID that stays and its number, which is the order of building.

- **Each step that builds is of exactly one line,** and each pull request too. A step that designs is of none, because the design names the changes.
- **What comes before and after a step is asked within its line:** where its work begins, what its result is built on, what a reopened result undoes, which step is the last one that changes files, and what the owner went on without.
- **A line has one accepted result and one pull request that counts.** "Nothing twice" therefore counts for each line: one open sending, one open wish, and a no that holds for that line alone. The yes to open the work as drafts goes on for the others.
- **Two lines can have the same files and the same commit.** What checks and reviews say counts for the pull request of their own line. As long as nobody can tell whose it is, a no of either counts and a yes of none.
- **A pull request that somebody opened by hand is of the lines at whose steps the owner linked it,** under every artifact type and for every task that knows it. So once the design leaves that line out, no rule acts on it for another task either. The owner can still tap, or link it to a step there too. A later commit that Orchard sends for another line ends no yes to it, also if both had the same commit before. What an agent links says nothing about whose it is.
- **A task is accepted only if every line is.** Who may act for a task ends then, and not with the first one.
- **Nothing in the data says "design", "change" or "rollout".** What the page counts comes from the lines.

A line has steps of its own instead of steps that repeat. So runs, saves, results, checks, reviews and tries keep the rules that they have, and there is no second place that says what a run was for.

## The design names them

A design names each change with [a block](../../contracts/change/README.md) that Orchard reads without a model, so the owner approves the list that they read. The tap sends the list back as it was on screen: what goes on, what is new, what is taken out, which of them are merged, which have an open pull request or one that is not finished, and what the owner went on without. If any of it is different by then, nothing is approved, because each of these decides what the approval does.

- **A name makes a change the same one** in another version of the design. The first name goes to the work that a task had before its design named anything.
- **A change that a version leaves out is out:** nobody works on it, nothing of it is sent, and nobody waits for it. Orchard closes no pull request, and the page says before the tap that an open one stays open. No rule acts on that one any more, but Orchard still looks what becomes of it. Its reviews still count, so taking a change out never makes a merge easier. If its name comes back, it goes on with what was built, and the page says that a yes to start holds for it again.
- **What is merged stays,** whether a design names it or not, because it happened. What the owner went on without there stays too.
- **A design without names is refused** once a task has several changes. Nobody could say which one the work is for.
- **The agent may propose another split,** as another version of the design. Only an approval makes it so.

## One agent, one change at a time

The steps of a change are the steps of the workflow once more, and the same agent goes on in the same conversation. A reviewer is a fresh one for each change.

- **Never two agents in one task.** The data refuses a worker at a second change, whoever starts it. At another step of the same change the store refuses one, as it does in a task with one change.
- **What waits for a person holds up no other change.** The agent goes on with the next one that can begin, and the page says which one it works on while the owner looks at another.
- **The lowest change that can go on does,** so what is sent back comes before what is new.
- **A yes to start holds for the steps of every change that the design names,** also for those that come with that tap, and the page says so there. The owner chose one account for that yes. Starting on another ends it for the whole design, except for a backup the owner chose at a limit. An answer lets just its own step go on. Starting another change on a different account leaves that answer alone, and a limit on one account leaves the other free. Each change has the tries that the owner chose, because one that failed often says nothing about the next.
- **Checks can accept a step only if the same approval starts the next step of that change.** A different change can begin while the last step waits for the owner. A late check on the pull request holds its own change. If it fails, the remaining automatic starts of that change end, even after a restart or a later pass. The other changes keep their approval.
- **Merged means that all changes are,** for whoever waits for the task. To open a flag, its [schedule](020-rollout.md#the-right) can name the changes that it needs. Finishing the task still takes all of them. The owner can say of one change that it is merged, whatever became of the others, and a yes to the flag says that of none, also once only one of them is left in the design. What was said about the flag stays when a design puts the changes into another order, and ends once a later result of one is accepted.
- **News of a pull request** go to the steps of its change. Once they are done, the owner hears them. The agent of another change hears neither these nor what was written for the steps of the last one.

## On top of each other

A change can need the work of another one. Then it stands on that one.

- **It begins on accepted work.** Nobody waits for a merge to build on, and nobody builds on what no person or right accepted. Work that began under this design goes on if the change below is sent back. If a new design adds a dependency, even a later step waits for the lower change to be accepted.
- **After a reported merge the base branch must contain it.** For a different head, Orchard asks GitHub for the merge commit before a new start, or when sending work begun on that merge. That commit proves ancestry alone. If GitHub cannot answer, the owner can try again. An earlier look or the owner's word alone cannot identify the merge of a different head. A later no from the owner takes precedence over GitHub's report.
- **Sending preserves where the upper change began.** Work built on the accepted lower change goes on top of the commit sent for it, even if somebody later merged a different head. After a hand merge the accepted commit counts in the start whether or not the lower change has a pull request. A hand squash can leave no such commit. Then the owner's word that the same result was merged must have held since the upper work took its base. Neither kind of start expires when the branch moves on. Sending leaves that branch alone and the word gives no right to merge.
- **Its pull request is for the branch of the project,** never for the branch of the change below. What somebody merges by hand into that branch would else never reach the project. Until the lower one is merged it shows both, and says so in its first line.
- **They merge from the bottom.** The owner waits for the change immediately below, because its work would go along. Work already in the base counts for that tap, even if the pull request still looks open. If a middle change brought the lowest along, the owner can merge the top one.
- **A yes counts for both together.** With each commit that it sends, Orchard keeps which commit it stands on. If the lower one is merged as that one, also squashed, the upper one stands as it was seen. If it is merged as anything else, no right merges the upper one any more, because nobody saw both together. Only the owner can merge the upper one, even after bringing in the newest base branch. A right looks all the way down to the first change that the owner merged by their own tap, because that tap settles everything below it.
- **A squash makes another commit of the lower one,** so git finds lines of both sides where nobody disagrees. Orchard knows where the upper one began, and compares from there.
- **No right merges a change that the design left out,** whatever was allowed for its task before.

## One yes for several changes

The list names each change and the commit on its open pull request. It offers the same review as opening that pull request alone. The owner can leave a change out, accept it, or also confirm its merge. An accepted change has only the merge choice left. Merging without checks always needs a choice on that one change.

The Host reads each comparison before taking the SQLite write lock. It tries the selection from the bottom up in one transaction and rolls it back to show what would happen together. The tap names the same selection, reviews and effects. A change that moved is left out with its reason. The Host tries the next one against what still stands, leaving it out too if it would do more than the owner saw.

The acceptances, individual merge confirmations and one receipt for the request commit together. Repeating the tap returns that receipt. Each confirmation then waits, resumes or ends by the same rules as a confirmation given alone.

## A task from before

It gets one line, and everything that was built and sent for it is of that one. No approval, right, result or decision is touched, so no old yes counts for more. A review of somebody else's pull request has one line too, which nobody can merge.

The columns came with `ALTER TABLE`, which can add no reference to two columns. Triggers refuse a step, a pull request or a wish that names no line of its task, also in data from before. They also refuse that one moves to another line later, and that a line with steps goes while its task is there.

## Not taken

| Instead of this | Why not |
|---|---|
| A task for each change, held together by a plan | The owner would approve several designs for one outcome, and each agent would have to read again what the last one knew |
| Steps that repeat, with the number of the round in each result | Every question about a result would need that number too, and one that forgets it mixes two changes without a word |
| The names as a field beside the design | The owner would approve a list that the text does not say, and agents that read only the text would miss it |
| A step for each change in the workflow | A workflow would have to know how many changes a task has before anybody designed it |
| The branch of the lower change as the base of the upper pull request | GitHub moves it to the project's branch only if the lower branch is deleted, and a merge in the wrong order ends in a branch that nobody looks at |
| The upper change waits until the lower one is merged | The agent would stand still for as long as the owner reads |
| Only a list of pull requests at the task | Checks, reviews and a yes are for a result, and a task would still have only one |
