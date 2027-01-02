# Orchard’s roadmap

The goal is to develop Orchard with Orchard, even when you’re away from your desk. See [where Orchard stands](handoff.md) for what you can use today. The linked issues say what each change must do and how to prove it. Unless marked as available, the work below is planned.

## Delivery order

1. Keep repository upkeep moving alongside independent product work. Plan **Artifacts and reviews**, **Workflows and intake** and **Rollouts** together.
2. Improve agent efficiency, then add remote access and connected workers. Start the week of real development as soon as the phone, worker and recovery trial are ready.
3. Finish recovery, then bring multiple spaces into one app. Managed hosting and shared teams come later.

Keep the theme label for the life of an issue. Add selected issues to [Next release](https://github.com/Zulbi-Labs/Orchard/milestone/6). If work slips, remove it from the milestone and keep its theme. Give the release its number when it ships.

**History.** Version 6 focused on one change from design to merge. The [real agent trial](https://github.com/Zulbi-Labs/Orchard/issues/228) still has gaps. [Version 6.1](handoff.md#new-since-version-6) added several changes per task, workflow copies and flag schedules. The [earlier roadmap](https://github.com/Zulbi-Labs/Orchard/issues/248) and references to 6.2, 7, 8 and 9 in older plans record the order proposed at the time. The order above guides work now.

## Repository upkeep

**In place.** After the [Bazel comparison](https://github.com/Zulbi-Labs/Orchard/issues/775) we kept Cargo, pnpm and Orchard’s scripts. The build [generates the web contract from Rust](https://github.com/Zulbi-Labs/Orchard/issues/777). [GitHub checks affected jobs](https://github.com/Zulbi-Labs/Orchard/issues/776) on pull requests, including drafts. The queue requires checks on the combined change with earlier entries and current `main`. Every push to `main` gets a separate full run.

Strict changes and uncertain coverage get the full suite before merge. [Switching back to all jobs](decisions/005-join.md#selecting-jobs-and-rolling-back) keeps required reviews, strict checks and platform checks in force.

**Next.** [Separate owner actions and test helpers by behavior](https://github.com/Zulbi-Labs/Orchard/issues/778) to reduce conflicts. [Test whether separate migration files are safe](https://github.com/Zulbi-Labs/Orchard/issues/779) before changing how migrations get their numbers.

## Artifacts and reviews

The [rename to artifact type](https://github.com/Zulbi-Labs/Orchard/issues/230) landed first as a separate change. Next, let [artifact types declare what they support](https://github.com/Zulbi-Labs/Orchard/issues/717) and [extensions describe their cards and side panels](https://github.com/Zulbi-Labs/Orchard/issues/725). Keep [one review task](https://github.com/Zulbi-Labs/Orchard/issues/722) with a pull request until it merges or closes. Fix the [missed wake when two waits change order](https://github.com/Zulbi-Labs/Orchard/issues/449).

## Workflows and intake

Bring [reports from a channel or queue](https://github.com/Zulbi-Labs/Orchard/issues/240) to the Lead. Let it [sort new work from updates](https://github.com/Zulbi-Labs/Orchard/issues/723). Choose [per source](https://github.com/Zulbi-Labs/Orchard/issues/724) whether to ask, create a task or start work within the project’s permissions.

Give each step [a prompt, a goal and prerequisites](https://github.com/Zulbi-Labs/Orchard/issues/739). [Adapt one task’s workflow](https://github.com/Zulbi-Labs/Orchard/issues/740) as its design changes and allow a [private prototype](https://github.com/Zulbi-Labs/Orchard/issues/726) while approval is pending. Let projects [edit the Lead’s duties](https://github.com/Zulbi-Labs/Orchard/issues/780) and [request a retrospective](https://github.com/Zulbi-Labs/Orchard/issues/781) on recurring feedback. Neither editing duties nor collecting feedback wakes the Lead.

## Rollouts

Take a flag through [named stages](https://github.com/Zulbi-Labs/Orchard/issues/716), including stages without percentages. [Follow a rollout run by another service](https://github.com/Zulbi-Labs/Orchard/issues/720) and let a waiting step [wake its agent to investigate trouble](https://github.com/Zulbi-Labs/Orchard/issues/721).

## Agent efficiency

[Measure usage](https://github.com/Zulbi-Labs/Orchard/issues/64) across all Codex and Claude runs for a task, including retries and failures. Reuse the per-run counters from the project limits work in Workflows and intake. Keep [live budget enforcement](https://github.com/Zulbi-Labs/Orchard/issues/71) separate. Trim [passing check output](https://github.com/Zulbi-Labs/Orchard/issues/66) and spare the Lead [rereading an unchanged conversation](https://github.com/Zulbi-Labs/Orchard/issues/67).

At the next authorized start, let Orchard [choose automatically whether to continue a worker conversation](https://github.com/Zulbi-Labs/Orchard/issues/774). You can prefer reuse for a project or step where continuation is safe. A fresh session gets a [compact handoff](https://github.com/Zulbi-Labs/Orchard/issues/773) from the approved state, with all required evidence still available. Keep one visible history, independent reviews and the approved account, payer, harness, model and effort.

## Remote access

Reach [one Host over Tailscale](https://github.com/Zulbi-Labs/Orchard/issues/506) from an installed iPhone page or another computer. [Pair each device](https://github.com/Zulbi-Labs/Orchard/issues/507) with a single-use invitation. Revoke a lost device even while it is offline. Bring the [full owner workflow](https://github.com/Zulbi-Labs/Orchard/issues/26) to both screens. Create projects, talk to the Lead, design and start tasks, direct agents, inspect checks and previews, review results and manage settings and permissions.

The Host checks each action’s conditions. [Merging](https://github.com/Zulbi-Labs/Orchard/issues/508) needs separate confirmation. By default phone merges are disabled and fresh device verification is required. [Optional alerts](https://github.com/Zulbi-Labs/Orchard/issues/509) reveal no work details. Messages and alerts never authorize action.

[Queue an eligible offline choice](https://github.com/Zulbi-Labs/Orchard/issues/761) and cancel it before sending. On reconnect the Host rechecks access, rules and the exact facts you saw. Apply a valid choice once, ask again if anything changed and recover the receipt if a reply went missing.

## Connected workers

[Choose one Host per space](https://github.com/Zulbi-Labs/Orchard/issues/234) to coordinate work. [Run a task or check on another computer](https://github.com/Zulbi-Labs/Orchard/issues/243), even if only that worker holds the repository. By default a disconnected worker may finish its current step within its permissions and limits, save and wait. A project can require it to stop instead. Silence never proves a run ended.

**Start the [week of real Orchard development](https://github.com/Zulbi-Labs/Orchard/issues/233)** as soon as a real phone and a second computer have proved the path through assignment, check, save, interruption and receipt, and [a stopped backup and paused restore](https://github.com/Zulbi-Labs/Orchard/issues/772) have proved recovery on the same build. Verify the actual trial backup first. Keep the Linux Host running and use the phone to initiate work and review the result.

Simulator checks and transfers can follow once the week starts. [Authorize a specialist check](https://github.com/Zulbi-Labs/Orchard/issues/766) on a Mac simulator while the agent stays on its original machine. If a worker goes offline, [wait or transfer its work](https://github.com/Zulbi-Labs/Orchard/issues/762) to an eligible computer. Before transferring, prove the old assignment cannot launch or is over, reconcile offline edits and approve the new assignment. Sign in separately on each machine.

## Recovery

Today Orchard [copies work before an upgrade and can go back locally](handoff.md#when-you-update). After connected workers and the trial, [full recovery](https://github.com/Zulbi-Labs/Orchard/issues/231) adds two paths that open paused.

- **After a bad update**, keep the [newest three completed points](https://github.com/Zulbi-Labs/Orchard/issues/466). [Verify the chosen copy](https://github.com/Zulbi-Labs/Orchard/issues/36) before switching, preserve newer work across interruptions and [end old waits without losing news](https://github.com/Zulbi-Labs/Orchard/issues/257).
- **After losing a disk**, restore a [manual backup taken during work](https://github.com/Zulbi-Labs/Orchard/issues/504) to an empty destination. Pause writers briefly, then verify the copy independently with the source detached. [Confirm locally](https://github.com/Zulbi-Labs/Orchard/issues/505) that the original installation is off before resuming on a replacement.

Both paths share a verified format. Show the build, saved code, notes, threads, decisions, evidence, unique edits and any outside repositories or connections needed. Keep work paused before normal startup. [Inspect and resume only selected tasks](https://github.com/Zulbi-Labs/Orchard/issues/669) after accounting for offline workers and uncertain outcomes. Old pairings and pending decisions grant no access. A lost reply or restart must never repeat an action.

**First supported rollback pair.** Keep R, the first passing recovery build that can open a return paused, and V, the later build that upgrades it. Retain the matching program, pages and packs for each. Prove R → V → R → V on Mac and Linux before supporting the pair. This does not promise a return to 6.1 or conversion of older formats.

## Multiple spaces

[Switch between independent spaces in one app](https://github.com/Zulbi-Labs/Orchard/issues/763) or combine their Inboxes. Each project has one home. Each space keeps its own Host, permissions, devices and pending decisions. [Move a whole self-hosted installation](https://github.com/Zulbi-Labs/Orchard/issues/764) between computers with work paused and only one Host able to act.

## Later

Let gaps in daily use of the installed page on a real iPhone guide the [native iPhone app](https://github.com/Zulbi-Labs/Orchard/issues/520).

Prove self-hosted operation with PostgreSQL before adding [managed hosting and moves to and from it](https://github.com/Zulbi-Labs/Orchard/issues/15). Add [shared teams](https://github.com/Zulbi-Labs/Orchard/issues/246). Other follow-ups include a native Mac app, imports, private bundles, more agent choices, machines on demand and a versioned API.

## Decisions that hold throughout

- A Lead alone never starts work on a subscription that requires your approval. [One approval can name several tasks](decisions/003-dispatch.md#a-lead-may-start-workers) if it names the plan for each.
- Only the Host decides what may happen. Connected workers will call it over a private network without requiring SSH.
- A message from outside only prompts Orchard to check the source. The message itself proves nothing.
