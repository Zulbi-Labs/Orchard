# Where the next walk will snag

Predictions in italics, drawn from issue old-566 and issue old-561. Keep the pictures. Show the same real-looking task throughout, including the moment a decision changes what happens next.

Use the [shared views](../calm-pages.md). File names start at `web/src`, with Review meaning `screens/Review.tsx`. Host modules start at `crates/host/src/orchard`. Keep keyboard access, dark mode and `useShown` with `Act`. The Host still checks exactly what was shown. Across all 23 screens, ask only the three questions in bold. Everything else below follows earlier answers or is ours to decide.

## 13 · Reviewing someone’s pull request

*Why am I accepting Sam’s commit? I want to tell Sam where the rounding went wrong.*

Keep the one-phase task (13a). Look up the pasted project link once. Show Sam, the fork and an eligible reviewer beside “Review #7 with Codex”. Drop “Look at it”. Put hashes and account facts in Details. Leave “Run checks on Sam’s code” unchecked (13e). “Accept review” opens the reply panel directly. Replace “Add part 2” with “Include” beside the affected line and evidence. Nothing preselected for forks. Keep editable model credit (13c). “Review latest” links a fresh task to the old one (13d).

Medium · Review, ReviewText, Result · Host unchanged for copy.

**13b — An agent found two bugs in Sam’s GitHub pull request. How should you send Sam the findings?** Copying means pasting in GitHub. “Post review” saves that trip but publishes under your name and can trigger bots. We’d keep Copy for now. Posting needs Host support.

## 14 · Opening a pull request

*Why does it tell me to merge a draft? Why start the waiting task myself after the merge?*

Put Try it with proof, before acceptance. Show the outgoing text, repository, visibility, identity and any immediate automation there. Move branches and hashes to Details. Default to one commit without intermediate agent messages (14a). “Accept and open pull request” gives both permissions explicitly, with “Accept only” and draft under “…”. Keep acceptance if sending fails. After a lost response, check GitHub before offering recovery. Show one tracked card with “Mark ready for review” on drafts. When Orchard verifies the merge, release eligible approved work to the scheduler (14m,n).

Large · Result, TryIt, PullRequest, Merged · Host changes in `sending.rs` and `beforehand.rs`.

**14b — Orchard opens a public pull request for a typo fix in your name. Which email should appear on the commit?** Using your Git identity can expose your work address. A verified no-reply address takes setup. We’d offer no-reply first and show the exact author before sending.

**14c,o — If an agent finishes a documentation fix overnight, may Orchard open a public pull request before you see the text?** Require your tap each time, costing a visit, or authorize one repository, author and source of the wording in advance. That can trigger builds and any existing automatic merge rule. We’d default to a tap and leave mismatches as drafts.

## 15 · Pull requests, flags and bots

*GitHub says ready, you say one check failed, and Jo only commented. What are we waiting for?*

Use one task step strip above the custom panel (15a). Show “Waiting for Jo’s approval” and “Optional check failed” separately. Remove the duplicate grid and competing verdict. Show “Waiting for the merge bot” until confirmed. On a flag show “25% live · up from 15%” with the next scheduled change. Put attempts and the exact rule in Details. Edit the proposed reply inline and “Send reply” once. Keep position and a link to the next question (15t). Keep Orchard’s own confirmation for panel suggestions. Only forward comments from approved people or after explicit review.

Keep four permissions per action, initially owner only, under “… → Permissions” (15b–d). A rule can continue after acceptance. Show immediate consequences before linking (15e,aa). Make acceptance before merge a workflow condition, on by default for Orchard results (15h). Never infer acceptance from merging.

We decide 15f,g,u–z,aj. Pause after ten automatic actions. Read the bot’s named check. Request missing checks. Retry confirmed timeouts twice. On silence, ask after an hour without repeating. Route failures to the worker or Needs you if work has ended. Name the strict options “All checks pass” and “All requested reviewers approved this version”.

Large · Artifact, ActOn, WhoMay, CameOf, `artifact-types/pull-request/panel.html` · Host supplies steps, blockers and merge conditions through `artifacts.rs` and `who_may.rs`.

## 16 · Artifact types

*Why read nine exceptions and edit JSON to change one bot command?*

Show “Pull requests → acme/site → Run CI”. Edit the inherited command, see `/ci run → /ci go` and immediate effects beside Save. Refresh the Host preview automatically. Enable Save only for that preview. Details holds JSON, files and access after setup. Show new access before consent. Replace “News to read” with “Updates”.

Keep polling and folder extensions. Jira and Slack are already in this branch. Linear follows. Sandbox even built-ins, measure the cost and require separate consent for exceptions (16a–d). We decide 16h–l. Store overrides in Orchard, inherit per field, enforce both sets of permissions on replacements, pause on account change and never override owner-only actions.

Large · Artifact types, Different, `ui/words.ts` · Host changes for isolation, account checks and structured defaults.

## 17 · Accounts

*Can Opus finish tonight? “Remove no limit” tells me nothing.*

