# 018 · Artifacts and their artifact types

**Decided on 2026-12-25.** The format is in [the contract](../../contracts/artifact/README.md). This has the reasons. It replaced the subscriptions of [decision 002](002-artifacts.md), and the artifact types and connectors of [decision 010](010-private-extensions.md).

## Why

Work rests on things outside: a pull request, a feature flag, a document. Orchard has to show them, tell the right agent when something matters, and act on them once the owner allows it. Somebody who has another such thing must be able to add it in one folder, without a change in Orchard. The proof is two artifact types that have nothing in common, pull requests and a flag in a file, over the same contract.

## Decision

**An artifact type is a folder with a description and a program.** Orchard asks one question, the program answers and ends. It keeps no notes, holds no state of Orchard's and decides nothing.

**A look says what is so now, and Orchard finds what is new.** Before, a program reported events and kept a cursor. Then each program had to get right what is hard: an event that two sources number the same, an event that comes while somebody reads, a crash between two writes, a cursor that is too old. Now there is one comparison, in one transaction with storing the reading, for all artifact types.

| | Events and a cursor | Readings |
|---|---|---|
| Crash in the middle | Lost or doubled events | The next look finds the same difference |
| Two events with one ID | One is lost | There are none |
| Reading and watching at once | Needs an order between two sources | One numbered row of readings |
| Something was on and off again between two looks | Seen, if the source keeps it | **Not seen.** An entry stays, so an artifact type can make it one |
| A very busy artifact | Pages without end | The newest entries, and an open word that some may be missing |

The fourth row is the price. For work that waits for a state to change it is the right one.

**Orchard draws and records each approval itself.** No artifact type, panel, agent or text can give one. A yes is for one artifact, action, input and version, with these files of the artifact type, and it is stored before the program runs.

**An installed program is trusted, and what it says is not.** It runs with the owner's rights, also while it only looks. Orchard cannot see what it really does and says so where the owner allows it. That yes counts for exactly the files that were there. Orchard compares them before it fetches a token and again right before each start, so a call that waited does not run on an old look. It is a look and no lock, and it is made for a copy of Orchard’s own too: whoever can write into the folder can already run programs as the owner. What no look would notice cannot be the program: `.git` is refused, and `.DS_Store` cannot be named. The Finder writes that one whenever somebody opens the folder, so to count it would ask for a new yes for nothing. What the program says is text of others: only closed fields pass to an agent as facts.

**A change of spelling keeps the same yes.** For one more release the Host reads both `artifact-types/` and the old `kinds/`. Only one of `artifact-type.json` and `kind.json` may be at the top of a folder. The Host checks that it takes the description it parsed into the list of files. For the approval alone, it uses the old path for that one file and sorts the paths again before comparing all the names and bytes as before. That keeps the old digest, including the order of files between the two spellings. A file in a subfolder keeps its own name. No copy, saved yes or rule needs rewriting. Changing a program, a recorded case or even the wording of a README still calls for another yes.

## A panel of its own

Fields and entries are enough to decide, but not to understand a stack of pull requests or a rollout. So an artifact type can bring a page of its own. Before, foreign markup was refused altogether, because it could draw a false approval. It still can, and these make that worth nothing:

- **Its channel has no word for yes.** It can only suggest an action. Orchard then opens its own question outside of the frame.
- **The frame has an origin of its own and no network,** and it gets one artifact. It cannot name another.
- **Orchard's words stand around it:** whose panel it is, the fields, and every decision. Nothing there moves because of the panel, so no tap lands on something else.

