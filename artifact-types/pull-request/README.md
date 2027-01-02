# Pull request

Pull requests on github.com, on a `*.ghe.com` and on a GitHub Enterprise Server. [artifact-type.json](artifact-type.json) says what it reads and changes, for an owner. This page is for who builds its panel or changes it.

## Another GitHub than github.com

`ORCHARD_TOKEN` goes only to github.com. For any other host the program asks `gh auth token --hostname`, and without a sign-in there it sends nothing.

`gh` keeps a sign-in in the keyring of the computer if there is one. A program that Orchard starts may not reach that keyring, and then the artifact type says that it finds no sign-in although `gh` works in a terminal. This helps, once for each server:

```sh
gh auth login --hostname git.cafe.example --insecure-storage
```

The sign-in then stands in a file of `gh` that each program of this account can read. Orchard asks `gh` for the token of github.com by name, because without a name `gh` can give out that of a company's server. Without a sign-in there the program starts without a token, and reads only the servers that `gh` is signed in at.

`gh` takes each name below `github.com` or below an organization's `*.ghe.com` for the server itself. The program asks for none of those, and it follows no redirect.

Without a sign-in that it can reach, the artifact type opens no pull request either. In the project's settings the owner can have `gh` itself do that.

## What the words mean at GitHub

| Here | At GitHub |
|---|---|
| `checks` | Check runs and commit statuses of the newest commit, and of the test merge that GitHub makes of it and its target branch. If that has any, the required ones have to pass there. `passed`: each one that is required succeeded, and none failed. `passed_some_skipped`: a required one was skipped or neutral, which is enough for GitHub. If none is required, each skipped one counts. `none`: there is none, and none is required. |
| `checks_ended_well` | `true` if `checks` is `passed` or `passed_some_skipped`, `false` if a check failed or runs or there is none, unknown if `checks` is. Without it, a repository that demands no check would be "ready" in the minute before its first check appears. |
| `merge` | `mergeStateStatus`. `ready_without_all_checks`: only checks that are not required did not pass. `not_allowed_yet`: a rule of the branch blocks it. `needs_update`: the rules want the newest commits of the target branch first. |
| `checks_running` | Jobs at work, plus workflows in the queue or between jobs with none at work yet. |
| `checks_failed` | Only the conclusion or state `failure`. It goes back to the agent. |
| `checks_stopped` | `cancelled`, `timed_out`, `action_required`, `stale`, `startup_failure`, and `error` of a commit status, which GitHub gives if a service broke. The owner looks. |
| `checks_not_run` | `skipped` and `neutral`, and a required one that nobody reported for this commit |
| `not_passed` | The names of the checks that did not pass, for the question before a merge. |
| `changes_requested` | People and apps that may write and want changes. |
| `review` | `reviewDecision`. GitHub can still count an approval of an older commit. |
| `approvals` | Approvals of the newest commit by people who may write. Everybody with an account can approve, and apps can too, and that does not count here. An account of a machine that is no app looks like a person. |
| `asked_without_approval` | How many people and teams were asked for a review and have not approved the newest commit since. See [below](#who-was-asked-and-has-not-approved). |
| `on_hold`, `held_by` | Whether a label says that nobody should merge it, and who set that. See [below](#on-hold). |
| `in_queue` | The merge queue. It has a way to merge of its own, whatever was chosen. |
| `changedAt` | `updatedAt`. A push moves it, also one that brings an earlier commit back. An answer with an earlier one than the last is [an old answer](../../contracts/artifact/README.md#an-old-answer). |

## Who was asked and has not approved

**GitHub's list of awaited reviews cannot tell this.** It takes somebody off [as soon as they send any review](https://docs.github.com/en/rest/pulls/review-requests), also one with only a comment. So the artifact type counts everybody in `ReviewRequestedEvent` of the timeline, without those whose last such event is `ReviewRequestRemovedEvent`.

- Orchard matches requests, removals and approvals by the account or team ID that GitHub gives. A name can change or pass to somebody else. If an ID needed for the comparison is missing, the number is unknown.
- Somebody has approved if their review in `latestOpinionatedReviews` is `APPROVED` for the newest commit and was sent after the last time that they were asked. Otherwise somebody who approved, was asked again and then only commented would count.
- A team has approved if such a review names it in `onBehalfOf`. Apps do not count, because they mostly comment and never approve.
- **The panel names them** below "Reviews", because a rule can wait for somebody who is not on GitHub's list any more.
- If a list is cut off or somebody asked is not shown, the number is unknown, and nothing happens by itself.
- **A team needs the right `read:org`.** Without it GitHub shows `null` for the team. `gh auth refresh --scopes read:org` adds it, and a token of your own needs "Members: read" of the organization. We have not seen a real team's review yet, only recorded answers.

## On hold

**The setting `hold_labels` has the words that count,** with commas between them. The owner can have others for a repository. A label holds if one of them stands in it as whole words side by side, whatever the case and the signs: `do not merge` finds `Do-Not-Merge`, `DoNotMerge` and `donotmerge`, and `hold` finds `status: on-hold` and no `threshold`. `onhold` is one word, so `on hold` is an entry of its own. An entry without a letter, such as `🛑`, holds as it stands. A dash alone means that no label holds.

- Who set it is in the last hundred `LabeledEvent` of the timeline. If it is older, the words say that GitHub does not say it.
- **If GitHub shows only a part of the labels, and none of those holds, it is unknown.** Orchard then merges nothing.
- `act.mjs` reads the labels and the newest commit once more as the last thing before a merge, also before it puts one in the merge queue and before a comment that Orchard calls a merge, such as `/merge` for a bot. If the commit is another one, nothing goes out. A label that comes later than that is not seen, and in the queue GitHub goes on without Orchard. GitHub compares the commit of a merge once more, but not of a comment.

## One check by its name

An [override](../../contracts/artifact/README.md#what-is-different-for-the-owner) can name a check, such as the job of a bot that merges. The artifact type then gives every run of that name on that commit, from check runs and commit statuses, the newest 20 for each name.

- **Nothing is left out there,** also what `checks` leaves out because GitHub does not count it.
- **A commit status has a number for each message.** A `pending` is dropped once a later message for the same name follows, so one run is not counted twice.
- **The job that stands in for the merge counts for no field,** unless GitHub demands it. If it is the only thing that did not pass, `merge` is `ready` where GitHub says "unstable". Otherwise a failed merge job would end every further try.
- A workflow that a comment starts runs [for the default branch](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#issue_comment), so its job is not among the checks of the pull request. The bot has to set a commit status there.

## What is surprising

- **`checks` is unknown if nobody can say what has to pass,** also if GitHub would merge. That is so
  - for an older branch protection rule with required checks if this account is no administrator there. GitHub then gives only their names, and not from which app they have to be. A ruleset says both to everybody.
  - if a rule wants workflows or the results of a scan, which it does not name as checks.
  - if a workflow waits for somebody's yes or did not begin well, because it shows no checks then.
  - if GitHub still makes the test merge, or says that a check did not pass that it does not show.
  - if the test merge has checks, but a required one stands only at the newest commit.
  - if a rule names an app and there is only a commit status of that name, because GitHub does not say which app wrote it.
- **Only the newest run of a workflow meets a requirement,** and only if a push, a pull request, a review or a deployment started it. Runs that somebody started by hand are left out, as at GitHub.
- **A cancelled run or job can be replaced** by a higher run number on the same commit, workflow and event. [Which answers count](../../docs/decisions/012-who-decides.md).
- **A merge although a check did not pass** needs its name in the input `despite`. The question begins with those names, and the program refuses if another one failed since.
- **What it opened counts only once Orchard found it itself,** with the branch and the commit that Orchard pushed. So `create.mjs` tries nothing twice and looks for nothing.
- **`was_draft` and `drafts_again` come from GitHub's own history,** because your rules rest at a pull request that ever was a draft until you say yes to it. The program asks for the number of entries and never counts a list that can be cut off. If GitHub keeps a part of that back, both are unknown, and nothing happens by itself. We have not seen the server of a company yet.
- **An artifact is never `gone`.** GitHub answers the same for a deleted repository and for one that this account may not see.
- **An entry stands where its comment was written.** The line where it is now is in `data`.
- **An answer in a conversation has no `about`,** because it is about today, also if the conversation began at an older commit.
- **A comment has the invisible mark `<!-- orchard:operation -->` after it,** because a bot can want its command first. Only it proves after a lost answer that the comment was written. Until version 1.1.0 it stood before the comment, so both places are known.
- **In a merge queue nothing is merged yet.** The answer is `asked`. It happened once the state is `merged`, and failed if the pull request left the line and is still open.
- **A merge never passes a rule.** GitHub lets an administrator do it through the API without a word, so the program refuses as long as GitHub says that something blocks it.
- **GitHub refuses the pull requests of its own "stacks" here.** Its other way to merge takes everything below along, and nobody said yes to that.
- **After an accepted result the artifact type proposes a merge** only if `merge` is `ready` and the newest commit is the accepted one. It proposes the way that this account used last.

## `data` for a panel

Times are as in GitHub's API, and `link` can be `null`. If all of it is too large, the longest list is cut. `cut` has the names of all lists that are not whole, so count in `sums` and in the fields and never in a list. Bodies of comments and reviews are not here but in the entries with the same ID.

| Name | One item, or the value |
|---|---|
| `sums` | `checks` with a number for each `state`, and `conversations` with `open` and `resolved`. Always of all. |
| `checks` | Those that did not pass come first. `name`, `on` (`head` or `test_merge`), `app` or `null`, `workflow` or `null`, `state` (`passed`, `skipped`, `running`, `failed`, `missing`), `required`, `says`, `link`, `started`, `finished`. `missing` is a required one that did not report, or only from another app or an older run. A neutral one is `skipped`, and `says` has GitHub's word. |
| `files` | `path`, `change` (`added`, `modified`, `deleted`, `renamed`, `copied`, `changed`), `added`, `removed`. The first 300; the field `files` has the number of all. |
| `reviews` | One for each account: its last approval or wish for changes, or else its last review. Those who want changes come first, then the newest. `id`, `by`, `app` (it is no person), `state` (`approved`, `changes_requested`, `commented`, `dismissed`), `may_approve`, `current` (about the newest commit), `at`, `link`. |
| `awaited` | `name` of a person or team, `code_owner` |
| `unapproved` | The names behind the field `asked_without_approval`. It is only there if there are any. |
| `conversations` | Stable thread `id`, `file`, `line` where it is now or `null`, `resolved`, `outdated`, `comments` with the IDs of the entries in this reading, at most the newest 50. `partial` if comments were hidden or left out. Open ones come first. The ID of any comment is the input of `answer`. |
| `chain` | `number`, `title`, `link`, `head`, `base`, `draft`, `here`. Open pull requests that build on each other, the lowest first, about 20 at most. `here` is this one. Alone, it is the only item. |
| `queue` | `position` and `state` in the merge queue, or `null` |

## Try it

```sh
orchard check-artifact-type artifact-types/pull-request
node artifact-types/pull-request/check.mjs
```

`check-artifact-type` gives each recorded answer whole. `check.mjs` plays the same cases, but answers a GraphQL request only with what it asked for, as GitHub does. It also looks where each token goes, breaks the program on purpose to see that a case notices, and reads the panel's text. A case that fails without your change belongs into its list `FAULTS`.
