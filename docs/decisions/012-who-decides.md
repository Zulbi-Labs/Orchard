# 012 · Who decides at a checkpoint

Proposed on 2026-12-23 for issue old-107. The owner decided the direction: the owner may let the Lead decide, and that is a setting. The rest are picks of the project lead. **Built:** the Lead can accept results where the owner allowed it, on the page "Who accepts results". Orchard can also accept a step after all checks pass, where the owner allows that with “Approve and start”: see [The checks accept a step](#the-checks-accept-a-step). Until the owner chooses one of these, they decide everything.

A checkpoint is a place where work waits for a yes or a no. Each has one of these choices:

| Choice | In a file | Meaning |
|---|---|---|
| You | `owner` | Always so if nothing is said |
| The Lead, and you when it is unsure | `lead_when_sure` | The Lead decides. [What always goes to you](#what-always-goes-to-the-owner) and [reasons for doubt](#what-unsure-is) go to you, with its recommendation. |
| The Lead | `lead` | The Lead weighs the doubts itself. What always goes to you still does. |

**For now only accepting a result can be handed over, and only as `lead_when_sure`.** A design stays with the owner, and a step that [designs](022-design-phase.md) cannot be handed over either: nobody accepts its result, only the owner's yes to a design ends it. `lead` comes after it was counted what reaches the owner.

**Not checkpoints, and always the owner's:** creating a task or accepting the Lead's list, questions about a decision or a permission, waits that get looser, going on without a phase, dropping, completing an initiative, reopening what was accepted, and every setting. So each task has at least one tap of a person.

**Accepting comes before the review,** because the review looks at the accepted commit. So "the Lead accepts Implement" means "good enough to be reviewed". A task counts as `accepted` for others only when every phase is accepted or left out by the owner.

**Accepting a result starts and sends nothing by itself,** whoever accepted it. Where the owner taps “Accept and open the pull request”, [that tap says both](014-publishing.md#one-tap-for-both). The next phase needs a tap, or a start that was [approved beforehand](003-dispatch.md#what-the-owner-approved-beforehand). Since 2026-12-25 “Approve and start” does that for the whole task.

**A question needs an answer in words.** “Something else” without any is refused, on the page and in the Host. An answer of the owner also [lets the phase go on](003-dispatch.md#an-answer-lets-its-phase-go-on).

## Going on without a phase

Verify and Review are one more agent each. For one changed sentence that can be too much, so one tap goes on without them.

- **Only the last phases, all of them together, and only if each just reads.** Then the accepted files are the same either way.
- **It is no accepted result,** and it is said wherever it counts: beside the phase, in the news, and in the text of a pull request. It never holds as `independent_review`.
- **It ends** when any accepted step of that change is reopened or a design is approved again. The owner can also bring the phases back until the work was sent or merged.
- **Only the owner can do it.** No Lead, worker or workflow has a word for it.

## The workflow suggests, the project counts

1. **A workflow only suggests,** also one of Orchard's own. Otherwise attaching a folder would give away the right to decide.
2. **The owner confirms it for a project,** each checkpoint stricter or looser than suggested. Only that list counts.
3. **It is for exactly what was on screen:** the project, the account of its Lead, and the whole text of the workflow with its skills. If any of it changes, the owner decides again until they give the right anew. So nobody gets a softer review by editing a file. An update of Orchard that changes a ready workflow asks again too, and has no way around it: who does a step is a part of what was confirmed. The tap for the new text ends the setting for the older one, also for tasks that still run with that.
4. **It is looked up at each decision,** and not kept by the task. So taking it back reaches older tasks too, at once, and also a yes that is on its way. Each setting has a new number, so an old yes never counts under a new one.
5. **Only the owner changes it.**

## The checks accept a step

The project lead chose the default on 2026-12-30.

“Approve and start” has one more line: “Accept a step by itself if every check passes”. It is ticked, and only [one place](../../web/src/screens/ChecksAccept.tsx) says so. With it, a step whose checks all passed on exactly the commit of its result is accepted, and the next one starts by the same yes. So the owner is asked at the end of each change.

- **It belongs to the yes to one task,** and ends with whatever [ends that yes](003-dispatch.md#what-the-owner-approved-beforehand). A yes from before says nothing about it, and neither does an older page. Then the owner accepts each step.
- **Never a review, a design, or the last step of a change.** The same goes for a step unless the same yes starts the next step of that change.
- **What the project says comes first.** Where the owner set who accepts a workflow, “You” as well as the Lead, no yes has this line, whichever came first, also in a task with another text of that workflow. If that setting ends later, however it does, the results of those tasks are the owner's. Only a yes from after that can have the line again.
- **Where the owner stepped in, the step is theirs:** once they opened it again, asked for changes or wrote about its result, no check knows what they wanted. The same goes for a step that had begun when they opened one before it. One that had not begun starts from what they accepted then.
- **“Always needs a person” wins over all of it.** The same step that stores the acceptance asks for that.
- **The page names who can accept each step up to the last one selected.** The Host names the steps the Lead may accept after a manual start, including one already running. It also names the steps the checks may accept if the same approval starts the next one. The owner accepts the rest. A step that starts or ends while the page is open changes the answer. On a list the tick names each task and step. If the names change in either direction, the owner sees the list again.
- **The commands on the page count.** If they change before the tap, the owner reads them again. The task keeps its checks when the project changes. Taking the new commands ends the old choice for good. The page offers that choice again and only a tick at this tap gives it for the new commands.
- **Never without a check,** or if one failed, was skipped, or nobody saw how it ended. What failed goes back first as long as [a try is left](003-dispatch.md#a-failed-check-goes-back).
- **Every sign of [“unsure”](#what-unsure-is) asks the owner,** except that a Lead could not read a file, because the checks do not go by reading. Nobody looks at the change before it is accepted, so a named gap asks in every step, also in Verify.
- **A changed `Makefile`, script or setting of a tool asks too,** by its [name](../../crates/core/src/touched.rs), because it can say what a check runs and nobody reads it first. A Lead reads it, so there it is only named. A test that only looks like one by name stays named. A file named by the checks needs the owner.
- **Orchard looks once at each result,** as soon as every check has ended, or nothing will run it any more. What it left to the owner stays theirs, also if a check passes later. A pause holds the look until the project goes on.
- **A repair is another commit,** so it needs its own checks. An acceptance never moves to it.

The last question and Home name every step Orchard accepted and the tests or scripts those changes touched. A changed check script stays named there even after the owner decides that step. If the search ends early, both places keep the known names and say that the list may be incomplete. The page says “by Orchard, because every check passed” and names what the same change touched of the tests, the news say it too, and the owner can reopen the step. A right of the project to [open a pull request by itself](014-publishing.md) still needs that the owner accepted every step.

When the owner decides, the task and Home name every step that Orchard accepted. A step that was reopened drops out of that list.

The [rule](../../crates/core/src/accept.rs) and the [step](../../crates/store/src/checks_accept.rs) have a [test](../../journeys/checks-accept.rs) for each of these, and [another one](../../journeys/nobody-taps-between.rs) plays a whole task.

### The checks of the pull request count too

Once [a draft of the work](014-publishing.md) is there, the checks at its place look at the same commit. They count like the project's own ones, for the last step that changes files and for each one after it, whether the checks or the Lead accept it. The page says “The checks on the pull request count too.” An earlier yes without that sentence does not have it.

| What they say about exactly the commit that Orchard sent | Then |
|---|---|
| All passed | The step goes on as above |
| One failed, and all have ended | [A try](003-dispatch.md#a-failed-check-goes-back), with the end of what it printed as data. Without a try the owner is asked. |
| One runs or waits, nobody could read them, or the commit is still on its way | Orchard waits, and asks the owner after three hours on its way, and after three more once it is there. The time of a result counts only while Orchard runs, so a computer that slept asks nothing by itself. |
| One was cancelled, ran out of time or wants something from a person, such as a workflow that waits for a yes | The owner is asked |
| Nothing runs any more, and one was skipped, neutral or never there, or there is none at all | After ten quiet minutes the project's own checks decide, and Orchard names those that did not run |
| The commit cannot get there without the owner, or nothing can tell how they stand | The owner is asked |

Orchard counts each named job for the same commit, workflow and event separately. A skipped job leaves the last answer in place. One still running must finish, even while the workflow waits for its next job. For two answers from the same job, the attempt that started later counts. A failure still counts. If a workflow waits for approval, never starts or runs out of time without showing a job, it needs an answer for the same event. A job that only ever skipped cannot give that answer, even if another job passed.

Only a cancellation can be replaced across different job names. For the same commit, workflow and event, Orchard leaves out a cancelled run or job while a higher run number is at work, even before its first job appears. The cancellation stays out if that run succeeds with at least one answer beyond skipped or neutral. A failed or cancelled replacement gives no such answer. Orchard still names jobs that only skipped among those that did not run.

**Why one that does not run stops nothing.** Many projects run their large checks only once a pull request is no draft any more, and this repository is one of them. Orchard opens only drafts, so asking then would ask at every task, and nobody would read it after the third time. The project's own checks passed on the same files, and whatever the place demands still has to pass before the merge, where nothing changes.

- **Never without the project's own checks.** They have to pass on exactly that commit, or the owner is asked.
- **What did not run is named** beside the step, and again beside the question at the end. A new commit, another set of checks or a break in what Orchard can read starts the ten minutes again.
- **If a check begins after Orchard or the Lead accepted a step,** the next automatic start waits for it. A pass or a new quiet period with no failure lets it go on. A failure, cancellation or timeout ends the automatic starts and asks once, by name. The accepted step stays accepted and uses no try. The owner can start the next step by hand. A step that started already goes on, and a step the owner accepted holds nothing back. The last question still names the check.
- **Orchard asks for the end of a log once for each time that a commit fails,** and only for a yes that can send the work back.
- **What was left to the owner for a reason stays theirs.** A check that ends or fails later does not take it from them. That holds also if a try is left, if the Lead left it to them, and if they then sent the commit themselves. A result without such a reason only waits for their yes, and a check that fails late can use a try.
- **Once the yes has ended nothing waits for them.** What failed or did not run is still named, and the Lead accepts nothing past one that failed.
- **Work without a pull request waits for none.**

The [rule](../../crates/core/src/request_checks.rs) and the [step](../../crates/store/src/request_checks.rs) have [a test](../../journeys/request-checks.rs) for each line. The artifact type says [how its checks stand](../../contracts/artifact/README.md#its-checks).

## Conditions

They are always about exactly the commit of the result and the approval in force.

| Condition | Holds if |
|---|---|
| `checks_passed` | The project has at least one check, and every one passed |
| `independent_review` | The phase that the workflow [marks as the review](#what-makes-a-review-independent), after the last change, ended with [`clear`](#the-word-of-a-review). It counts only together with `checks_passed`. |

- **Unknown is not a yes.** What failed, is missing or still runs sends the decision to the owner.
- **A no is stronger than a later yes about the same commit.** Otherwise a Lead could ask until somebody agrees. A repair is another commit and ends it.

### The word of a review

A phase marked with `review` ends with `clear`, which means that nothing has to be repaired before going on, or with `findings`. What it found stands in a list of findings, and its gaps name only what it could not check. For a design see [022](022-design-phase.md) too.

- **It is the reviewer's word.** Orchard knows who said it and about which commit, not if it is true. The page never shows it as a check that passed, and the owner still decides about the result.
- **Orchard refuses a result without it,** and one whose gaps do not fit. A phase without the mark cannot have the word.
- **What Orchard checks itself is no gap.** That a command of the project cannot run inside a run stands in the summary. Otherwise `clear` would hardly ever come. So `clear` never says that such a command passed.
- **`clear` can come with small findings.** They do not take the result from a Lead that may accept it, but it has to read them first, like every other part.
- **Reviews from before there was a list** have what they found in their gaps. Nobody can tell that from what was not checked, so the page says that it can be either.
- What an accepted review found and its gaps stand in the [text proposed for a pull request](014-publishing.md). That is wanted.

### Whether the change stayed inside the design

The review of a change also says `inside`, or `outside` with each part that the approved design does not ask for.

- **It is another question than `clear`.** A part can be good and still be something that nobody approved.
- **Outside goes to the owner, and so does no word.** It holds whatever conditions were named, and the Lead cannot overrule it. A reviewer that cannot tell leaves it out, because one that is made to answer would guess.
- **One among several is enough.** If any review of the commit says outside, a later or another `inside` changes nothing until there is another commit or approval. Sending back or replacing a review leaves its unanswered question open. Only a later `inside` from that same step on the same commit and approval settles it.
- **A review only claims it.** The owner sees the parts in the reviewer's words beside the result, with who said it, and Orchard compares nothing itself. No review widens a design. If the owner accepts the result, the design stays as it is.
- **It is asked only about an approved design.** The review of a design comes before there is one, and nobody approved one for [somebody else's pull request](016-review-of-others.md). A result that nobody reviewed yet, such as that of Implement, is not held up by this, because [accepting comes before the review](#012--who-decides-at-a-checkpoint).
- **A review from before Orchard asked is unknown.** During the update, a result with such a review goes to the owner even if the Lead already read it. A late yes from the Lead is refused. The results of later steps on the same commit go to the owner too, unless the review ran again.
- **The [text proposed for a pull request](014-publishing.md) leaves these parts out,** because they say what the owner approved and nothing is missing.

### What becomes of a finding in a change

The owner reads the findings beside the code and chooses for each: follow, set aside or ask, with their own words. One tap sends them to the agent that made the change, and it goes on.

- **A review counts for exactly the commit that it looked at.** A repair takes the review away as a result, so the step has to run again before the task is done. Until then its findings stay on the page, which says that nobody reviewed the newer commit. An agent can say that a finding is repaired, and that says nothing about a review.
- **The repair is not reviewed by itself.** The owner starts the review as they start any step that ran before. One that ran after each repair could go round for ever at the owner's cost.
- **The words of a finding are data.** The reviewer read what strangers wrote. So the owner's note has only the numbers and the owner's own words, and the findings stand in the brief beside it, each with what the owner chose.
- **The agent gets only what was sent,** without what was set aside, and can answer only that: repaired, not followed and why, or an answer. What the owner sets aside later is not its to answer any more. It says so together with its result or not at all. After an answer to a question the finding is as open as before, and the owner chooses again.
- **Only the newest review of a step can be sent,** and only to the last step before it that changes files. After the newest one went back to its reviewer there is none, and no older one takes its place.
- **A choice belongs to the result that it would send back.** So one that nobody sent, or whose answer was lost, is not there again once the agent has said something new.
- **Both ways to look at it are one:** beside the code or in the code, the same findings, choices and words. This browser remembers which one the owner took.

### What makes a review independent

- **It starts fresh,** with only the brief that follows from the confirmed workflow.
- **Maker, reviewer and Lead are three different runs.** A run that made any part of the change, or was the Lead of this project, reviews nothing.
- **The Lead did not steer it.** If it answered a question of the review or wrote to it, or if Orchard cannot tell where a part of it came from, the owner decides.

The three may use the same model. This keeps out a reviewer that the Lead talked into something, and not a mistake that all of them make.

### Several reviews of one commit

For [reviews together](003-dispatch.md#reviews-of-one-change-together), `independent_review` needs a clear, independent word from **each** reviewer in the approval, on that commit. A missing word leaves the question open. One finding outweighs any number of clear words. Two people who report the same gap each keep their own line. The owner can send findings back together only after the last word arrives. A repair needs every review again.

## What always goes to the owner

Also with `lead`. For the checks, 4 to 7 do not apply, because no Lead is asked and the yes itself is for steps that start by themselves:

1. No setting is confirmed, or it was taken back.
2. A named condition does not hold.
3. A check failed, is missing or still runs. Accepting despite a check is the owner's alone. After a failed one the filled button asks for changes, and accepting stands beside it (2026-12-26).
4. The Lead wrote any part of it, or nobody can tell who did.
5. Saying yes to a design would close an open question that only the owner can answer.
6. A run that started by itself made it. So a phase has either a start by itself or a yes of the Lead. A try is such a run too.
7. The Lead hands it up, cannot run, or did not decide [within 15 minutes](../../crates/core/src/lead.rs). An idle Lead is never a yes.
8. It is [the review of a pull request](016-review-of-others.md#the-code-of-somebody-else), whose author can steer what the reviewer says.

### Small edits of an approved design

**Agreed with the owner on 2026-12-21, not built.** Until then every edit of an approved design goes to the owner. It first needs a comparison that can be relied on (old-10), because the present one misses reordered sections.

| The edit touches | Careful | Balanced, the default | Hands-off |
|---|---|---|---|
| Typos, wording, layout | Lead, listed | Lead, listed | Lead, silent |
| Details outside the parts below | Owner | Lead, listed with Undo | Lead, listed |
| Acceptance, scope, or anything the owner answered | Owner | Owner | Owner |
| Money, permissions, personal data, release | Owner | Owner | Owner |

The last two rows cannot be changed. Whoever wrote an edit cannot pass it.

## What "unsure" is

A Lead can always say that it is unsure, but it can also be sure and wrong. So with `lead_when_sure` the Host also looks for signs:

- The result names a gap, or a review of this commit found something or gave no clear word.
- A review of this commit says that a part of the change is [outside the approved design](#whether-the-change-stayed-inside-the-design), or did not say whether one is.
- The Lead answered a question itself in this phase. It would accept what rests on its own reading. If the same agent does several steps, an answer in one of them counts for all, also after a new agent took over.
- The change touches a file whose name stands in a check's own command, or one that agents follow, such as `AGENTS.md`.
- A check changed or ran again after Orchard looked at the change.
- The Lead cannot read all of the change, or Orchard cannot tell what it touches.
- The brief or the approved design says something under Money, Permissions, Personal data or Release, or Orchard cannot read a heading for certain. Where an agent designs, the Lead and Orchard both check the brief that this design came from, even when a different brief was accepted later. The reason names each text that caused the doubt.

**Since 2026-12-30** the Lead also has to leave such a result to the owner when only the separate brief says it. The design can omit something the owner wrote. On upgrade, open offers affected by this change return to the owner. Decisions already made stand.

**They are signs and no proof:** a worker can leave out a gap, and a design can change what customers pay under the heading Scope. Whoever has work where that must not happen picks "You". Most honest results name a gap, so this still asks often. That is meant. Orchard counts which sign sent how much to the owner. Nobody adds another sign before that was looked at on real tasks. The one about the approved design is an exception that the owner asked for on 2026-12-28, because no other sign sees a good change that nobody wanted.

## The Host enforces it

In the step that stores the Lead's answer, the Host compares everything that [the owner's tap](005-join.md) compares, the ID of each review it rests on, the number of the setting, the run and account of the Lead, and everything that would send it to the owner. If something changed, nothing is accepted.

**Kept with each decision:** who decided and under which setting, the commit, the approval, each check with its attempt, each review with its word, and the Lead's reason or why it went to the owner. The page says "Accepted by the Lead", as news and not under "Needs you".

The [rules](../../crates/core/src/accept.rs) and the [step](../../crates/store/src/lead_accepts.rs) have a [test](../../journeys/lead-accepts.rs) for each way around the owner. What closes the less obvious ones:

- **Accept something else than it read:** its yes is refused until it was given [every part](../../contracts/worker-tools/README.md#the-lead-and-a-result), and names one result.
- **Accept what nobody asked for:** one review that says outside, or nothing about it, gives the result to the owner.
- **Accept its own work, or steer the review:** only a worker makes a result, only the Lead has the tool, and an answer of the Lead in that phase sends the result to the owner.
- **Tire the owner out:** the Lead cannot send work back, so no round goes on without a tap.
- **Decide while the owner is at it:** whoever is stored first counts. The owner can reopen what the Lead accepted.
- **Work on another account:** the setting names the account. Another Lead, or other settings of an account that is paid by use, end it, and it never comes back by itself.

### What a worker can weaken

Only [ordinary files](../../crates/core/src/touched.rs) can go on without you. A file at the top of the project needs you unless it is a plain document. Settings, build files, scripts, executable files, links, submodules and unknown kinds need you too. Orchard asks about hidden names, names it cannot compare as plain text and folders for tools. It looks for setting words in every part of the path, regardless of letter case. Data files need you outside folders for test data.

Orchard asks when the approved command names a changed file or a folder on its path. It also looks for the file name with its ending in files the command names directly, at the commit of the result. If it cannot finish that comparison, it asks you.

Ordinary code and tests can also change what a check proves. Orchard cannot see whether a test became weaker or find every test by name. That is why a review and the last step are never accepted by checks. The last step names the changed tests that Orchard recognizes, including test data and snapshots, and lists other files the checks may use separately. Acceptance gives no right to run, publish or merge.

On the same 30 merges, reading every file with the same name let 21 through and following a path from the project root let 23 through. Requiring ordinary files and folders let 18 through. The other changes touched scripts, settings, data, agent instructions or names in the checks.

The independent review can also catch a name a program computes or code that behaves differently while it is tried. Whoever cannot live with it picks "You" for the Lead, and for the checks says that accepting [always needs a person](021-needs-a-person.md).

### The "no" of the Lead

**Only a check sends work back without a tap,** and only as often as [the owner's yes](003-dispatch.md#a-failed-check-goes-back) says. A result that goes back that way is not offered to the Lead. Accepting stays a decision.

**The Lead writes the words, and the owner sends them.** When it leaves a result to the owner, it can add what is wrong, where, and how one sees that it is repaired. "Send back" has these words in its field, marked as the Lead's. The same tap lets the phase go on, so each repair that the Lead asks for has a tap of the owner.

If a repair in the words of the Lead may ever start without a tap, the Lead needs a "no" of its own. Then it covers only what the Lead could also accept, the same commit goes to the owner, and so does the third "no" in a row.

## Ready, merge and deploy, later

Each gets its own choice and conditions, and the format refuses them until Orchard can do them. Accepting never merges, and merging never deploys. Each is about one exact version, waits for its waits first, and happens at most once: if the answer gets lost, Orchard looks before it tries again.

## What remains

- **A text can talk the Lead into a yes.** Checks and a review make that harder, because the Lead writes neither. They do not show that the Lead judged for itself. The page says so where the owner confirms.
- The reviewer may be the same model as the maker and miss the same mistake.
- How often normal work reaches the owner is not known.
- Each change of a pack asks again in every project that handed something over. So does an update of Orchard that changes its own skill for workers.

## Open, for Drew

**May the Lead be started for such a decision?** Today the [rule for questions](003-dispatch.md#a-question-may-start-the-project-lead) holds, so a Lead on a Claude plan gets no result at all, and the owner decides. Proposed: the tap that approves a task to start by itself also covers one start of the Lead for each result that it decides, if that tap named it with the account.

**Later:** giving a result to a Lead that already runs is no start, so a Lead on Claude could have one while it runs.

## Not chosen

| Instead of this | Why not |
|---|---|
| The project can only be stricter than the workflow | The owner sets the project. They would have to edit a pack to give more. |
| One switch "the Lead decides" for a project | It would include merging and deploying as soon as Orchard can do these |
| Confirm again only if the phases change, not their skills | The skill of a review is most of what the review is |
| How sure the Lead is, as a number | The Host cannot check it, and a model is often sure when it is wrong |
| An agent that decides in place of the Lead | A review phase already gives a second opinion |
