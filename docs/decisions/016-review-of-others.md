# 016 · Review a pull request of somebody else

Proposed on 2026-12-24 for issue old-109, and built up to the text to copy. The project lead made [the six choices](#choices-for-drew-to-confirm), and Drew has not confirmed them yet.

The owner pastes the link of a pull request and gets a review of exactly its commit. When a newer commit makes that review old, the page says so.

## Reading it

Tested against a folder and a stand-in for `gh`. Only open pull requests at the [place of the project](014-publishing.md#decision) are read, with the owner's `gh`. Orchard asks GitHub for the commit and then fetches exactly that one by its ID, so nothing else can arrive in its place. The fetch runs no hook and follows no submodule. A repository with only a part of its history is refused, because it could show the owner's own work as a stranger's.

**All of it has an end,** because anybody can open a pull request in a public repository: 200 MB, 10,000 new commits, 3,000 changed files, 128 MB of memory for one object, 60 seconds and [some more](../../crates/runner/src/git/incoming.rs). A few MB can unpack to any size, so the fetch goes into a folder of its own and stops as soon as it is too large. Commits written by hand in a way that tools read differently are refused.

**Looking is not taking.** Only the tap that makes a review brings the commit into the copy of the project. One look starts one review.

## The review

A workflow with one phase that only reads. It starts at the commit of the pull request.

- **One tap starts it.** Orchard writes a short design with the link, the commit and what to look for, and quotes the author at its end as somebody else's words. The tap approves exactly that text. The page says who pays, who wrote the pull request, whether its branch is in a copy of the repository, and that the project's checks run its code.
- **The result** is `clear` or `findings` with a list. Each finding has a place in the reviewed commit, what is wrong, evidence, and a weight: `blocks`, `matters` or `small`. `clear` can stand beside `small` ones only.
- **Accepted is the end.** It means "I have read it", adds no branch and sends nothing. A merge of the pull request says nothing about this task.
- **A newer commit** gets a new task that names the old one. So one task is always about one commit.

## The code of somebody else

- **The project's checks run it** in [their sandbox](../../crates/runner/README.md#checks): no network, no sign-ins. It can read the package caches that all projects share. If the branch is in somebody else's copy, the checks are off until the owner turns them on for this review. A check that opens this computer's own network never runs here.
- **The reviewer is told not to run it. That is only a sentence.** Its commands have no network and no sign-in, and it gets no `gh`.
- **A text can give orders.** The strongest are files that a coding tool follows by itself, such as `AGENTS.md` or `.claude`. The reviewer's folder has those [as they were](../../crates/runner/src/adapter/steers.rs) where the branch left its base. What the pull request makes of them is only in the diff. So that folder is not exactly the commit, and no save may come from it.
- **A pull request can hide code from its reviewer,** with `.gitattributes`, a zero byte or `.gitignore`. A setting shows binary files as text, and the skill says to search all files.
- **Settings for mise can start any command,** so the reviewer's commands get two variables with which mise trusts nothing there. A reviewer who takes them away can still start the author's code.
- **No Lead and no connected tool reads what such a review says,** if the branch is in somebody else's copy. A question of the reviewer can carry the author's words. It goes to the owner. The title of the task has only the number in it.
- **Only the owner accepts a review,** whatever they set for other phases, because its author can steer what the reviewer says. Nobody can open it with "Try it", which would run a stranger's program beside the owner's.
- **What remains.** A comment in the code can still talk a reviewer into something, and an instruction file can point to another file that the pull request changes. So a review stays an opinion, and decides nothing.

## Sending it back

It speaks to others in the owner's name, so it comes in steps, and each later one only if somebody misses it.

### 1. Copy

Built. Once the owner accepted the review, Orchard prepares a text. They change it, copy it and put it there themselves. **Orchard sends nothing.** The text names the reviewed commit, links each place, and says that a `clear` review is no approval.

**[One function](../../crates/core/src/comment.rs) cleans every word that the reviewer wrote.** It takes out signs that nobody can see and the owner's folders, and breaks apart with a space what GitHub or a bot would act on: `@name`, `#12`, addresses, HTML and a line that begins with `/`. **It is best effort, and the real border is that the owner reads the text.** Still open: a mail address and the ID of a commit become links, a bot that reads the bare text can obey a line in a block of code, no list knows every bot or every spelling of a folder, and Orchard promises nothing about sign-ins in the text. What the owner writes stays as it is.

**From a stranger's copy nothing is chosen beforehand.** The owner reads each part and adds it, and there is no "add all". Above them stands: "A model wrote this after reading what X wrote. It can say what X wanted it to say."

**The last line** is "A model wrote this review with Orchard. I read it before I sent it." The owner can take it out.

### 2. Send as one comment, if copying is not enough

Not built. The same text as one review of the kind `COMMENT` on the reviewed commit, never "approve" or "request changes". Only the owner's tap sends it, with all that was on screen. Even a comment can start programs of the project, and a bot can obey words in it. [A review that was sent cannot be deleted](https://docs.github.com/en/rest/pulls/reviews). If the answer is lost, Orchard shows what it finds and never sends again by itself.

### 3. At the lines, with a draft: not planned

GitHub does not document whether only its author sees a draft, or what a line outside of the change does. A draft is not Orchard's alone, because the owner can send or change it at GitHub in between. One wrong place can make GitHub refuse the whole review.

### Questions for Drew

| | Until then |
|---|---|
| May the last line say that a model wrote the review? | Yes, and you can take it out |
| Is copying enough, or should Orchard send it? | Orchard only prepares the text to copy |

## Choices for Drew to confirm

The project lead made them.

| | Choice | Instead of |
|---|---|---|
| Who reads GitHub | Orchard with `gh`, only at the project's own place | The [artifact type for pull requests](018-artifacts.md), which came later and needs the owner's yes first |
| Files that steer a tool | As they were before the pull request | The exact commit, with a reviewer that follows its author |
| Approving | One tap for a text that Orchard wrote | Writing and approving a design for each review |
| A newer commit | A new task | The same task again, with results about two commits |
| `small` findings beside `clear` | Allowed | Nearly nothing would ever be clear |
| Checks on a stranger's copy | Off until the owner turns them on | Always on, or never |

**Left out:** approving or refusing a pull request at GitHub, comments and checks from there, other repositories, and reviews that start by themselves.
