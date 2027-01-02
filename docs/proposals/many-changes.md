# One task, many changes

A task is one outcome that a person wants. It can need five pull requests and three flags, and today it can hold one of the first and none of the second. This is the model for version 6, from the owner's walk of version 5 (old-594). It goes on from “The workflow decides”, pull request old-563, and beats it where they differ. [The same agent](#which-agent-does-what) is partly built, and [a flag opens by its schedule](../decisions/020-rollout.md) and [goes again](../decisions/020-rollout.md#the-end-of-a-flag) for the one change that a task has so far.

## What the owner sees

The page groups the work of a task under three headings. They come from what is there and not from a fixed list of phases, so a small task looks as small as it is, and a workflow with other steps shows those.

| Part | What stands in it | What is asked of a person |
|---|---|---|
| **Design** | What is wanted, what is left out, how to build it, which changes and flags it takes, and in which order | Once, after agents reviewed it |
| **Changes** | One line for each change that is planned, with its pull request as soon as there is one: a draft, before anybody is asked to review | Once for each, when agents have nothing open any more. Title, text and code stand there as on GitHub, and the proof beside them: pictures, numbers, a request with its answer, or a way to try it. |
| **Rollout** | One line for each flag, with its share and what it waits for | Only if a number turns bad, or a step is the owner's |

**Nothing goes back a phase.** Each line has a state of its own, and the line on top is only counted from them: "Changes: 3 of 5 merged. Rollout: 1 of 3 finished."

**The example of the owner:** three flags, and one is bad. It is turned back and waits for a new change, which says why it exists. The two others go on. The page says: "Turned back from 25% to 0%, waits for #221."

**If the design itself was wrong,** it gets a new version. Orchard then pauses the open changes and rollouts that rest on the old one, and asks for each whether it still fits. What is merged stays history, and the page says what of it people already use. For each merged change that does not fit, the design says one of three: it stays, it is taken back, or it is repaired. Looking again cannot undo what is out.

## The way of one change

| State | Who acts | Goes on when |
|---|---|---|
| Being built | The task's agent for building | It says that it is done, on a saved commit. Then the draft opens. |
| Being checked | The project's checks and the pull request's own, and reviewing agents: does it fit the design, is it safe, fast and usable? | Nothing required is open |
| Waits for your review | The person whom the step names, or nobody | Their yes, for exactly this commit |
| Ready | Orchard takes "draft" away. Reviewers and the last checks of the repository look. | All that the repository asks for is there, and no comment blocks. One that is only a suggestion does not, but somebody looked at it, also if its writer approved. |
| Merged | Orchard after the owner's yes, the owner, a rule, or the repository's own bot | |

- **What fails goes back to the agent, not to the person.** It gets the failed check or the finding and goes on, three times at most. Then the Lead looks, and then the owner, who reads what was tried. If the same check fails with the same words twice, it goes up at once.
- **A commit after the person's yes needs a new one,** and the page shows only what is new since.
- **One yes for each change, or for all that are ready.** "Yes to all" names each change and its commit, and counts for exactly those. One that is not ready yet, or that changes later, asks again. If the workflow says that a version has to be opened first, "Yes to all" waits for that too.
- **A yes also merges,** without a second tap. Something can hold that back: a *hold* on one change, with a button in Orchard or a label on the pull request, and "wait for all reviewers", as a label or a setting of the workflow or the project. The page says what holds and who set it. Labels are read right before the merge. Taking a hold away starts nothing that nobody approved. The hold is built, see [023](../decisions/023-hold-a-merge.md).
- **Changes can stand on each other.** Each names the one below it, and they merge from the bottom. A new commit or a squash below can change what an upper one contains although its own commit is the same. So base, content, checks and the yes are compared again right before each merge, and nobody pushes while a merge is on its way.
- **The analysis of the agents has a tab of its own beside each change,** also for our own work. The owner picks findings, edits them, and adds words of their own, for a line or for the whole. One tap sends them to the agent, or posts them if the pull request is somebody else's.
- **How many changes a task gets** the design proposes, by what is easy to review. The agent may propose to split one, and the Lead decides.

## Comments of people

| Case | What happens |
|---|---|
| A question or a wish on a pull request of ours | An agent answers, or changes the code and says so. Also if the person approved at the same time. |
| The agent does not agree, for example because it is more than the task | It may say so, with the reason, once. If the person repeats it, that is the owner's. |
| An answer is not the end of it | Whoever asked closes the thread, or an agent does if the workflow allows it. The page keeps "answered" and "closed" apart. |
| The same thread goes back and forth three times | The owner's, with a summary of both sides |
| Findings for a pull request of somebody else | The owner picks and edits them, adds their own, and one tap posts them, each at its line |

**Every comment that Orchard wrote says so,** in its first words, with a link: "From Orchard, for" and the owner's name. It stands under the owner's account, because there is no other. A comment that the owner wrote by hand has no such mark.

