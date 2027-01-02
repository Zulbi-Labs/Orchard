# Deployment

One place where one repository runs, such as "production of shop", as GitHub's deployments tell it. It works with github.com, a `*.ghe.com` and a GitHub Enterprise Server. [artifact-type.json](artifact-type.json) says what it reads, for an owner. **It only reads:** it has no action, so nothing here deploys or takes anything back.

A link names the place: `https://github.com/cafe/shop/deployments/production`. **The artifact is the place and not one deployment,** because a task waits until its change is live somewhere, and the next deployment of another commit can take it away again. A single deployment never changes after its end, so it could not tell that. The single ones are the entries.

The sign-in works as for [pull requests](../pull-request/README.md#another-github-than-githubcom). `github.mjs` is the same file in both folders, because each artifact type is copied alone, and the tests compare them.

## What the words mean

| Here | At GitHub |
|---|---|
| `state` | `runs`: one is there, and nothing disturbs that. `deploying`: another one is under way. `failed`: the last one did not end well, and a part of it can be there. `taken_back`: the newest one that succeeded is inactive, and no later one took its place. `unknown`: nobody knows, for example because the newest one has no status. `nothing`: none ever succeeded. |
| `commit`, `since`, `address` | Of the one that is there. All are empty if nobody can name it for sure. |
| `went_back` | The commit there is older than the one before, or the newest one was taken back. |
| `newest` | How the newest deployment stands, also if it changed nothing yet. |
| version | The commit of the last one that succeeded, or `none`. |

## Does it contain this change?

Orchard names the commits of the merges, and [the contract](../../contracts/artifact/README.md#whether-it-contains-a-change) says what the answers mean. The artifact type compares the history of each with the commit that is there, because one deployment often brings several merges.

GitHub has no "this runs now", so everything that could be there counts:

- **Several can be "active" at once.** For production GitHub does not take the older ones out. One takes the place of another if it was created later and succeeded later. If neither did, both count.
- **One under way, one that failed and one without a status count too,** until a later one succeeded.
- **One that waits for somebody's yes** has changed nothing, unless it began once before.
- **"Inactive" without a successor** means that it was taken away. What was there before may be back, and nobody says so. So its change is a no only if nothing that can have been there before has it, and `cannot_tell` otherwise.

It is a **yes** if one is there for sure and everything that could be there has the change. It is a **no** if nothing of that has it. Everything else is **cannot tell**: a commit that GitHub does not know any more, a history of its own, an account that may not read the code. The time is never a reason.

**A look reads the newest 300 deployments.** An older one can still end after all of them. GitHub names the one that ended last (`latestCompletedDeployment`), so if there are more than 300, there is an answer only while that one is among those read, succeeded and was not taken back. Several pages are read twice, because two pages of two moments could show together what was never so.

**What it cannot see:**

- **A change that was reverted is still in the history.** So the answer stays yes after a revert was deployed.
- A change that was picked onto another branch, or squashed again, is another commit. The answer is no then, although its content is there.
- If several parts of one repository are deployed to one place, GitHub does not say which deployment belongs to which part, and the last one counts for all. Give each part a place of its own.
- One that began more than 300 deployments ago and is still under way shows only when it ends.
- A tool that switches back to an older build without telling GitHub, as the instant rollback of some hosts does, shows nowhere here.

## A place that is gone

GitHub answers the same for a deleted place and for one that this account may not see. So the artifact type never says `gone`. The last reading stays, with the reason, and every answer about a change is `cannot_tell`.

## Your company has its own tool for deployments

Write an artifact type of your own with the same fields, and everything in Orchard that asks for them works with it. Nothing there knows GitHub.

| Needed | Why |
|---|---|
| `"contains": true` | The answer about each change. Only this may open something. Never derive a yes from a time or from a number of a version. |
| `state` with `runs`, `deploying`, `failed`, `taken_back`, `unknown` and `nothing` | A rule can compare it. Use `unknown` whenever your tool does not say it clearly. |
| `commit` and `since` | What the owner reads. Leave both empty if you do not know them. |
| `went_back` | The news that an older state is there again. |
| `address` | Optional. Where it can be seen. |

Take one place as the artifact, with an ID that never changes. If your tool knows only the number of a build, keep the way from that to the commit in your program, and answer `cannot_tell` for a build that it does not know.

## Tests

`node check.mjs` asks the program about the small GitHub of [stand-in.mjs](stand-in.mjs), and breaks each rule once. `node record.mjs` writes `cases/` anew from the same one. **All of it is played.** The shapes of the answers come from public repositories, read in December 2026.
