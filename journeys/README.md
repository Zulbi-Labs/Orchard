# Critical user journeys

A journey is a user goal across actions and outcomes that one can see. Above each table stands what is real in it. **None of these proves what a live provider does.** Run one with `mise exec -- cargo test --locked --test <its name>`.

**With the whole program:** the real `orchard`, git, checks in their sandbox and agents as processes that follow scripts. GitHub and gateways are stand-ins, unless a line says otherwise. They share [its driver](program/mod.rs).

| User need | Journey |
|---|---|
| Take a task from an idea to a branch in my repository | [`seven-steps`](seven-steps.rs), also the demo, and a Lead that accepts results |
| Say yes or answer once, and the work goes on without another tap | [`one-tap`](one-tap.rs), with a crash in between, two taps at once, a pause, a spent budget and an old page |
| Let what fails go back to the agent, as often as I said | [`tries-again`](tries-again.rs), with everything that starts nothing or ends the yes |
| Know that nothing runs on my Claude plan unless I said yes to that task or action | [`every-claude-start-asks`](every-claude-start-asks.rs), with a played Claude Code. It reads from the code which functions can lead to a start, and a new one fails there until somebody says who agreed to it. |
| Say beforehand what follows when a plan is used up | [`after-a-limit`](after-a-limit.rs), with another Host, a crash, a lighter model, a backup and an old page. The rules are in [`at-a-limit`](at-a-limit.rs). |
| Lose nothing when Orchard is killed | [`killed-host`](killed-host.rs), one kill at each point where the database, git and a process can disagree |
| Hear what really happened | [`what-is-told`](what-is-told.rs), above all when something went wrong |
| Build on a change once it is merged | [`build-on-others`](build-on-others.rs), with merges, squashes and pull requests that Orchard opened |
| Send my work, and follow it from then on | [`open-as-an-artifact`](open-as-an-artifact.rs), opened by an artifact type or by `gh`, with a stop at each point |
| Have one change built, reviewed, repaired and merged while I am away | [`review-loop`](review-loop.rs), the whole story at [a made-up review service](review-service), with a killed Host. It says where Orchard still needs a tap. |
| Know whether what I merged is live | [`merged-is-live`](merged-is-live.rs), with a small artifact type of its own. The deployments of GitHub have their own tests in [the artifact type](../artifact-types/deployment/README.md#tests) |
| Let a new flag open step by step by itself, and go off when a number turns bad | [`open-a-flag`](open-a-flag.rs), with files as the flag, its number and its log, played agents that read the log, and a clock that the test turns. [`open-step-by-step`](open-step-by-step.rs) has everything that can go wrong with the time, a lost answer, a second Host or somebody's hand, without programs |
| Have a flag that everyone has taken out of the code, and delete it once that runs everywhere | [`end-of-a-flag`](end-of-a-flag.rs), with everything that can change between the page and the tap, everybody who must not delete it, a lost answer, two flags of which one stays, and data from before |
| Let an agent ask for a pull request, and decide which ones leave without my tap | [`ask-to-open`](ask-to-open.rs), with a stop at each point |
| Approve a design and find its work as a draft, with every repair on it | [`draft-from-a-design`](draft-from-a-design.rs), with a stop at each point and everything that ends that yes |
| Trust a check, whatever the one before it did | [`held-checks`](held-checks.rs) |
| Correct a project after adding it, and try a command before it becomes a check | [`project-settings`](project-settings.rs) |
| See pictures, tables and pages of what a worker made | [`show-proof`](show-proof.rs) |
| Open the page of a result before I accept it | [`try-a-result`](try-a-result.rs). The case with Orchard's own page downloads its packages, so it is started by hand. |
| Connect the repository I mean, and test a result on my own computer | [`right-repository`](right-repository.rs) |
| Review what somebody else changed | [`review-a-pull-request`](review-a-pull-request.rs) |
| Link something outside, act on it with one tap, and let its news start an agent | [`act-on-an-artifact`](act-on-an-artifact.rs), with the example artifact type |
| Bring in an artifact type by its folder, update it and take it out again | [`bring-in-an-artifact-type`](bring-in-an-artifact-type.rs), with the example artifact type |
| Say what is different for you at an artifact type, everywhere or in one place: names, fixed words, who may trigger what | [`make-an-artifact-type-yours`](make-an-artifact-type-yours.rs), with [the tickets](ticket) of a made-up company |
| Ask for something outside whose outcome comes later, such as a merge by a bot, and hear how it went | [`hear-the-outcome`](hear-the-outcome.rs), with the example artifact type and a bot. [`let-a-bot-merge`](let-a-bot-merge.rs) shows it at the pull requests of the demo |
| Answer what somebody wrote outside, and only what is still there | [`name-an-entry`](name-an-entry.rs), with the example artifact type |
| Let something happen outside without a tap, because the owner allowed it beforehand | [`act-without-asking`](act-without-asking.rs), with the example artifact type |
| Link a pull request or a flag in a file, see its news and change it with a tap | [`artifact-types-that-come-along`](artifact-types-that-come-along.rs), with recorded answers of GitHub |
| See first what matters most to me, in my own order, with what each agent does right now | [`first-things-first`](first-things-first.rs) |
| Ask a conversation of mine what needs me, and let it write down a new task | [`connected-tool`](connected-tool.rs) |
| Say what I want, and have a project for it | [`begin-a-project`](begin-a-project.rs), with two taps at once, a crash in between, folders that are taken, and the demo |
| Ask an agent something without a project | [`start-a-thread`](start-a-thread.rs) |
| Keep my own way of working in a private folder | [`private-tools`](private-tools.rs) |
| Ask for changes, and have them made by the same agent, which still knows what it did | [`same-agent`](same-agent.rs) |
| Talk my idea through with an agent, have its design reviewed, and let another one build only the design that I approved | [`ask-then-design`](ask-then-design.rs), with a stop at each point where something is saved |
| Let one agent do the steps of a phase, each with its own yes | [`one-agent-per-phase`](one-agent-per-phase.rs) |
| Go back to the older Orchard after an upgrade | [`go-back`](go-back.rs) |
| Update an Orchard whose plugin still has an agent at work, and say when that agent has ended | [`left-by-a-plugin`](left-by-a-plugin.rs), with a run that the test makes into one of a plugin |
| Work on an account that is paid by use | [`paid-by-use`](paid-by-use.rs). With `-- --ignored` it takes the real Claude Code and Codex, in a network where every other address is a trap. That needs Linux, `claude`, `socat` and `codex`, and no account. |
| Keep Orchard running as a service on Linux | [`as-a-service`](as-a-service.rs), in units of your own systemd. Checks play it only on GitHub's computers, and by hand it takes `-- --ignored`. |

**With a real Host, and [a stand-in](host/mod.rs) for everything behind it:**

| User need | Journey |
|---|---|
| Sign in, and keep other pages and programs out | [`sign-in`](sign-in.rs) |
| Let a model work, ask and finish through MCP | [`worker-tools`](worker-tools.rs), with the real `orchard mcp` |

**In the store,** over two connections to one SQLite file, with restarts and cut writes. Everything around the store is a stand-in: the Host, the Lead, workers, git, checks and services.

| User need | Journey |
|---|---|
| Recover my approval after losing a reply | [`recover-approval`](recover-approval.rs) |
| Decide once, on exactly what I saw, while agents and a Lead work | [`answer-once`](answer-once.rs) |
| Let an agent design first, and let nobody build before I approved its design | [`approve-a-design`](approve-a-design.rs), with the data of an older Orchard |
| Say what to do about each finding of a review, and see what became of it | [`answer-a-review`](answer-a-review.rs), with the data of an older Orchard |
| Leave out a phase that this task does not need, and switch it on only by my approval | [`optional-phases`](optional-phases.rs) |
| Answer several questions of one agent, together or one after the other | [`several-questions`](several-questions.rs), with the data of an older Orchard |
| Repeat a worker's call without doing it twice | [`told-once`](told-once.rs) |
| Let one run at a time have a conversation, and only one that may go on with it | [`one-conversation`](one-conversation.rs) |
| Keep my work going when a worker dies | [`survive-handoff`](survive-handoff.rs) |
| Let an agent go on when something outside changes, and hear it once | [`follow-an-artifact`](follow-an-artifact.rs) |
| Let what is outside hear that a result is accepted, and propose the next step | [`hear-of-a-task`](hear-of-a-task.rs), and with programs in [`act-on-an-artifact`](act-on-an-artifact.rs) |
| Have something done outside once for what I saw, and never by itself where I have to look again | [`act-only-once`](act-only-once.rs), and with programs in [`act-without-asking`](act-without-asking.rs) |
| Know what became of something I only asked for, also after a crash or an upgrade, and ask again only where that is safe | [`ask-and-hear`](ask-and-hear.rs), and with programs in [`hear-the-outcome`](hear-the-outcome.rs) |
| Correct a project's checks while tasks are under way | [`change-checks`](change-checks.rs) |
| Hear once what a merge frees, also after a crash or an upgrade | [`wait-for-others`](wait-for-others.rs) |
| Accept the Lead's list of new tasks with one tap, without what I leave out, or nothing of it | [`accept-a-list`](accept-a-list.rs) |
| Let the Lead accept results, and stay the one who decides | [`who-accepts`](who-accepts.rs) for the setting, [`lead-accepts`](lead-accepts.rs) for each answer |
| Say no or change a right while somebody asks for a pull request | [`a-right-to-open`](a-right-to-open.rs) |
| Let a task have several changes, and keep what becomes of one away from the others | [`several-changes`](several-changes.rs), with a task from before |
| Hold the merge of one change, and know that nothing merges that nobody checked and reviewed | [`hold-a-merge`](hold-a-merge.rs) |
| End work for good, and only for what I saw | [`end-an-initiative`](end-an-initiative.rs) |
| Take up again what I had put aside, and start its agent myself | [`taken-up-again`](taken-up-again.rs), and with programs in [`act-on-an-artifact`](act-on-an-artifact.rs) |
| Pause a project, and let only chosen tasks go on | [`pause-a-project`](pause-a-project.rs) |
| Keep an action for a person, and choose what goes on once I end that | [`always-needs-a-person`](always-needs-a-person.rs), and [in a browser](../web/tests/host/needs-person.spec.ts) |
| Write to an agent at work, and change my words or take them back until it has them | [`change-your-words`](change-your-words.rs), and [in a browser](../web/tests/host/own-words.spec.ts) |
| Interrupt an agent at work, and have it go on once with my words first | [`interrupt-and-go-on`](interrupt-and-go-on.rs), with a Host that dies at each moment, and [`interrupt-an-agent`](interrupt-an-agent.rs) for each rule |
| Talk with an agent about something that is no task yet | [`talk-in-a-thread`](talk-in-a-thread.rs) |

**In a browser against the real Host,** at desktop and phone size: [the main path](../web/tests/host/main-path.spec.ts), [a thread](../web/tests/host/thread.spec.ts) and [a connection that breaks](../web/tests/host/harness.spec.ts), with `mise exec -- pnpm --dir web test:host`. They need Chrome, so they are not part of the full check.

The driver starts Orchard with [shorter limits](program/mod.rs) than an owner has. A test about one of them starts it with `REAL_LIMITS`.

A test starts a program of this workspace through [`own`](../crates/runner/tests/common/own_program.rs), because Cargo can replace the one in `target/debug` at any moment. Add a line here when a new journey can run.
