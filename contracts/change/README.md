# The changes that a design names

A task can have several changes, each with a pull request of its own. The design names each with a block, in the order in which they are built. Orchard reads the blocks without a model, and approving the design approves that list. A design without such a block has one change, as most have. [Decision 024](../../docs/decisions/024-several-changes.md) has the reasons.

````markdown
```change
name: alarms-in-the-data
title: Keep the alarms in the data
stands on: nothing
```

```change
name: alarms-on-the-page
title: Show the alarms on the page
stands on: alarms-in-the-data
```
````

| Line | What it says |
|---|---|
| `name` | By this name another version of the design finds the change again, so it stays the same. Small letters, digits and single hyphens, 40 characters at most, and a letter first. Not `nothing`. |
| `title` | What the owner reads, 120 characters at most |
| `stands on` | The name of a change above it whose work it needs, or `nothing` if it begins on the project's branch. It begins once that one is accepted, and is merged after it |

- **All three lines have to be there,** each once, and nothing else. The same name twice is refused, and so is a name that no change above has. A line that only looks like the beginning of such a block is refused too, so nobody approves a list that Orchard did not read.
- **12 changes at most.** What needs more is several tasks.
- **Another version of the design** keeps each change whose name it still has, with what was built for it. A name that is gone takes its change out: nobody works on it any more, and an open pull request of it stays open. What is merged stays, whatever the design says. A task from before goes on as the first change that a new version names.
- **A design that names none** is refused if the task has several, because nobody could say which of them the work is for.

[cases.json](cases.json) has designs with what Orchard understands, and designs that it refuses, with why.

## A change behind an existing flag

Link the flag and the place where the change runs to the task. Confirm both links. In the design, write

```behind
change: alarms-on-the-page
flag: menu
variant: new
runs in: production
```

Use each artifact’s external ID or address. Omit `change` for a single change and `variant` if the flag has none. A change has at most one such block. A new design can replace it. An earlier approval keeps what it had.

The artifact type can report a sentence in the text field `audience` and whether the flag is off for everyone in the yes-or-no field `off_for_everyone`. For example, “Staff, and 5% in Europe”. For a named variant, report its name in `variant`. The artifact’s version must change whenever the targeting rules change. A type with only `share` still reports a percentage. Schedules keep their own steps.

When a share belongs to one variant, the artifact type may supply the complete list in the text field `variant_shares`. Its JSON object maps each variant other than plain off to a percentage or `null` if unknown. For example, `{"classic":0,"new":100}`. Orchard uses the named variant. Without a name it can use the only variant, or say why it cannot tell. A single labelled share by itself does not prove that there is only one variant. If a rule can fall back to the variant in `default_variant`, zero weight in the rule still leaves the share unknown. Report `null` for that share, including in the field used by the schedule.

Going on without the last steps uses the approved design. If approving another design finishes the change, the approval shows the proposed flag and its audience. Both taps read the flag again before finishing.

The owner sees who could receive this change once it runs there. If Orchard cannot tell, it says so. The owner can accept, wait or propose a separate flag in another design. This declaration grants no permission to move the flag, deploy or merge.
