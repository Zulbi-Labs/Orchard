---
name: implement
description: "Use when building a requested behavior with settled scope or fixing a reproduced regression. Skip exploratory design and review-only requests."
---

Locate the accepted case and trace it from the user action to the code that owns the invariant. Reproduce a defect before fixing it when feasible. Preserve unrelated changes.

Aim for one coherent, independently verifiable behavior. Reduce scope by separating unrelated outcomes. Keep every layer needed for correctness, including migrations, failure handling, recovery and tests. Diff size is a review concern. It never justifies a second source of truth, a bypass or a weaker check.

For example, if retrying approval creates two runs, a disabled button improves feedback. The durable fix must also cover concurrent clients and a restart at the point where work is committed.

Prefer an existing boundary that can enforce the rule once. If it cannot, change it within scope or explain the specific dependency and propose a safe sequence. Avoid speculative layers and cleanup unrelated to the outcome.

Run the repository's relevant deterministic checks. Explain any remaining limitation and identify the exact build or diff tested. Preserve approved references. Escalate changes to product intent or authority through the project's decision path.

Give `verify` the exact candidate, failure fixture and accepted reference. After `verify` passes, hand off the candidate and acceptance cases to an independent `review` in a fresh context or worktree. Loop directly with that same reviewer thread until **Approve**, exercising judgment to accept or skip optional non-blocking comments. Treat three rounds as an escalation checkpoint: escalate to the orchestrator only if round three still blocks, you and the reviewer disagree on a blocker, or an authority or workflow gate applies. After auditing root cause, scope or reviewer noise, the orchestrator may authorize additional review rounds. If the change uncovers an unexplained failure, isolate it with `investigate` before expanding scope.
