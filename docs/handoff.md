# Where Orchard stands

The product notes cover version 6.1, January 1, 2027. If this page and the code differ, fix the page with the change. The [December 25 notes](handoff-2026-12-25.md) are history.

**Orchard lets agents work on tasks whose design a person approved.** It runs on your own computer, starts the agent tools that you have, tests what they make, and asks you where a decision is yours. It is used to build itself.

**The history was moved.** This repository begins its numbers at 1 again. `old-593` means number 593 of an archive, which not everybody can read. What matters of it stands in the documents here.

## Start

- **Look at it:** the demo in the [README](../README.md#try-it) needs no account. [On a project of yours](../README.md#use-it-on-a-project-of-yours), [on Linux](start-on-linux.md), or [paid by use](pay-by-use.md) comes after that.
- **Build it further:** [AGENTS.md](../AGENTS.md), then [when to run what](first-tasks/README.md#when-to-run-what). `main` is the only trunk.

## What works

Give the Lead a task, agree on a design and choose what may start. Orchard runs [your own tools](decisions/006-who-runs-agents.md), keeps their work on branches and checks what they hand in. You can ask for changes, answer questions and [send words while an agent works](decisions/017-threads.md#words-to-an-agent-at-work). Home lists what needs you.

At approval you can let Orchard open a draft pull request. You can hold a merge in Orchard or with a [label on GitHub](decisions/023-hold-a-merge.md). You can also [review somebody else's pull request](decisions/016-review-of-others.md) and copy the review out by hand.

## New since version 6

- **Several changes in one task.** Each can have its [own pull request](../journeys/one-agent-several-changes.rs). One can build on the accepted work of another before it merges. The lower change merges first.
- **One decision for several changes.** Look through the files, checks and reviews. Choose which results to accept and which pull requests to merge. Orchard checks each choice again and [reports each outcome](../web/src/screens/DecideTogether.tsx). A confirmation covers that comparison once. You can withdraw it while it waits.
- **Reviews on the draft.** When you approve the design, choose whose line comments a Codex builder on a plan may read. Set a limit on starts. [Small fixes within the design and posting answers](decisions/014-publishing.md#answering-a-review-of-an-accepted-change) each take a separate tick. A fix spends a try, reopens the work and needs fresh acceptance. A second disagreement comes to you.
- **Who does each step.** Pick an account and model per step. A workflow can have [several reviewers read the same commit](../journeys/answer-a-review.rs) side by side. A review says whether the work stayed within the design.
- **What can go on by itself.** You can let [checks accept a step](../journeys/checks-accept.rs) and count [checks on the pull request](../journeys/request-checks.rs) too. They must match the commit. Checks cannot accept a review or the last step. Before you resume, see what can start again and what needs a decision.
- **Your own workflow.** Save a copy of “Build a change” for one project or share it. [Approved tasks keep their version](../journeys/go-back.rs). Compare what the workflow allows with what [this task may do](../web/src/screens/TaskActions.tsx) and keep actions for yourself.
- **Who gets a change.** Before you accept work behind an existing flag, Orchard [shows who could get it](../journeys/open-a-flag.rs) or says it cannot tell. Accepting alone does not move the flag.
- **When a flag opens.** An approved [schedule](../journeys/open-step-by-step.rs) can start once the changes it needs are merged and live. It waits for the whole task to be live before it ends. Orchard [follows the cleanup](../journeys/end-of-a-flag.rs) through removal from the code and deployment. You decide whether to delete the flag.
- **Everyday work.** Follow links to files, commits and deployments beside the task. Project choices such as the [agent for new tasks](../web/tests/browser/project.spec.ts) save as you change them. Home keeps [unanswered questions](../journeys/act-on-an-artifact.rs) even after 50 newer actions.
- **Limits and retries.** See [which work a usage limit holds up](../web/tests/browser/accounts.spec.ts). After a restart, [Accept and open keeps your choice of a draft](../journeys/ask-to-open.rs). A delayed error no longer sends a [second merge request to a bot](../journeys/let-a-bot-merge.rs).

## When you update

Orchard [makes a copy before upgrading](../journeys/go-back.rs). You can [go back](start-on-linux.md#go-back-to-the-older-orchard) on Mac or Linux.

1. If you used a runner plugin, [stop its agents before updating](use-it.md#a-newer-orchard) and remove `--runner` and `--room-proxy`. Afterward, check any runs listed in Agents and plans with the old service before confirming they ended. Choose a new account and approve it. Old tasks and results stay readable.
2. If you used the **Pull request** artifact type, review its changed files and choose **Let Orchard run “Pull request”** again. For linked work, “Look at what changed” under “Needs you” takes you there. [Save each rule you still want](../journeys/act-without-asking.rs) for the changed artifact type.
3. For an artifact you linked by hand, open it and find **For this task**. An old rule now needs **Comment** for ordinary words or **Change** for actions such as asking a bot to work. [Neither allows a merge](decisions/018-artifacts.md). For pull requests Orchard published earlier, review the [separate list](../web/src/screens/TaskAccess.tsx) and untick any that should stay off.
4. Earlier approvals give no right to read, fix or answer review requests. Choose these when approving a design if you want them. Check any waiting starts or choices at a usage limit that ask for your sign-in again.

## What was tried

- On a Mac, [Codex and Antigravity did real tasks](../README.md#agents-and-plans), including work on Orchard with Codex. [Codex took a message while working](https://github.com/Zulbi-Labs/Orchard/issues/556). An earlier [Linux task with Codex](handoff-2026-12-25.md) used a plugin since removed.
- In [five short Mac runs](https://github.com/Zulbi-Labs/Orchard/issues/228#issuecomment-8203722234), Claude Code with Haiku answered as Lead, built a small change with a question on the way and tried its sandbox. In [a sixth](https://github.com/Zulbi-Labs/Orchard/issues/557#issuecomment-8226282678) it heard new instructions while working. Those runs did not cover the steps after Implement or a plan at its limit.
- The [draft through review, repair and merge](../journeys/review-loop.rs) ran with a real Host, played agents and a stand-in service. The new merge, flag and deployment tests used stand-ins or files. Jira and Slack used stand-ins too. We have yet to try the whole path with live services and a real agent, or upgrade a working installation with real data to 6.1.

## Known limits

- On [Ubuntu 24.04.5 with its default AppArmor restrictions](start-on-linux.md#one-sandbox-inside-another), Codex ran commands after both setup steps in the guide. Claude Code 2.1.354 still could not run any. See [Claude Code #43454](https://github.com/anthropics/claude-code/issues/43454) and [sandbox-runtime #429](https://github.com/anthropics/sandbox-runtime/issues/429). The trial used real clients and a scripted gateway, without a model or sign-in. Choose another tool if Orchard shows the warning.
- [Paid by use](pay-by-use.md) has no cost tally. Only Linux confines a run to its gateway. A live gateway and a company proxy remain untried.
- Use repositories you trust. Agents use your sign-in. Workers and checks can read shared package caches. See [what the sandboxes stop](../crates/runner/README.md#what-each-tools-sandbox-stops).

## Next

The [roadmap](roadmap.md) gives the delivery order by theme. The [issues](https://github.com/Zulbi-Labs/Orchard/issues) give the acceptance criteria. [CONTRIBUTING](../CONTRIBUTING.md) says who may open or answer them. [Decided for the owner](decided-for-the-owner.md) records choices still to confirm.

## How a change gets in

GitHub checks affected jobs on pull requests, including drafts. An independent reviewer reads the change. The keeper puts it in the queue, which requires checks on the combined change with earlier entries and current `main`. Data, rights and what starts an agent need strict review and the full suite before merge. Every push to `main` gets its own full run. [Merge a change](first-tasks/README.md#merge-a-change) has the steps and [decision 005](decisions/005-join.md#the-merge-queue) the reasons.

## Reading order

1. `crates/host/src/desk.rs`, everything that an owner and a run can do, and `tools.rs`
2. What agents are told: `packs/orchard/skills`, `packs/engineering/workflows`, `crates/host/src/orchard/brief.rs`
3. `crates/core`, then `schema.sql`, `host.sql` and `results.rs` of the store
4. `crates/host/src/orchard`: `mod.rs`, `runs.rs`, `owner.rs`, `repair.rs`
5. The [runner's notes](../crates/runner/README.md) and the [journeys](../journeys/README.md): `seven-steps`, `killed-host`, `what-is-told`