The price is a border that a panel cannot cross even where it would be nice, and [what Safari does not close](../../contracts/artifact/README.md#what-the-frame-cannot-close).

## Who may trigger an action

The owner chooses for each project and action: only me, the Lead, the worker of the task, or by itself under conditions. The words are those of [decision 012](012-who-decides.md), the two do not share a table: accepting a result is about a commit of Orchard's, and this is about something outside. A flag that opens in steps has a right of its own, see [020](020-rollout.md).

- **Nothing is special about a merge.** It is one action of one artifact type. A path of its own would be code that knows GitHub.
- **A rule compares closed fields only.** A text could be written by anybody.
- **A rule rests on the fields that it names and not on the version.** Several artifacts can share a version, such as two switches in one file. If each new version were a reason, somebody who edits one would move the other. The artifact types that come along give each switch a version of its own, but Orchard cannot rely on that for the artifact type of a stranger.
- **No rule acts at a draft,** nor after it without a yes of the owner to exactly that version ([why](014-publishing.md#nothing-acts-at-a-draft-by-itself)).
- **A rule counts only for links that the owner made or confirmed.** Otherwise a comment could talk an agent into linking somebody else's pull request, and the rule would merge it. What an action made waits for the same yes, because nobody read before which rules count for the new one. It does not take over the yes of the artifact that it came from, also not at the same place: that saves one tap and needs a second rule.
- **Linking gives the task context.** For an existing artifact a person must also allow Comment or Change on that link before agents or rules can use it. A grant never replaces a rule, its limits or a required personal decision. Giving or withdrawing it leaves the approval of a draft in place. Orchard checks the current grant when the rule acts. Doing something once by hand gives no grant. After confirmation, only a direct receipt for a new artifact made by this task counts as creation. A later answer to `did_it` can identify what to link but gives no permission. Finding a match by address, author or text cannot prove it. The update asks once about earlier publications with automatic rules and gives no permission by itself.
- **Comment covers ordinary words.** An action that asks a bot, starts a job, sets a field, creates something or has an unknown effect needs Change, even if it writes a comment. Words matching another declared command must go through that action and its own limits. A merge keeps its separate checks. Neither tick authorizes one. A bot can also listen to ordinary words without a command or a mention. Orchard cannot detect that from the text.
- **A hold and a permission answer different questions.** A personal hold stops even a possible merge, inferred from names, outcomes or words. Only a declared merge or its declared replacement command uses the separate merge rules. A guess can stop an action but cannot grant that exception. If it might merge, the owner decides.
- **An approval grants only the ticks beside it.** All rules, including a declared merge, wait for the first approval of the task. Leaving work out suspends its permissions. Bringing it back or approving the design again shows the previous choices as a proposal. Only the choices returned with that tap apply. Without a tap there is no new grant.
- **A grant ends with the link or task.** Revoking it, unlinking, dropping the task, accepting its result, completing its initiative or archiving its project also invalidates a pending action. A later grant cannot make that action current again. Opening the task again [still asks first](003-dispatch.md#work-that-comes-back). A task’s own creation receipt still counts after acceptance while the artifact stays open and linked. On an existing artifact, a rule that would act after acceptance without a grant asks once for the owner to do that action by hand. If the action is no longer possible, the inbox explains why and offers no tap. A finished task cannot get a new grant. Existing merge rules keep their own checks, including after acceptance. “Merge when it is ready” is most useful exactly then.
- **The same thing is done twice only on purpose.** Two yeses to one screen, or a tap and a rule, would write a comment twice, and no version of the source protects from that. So what was done is a reading too, and a yes names the one that it saw.
- **Nothing changes between the look and the action through Orchard.** Both are one turn at the artifact, and the action names that look. A look that was cut off is none.
- **Ten in a row without the owner** is the end, counted and not looked up by time, because a clock can go back, so two programs cannot answer each other for ever.
- **Orchard is no wall.** An agent with a sign-in of its own can act past it. The page says so.
- **The artifact type offers whole conditions, and the owner picks one** (decided on 2026-12-25, [the format](../../contracts/artifact/README.md#ready-made-choices)). "As soon as it can" and "when all reviewers agreed" are two sentences that anybody understands, and six conditions are not. The sentences are the artifact type's, or Orchard would know what a merge is.

## Waiting

An agent that has nothing to do ends its run and says which news it waits for, by the number of the reading that it saw. The end of a wait is one more reason to start for [decision 003](003-dispatch.md), and no permission. It never starts an agent on a Claude plan.

**An old answer ends no wait** (2026-12-29, [the rules](../../contracts/artifact/README.md#an-old-answer)). Orchard numbers its own looks, and that says nothing about how old an answer is. The order comes from the time that the source itself gives for its last change, in the same answer. The history of commits cannot give it, because a push back to an earlier commit is a real change and looks the same. If the time cannot say which answer is newer, the last one stays. Its prices: if such answers go on for an hour and nothing better comes, the state is taken without news, or a source whose clock went back would stand still for ever. Orchard keeps the last trusted reading while an agent waits for it or a request still needs an answer, including an unsettled failure. Otherwise a slow copy could turn a failed request into a success. Taking a new starting point also loses the comparison with the state at which the owner let rules act again. So any rule that still had to ask then goes on asking until the owner sees it on the list and allows it, even when the source returns to its earlier state. A source that gives no time goes on as before, and its old answer can still end a wait: a list of the versions that were there does not help, because a switch that really goes back looks the same. And an older state of the same version with the same time looks like the state now: GitHub does not move `updatedAt` when checks end.

A wait always ends: with news, after its deadline, or because nobody can look any more. The page says which it was.

## Merged is not live

A deployment has to say whether it contains a certain merge. No field can, because a field says one thing to everybody, and that depends on who asks. A comparison of the version that runs with the merge would be wrong too: one deployment carries several merges, and only the history knows which.

**So Orchard names the changes in the look, and the artifact type answers for each** ([the format](../../contracts/artifact/README.md#whether-it-contains-a-change)). It is a part of the look and no question of its own, because an answer between two readings would belong to neither. Orchard knows the merges and nothing of deployments, and a release or a package can answer the same question. “Cannot tell” is an answer: a guess would open something for people who do not have it yet.

## An action that nobody is sure about

A program can die after it merged and before it said so. Orchard then says `unsure` and never tries again by itself. An artifact type can offer a question that proves whether it happened. Without proof the owner looks and decides. A second try names the risk of doing it twice.

It is also never one of the tries below.

## What is different for one owner

Decided on 2026-12-25, [the format](../../contracts/artifact/README.md#what-is-different-for-the-owner). A company starts its CI with a comment, or a bot merges. Before, the only way was a copy of the whole artifact type, and nobody repairs a copy.

**One artifact type, and one text without code that says what is different:** everywhere, and for one place such as a repository. The narrowest counts, value by value.

- **Orchard keeps the text in its own data,** and a file only brings it in or takes it out. A file that Orchard watches would be a second truth beside the choices on the page, and any agent could write in it.
- **What stands in for an action has to meet what both need.** Otherwise a comment with "/merge" would be a merge without its conditions.
- **Something that does not fit after an update rests.** Falling back to the artifact type's own action would do what the owner replaced on purpose.
- **A place that nobody knows allows nothing by itself,** because an exception could forbid it.

Not taken: an artifact type that inherits from another one, because then two programs answer for one artifact. Patches to `artifact-type.json`, because they could take `always` away. Patterns such as `acme/*`, until somebody needs them. An override that agents may propose, because it says what they may do.

## An action that only asks

Decided on 2026-12-25, [the format](../../contracts/artifact/README.md#an-action-whose-outcome-comes-later). A comment asks a bot to merge, and a job does it minutes later or fails. "Did" is then true for the comment and wrong for the merge.

**So the outcome is a state of its own:** asked, running, happened, failed, or no answer. It is worked out from the next looks. The state of a named check counts, and the text of a bot does not, because anybody can write a comment.

**A failed one is tried again by itself, three times for one version, with growing pauses.** The owner asked for that: infrastructure fails, and a night should not end there. Four borders keep it harmless:

- **Only a failure is repeated,** also a definite refusal of the source. After no answer the first one can still happen, so a second one could do it twice.
- **Before each try everything is looked at anew:** version, conditions, whether it happened, whether the last job has ended.
- **A reason that somebody has to repair is not repeated.** A failed test, a conflict or a wanted change is a condition that does not hold. The agent gets it as news.
- **If nobody can tell why, the page says so,** and the limit is the same. To guess from the log of a job would be to believe the text of others.

**The job of the request is no check of the content.** GitHub would call a pull request unstable because the merge job failed, and nobody could ask again. So the artifact type leaves that one part out, unless GitHub demands it. The price: whoever names a real test there takes it out of the conditions. The page says so at the yes.

**Between the look and the bot's work somebody can change the content.** Not every bot can be told a version, so that stays possible. The fixed text can hold `{version}` for those that compare it, and otherwise the sentence says it openly.

Not taken: to refuse bots that take no version, because then no company with such a bot could use this. A limit in hours, because one commit is what failed. Webhooks, for the reason below. A step "start the missing job" inside the merge, because an action with a rule of its own does the same and needs no new word.

## What it does not do

- **No webhooks.** Orchard is no public address. It looks every minute or so while a task is open, and at once when somebody asks.
- **No artifact type runs somewhere else.** Orchard does not sandbox these programs.
- **No list of artifact types to install from.** The owner names a folder, and Orchard copies it. It is a copy because agents write in the folder of an artifact type that somebody works on. An update waits as a second copy, and only the yes in the database says which one runs. So a crash never leaves half of an update in force.
- **A moment is no gate.** An artifact type hears that a result is ready and can propose something. It cannot hold it up. What has to be true before a result counts is a [check](007-checks-and-releases.md).

## Review evidence

The family of an artifact type selects its view. An optional part is evidence for the
owner, never a condition, permission or panel input. Keeping the current requests apart
from dated entries lets a source report a request without guessing which commit it
concerned. An on-demand comparison stays outside the saved reading so that opening a
review cannot move a baseline or release a hold. Two readers of the same address keep
independent histories and rights, even when the owner groups their cards.
