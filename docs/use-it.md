# Use Orchard

The details behind the [five steps in the README](../README.md#use-it-on-a-project-of-yours). **macOS is what we use:** macOS 27 with Apple silicon and Chrome. We did not try Safari. For Linux, or a machine that you reach by SSH, there is [a guide of its own](start-on-linux.md).

## Start

- **Keep Orchard's folder,** because the program reads its packs and its extension for checks from there. You can move it, but only as a whole.
- **The data** is in `~/Library/Application Support/Orchard`, on Linux in `~/.local/share/orchard`. `--data` picks another folder.
- **Agents and plans,** under Settings, shows whether each tool is signed in. Asking that uses no model. It also shows what is left of the limits of Codex and Antigravity and when Orchard read that, and the same stands beside Start. Claude Code does not say it while no run asks. Codex starts for a moment for each reading and then touches its own caches and logs in `~/.codex`.
- **What you start yourself needs no budget.** Only what shall start by itself does.
- If your own setup sends Claude Code or Codex through a gateway, Orchard says so and starts nothing on the plan. Add [an account for it](pay-by-use.md).

## A project

- The branch that work starts from needs at least one commit.
- If the folder belongs to a repository somewhere else, as with `git worktree`, Orchard names that one and asks again.
- **Try each check in the project's settings** before you rely on it. It runs in a fresh copy of the exact commit, without your files, and without a network unless you allow it this computer's own. [What that opens on a Mac](../README.md#what-the-sandboxes-protect-against). Everything that it needs has to be installed or [prepared](prepare-downloads.md) before. Each check builds from nothing, so nothing that one leaves behind can reach the next.

## A task

- **The agents work by the text that you approve,** the design or, for a small change, the brief. So read it before you approve it. A new one can be a form with hints such as "What may change". Put your own words in their place. Beside the approval the page names the parts that still have the hints.
- **Nothing starts before you tap,** unless you allowed it before, as below. Each run uses up your plan or costs money.
  - You approved beforehand that a phase starts by itself. That also covers new tries after a failed check or an agent that ended without a result. The page offers 3, and you can choose fewer.
  - You let a project's Lead start for a question.
  - You let an account start work by itself. An agent on it that waited for news then goes on when the news comes. If you also chose people whose comments may go along, the agent gets their words without a tap.
  - You chose for an account what follows [when its limit is reached](decisions/003-dispatch.md#when-the-limit-of-a-plan-is-reached): the work goes on at the reset, with a lighter model, or on a backup account. A Claude plan as the backup still waits for your tap. At first the work waits for the reset, and then Orchard asks you. If nobody knows when that is, it asks at once.
- **You can keep some of an account's limit for yourself,** in Settings under Agents and plans. With less than that left, nothing of the above starts there by itself, except a lighter model that you chose for a reached limit. What runs goes on, and you can still tap.
- Accepting adds the branch `orchard/<task>-<phase>` and changes nothing else in your repository. Sending it to GitHub as a pull request is [a tap or a right of its own](decisions/014-publishing.md).

## Like an app

Chrome offers to install the page at the right end of the address bar. Orchard then has an icon and a window of its own, without tabs, and the icon counts what needs you. Orchard itself still has to run. To be rid of the app, choose Uninstall in its window's menu.

Turn on notifications in Settings if you want to hear of new things that need you while you do something else. They come only as long as a window or tab with Orchard is open, signed in and connected. A sign-in lasts 12 hours, or until Orchard starts again. A last notification then asks you to sign in. It also ends when you quit the browser. If the test there does not show up, your computer holds them back: on a Mac, look for Chrome and Orchard under Notifications in System Settings.

It works the same if you reach Orchard [through SSH](start-on-linux.md#4-open-it-on-your-laptop). Each port is an app of its own.

## A newer Orchard

**Upgrading from a version with runner plugins.** Before updating, use the old Orchard to stop work in tasks, Leads and threads. Check the original service for any agent that might still be working. Remove `--runner` and `--room-proxy` from the start command, including in a service. The new Orchard refuses both options.

- **If you already updated**, open Agents and plans. For every run listed there as possibly still working, check the named service and conversation. Stop the agent there, then confirm its end in Orchard. Until then Orchard keeps its place. A previous acceptance for an account cannot settle a run.
- **Old tasks, runs and results stay readable.** The change at data version 76 ends approvals for plugin accounts. They cannot start work. Choose another account and approve it before continuing.
- **Keep the old notes and sign-in files if you might [go back](start-on-linux.md#go-back-to-the-older-orchard).** Orchard leaves them under `private/plugin-notes` and `private/plugins` in [its data folder](../README.md#what-it-reads-sends-and-starts). Delete them only once all those runs have ended and you no longer need the older version.
- **To revoke an old sign-in**, use `t3 auth session list` and `t3 auth session revoke <name>` for the session marked `client: Orchard` in T3 Code. For Omnigent, run `ORCHARD_PLUGIN_DATA=<folder> mise exec -- node --disable-warning=ExperimentalWarning runners/omnigent/sign-in.mjs out` from the old checkout before updating. Use its folder under `private/plugins`, including any number after the name. If you already updated, use a separate copy of the old checkout for this step.

Stop Orchard, then `git pull` and [build](../README.md#build) again. A newer one brings older data up to date when it starts, after a copy, but an older one refuses newer data. [The way back](start-on-linux.md#go-back-to-the-older-orchard) is the same on a Mac and on Linux.

After a crash no next worker starts by itself, also not as one of [the tries](#a-task) that you approved. The same holds for a usage limit, unless you chose something else for that account. The task says what happened, and whether it waits for you.

## Add your own

| What | How |
|---|---|
| [Packs](../contracts/pack/README.md) with your workflows and skills | `orchard serve --packs <folder>`. The [engineering pack](../packs/engineering/pack.json) comes along, and was [tried with Codex](../packs/engineering/trial.md). |
| [Types of artifacts](../contracts/artifact/README.md) that follow something outside, such as a ticket, show it beside a task and act there once you allow it | Settings, Artifact types. [These](../artifact-types/README.md) come along. |
| [A bundle](../contracts/bundle/README.md) that holds private packs outside of this repository | `orchard serve --bundle <folder>`. [A table](../contracts/bundle/needs.md) compares what is there with your needs. |
| [A conversation of yours that may read what needs you](../contracts/reader/README.md), such as one in Claude Code | Settings, Connected tools |

`orchard` is `target/release/orchard` in Orchard's folder. Nothing puts it on your `PATH`.