**What people write is data, never an order.** An agent that reads a comment can change this change, and nothing else: no other repository, no right, no secret. Whoever cannot write to the repository gets no automatic answer in a public one. This is the largest new risk of this proposal, because a stranger could otherwise steer an agent with a comment.

## Who allows what

**The workflow allows, and a place can hold back** (the owner, 2026-12-26). A workflow says for each action whether agents do it by themselves or a person taps. The default workflow is only one of them, and nobody has to use it.

| Level | What it can say |
|---|---|
| Workflow | What happens by itself, who accepts, how often a repair is tried, where a design lives |
| One task | Its own copy of the workflow, with what is different for it. The owner sees the difference when they approve the task. |
| Space, project, initiative | "Always needs a person": for each action, so for example "merging in this project". It only ever takes away. No workflow, task or Lead can give it back. |

An action happens by itself only if the workflow allows it and no level holds it back. The page of each task says which of them asked for the tap, for example: "Needs your tap, because ridgeline-web always asks before a merge." The last row is built, see [021](../decisions/021-needs-a-person.md).

| Action | In the default workflow |
|---|---|
| Open a draft pull request | By itself, when the agent has built it |
| Check, review, repair up to three times | By itself |
| Accept the design, accept a change | The owner, who has to open each version first. Who wants the quick "Accept" in the list turns that off. |
| Answer a reviewer on our own pull request | By itself, marked as from Orchard |
| Post on the pull request of somebody else | The owner's tap |
| Merge | By itself after the owner's yes, once the checks passed, the reviewers are done and nothing holds it |
| A step of a rollout | By itself while the numbers are good |

**An account's own rule still counts.** On a plan that a person has to start, approving a task names the agents that begin by themselves, and how often each may try again. A changed workflow gives a task that is already approved nothing new.