Use “Claude Code · Opus · newest” in the shared model picker, including the demo. Replace “Remove no limit” with “Turn off automatic starts”. Show remaining quota, reset, estimated usage charges and optional fallbacks in order, empty initially. Say “Quota unavailable” when unknown. Move revocation to “…”. A Claude plan still requires your tap or prior approval for exactly that work (17a–d). Keep command setup in Terminal (17e). Estimates were requested (17f).

Large · Accounts, Models, Limit · Host tracks costs in `accounts.rs` and resumes eligible work only within existing approvals.

## 18 · Appearance

*I like the themes. Why open a task three times to compare them?*

Preview the same Work row live. Say “System”. Drop repeated storage notes. No vote on shades (18a–f). Keep three themes, amber attention, green logo and teal Lake buttons. Follow issue old-28 for synced preferences, text size, contrast and reduced motion.

Medium · Settings, `ui/settings.ts`, `theme.css` · Host saves preferences across browsers.

## 19 · Connected tools

*I typed Claude Code. Why show me three Terminal commands?*

Choose the tool, prefill its name, show “Shares names, titles, questions and summaries from every project with your model provider”, then “Allow reading”. Show one copyable command and last use. Put Disconnect under “…”. Drafting stays separate. Keep all-project reading (19a). Route steering requests to the shared decision panel (19b). Chat text grants nothing.

Medium · ConnectedTools, Needs · Host changes for proposed actions.

## 20 · Notifications

*What will someone looking over my shoulder see?*

Preview “Something needs you” versus “Review checkout fix” beside Off, Private and Show details. Keep “Requires an open, connected Orchard tab” visible. Put session timing in Details. Use the shared Needs you icon. Default off, notify only while away, test on enable and link to the decision (20a,b). If the test fails, show what to try.

Small · Settings, `frame/Notices.tsx`, `ui/notices.ts` · Host unchanged.

## 21 · Phone

*Can I answer from my phone today, or is this a narrow browser?*

Label these layout previews. Use Home rows and full-screen panels with Back to the same row. Omit Settings from phone navigation. Follow 21a–c. Start with “What needs me?” in T3 Code or Omnigent. Skip push alerts. A future phone session needs verified owner decisions and Host enforcement against settings changes. Screen width proves nothing.

Large · Needs, `frame/Sidebar.tsx`, ConnectedTools · Host changes for remote decisions. Keep local access only pending that design.

## 22 · Workflows

*Where do I skip planning approval for this project without changing tasks already running?*

Replace “Packs and bundles” with “Workflow templates”. Select a step in the shared strip to edit its approval requirement, reviewer, model and prompt in project settings. Allow custom workflows. Keep exact instructions in Details and private folder imports under “…”. Follow 22a,b. Freeze the template per task and show only what the Lead changed. Keep folders (22c).

Large · Packs, ProjectSettings, TaskHead · Host stores versions and task changes.

## 23 · All work and search

*This should be the project list zoomed out. Which task is holding the others up?*

Keep project then initiative (23a). Share List, Dependencies and Board, remember the view, tuck filters behind one phone button. Show priority, agent and blocker beside phase dots. Offer simple answers in the row and open complex ones in the side panel. Let ⌘K find “time” across projects. Keep the focus fix already on this branch when data arrives.

Medium · Work, Projects, Initiative, `frame/Search.tsx` · Host adds inherited priority and wait summaries.

## What is over-engineered

Physical lines on December 25, 2026, 23:54, including comments. Ranges show the size of the relevant code. Deleting a rule may save fewer lines. Rust paths start at `crates/<crate>/src`.

| Mechanism and lines | Verdict and loss |
|---|---|
| Inferring protected sections from Markdown, core `document.rs` 1–557, packs `pack.rs` 419–505 (644) | Delete from universal rules. Templates lose automatic warnings about untouched sections unless they opt in. Keep version comparisons. |
| Proving the owner scrolled, `Log.tsx` 84–94 and core `handoff.rs` 53–54 (13) | Delete the routine gate. Lose a forced pause after login access. Keep stop, saved edits and Claude start checks. |
| Fixed design-to-flag sequence, core `point.rs` 1–24 (24) | Replace with workflow steps. Lose implicit ordering. Migrate existing waits before removing it. |
| Second task row, `Projects.tsx` 149–161 (13) | Delete. Move its changed time to Work row Details or lose recency. |
| Restoring emoji, `artifact-types/slack-thread/words.mjs` 84–93 (10) | Delete the reconstruction. Show Slack’s spelling. Lose exact display and sometimes see an extra-content warning. Keep operation identity. |
| Agent reading receipts, Host `orchard/reading.rs` 1–428 (428) | Keep. Fetching proves little about comprehension, but without coverage checks a Lead can accept truncated evidence. |
| Moving buttons, `web/src/ui/moved.ts` (73) | Keep. A refresh could put Merge under a finger aimed elsewhere. |
| GitHub text handling, core `loose_words.rs` 1–317 (317) | Keep. A copied sentence could close an issue on merge. |
