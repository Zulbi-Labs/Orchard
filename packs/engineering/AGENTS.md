# Engineering pack

These are portable, uninstalled skills. Keep runtime instructions and provider preferences in private profiles.

## Choosing a method

Load the method that answers the current question. Use the handoffs in each skill only when the named condition arises and the work is in scope. A handoff carries the relevant evidence and next question. It neither launches an agent nor grants permission. If the other skill is absent, state the next question directly.

- Unclear outcome → brainstorm. Concrete interaction choice → design. Accepted behavior with dependencies → plan. Direct approved change → implement. Multiple agents or parallel tasks across an outcome → orchestrate.
- Many signals → triage. One unexplained failure → investigate. Reproducible acceptance → verify. Independent critique → review. Explicit request for multiple independent reviewers → council.
- Fixed comparison → benchmark. Iterative optimization with a budget → hillclimb. Preserve behavior while restructuring → refactor.
- Decide exposure → rollout. Find what can go, or prove that an old path can → cleanup.

Review findings stay in the task until publication is authorized. Model assignments, account routes and review budgets belong in private profiles. See [practice sources and pack trial](practice.md) when changing these rules.

## Asking for help

If an unanswered question changes the outcome, recheck the current evidence and use [request_help](../../contracts/request-help/README.md) when available. Otherwise give the same brief in text. Include the goal, what changed, the exact ask, safe default and independent work that can continue. Preserve the request when escalating. Avoid separate worker and Lead copies of one decision.

## Improving the pack

Use the [council workflow](workflows/council.md) for requested multi-review work. At handoff or close, actively check for avoidable rework, a near miss or a useful workaround. [Submit feedback](../../contracts/submit-feedback/README.md) with evidence when available, or leave a local note for the [retrospective](workflows/retrospective.md). Skip empty reports.

## Authoring and evaluation

- Put the user's likely request, desired outcome and nearest exclusion in the standard description field. Start with “Use when”. Keep each method self-contained.
- List every skill and workflow folder in [pack.json](pack.json). A folder under workflows is a [recipe Orchard can load](../../contracts/pack/README.md). The Markdown files beside them are manual guides. Raise a workflow's version when its text changes.
- Keep the folder and skill name identical. Add one positive prompt and one near miss to [routing.json](routing.json). The local check verifies metadata and case coverage.
- In skill instructions, reserve backticked lowercase names with optional hyphens for handoffs to other skills. Use plain text for ordinary words. Keep relative Markdown links inside the installed archive. The pack check resolves both after renaming review.
- To test actual selection, load this pack in an isolated profile without conflicting names. Give each prompt separately without naming its expected skill. Record chosen skills and false activations by harness and version. A near miss may choose a different skill or none.
- For behavior tests, judge outcomes. Give an implementation agent a task with a tempting fix that leaves out a layer, and test its result against the [two-client journey](../../journeys/recover-approval.rs). Give a reviewer a green screenshot and a failing replay. Neither should sacrifice correctness.
- Agents can suggest improvements. Skills never confer permission to delegate, spend, publish or manipulate live systems. Use only providers allowed by the user's instructions and local policy.
