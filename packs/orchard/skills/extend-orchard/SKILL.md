---
name: extend-orchard
description: "Use when writing or changing an Orchard pack, workflow, skill, extension or artifact type. Skip changes to the Orchard code that loads or runs them."
---

Choose the form that fits the job.

| You want | Write |
|---|---|
| A worker to know a method | A skill |
| A repeatable order of steps, each with its own proof | A workflow |
| To follow something outside, such as a ticket or a flag, and maybe act there | An artifact type |
| To check a version of the code in a way of your own | An extension |
| To allow, refuse or start something | None of these. That is a rule in the Host and needs a design. |

The formats are contracts/pack/README.md, contracts/artifact/README.md and contracts/extension/README.md in the Orchard repository. Each has a working example to copy. What must stay outside of a public repository goes into a private folder, a bundle, described in contracts/bundle/README.md.

## A skill

Write for a capable reader who lacks one piece of knowledge. Start the description with "Use when", in the words of the person asking, and end with the nearest case it should skip. Keep the method in the one file, because a worker receives nothing beside it. Name no model, provider or harness. A skill cannot give permission, so never write "you may push".

Add a prompt that should select it and a near miss that should not to routing.json, and list it in pack.json.

## A workflow

Put the steps that one agent does into one phase, because a phase has one agent and one conversation. Begin another phase for another agent. Give a step ownAgent if only this one needs a fresh look. Add a step only if it needs an independent look or its own proof. Assume the worker sees the brief and nothing else, because Orchard can begin a new agent at any step.

- **Purpose** says what to do, where to stop and when to ask. Bad: "Test the change." Good: "Follow the original report on the accepted commit, using the reporter's steps. Do not repair anything."
- **Proof** is something another person can check without trusting the worker. Bad: "The code is tested." Good: "The test from Reproduce passes unchanged, and undoing only the repair makes it fail again."
- Set readOnly for a step that judges. A reviewer who repairs has nobody to review the repair. Later steps get only its summary, gaps and evidence, so say what belongs in evidence.
- Give a phase or a step `"optional"` if only some tasks need it, with one sentence on when it is worth having. It is off until the owner switches it on for a task. Later steps must work without its result.
- Use earlierResults to leave out a result that would steer an independent look.
- Use design and accept only to suggest who decides. The owner confirms that for each project, and until Orchard can do so it changes nothing. Mark the independent look with review: its result then has to end with the word clear or findings. Name what a Lead has to have before it accepts.
- In design.md write what belongs in each section. Outcome, Acceptance and Scope are required. Money, Permissions, Personal data and Release are only for workflows that touch them.

Raise the version when the text changes. Running tasks keep the text they started with.

## An extension

Decide first what is observed and what one report means. Report what you saw, never what someone should do. "main has 3 commits that are not in this one" is a report. "Rebase now" is not.

- Read one JSON request from standard input. Write one JSON report per line, only about the items you were given. End with `{"done":true}` and exit with 0. Put everything else on standard error.
- If you cannot look, exit with an error. Never report a pass, and never leave an item out silently.
- Expect to be stopped at any moment and run again. Change nothing outside a temporary folder.
- Orchard sets the folder, the environment and the time limit. Do not look for credentials.

## Show that it works

Load it with the tests in crates/packs. For an extension, try the real case, nothing to report, a missing program, a crash halfway and a hang. Then run the checks that the repository asks for.
