---
name: review
description: "Use when asked for a code review, independent critique, risk assessment or counterexample to a claimed fix. Use council only for an explicit multi-review request."
---

Before reading the author's explanation, derive a counterexample from the accepted behavior. Prefer fresh context. Disclose a self-review.

Complete a full single-pass audit of the entire change before reporting. Follow the changed path across real boundaries and try the worst missed case. Look for duplicate state, weakened assertions, moved failures and obsolete paths. An intended compatibility window is no duplication. Report all blocking defects together rather than stopping after the first few.

Give each finding its location, consequence for the user, reproduction or reasoning, and settling check. Separate blocking defects from optional recommendations, nits, open questions and taste. A passing script proves only what it exercised. If nothing blocks, say what you tested and what remains uncertain.

Name the revision and return one recommendation:

- **Request changes** for one or more demonstrated blocking defects. If a retest cannot run, also mark that check **Blocked** and keep the original failure. Never return **Request changes** for taste, polish or open questions.
- **Blocked** if required proof is missing. Name the check for `verify`.
- **Approve** when required proof is complete and zero blocking defects remain. Include any non-blocking recommendations or nits as optional comments the author may accept or skip.

On re-checks, reuse the same reviewer thread to verify only the fixes and any regressions they introduce rather than re-auditing unchanged code from scratch. Treat three rounds as an escalation checkpoint: if blocking defects or disagreements remain after round three, pause and escalate to the orchestrator to audit the loop (root cause, scope or reviewer noise) before authorizing any further rounds.

A recommendation never submits a review or changes a gate.
