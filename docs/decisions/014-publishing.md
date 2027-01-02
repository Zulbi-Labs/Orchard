# 014 · From accepted to the project's branch

Accepted by the project lead on 2026-12-23, and built. Drew's word on [two questions](#questions-for-drew) is open. Orchard has opened pull requests in its own repository since old-259, and they were merged.

## Decision

**Publishing is a tap of the owner, one for each pull request.** Accepting alone never does it, but since 2026-12-25 [one tap can say both](#one-tap-for-both). A worker and a Lead can only ask for it. [The owner can give this right away](#a-right-that-the-owner-can-give) for one project, in a sentence that says all of it. The tap stays the start.

**A project first gets a place:** GitHub, `owner/name`, branch. From then on Orchard also reads that branch, and nothing else changes.

**The tap shows all that leaves this computer:** the repository, the branch, the base, title, text, the commit with its author, and the changed files. If anything but title and text changed since, it is refused. A newer commit on the base branch alone does not refuse it. The page also says, where it applies:

- "Everybody can read this," for a public repository.
- That it can start programs on GitHub with the secrets of this repository, and that mails about it cannot be taken back. Since 2026-12-26 this stands only where something is not usual: others can read the repository, a file below `.github/workflows` changed, which it names, the place or the base branch is not the one of the project, or an artifact type of somebody else opens it and names a risk of its own. In the usual case the line with the repository, who can read it and the author is enough. Drew found the pages "really clunky and over engineered and not easy" (old-566), and that issue sums up why: they explain every rule of the Host.
- Which checks failed or were missing at Accept, and which files can be run from now on.
- Which files do not fit together with the newest base branch. That is a remark and refuses nothing. It is git's own answer without the project's attributes, so it can name a conflict that the project would not have, and miss one that it would. If git cannot tell in five seconds, the page says that nobody knows.

**One commit, with the files that were accepted.** Its parent is the commit that the task started from, and author and committer are the one that the owner's git says. **No text of an agent goes into it that the owner did not see in a field of their own.** GitHub does not read a commit as Markdown: `Fixes #12` closes the issue, and `[skip ci]` turns the project's checks off. The agent's saves stay in Orchard.

**Title and text are the owner's.** A title with words that close an issue, call people, name an author or skip checks is refused, and the page names the word. So is one with signs that nobody can see or that turn the text around. The text starts with the outcome, the summary, its gaps, the phases left out, the checks as they stood and which agents did it. GitHub can copy it into the commit of a squash, so Orchard breaks such words apart in what it proposes, and says so.

**Orchard sends the commit with the owner's own `gh`,** from its own copy, so no hook of the project runs, and keeps no token. [An artifact type](#each-opened-pull-request-is-an-artifact) can open the pull request, also as a draft. If `gh`, the sign-in, the right to push or the place is missing, the page says which one.

**Merging stays on GitHub.** Once a minute and before a start, Orchard fetches the place's base branch into its own copy and asks about its open pull requests by their numbers. If it cannot read, it goes by the last state, tries less often, and says so in one quiet line. It never touches the owner's folder.

| How it was merged | What proves it |
|---|---|
| With a merge commit | The base branch contains the commit that was sent |
| Squash or rebase | GitHub says that this pull request was merged at exactly the commit that was sent, and as which commit. The base branch contains that one. |
| Somebody added commits first, then squash | Nothing. The owner says it. |

**The next task starts from the merged state.** Of the two base branches, in the owner's folder and at the place, a start takes the one that contains the other. If neither does, it is refused and names both.

**Why never on top of the base branch of now.** The accepted files are a whole state of the project, without what others merged since. On the newest base, the commit would take all of that out again.

## One tap for both

**Decided by Drew on 2026-12-25** (old-566). Where the last phase is done and the project has a place, the filled button is “Accept and open the pull request”. They stay two rights, and this button names both. “Only accept” and “as a draft” stand beside it.

- **Beside it stands one line** with the title, the repository, the author and who can read it. It opens to everything that the tap of a pull request shows. What is in the way of it, such as a changed workflow, stands in front.
- **First everything is compared, then it is accepted, then it is sent.** If something would refuse the pull request, nothing is accepted either.
- **What an agent asked for counts here too.** Its words stand there before the tap, and the tap names the wish. A wish that only waits for this acceptance is one of them.
- **A right to open comes after the owner.** It looks again only once the owner's own sending is on record, so it never sends its words in place of theirs.
- **After the owner said no to a pull request, the filled button only accepts.** They can choose the other way again in the menu.
- **What is accepted stays accepted,** also if sending fails or the Host dies in between. Then the page says how far it came, as after any other tap.

## Nothing twice

The tap is written down before anything is sent, with everything that goes into the commit, so a second try makes the same commit with the same ID. A new branch is pushed only if none of this name exists.

- **A lost answer is looked up, never repeated.** If the branch is at our commit, it goes on. If nobody can tell whether the pull request was opened, a look that finds nothing proves nothing for ten minutes. `gh` can be asked again before that, because GitHub refuses a second one for the same branch. An artifact type cannot, because nobody knows what its program does.
- **Of two taps with the same page, the later one says that the other one sent it,** whatever stopped it. Until something is written down, a failure is told as what it is. A tap waits for no other one, because the looks at GitHub can take minutes.
- **After a stop in between** the page shows how far it came. "Finish" does the rest, with the same refusals as the first tap. "Dismiss" changes nothing at GitHub.
- **A branch or pull request of somebody else is never touched.** Orchard says what is there and offers another name. The same goes for a copy of the repository with the same branch.
- **A pause or a right that was taken back does not take back the owner's own tap,** but their tap stops if they dropped the task, took back the result, or changed where it goes or how it is opened. Orchard asks that right before the push and again right before it opens the pull request, also after "Finish".
- **A later result** goes on top of the commit that was sent, never as a forced push, and needs its own tap. If the pull request is merged or closed by then, there is a new one that names the old one. A task has only one open.
- **If somebody took a part of a merged one back since,** Orchard refuses and names the files. Otherwise only what came later would arrive, and the task would count as merged.
- **If more people can read the repository than at the tap,** "Finish" is refused.
- Orchard removes nothing at GitHub.

**Limits that stay:**

- GitHub opens a pull request for a branch and not for a commit, so somebody can still change the branch within that second. Orchard then reads what it opened, and says if the owner should close it.
- If others changed the same lines since, or renamed a file, git cannot tell whether a part was taken back.
- Somebody can open a closed pull request again in the moment before Orchard opens the next one.

The cases are in [a journey](../../journeys/build-on-others.rs), the [runner's tests](../../crates/runner/tests/git.rs) and beside the code. They run against a folder and a stand-in for `gh`, so no test reaches GitHub. Recognizing a squash or a rebase was tried only against the stand-in.

## The newest base branch comes into open work

Accepted by the project lead on 2026-12-24, as issue old-252. A worker has a copy without any remote, so it cannot fetch what others merged since.

**The owner chooses it with Continue, off at first. It never happens by itself.** Orchard merges the last save and the newest base branch in its own copy, without any program of the project. That merge commit is the first save of the next worker. The page says before the tap what would come in and which files do not fit. From then on the work counts as begun at the newer commit, and earlier saves keep their own start.

- **Conflicts are the worker's to solve.** A text gets both sides between marks. The brief names each file. A result with such marks in it is refused.
- **Work of this task that was taken out of the base branch** goes out of the open work too, and git calls that no conflict. So the page and the brief name the files.
- **If the base branch was rewritten** and lacks the commit where the work began, it is refused. What others did would count as this task's work.
- **After it, another one waits** until a worker handed in a result, because it would hide what the first one left to solve.
- **Only the phase where the work begins can get it.** Later phases build on its accepted result, and a reviewer cannot solve a conflict. Issue old-100 has what stays open.

## Each opened pull request is an artifact

Decided and built on 2026-12-25. [The contract](../../contracts/artifact/README.md#create) has the format, and [a journey](../../journeys/open-as-an-artifact.rs) the cases.

**The artifact type opens it, and Orchard keeps the push.** An artifact type never gets the code. After it says "opened", Orchard looks for itself whether that pull request has our branch and our commit. If no artifact type can open one, Orchard does it with `gh`.

**The tap names who opens it.** The owner chooses that in the project's settings. Without a choice it is the only allowed artifact type that can. **`gh` stays a choice beside the artifact type,** because a program that Orchard starts cannot reach a sign-in in the keyring, as is usual for a company's GitHub. If the artifact type refuses, the page names that way, and Orchard never takes it by itself: the owner had read something else.

**It becomes an artifact of its task whoever opened it.** It is stored first and linked then, and only the linking is ever repeated. The link is confirmed if the owner's yes named the artifact type, because they then read that their choices for it count at once. So the name is stored and not only that there was one.

**Whatever the owner [changed about that artifact type](../../contracts/artifact/README.md#opening-a-new-one) for this repository counts here too,** and the tap is a yes to exactly that: the files of the artifact type, its settings there, and how it opens one. Orchard stores that yes, and compares it again before the push, right before it asks the artifact type or `gh`, and before "Finish". If the owner hid it there, `gh` does not take its place by itself, because what they forbid could be just that. The place is never in doubt here: GitHub confirms the name of the repository before each question, and otherwise nothing is sent.

**The yes counts only for what Orchard itself saw there:** this number, open, with exactly the commit that was sent and nothing on top, a draft or none as sent, and opened by us. Whoever can write there can open one from our branch before we do, with the same commit, and a rule would then merge theirs. So its number has to come back from our own opening, or it has the owner's account and exactly their words. Otherwise it is linked, and the owner confirms it. The store decides that once, in the step that writes the pull request down, and opening, a look after a lost answer and linking all take it from there. An artifact type is only asked for its own ID of that address. Otherwise a rule could merge a commit of somebody else, or another pull request.

Those that were open before this was built, or before the owner allowed an artifact type, are linked too, and the owner has to confirm them: otherwise an older rule would merge them at once. If the owner unlinks one, it stays unlinked.

**A later commit opens nothing.** It goes the way of before, is no draft, and keeps the artifact and the yes for it. A rule can merge it by itself, so the page says that before this tap too.

**The same counts for one that the owner adds, or confirms after somebody else linked it.** The page names what their rules let happen there without another tap, and that this can be right away. It does not say whether it is, because that would need another look, and things outside change between the page and the tap. Before the first look nobody knows the place, so it names whatever can happen at one of them.

**Each of these taps carries what the page named,** each action with the mark of exactly what it does there. The Host compares that right before it keeps the tap, and no rule can begin in between. If one more can happen now, or the same one does something else, it refuses and the page says the new sentence. One less is no reason to refuse.

## A right that the owner can give

Decided and built on 2026-12-25. [The contract](../../contracts/artifact/README.md#an-agent-asks-for-one) has the format, and [a journey](../../journeys/ask-to-open.rs) the cases.

**Why it changes.** This page knew no standing permission. Since then the owner can let a merge happen by itself, and an agent that works at night still stopped before its first pull request. Opening one is smaller than merging it: it changes no branch that others use. So it gets the same choice as every other action: only me, the Lead, the worker, by itself.

**What "the owner sees it" means then.** The owner saw a sentence, and nothing that it does not name may leave the computer without a tap. It names the repository, the base, who can read it, the author, the account that opens it, whether it is a draft, whose words are in it, and which choices count for it once it is open:

| What leaves | Why nobody has to read it again |
|---|---|
| The files | Exactly the accepted commit, and **only if the owner accepted that result themselves.** Accepting and publishing stay two rights. If the Lead accepted, or [the checks](012-who-decides.md#the-checks-accept-a-step) did for any step, it waits for the owner. |
| The commit | The task's title, which the owner approved with the design, and the credit. Never a word of an agent beside that. |
| Title and text | Orchard's own sentences: the task, the phases, the checks. Or those that the owner chose at the artifact type, and the sentence says which. The agent's summary and gaps are never in it. Its wishes for both are left out, unless the owner opened these inputs in the choice. Its sentence then says "words of the agent that you did not read". |

**Nothing is pushed, and it waits for the owner with the reason, if**

- a check did not pass at Accept, or there was none,
- a file below `.github/workflows` changed, because the owner is told of those before the tap,
- more people can read the repository than when the owner chose, or its base or author is another one,
- another account is signed in there, or GitHub does not say which one,
- something can now happen there by itself that the sentence did not name, or an action with the same name does something else. The right keeps each action and its mark, as a tap does. A title alone from data 45 cannot allow an action,
- how the artifact type opens one there has changed,
- the title has one of the refused words, or anything else would refuse the tap,
- the branch or a pull request is there and is not ours.

**What stays as it was:** one open pull request for each task, nothing twice, a lost answer is looked up, never a branch of somebody else, no forced push. "Finish" after a stop needs a tap only if the first try did. **A later commit for an open pull request still needs a tap.** People may have reviewed the one before.

**How it is built,** where the design left it open. We took the more careful way each time:

- **The right is for one project and a setting of its own,** not a rule for actions. A rule there has conditions that the owner chooses, and here none of them is a choice. It is only for an artifact type that the owner agreed to. `gh` alone needs the tap, because no yes to an artifact type stands behind it.
- **A new right opens nothing old,** only what was accepted after it, or what somebody asked for since. What came first is the order of the database and no time, because two times can be the same. Each task gets one pull request this way. Pausing the project lets the right rest.
- **“Stop reading it” ends the right.** The owner can no longer see or change it there. Connecting again only lets Orchard read the branch, even where an older Host left a right behind. Opening pull requests automatically needs a new choice.
- **One question decides every step of a right:** does this right, by its number, still count, did the owner say no to nothing here, was the work accepted after the right, is the project not paused, does nothing keep it for a person ([021](021-needs-a-person.md)), is the wish the same one. The step that writes down what is sent asks it. So does the last one before the push (since 2026-12-26), because the looks at GitHub before it can take minutes: then nothing has left. Both last ones also compare again all that the sentence of the right names. A try that a pause stopped is not the one that a right has, so it goes on after the pause. And so does the last one before the pull request is opened, because the push can take minutes too: then the branch is there and nothing is opened. The page says which. From that last answer on a no comes too late, and is refused. A later commit is in the pull request as soon as it arrives, so for that one the answer before the push is the last one. A push that already runs cannot be called back either.
- **The right belongs to an account and not to its name.** It is kept as `github.com/583231`, because a name can go to somebody else.
- **One token for all that a right sends.** Orchard takes it from `gh` once, asks with it who it is before the push and before the opening, and gives exactly this one to git, to `gh` and to the program of the artifact type. So whoever signs in as somebody else meanwhile changes nothing. It is only in memory and in the environment of these programs. If it stops working, nobody gets another one, and the owner decides. An artifact type that has its token from another program than `gh` needs the tap, because nobody can tell whose token that is. The owner's own tap goes as before: nothing in it names an account, an old `gh` cannot print a token, and an artifact type may have a token of its own then.
- **“Only accept” reserves this result for a manual send.** The same decision ends the permission to publish drafts for this task, even during a pause. A push or opening that has not passed its last permission check stops there. A later request from an agent still waits for the owner. A new result has its own decision. Older acceptances keep their behavior because the old page sent the same request for both choices.
- **An accept despite a check that did not pass is no yes to sending it.** Neither is one of the Lead, for any phase of the task.
- **The owner's no holds for the task,** whatever files come later. No right opens anything for it, until the owner sends something themselves or lets the right count there again. That is a tap at the task, because a right for the whole project says nothing about this one, and as a new right it is only for what comes after it. An agent hears `declined` for the same files. It can ask again once something new was accepted, and that waits for the tap.
- **It rests for work that comes back,** as [every rule does](003-dispatch.md#work-that-comes-back).
- **To put away what is out of date is no no.** It decides nothing.
- **What waits for the owner stays so for the same files,** whoever hands them in again and in whatever words an agent asks.
- **After three failed looks it waits for the owner,** for example without the network. If it stopped after it began, Orchard goes on once by itself, if the right still holds and nothing can arrive any more. What fails then waits too.
- **An agent that wants a draft gets one only if the sentence allows its words,** and then the sentence says so. Otherwise it is what the sentence says. It never makes one that is no draft against the owner's word.

**While a merge that was asked for has not ended, Orchard sends no later commit there,** and says so. The bot could merge the new one, which nobody asked for.

**Not taken:**

- **The artifact type pushes too.** Then each artifact type would have to get right what "Nothing twice" says, and a stranger's program would get the code.
- **A permission without a sentence,** such as one switch "publish by itself". Nobody could say later what was agreed to.
- **An agent that waits for the acceptance.** Its run is over by then, and it could hold up nothing but itself. So the wish waits, and not the agent.

Room is left for a ticket or a message, which need no commit, and for other places such as GitLab. Such a place also has to say which commit was merged and how to fetch somebody else's. That is not designed.

## A draft that the approved design allows

Agreed with the owner on 2026-12-26 for [one task, many changes](../proposals/many-changes.md), and built on 2026-12-27.

**Approving a design can give one more right:** Orchard opens a draft pull request for this task by itself, as soon as the agent says that the change is done. The page shows it as one sentence beside the tap, which names the repository and who can read it, and the owner can leave it out there. It is [the same way](#a-right-that-the-owner-can-give) as the right of a project: the same comparison before the push and before the opening, one token, nothing twice.

| | Right of a project | Right of an approved design |
|---|---|---|
| For | All tasks, one pull request each | This task and this version of its design |
| When | The owner accepted all of the work | The last phase that changes files handed in a result |
| What it opens | As the owner chose it | Always a draft |
| Later commits | Need a tap | Go onto it, while it is open, still a draft, and has nothing from somebody else |
| Checks | Have to be passed | Are still running, so its text says that nobody accepted it yet |
| What the owner allowed to happen by itself there | Counts at once, except at a draft | **Counts for nothing** until the owner's yes after the draft |

- **It gives nothing else:** no start of an agent, no acceptance, not "ready", no answer and no merge.
- **It ends** with a new version of the design, also one that nobody approved yet, with a pause, and with a word of the owner. Dropping the task, completing its initiative or disconnecting the repository ends it too. Taking work up again, letting project rules act or reconnecting cannot restore it. The owner can allow drafts again at the next approval. What is open stays open. A yes from before, or from an old page, never has it. Going back to an older copy of the data ends it as well, because that copy knows nothing of a draft that is open since.
- **The link counts at once,** because Orchard made both ends of it. It gives no rule anything: [nothing acts at a draft](#nothing-acts-at-a-draft-by-itself).
- **A no to a pull request of this task counts here too.** So does one that somebody closed or merged at GitHub: Orchard opens no second one by itself.
- **What was begun goes to its end,** also if a check fails meanwhile and the work goes back. The next result goes on top of it. Otherwise a branch would stay there without its pull request.
- **When all of the work is accepted with the same files,** the open pull request counts as the one of the accepted work. So Orchard finds its merge, and nothing is sent again.
- **If something speaks against it,** nothing is opened. The task says why, and once the work is accepted the owner decides with their own tap, as before.

## Nothing acts at a draft by itself

Decided on 2026-12-27 for now, and it can change later. A pull request that Orchard opens before anybody accepted its work must not be merged by a rule from another day. We first held the link back until the work was accepted. That was wrong as often as Orchard did not recognize the draft: after a lost answer, under another name of the repository, or with a clock that went back, the rule acted. So it is the other way round now, and what Orchard does not recognize stays still:

1. **At a pull request that is a draft no rule of the owner acts,** whoever opened it. If nobody can read whether it is or was one, none acts either.
2. **Orchard by itself only opens drafts,** adds commits only while it is still a draft, and never makes it ready.
3. **“Make ready for review” is always the owner's own tap,** for exactly the commit on screen. It names the rules that act from then on.
4. **That yes stays with the pull request,** not with a task, a project or a way of sending. Another commit there ends it, and so does work that the owner opens again, also if two artifact types know the same pull request and only one of them looked. The same address or the same commit says that they do, and an address from before the repository got another name counts too.
5. **If something was a draft and has no such yes,** nothing acts there until the owner taps “Let my rules act”, also if somebody else made it ready at GitHub.

**GitHub's own history says whether it was a draft.** We first trusted what Orchard remembers. Two reviews found six ways around that on 2026-12-28, all for one reason: Orchard can lose an answer, forget a project, or look too late. So [the artifact type](../../contracts/artifact/README.md#drafts) now says three things in each reading: whether it is a draft, whether it ever was one, and how often it became one again.

- **It is the count of the whole history, or it is unknown.** Then nothing acts, and the page says why. A number that is smaller than before is unknown too.
- **The yes counts for one commit and one such number.** If somebody makes it a draft and ready again between two looks, the number is higher, and the yes is over.
- **It is read right before each action, together with commit, base and checks.** A few seconds are left between that look and the merge, and nobody can close those from here: GitHub compares the commit once more, but not the history.
- **At the address of a pull request an artifact type without `draft` lets no rule act.** A pull request that never was a draft needs no yes.
- **What Orchard remembers is the second line.** The mark is written when it begins to open a draft, before anybody read it. After a project is deleted only a hash is left of it.
- **The yes also names what the Lead and the worker may do from then on,** and not only what happens by itself. Whoever read an older sentence is asked again.
- **It names the rules of exactly the tasks that have the pull request.** If another one has it by the moment of the tap, the owner reads the list again. The yes keeps the rules, the version of the artifact type, and the personal settings for what the rules allow, including words left to an agent. A yes from before Orchard kept these terms needs another look.
- **Only confirmed links count for a yes.** A link an agent makes can hold an action back while the owner decides. It cannot change the terms of the yes. Adding or confirming a link names what may happen by itself and what the Lead and workers may do. If adding, confirming or removing a link changes the terms in either direction, the page warns before the tap. The Host checks that the warning still fits. The owner approves the new terms on the pull request. The same terms leave the yes alone.
- **A repair and the tap that ends the draft wait for each other.** While “Make ready for review” is at work, Orchard sends no commit there by itself, and while one is on its way, the tap is refused. If a look found the later commit and then the earlier one again, somebody took it out, and nothing is on its way, until the later one goes out once more. Whether it still is a draft is asked once more right before the push, because the looks before it can take minutes.
- **No schedule moves a share at a draft,** so an artifact type cannot have both.
- **The yes keeps who gave it, for which commit, what they read and which action it came with.** Only a tap of the owner counts today. One yes that makes ready and merges, and a right that needs no tap, can be added there. Neither is built.
- **An old choice does not vanish.** One that acts at drafts, or one for “Make ready for review”, stays in sight, rests, and says why in one sentence. It is no yes.

**What that costs today:**

- Rules that the owner made on purpose for drafts rest too. [Answering a review](#answering-a-review-of-an-accepted-change) takes a separate yes for that draft.
- Nobody can let “Make ready for review” happen by itself any more, also not at a draft of their own.
- The yes does not ask whether the work was accepted. The page of the task says that beside it.
- While nobody knows whether Orchard opened a draft, each pull request of that repository that nobody read before counts as that draft. So an ordinary one can need one yes too many.
- If the number of times ever falls, nothing acts there by itself any more until it is as high again. The owner still merges with a tap.
- An extra artifact type at the same address can name an older or a removed commit of Orchard, such as the last one with a review. If the owner's yes is to the commit before a removed one, or to one of somebody else, each look of that artifact type ends it. The same happens if another repository takes the old name of this one and has a pull request with the same number.
- A GitHub that does not know these entries of the history cannot be read by this artifact type at all. We only tried github.com.

**What it cannot know:**

- Whether GitHub's history is right. Nobody can take an entry out of it, as far as we know.
- What GitHub does by itself. If somebody turned on its own automatic merge, that is no rule of Orchard, and the sentence beside the tap does not name it.
- Whether “Make ready for review” happened, if its answer was lost. It stays the owner's yes to that commit until they say that it did not happen.
- That two entries are one pull request, if two artifact types write its address in different ways and read it at different commits. Opening the work again then ends the yes under one of them only.
- That a commit was taken out again before any look found it, or if only an artifact type found it that writes the address in another way. The owner cannot say yes to the earlier one then, until another commit is there.
- That another commit was there and is gone again, if only another artifact type saw it. For one of somebody else, that artifact type must have read the commit of the yes right before it, at an address that both know. For one of Orchard, it must know the address that Orchard sent to, or the one of the artifact type with the yes. An artifact type that was linked after the repository got another name knows neither. A rule then still acts only at exactly the commit that the owner said yes to.
- Whether the program of an artifact type tells the truth. The owner agrees to its files.
- That something is a pull request, if its artifact type names no `draft` and gives no address, or one that does not look like GitHub's.

**One repair is left for later,** because an address is a weak way to tell that two entries are one pull request. It is for the extra artifact type that names another commit, the old name that another repository takes, and the later commit of Orchard that only an artifact type with the new name saw. Of the artifact types that come with Orchard only one stands for a pull request, so two of them never meet, and the old name does not let anything through. The repair: a yes remembers which sending, and which try of it, was the newest when it was given. A look at any address that finds the commit of a later one ends it, and nothing older does. Whoever builds the one yes that merges begins there.

## A part of Orchard, or an artifact type?

**A part of Orchard, behind a border of four calls:** look at the place, send the commit, open the pull request, say how it stands. An [artifact type](018-artifacts.md) can do the third, and gets no code. Publishing sends the accepted commit out of Orchard's own copy, and only then there is a pull request to follow. Another place for work is later a second one behind the same border. GitHub Enterprise already works, because `gh` knows its host.

**A case that has to fail.** The owner's own `next` has three commits that they never pushed, and the task started from them. Orchard refuses: "Your next has 3 commits that are not on GitHub. They would be sent too. Push them first."

## Left out

Reviewers and labels. Several pull requests for one task, and stacks. Forks. Moving the owner's own branches. Signed commits: if a repository demands them, GitHub refuses the merge.

What happens at the pull request afterwards, such as checks, comments and the merge, belongs to [its artifact type](../../artifact-types/pull-request/artifact-type.json).

## Questions for Drew

1. **One commit, or all saves of the agent?** Pick: one. Against it: the ID on GitHub is not the one that was accepted. Orchard keeps both, and the page shows them together.
2. **Whose name is on the commit?** Pick: the owner's, as in their other commits, with the agent named in the text. The address is then visible to whoever can read the repository, so the tap shows it.

## Answering a review of an accepted change

An owner can let the builder read line comments on the draft Orchard opens for one task. The owner chooses the people and how many starts to allow when approving the design. Earlier approvals give no such right. Posting answers takes a separate choice. The owner can stop reads, repairs and replies together and still let Orchard update the draft.

The reason for a separate run is that a reviewer can put anything in a comment. The builder gets an empty folder, the approved design, the accepted edits and numbered conversations. It can read the brief and give an assessment. Only the Host knows which comment a number can answer. The [rules for starts](003-dispatch.md#who-can-start-work-automatically) and [settings that require a person](021-needs-a-person.md) still apply. Lifting a restriction cannot release a waiting start or answer.

Orchard waits for a quiet period, reads the draft again and groups up to ten requests in one start. It counts even an interrupted start. A question or a first disagreement can get an answer with reasons. A larger request, an uncertain assessment or a repeated disagreement needs the owner. At most three rounds can go to one conversation. A repair and its reply count once. An answer leaves it open.

Before a reply, the GitHub reader checks the signed-in account, the writer's access, the draft, commit and conversation again. GitHub cannot compare them atomically with posting a comment. If the receipt is lost, Orchard looks for the exact marked reply by that account in that thread. It never posts a second answer on a guess.

### Taking up accepted work again

At design approval the owner can separately allow small repairs inside that design. Reading or answering alone never allows one. A repair spends a try of the same builder on the same open draft. The assessment names a request. Only the Host can match it to the writer, the accepted work and the remaining permission.

Reserving the try and retiring acceptance happen together. A merge already reserved or of unknown outcome wins. If the repair wins, neither an owner tap nor a rule can merge on the earlier acceptance. Its decision stays in the history beside the request. A failed, stopped or unchanged attempt leaves the choice with the owner. A reply about a repair waits for new work on the draft, checks, any later reviews and a fresh acceptance.

Waiting tasks see the same change as when work goes back to the builder. The board recalculates what can start in that transaction. Flag steps still need a merge of accepted work, so the earlier decision cannot release them either. Work already started continues.