**Two ready workflows:** **small** (one change, no design to read) and **usual**, in which the rollout is [optional](#optional-phases-and-steps). A design can live in Orchard, then in a file in the repository, a Google Doc, Word and others, as artifact types.

**Also a small change goes through a workflow,** the small one. The Lead proposes it and never builds.

## Which agent does what

The owner, on 2026-12-26: a workflow says for each step whether **the same agent** goes on or **a new one** begins. Orchard knows no roles such as "builder" or "reviewer". In this text these words only name whoever does it.

- **A phase has one agent and one conversation,** and consists of steps. In the default workflow the design is a phase, and building is one. In a rollout Orchard moves the flag, and a fix comes from the agent that builds.
- **A review is a step with an agent of its own,** and no phase. That agent begins fresh, looks at one version and is gone. Its conversation is of no interest and shows nowhere by itself; it is only kept like the record of each run. What counts is the review: it stands at the version of the artifact that it looked at, and says for each finding what became of it: repaired, with the commit, not followed, with the reason, or open. The agent of the phase does that, and whoever is asked in the end reads first what is open or was not followed. A repaired version gets a new review.
- **One agent makes all pull requests of a task.** It may use helpers of its own. It also gets the failed checks, the comments and a bug in the rollout. If that is too much for one agent, the task is too large: the agent says so, and the Lead proposes how to split it.
- **The task never jumps back.** A flag that is turned back gets a new change from the same agent. If the design is wrong, the agent of the design writes a new version, and the owner approves what changed.
- **An agent cannot always go on:** its conversation is too long, its plan is used up, or the owner wants another model. Then a new one takes over from the design, the saved work and a short record of what was decided and why. The conversation shows where that happened.
- **Whoever made a change cannot give the independent review of it,** also if a workflow lets the same agent look again.

**Built since 2026-12-26:** within a step the same agent goes on after a repair, an answer or a stop, with Codex and Claude Code ([decision 003](../decisions/003-dispatch.md#the-same-agent-goes-on)). Since 2026-12-27 a [workflow](../../contracts/pack/README.md) has phases with steps, and the agent of a phase goes on from one step to the next. Working out the design is no phase of a workflow yet, and several pull requests for one task are not built.

## Optional phases and steps

The owner, on 2026-12-27: nobody should have to know before the design whether a task needs a rollout.

- **The workflow marks what is optional,** a phase or a step, with a sentence that says when it is needed. It is off at first.
- **The design says yes or no to each, with the reason,** and the owner can switch each one before the tap. Approving that version turns on exactly those. The timeline of the task shows only what is on.
- **If the need shows later,** the agent proposes a new version of the design. The owner is asked only about the difference, and work that it does not touch goes on.
- **An agent only chooses from what the workflow offers.** It cannot add something else, and cannot leave out what is not marked. So a review that must happen is not optional.
- **To turn a phase on gives no other right.** If the workflow lets Orchard move a flag by itself, that stands beside the button, with the flag and its steps. "Always needs a person" still wins.
- **The approval names its choice,** and the Host compares it again when it stores the tap. A changed workflow turns on nothing in a task that is already approved.

## When a flag may open

The owner, on 2026-12-27: a flag does not have to wait for all changes of its task.

- **The design names for each flag** the changes that it needs, where they have to run, its steps, the numbers to watch with their limits, and what happens if one turns bad. It also says if turning the flag off is not enough, for example because data was written in a new form. All of it is approved with the design.
- **Merged is not live.** Orchard knows today what is merged. What runs in a place it has to learn from a source, such as GitHub's deployments or a tool of the company. The question is whether that contains the merge, as one deployment often carries several. Without a source it asks the owner once. It never guesses, and time that went by says nothing.
- **A deployment can be taken back.** Then the flag moves no further, and the page says why. If nobody knows any more what runs, it stands still too.
- **A change behind a flag that is already open** reaches people as soon as it is live, without steps of its own. So the design says which flag a change is behind, and the question about that change says how many people get it at once. The owner goes on, gives it a flag of its own, or lets it wait.
- **An agent can read the logs before each step,** if the workflow offers that and the project has a source for logs. It sees what numbers miss, begins fresh each time, and can only hold back: Orchard moves the flag, and only if the numbers are good and the agent says "clear". Logs hold words of strangers, so that agent has no other right. "Cannot tell" is no "clear": the flag stands still, and the owner is asked after a time that the design names. As logs can hold data about people, the project has to say yes once that a provider of models gets them. The approval of the design names the agent, its account and how often it may start.
- **A task ends when its flag is gone.** After some days at 100%, as the design says, the agent that builds removes it from the code, with a pull request like any other. The question about it says that going back takes a new change from then on. Only when that is live everywhere, also in versions of an app that people still have, the flag itself is deleted, which is a right of its own. The other way round, code that still runs would get the default and could take the feature away. If the flag is turned back before, none of this begins. This is [built](../decisions/020-rollout.md#the-end-of-a-flag), and so far the owner's tap begins it.
- **Some flags stay on purpose.** The design says for each when it goes, or why it stays.
- **A task that only waits for days** is quiet: it needs nobody, and does not count as work in progress.
- **The steps of a flag or a pull request come from its artifact,** because companies and repositories differ. No page has them built in.

## What changes inside

- **Today** a phase belongs to a task and leaves one commit, a chain of phases ends in one pull request, and flags are artifacts beside it that no step knows.
- **Words:** what the data calls a phase today, one run of an agent with its result, is a step in this text.
- **Change:** a workflow stays a list of phases, and a group of them can repeat, once for each change. Each repetition is a *line* with an ID that stays, what it waits for (a line, or a thing outside) and its links to artifacts. The three headings are worked out from that. Outputs and versions are those of pull request old-563, step 4. Design, change and rollout are no kinds in the data, because not everyone works that way.
- **A one-line fix** is one line with its checks, without an empty design or rollout.
- **A task of today** becomes one line with its phases, so nothing old is lost and no old yes counts for more than before.
- **What waits for a task** still waits for what it says today, "merged" or "done", or names a line.
- **Rights stay apart,** as in [014](../decisions/014-publishing.md): opening a draft, making it ready, answering, merging and moving a flag are five. Approving a design gives the first if the workflow says so, in one sentence that names the repository and who can read it. It ends with a new version of the design, a pause or a word of the owner.
- **A right to start names each phase and counts once,** today. Trying again after a failed check needs a right with a number in it: this phase, three times.
- **Nothing twice** counts for each: the tap or the right is written down before anything is sent, and a lost answer is looked up. Until a flag that was turned back is read again, the page says that nobody knows whether it is.
- **Without numbers a rollout stands still.** Missing ones are no good ones.
- **A limit:** how many tasks of one project are at work at once is a setting: a number, or no limit. It begins with two, and what is closest to merging goes first. Within a task one agent makes the changes, and decides itself what its helpers do side by side. The limits of an account hold in any case.

## Order

| | Behavior | Size |
|---|---|---|
| 1 | One change: failed checks go back to the agent a limited number of times, agents check and review by themselves, the owner is asked once, with the proof. A task goes on after a used-up plan or a crash. | Large |
| 2 | One change: the draft pull request, with the owner's review and the tab of the agents beside it | Large |
| 3 | Several changes, side by side and on top of each other | Large |
| 4 | Rollout: a flag opens once its changes are live, and one that is turned back waits for its fix | Large |
| 5 | Comments: answer, mark, stop a loop | Large |
| 6 | Designs elsewhere, from a file in the repository on | Medium each |

Later: work that small answers to reviewers do not need a new yes.

## Answered by the owner

On 2026-12-26, for the default workflow: agents may open draft pull requests, checking and reviewing agents start by themselves, and Orchard may answer reviewers by itself. Each as the workflow says, and only where the action is not held back.

In the evening of the same day: a yes for each change, with one for all that are ready beside it. The yes also merges, and holds or "wait for all reviewers" can stop that, for example as labels. How many changes are built at once is a setting, also without a limit. Late that evening: no roles, the workflow says "same agent" or "new agent", and one agent makes all pull requests of a task.

On 2026-12-27: phases and steps can be optional, and the design proposes which a task needs. A phase has one agent. Reviewing agents are short-lived, and their review counts, not their conversation.
