---
name: orchestrate
description: "Use when coordinating multiple agents or parallel tasks across a larger outcome, managing cross-change ordering and handling escalations. Skip solo implementation of one change and single-issue planning."
---

Verify authorized delegation and partition work by independent write scopes and behavior boundaries before launching parallel tasks. If dependencies, phases or recovery paths are still unclear, settle them with `plan` first.

Delegate complete outcomes rather than micromanaged step-by-step checklists. Give each builder the accepted behavior, non-goals, boundaries and relevant evidence, and route execution through `implement` so each change cascades from `implement` through `verify` into an independent `review`, using three rounds as an escalation checkpoint.

Split or stack changes only along natural behavior boundaries to aid review. Never shrink a diff at the expense of correctness, shared invariants or tests. Keep large mechanical changes in one change.

Stay out of normal builder and reviewer loops. Intervene only when:

- a review reaches the round-three escalation checkpoint or the builder and reviewer disagree on a blocking defect: audit the loop for root cause, scope or reviewer noise, then redirect or authorize additional rounds,
- changes share ownership, depend on cross-PR ordering or conflict at integration,
- an authority, release or workflow gate requires a decision, or
- the owner needs a concise milestone summary or product decision.

When escalating to the owner, use `request_help` when available or give a brief in text with the conflict, options, recommendation, safe default and independent work that can continue. Keep milestone updates short and factual. Orchestrating never grants permission to publish, merge, expand a grant or waive a failed check.
