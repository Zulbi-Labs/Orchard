# 020 · A flag that opens by its schedule

**Decided by the owner:** on 2026-12-22 the schedule of a rollout is part of the design and runs by itself after the yes (old-50), on 2026-12-27 a flag waits for its own changes only and until they run where they have to ([many changes](../proposals/many-changes.md#when-a-flag-may-open)). On 2026-12-28 an agent was agreed on that reads the logs before each step. The rest are careful defaults, and those that the owner may want to change stand [at the end](#picks-that-the-owner-may-change).

## What the design says

A design names a flag with a block. The whole format is in [the contract](../../contracts/rollout/README.md).

````markdown
```rollout
flag: /home/kim/shop/flags.json#menu
with: variant = new
needs: this change
runs in: https://github.com/cafe/shop/deployments/production
steps: 10% for 24 hours, 50% for 2 days, 100% for 1 day
watch: /home/kim/shop/errors.jsonl, good up to 0.1, off from 0.2, at least 500
logs: /work/shop/shop.log, at most 6 reads, ask me after 2 hours
if a number turns bad: turn it off
off is enough: yes
clean up: 14 days after everyone has it
```
````

**Text, and not a form,** because the design is one text that the owner reads, compares and approves. Its lines are fixed, so Orchard reads them without a model. A block that leaves a line out cannot be approved, on any way that approves a design. The store says so, not the page.

**The owner reads Orchard's sentence and not only the block.** It stands beside the tap, is made of what Orchard understood, and the tap carries it, together with what the artifact type of the flag does then. Titles and reasons from outside stand in quotes that they cannot end. If the change is merged already, the sentence says so, because the flag can then open at once. A design can be approved without giving this right.

**What a reader would take for a schedule is one, or the design is refused.** That is also so for a block in a list, with another word beside `rollout`, and for steps without such a line.

## The right

- **A flag can open before the task is done.** In a design with several changes, `needs` names the ones the flag uses. The sentence names them and everything they stand on. The right keeps their lines from this approval, so another change with the same title cannot take their place. An earlier approval that said `this change` still waits for the whole task.
- **An increase needs a current answer for every one of those changes.** Orchard checks the accepted work, its merge and what runs in the named place again just before it moves. An unknown answer holds the increase. Turning off needs none of this. Finishing the schedule still waits for every change, so opening early never starts cleanup or permits deletion early.

- **It is a right of its own,** kept as one row with the block that was approved. It is for this version of the design, this flag, these steps and the actions of the artifact type as they were then.
- **It can come after the approval,** because a flag is often made only by the change itself. Until then the page says what is missing. It is the same sentence and the same tap, and it counts only for the approval of the newest version.
- **Only Orchard uses it.** As long as it counts, no rule of the owner, no Lead and no worker moves this flag.
- **It ends** when another version of the design is approved, or when the owner leaves the flag as it is. A newer version of the design that nobody approved holds the steps.
- **The same version can be approved again,** such as [with another optional phase](003-dispatch.md#optional-phases-and-steps). That says nothing about a flag: the right, a pause and an "off" stay as they are, and an approval that brings a yes for it is refused.
- **The approval of another version goes on where the flag is,** if it has the same share as one of its steps, or else with the next higher one. If the new design has no schedule for a flag that is open for somebody, the owner first turns it off or leaves it.
- **But it answers nothing that holds the flag or that the flag asks the owner.** A pause, "off", a move by hand, a crossed limit, a lost answer and a move that failed three times stay as they are, also if the yes for the flag comes only after the approval. The sentence beside the tap says what stays, and what the flag asked before stands under "Needs you" again. So it is after a task was dropped and taken up again, and after an older Orchard came back. Whoever took the flag over themselves ended that, so a yes after it begins anew, and only a step that nobody knows about still asks, and an "off" that runs right then is still off.
- **What the approval does answer:** the time of a step begins again with it, because the steps can be other ones. And the owner agrees to what the artifact type does for "off" now, so a flag that asked whether it may turn off like that is turned off.
- **A step that the old right began is not taken for undone.** If its program did not write yet, it does not write any more. If nobody knows, the flag asks. Turning off goes on, and at once if the last try failed.
- **From an old page only a pause and "off" count.** Going on, a yes and leaving the flag to the owner rest on the pause, on who has the flag and on whether it has to be off. So does the approval of a design that moves the flag, and it rests on the last right as well, also if another task had it. Otherwise an old page could end a newer pause, take a flag back that the owner took over, or leave one open that it shows as off, and nobody would watch it.
- **A task cannot be dropped, and its project not archived or its initiative completed, while somebody can have its flag and Orchard watches it,** whoever opened it. The same with an approval of another version that says nothing about such a flag. If nobody can read the flag, somebody can have it. Otherwise nobody would watch, and nobody would hear of it. The owner first turns it off or leaves it, which is one tap. Orchard looks at the flag itself right before each of these, because its last look can be a day old, and that look moves nothing. It waits 20 seconds at most for a source that hangs, and then nobody can read the flag. "I move it myself" needs no look, so it is always the way out.
- **An archived project keeps its rights,** and only a flag that somebody can have still reaches the Inbox from there. Such a project cannot be deleted either, also not with a flag that Orchard only asks about because an older Orchard ran in between. The owner brings it back first, because nothing in it takes a tap.
- **Going back to an older Orchard ends it.** Only the newer data knows what was done since. The command says so before and after, because nobody watches an open flag from then on.
- **Whichever Orchard runs next asks once about each such flag,** if it is from after 2026-12-29. It looks at the flag, which moves nothing. If somebody can have it, also because nobody can read it, "Nobody watches the flag" stands under "Needs you" until the owner allows it again or moves it themselves. What they agree to is the same sentence as the first time, and a pause or an unfinished "off" still counts. If the brief has more flags, this yes is only for those whose right is over: one that is done or that the owner moves gets no new right with it. As long as a look says that it is off for everyone, no number until then counts later. Going back ends the yes to its artifact type as well, so at first nobody can read the flag, and the question says that the owner agrees to the artifact type first. It goes while the flag is off for everyone, and comes if somebody opens it. It also comes for a dropped task and an archived project, and says what has to happen there first. Orchard never allows it again by itself. An older version of the data knows nothing of a flag that got its yes only after the copy, so nobody can ask about that one.

## When it moves

One rule in [core](../../crates/core/src/rollout.rs) decides, and it gets everything as a value: what was read, and when. The [store](../../crates/store/src/rollouts.rs) asks it in the transaction that writes down the move, so nothing comes between.

| | Then |
|---|---|
| The change is not merged, its work was reopened since, or the place where it has to run does not say that it has it | Stands still. "Cannot tell" is no yes. Orchard asks the place itself each time it looks at the flag. |
| The design names no place | The owner is asked once for each merge |
| Every number was good for the whole time of the step, and there is enough data | The next step, and never more than one |
| A number is not good, but its limit is not crossed | The time begins again |
| A number is unknown, too old, has a gap or too little data | Holds, and says so. For its first 15 minutes a step needs no number, because many sources know the first one only later. |
| The design names no number | The owner is asked after the time of each step |
| Everything else lets it go up, and the design names a log | [An agent reads that](#an-agent-reads-the-logs) first. Only its `clear` lets the flag go up. |
| A limit is crossed | Off at once. Going up again needs the owner and begins with the first step. |
| It has to be off, and its artifact type now does something else for that than the owner agreed to | Orchard asks, and the owner's tap counts for the new way. If the artifact type cannot be used at all, it says that the owner has to do it there. |
| The owner took back the yes to the artifact type of an open flag or of its number | That is always possible, because it is about what may run here. The Inbox says that nobody watches the flag any more, also one that somebody else opened: at once for the flag, and after 15 minutes for a number. A pause, an archived project or a newer design does not hide that. |
| What ran does not have the change any more, or nobody can tell | Stands still, and the time begins again once it is there |
| Somebody else moved the flag, or it gives another variant | Stands still and asks. A crossed limit still turns it off, also if the first step had not come yet. |
| The owner paused it, the project is paused, or a newer version of the design is there | Stands still. A crossed limit still turns it off. |

**Each missing number gets 15 minutes once.** While somebody can have the flag, a pause, a new step or a restart does not start that time again. Count from when the flag opened or the last line for that number, whichever came later. A report that nobody came counts as a line. It supplies no good value for the step. Seeing the flag off for everyone ends it for all of them.

**Where a person opens every flag** ([021](021-needs-a-person.md)), it goes on looking and asks before each step. Off still happens by itself.

**Turning off needs less than going up.** It is the direction that harms nobody more, and the owner agreed to it with the schedule. So a pause and a move by hand do not stop it. If it does not work, it is tried again and again, and from the second try on it stands in the Inbox.

**A yes is for the question that was shown.** The same question gets another ID if something happened in between, such as a second crossed limit or another merge.

**While it opens, the owner hears only what needs them.** Each deployment changes the place, and Orchard looks at that itself. So news of the flag, the place and the numbers asks for the owner only if its artifact type says that it should wake somebody, such as a deployment that failed. What came until its end stays quiet after it as well.

**Others hear of it.** Orchard says itself how far the flag is, so a task that waits for "on for everyone" goes on, and the task gets the flag's name unless somebody named one before.

## An agent reads the logs

It sees what no number says, such as an empty page that answers without an error. **It can only hold a flag back.** The rule in core asks for it only where it would go up otherwise, so a crossed limit, a pause and a move by hand count as before, also while it reads.

| It says | Then |
|---|---|
| `clear` | The flag goes up, if everything still allows it |
| `found` | The flag stands still, and the owner is asked, with its words in quotes |
| `cannot_tell`, no answer, a crash, no start left, a log that is cut or has a gap | Never `clear`. As long as starts are left it is tried again after a pause. After the time that the design names, the owner is asked. |

- **The design says which log, and the owner says which agent.** An agent wrote the design, so it cannot choose who reads. The page asks for the account and the model beside the yes to the schedule.
- **It has two tools: its brief, with the log in it, and one answer.** No files, no messages, no link, and no network but that of its model. The log holds words of strangers, so whatever it says to the agent finds nothing to use. A fresh agent begins each time.
- **The agent's own program offers it nothing that reaches further.** Claude Code starts without any tool of its own. Codex starts without its shell and in a folder that it can only read. What it keeps can ask a question, and list and read the resources of the one server that it has, which is that of Orchard. For models that call their tools from a script it still has that script, in which it can compute and call Orchard, and one tool that edits files, which its sandbox refuses. A [test](../../crates/runner/tests/long_answers.rs) with the real Codex and a made-up model tries that.
- **Antigravity cannot read logs.** It has no switch for its own tools, and it keeps each conversation, with the log in it, in the owner's home folder.
- **`clear` counts only from whoever was given every part.** It counts for one step and the time that was read. Waiting for the owner to decide starts no more readers. If the owner lets the flag go on by itself, a reading older than an hour no longer counts. If the time of the step begins again, nobody read anything yet.
- **What an agent found waits for the owner,** also if the time of the step begins again or another design is approved before they answer. A later agent would read only the logs from then on, and its `clear` would hide it. The page of the approval names it. Only a yes, another share or taking the flag over ends that, and not that a schedule is over.
- **Nothing waits for the source of a log.** It can take minutes, so Orchard gets the log beside its looks at the flag. A limit and "off" count meanwhile.
- **The provider of the model gets the words of the log, and that needs a yes of its own.** It is for one log, one provider and the project, and it can be taken back at the flag. Then an agent that reads it now is stopped. Going back to an older Orchard ends it.
- **Orchard stores none of the log.** It is in the memory of the Host while an agent reads. The log of that run has nothing that the agent or its tool said, thought or was given. Of an error Orchard keeps only which sort it was, so it is harder to find out why a tool failed. Its tool keeps no conversation, as others do so that the same agent can go on. What the agent leaves in its folder goes with the folder. Its one answer, including any short quotes, belongs to the task and goes when the project is deleted. It is told to copy no names or secrets, which nobody can enforce.
- **Its start is written down in the transaction that decides about the step,** so two Hosts begin one, and one that was lost counts as one of the starts that the design allows. It is a run like all others: it ends after 15 minutes, and a restart finds it. Only on a full disk it does not wait for room like others. That try counts as `cannot_tell`, so the owner is asked in time.
- **Before the first step nobody reads,** because nobody had the flag.
- **The owner can let the flag go up all the same.** That is for this step only.

**The step is on because the line is there.** [Optional phases](003-dispatch.md#optional-phases-and-steps) could switch it, but no workflow has such a step yet. So there is one switch, and it is the design.

### Decided meanwhile, and not by the owner

**It does not start on a Claude plan.** Only an account that may start by itself can be chosen, and the page says of every other one why not. [Decision 003](003-dispatch.md) lets a yes from before count on a Claude plan only for a phase of the task. This one starts days later, several times, and reads words of strangers. The likely next step, if the owner wants it: on a Claude plan Orchard asks "Read the logs now" before each step, and the flag waits for that tap.

## Nothing twice, nothing skipped

- **A move is written down before its program starts,** as every [action](018-artifacts.md). There is one at a time for each flag, and the store refuses a second one, also from a second Host.
- **Only a reading says that a move happened.** What the program answered is not enough. If the flag has the new share, the step begins with that reading. The old share alone cannot rule out a move that somebody undid.
- **Orchard records when it lets the program write.** It does so at the program’s last question, or before launch if the program never asks. A stop before that leaves proof that the move never ran. Older Hosts recorded the time earlier, so their interrupted moves still need evidence.
- **A lost answer** is looked up once with the question of the artifact type. If nobody can tell, the owner decides. Only turning off is tried again without that, because off twice is off.
- **A step needs its whole time in the data and not on the clock.** The source says from when to when it knows a number without a gap, and only that counts. So after a sleep of two days Orchard reads the time that it missed. A clock that jumped ahead moves nothing, because the data does not reach that far.
- **What nobody read yet can still turn the flag off.** Orchard keeps up to when it compared the numbers, and asks from there, also if it stopped right after it opened the flag, or if a yes or another approval came in between. For the step itself only what was measured since its beginning counts.
- **A clock that went back** makes the time of the step begin again.
- **A program whose artifact type [asks before it writes](../../contracts/artifact/README.md) hears a tap until then.** So a pause, "off" or a yes that ended in between still stops it.
- **Only stand-ins turn the clock.** With them a file called `clock` in their folder adds milliseconds to the time of a rollout. No other build and no other start reads it.

## The end of a flag

After 100% [the design says](../../contracts/rollout/README.md#the-end-of-a-flag) how long the flag stays in the code. The rest is one line on the card of the flag, and never a second card: out of the code, live without it, deleted. One rule in [core](../../crates/core/src/flag_end.rs) says what is so now and whether the owner may be asked, and the [store](../../crates/store/src/flag_ends.rs) asks it in the transaction of each tap.

- **In this order,** because code that still runs would get its default without the flag, and could take the feature away. If the flag is turned back before, its days begin again, and Orchard asks. That holds for every reading that was kept, also if the flag was back or gone for a moment between two looks at its end, or while its last step still went on. While the change is on its way that is said as well, because the change would give the new way to everyone.
- **It is a change like any other.** The tap takes the accepted results back and tells the agent that builds what to do. Its question says that going back takes a new change from then on. What waited for this task still counts the change from before, so nobody waits a second time.
- **Merged is not live, and unknown is never live.** Every place of the task counts, also one that it got since. One that only an agent linked can hold it and never says yes in place of the owner. Only the owner can take back their own “not merged”, even after a new yes from the repository. If the owner takes back that the change is merged, what was said about it is over too, also after it is merged again. A deployment that was taken back stops it, and the card says where. If the owner opens that work again, it stands still until the newer result is merged and runs everywhere as well: somebody missed something, and a delete cannot be undone. It also stands still if a new approval brings back the last steps that the owner went on without, because they can still find something. It goes on once they are left out again, or once their result is merged and live too.
- **Only the owner deletes.** The artifact type has it beside its actions and never among them, so nothing that names an action can reach it. The data takes a try to delete only from an action that an owner decided and nobody else proposed.
- **The tap is for what the card showed:** this flag in this version, each place with what it said, whether somebody reads it, the files that still have its name, and what its artifact type does. Before anything is sent the Host reads the flag and every place again. If one of them is another now, or cannot be read, nothing happens and the card shows how it is. The page alone decides nothing. Orchard compares all of it once more right before the program writes, by the last looks, because it can ask for a token in between. A task that was dropped meanwhile, or whose project was archived, needs a new tap, also if it is back.
- **What nobody can say is called unknown.** An artifact type that never counts who reads a flag does not hold it, because then no flag there could ever go. The card says "Unknown" beside the button. An artifact type that counts and cannot say it now does hold it.
- **The files with its name are a hint and no lock.** Orchard searches the newest base branch for the title of the flag. A name can also stand in a text or in a list of changes, and code can build it from parts.
- **A look counts from when it began.** A restart, a return to the task or project, an unclear reading, a change of places, a rollback or a correction of the merge breaks the stretch of evidence. Whoever opens a flag further or releases a waiting task can combine readings only within one stretch. To end the task every place must first say the cleanup runs there. Only then can a new look say the flag is gone. An answer already on its way cannot do that. A deletion attempt also needs a new look after it ends.
- **The artifact type names a deployment before the first answer.** Even a place that has never answered counts when the Host asks what runs everywhere and when it considers starting another task. A task can share a place with another task without sharing its merge.
- **Nothing twice.** The try is written down before its program starts. Of a lost answer Orchard looks for the flag first, for five minutes, before the owner can tap again. Only a look says that it is gone, whatever the program answered. A flag that somebody else deleted ends the card and is no error. Its absence says nothing about who deleted it. Without a receipt an uncertain attempt stays uncertain in the history.
- **The same flag at two sources is two cards.** Each has a tap of its own, so if one fails the other stays done, and the next tap is about what is left.
- **Two tasks can have one flag,** one after the other. It is not deleted while the code of the other one can still ask for it: that task has to take it out too, and that has to run at its places. If nothing takes it out there, such as after the owner kept it, the card names that task and has no button. The same holds for a task that is only linked to the flag, also by an agent, because no approved design says that its code does not ask for it. The owner can take the flag from that task. A try to delete counts for both.
- **A flag that is gone before the change is live** does not end the card, because the code that runs still asks for it. The card says both.
- **Whoever gets another variant than the design says does not have the flag.** So nobody who waits for everyone goes on because of it.
- **Once no code asks for the flag, who gets it says nothing any more.** Whoever turns it off at its source then takes nothing away, so nobody who waited is held up again, and the task still gets done.
- **A flag that Orchard only watched** gets no button. That is also so if a source refused the step, or nobody knows whether it did it, and the flag was open after that. It says that the owner deletes it at its source, and sees when that happened.
- **Keeping it is the owner's as well,** at any time but while the change is on its way or the flag is being deleted, and with a reason.
- **The wait is no work.** Nobody is asked, and the Inbox has nothing, until the days are over.
- **A task that was done before Orchard knew this stays done.** One that was still open gets for each flag what the newest approved design about that flag says, counted from when everyone got the flag.

## What the contract got

Four small things that name no product, all in [the format](../../contracts/artifact/README.md): `share`, with which an artifact type says how to give something to a part of the people and how to turn it off, `measures`, with which one says how a number was between two moments, `ends`, with which one deletes for good, and `logs`, with which one hands over what a log has of a time, and whether that is all. No artifact type learns of a schedule. Orchard asks for a share and for a time.

## Picks that the owner may change

1. In a paused project a crossed limit still turns a flag off.
2. After a crossed limit the owner is asked, also if little happened. A repair that starts by itself needs [several changes in one task](../proposals/many-changes.md#order).
3. A number that is not good makes the time of the step begin again. The other way would be to ask at once.
4. By itself Orchard turns a flag off only in the way that the owner agreed to. The other way would be to run whatever a new version of the artifact type does for "off", which is quicker and lets another program act without a yes.
5. After the approval of another design a flag that was turned off stays off, and "Begin again" is a tap of its own. The other way would be to take the approval for that tap.
6. The agent that takes the flag out waits for the owner's tap. That it begins by itself after the days, and that two flags leave the code side by side, comes with [several changes in one task](../proposals/many-changes.md#order).
7. A flag that Orchard did not open is not deleted here, whatever its artifact type can do.
8. A step is a share in percent. A group such as "the team" needs a word in the contract, and comes with the first real product that has them.

## Not taken

| Instead of this | Why not |
|---|---|
| A [rule by itself](018-artifacts.md#who-may-trigger-an-action) with a step and hours, which a flag can have already | It knows one artifact. This rests on three, for a time, and has a memory. |
| A run that is a phase of the task | Then it would hold the end of the task, have its files, and count as its work |
| Numbers in the fields of an artifact | A field says what is so now. After a sleep nobody would know what was in between. |
| The artifact type says whether a number is good | Then the limit that the owner approved would be a matter of the program |
