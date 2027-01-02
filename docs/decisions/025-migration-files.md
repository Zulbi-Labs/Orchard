# 025 · Can two data changes land independently?

**Assessment for [#779](https://github.com/Zulbi-Labs/Orchard/issues/779). Keep [the shared number](005-join.md) for the next pair.** Separate files let authors write SQL independently. They still need to agree on one order before final review. Both proposals starting at 117 received 118. In either arrival order the second review was stale. Accepting both as 118 would let a Host with the first change skip the [pre-upgrade copy](../../crates/host/src/orchard/before_upgrade.rs) for the second.

## What ran

Run `mise exec -- cargo test --locked -p orchard-store --test migration-files`. The [test](../../crates/store/tests/migration-files.rs) uses temporary SQLite files and the real Store as its baseline (117 in this trial). Only the test adds numbers above it. It records the exact SQL, name, prerequisite and number of each step. No old migration was reconstructed.

- [Labels](../../crates/store/tests/migrations/labels.sql) and [colors](../../crates/store/tests/migrations/colors.sql) each create and populate a table. [Find label](../../crates/store/tests/migrations/find-label.sql) builds an index on labels. It waits for labels even if colors has landed. All three legal orders worked, including labels, index, colors.
- Each order has four builds, from the baseline through all three changes. Across the three orders, 30 fresh setups led to 18 forward upgrades (including jumps) and 12 unchanged reopens. Each upgrade made a readable copy with the old rows, objects, history and number. Restoring each copy to another path and reopening with the previous sequence worked. Fresh setup and unchanged opens made no copy.
- Four checked-in databases, 41 through 44, went through the released upgrade before the new steps. Their task IDs survived. Each copy retained its original number and task IDs. These are the historical snapshots in the repository. The exhaustive matrix starts at the current Store.
- A blocked copy stopped the upgrade. A uniqueness failure and a child process exiting after index creation, before recording it, each undid the preceding colors step too. The copy and original still opened at labels alone. Retrying the complete upgrade succeeded.
- The released Store refused newer data. The trial also refused a shorter build, a different order ending at the same number and a longer build on that fork. Removing a middle row or the whole history, changing a number, name, prerequisite or SQL, and lowering the database number to or below the baseline all failed. A maximum alone misses an edited middle step.

Separately, four [Host recovery cases](../../journeys/go-back.rs) passed on the unchanged baseline. They covered termination during upgrade and copy retention, a blocked copy, restoring the version 44 snapshot and upgrading and restoring each of 113 through 116. These ran against existing Host behavior.

## How to use the result

For the next theme, write the two changes independently. Record any prerequisite by name. Let the first take the next production number with its description. Once accepted, give the second the next free number on that history **before** its final check and review. Exercise both the intermediate and combined upgrades and the return to each predecessor. Keep the old names readable for [#230](https://github.com/Zulbi-Labs/Orchard/issues/230) as agreed there. Changing the public vocabulary alone needs no table rename or data number.

The test's queue function only reads the reviewed sequence. It requires the entire accepted prefix and exactly one next step. Gaps, duplicate numbers or names, missing prerequisites and a changed predecessor fail, even with the same last number. Reassign on the author's branch and repeat verification and review. The live [queue](../../scripts/merge.mjs) and [SQL check](../../scripts/data-number.mjs) are unchanged.

Adoption needs a separate decision. The experiment assumes one offline writer and trusted transaction-safe SQL. It stores full SQL for comparison, so even a whitespace edit invalidates history. The legacy upgrade commits separately. Production would need to bind the reviewed files to each real queue join, preserve one atomic upgrade through the transition and retain repairs for older databases. The trial uses [Store's SQLite copy](../../crates/store/src/copy.rs) only. The Host also restores related files and revokes permissions. Keep its [go-back journeys](../../journeys/go-back.rs) and prove those paths with any replacement before switching.
