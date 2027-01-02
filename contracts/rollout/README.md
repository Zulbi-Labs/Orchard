# The schedule of a flag in a design

A design that puts something behind a flag names the flag with a block. Orchard reads it without a model, says in its own sentence what it understood, and after the owner's yes it moves the flag by exactly these steps. [Decision 020](../../docs/decisions/020-rollout.md) says when it moves and when it stands still.

````markdown
```rollout
flag: /home/kim/shop/flags.json#menu
with: variant = new
needs: this change
runs in: https://github.com/cafe/shop/deployments/production
steps: 10% for 24 hours, 50% for 2 days, 100% for 1 day
watch: /home/kim/shop/errors.jsonl, good up to 0.1, off from 0.2, at least 500
if a number turns bad: turn it off
off is enough: yes
clean up: 14 days after everyone has it
```
````

| Line | What it says |
|---|---|
| `flag` | The flag, by the text with which it is [linked](../artifact/README.md#the-program) to the task. Its artifact type has [`share`](../artifact/README.md#a-share-of-the-people). |
| `with` | Optional, once for each thing that the artifact type has to know besides the share, by the name of the input: `variant = new` |
| `needs` | Use `this change` for a single change. Otherwise name changes of this design, separated by commas, such as `alarms-in-the-data, alarms-on-the-page`. Each change they stand on must run too. The approval lists them all. |
| `runs in` | Where they have to run: the text of an artifact whose artifact type [can tell what it contains](../artifact/README.md#whether-it-contains-a-change). Or `ask me`, then the owner is asked once. |
| `steps` | 1 to 10, from 0.01% to 100%, each with a higher share than the one before, and how long it lasts at least: 1 hour to 60 days. The last one lasts too, and after it the rollout is done. |
| `watch` | Once for each number, 5 at most: the text of an artifact whose artifact type [measures](../artifact/README.md#a-number-over-a-time), what is good, what turns the flag off, and how much has to be measured in each step. Or once `ask me`, then the owner is asked after each step. |
| `logs` | Optional: the text of an artifact whose artifact type [has logs](../artifact/README.md#a-log-of-a-time), how often an agent may start to read it over all steps, and how long nobody may know what it says until the owner is asked, 1 hour to 7 days: `/work/shop/shop.log, at most 6 reads, ask me after 2 hours`. The agent reads before each step after the first. It can only hold the flag back. **The line never says which agent.** The owner chooses that when they approve. |
| `if a number turns bad` | Always `turn it off`. The line is there so that the owner reads it. |
| `off is enough` | `yes`, or `no, because …` with what else has to happen, such as rows that somebody has to write back. The page shows that beside the tap that turns it off, and after it is off. |
| `clean up` | `14 days after everyone has it`, 1 to 365, or `stays, because …` for a flag that is there for good. The first needs a last step of 100%. |

- **A number has two limits.** `good up to 0.1, off from 0.2` is for one where more is worse, and `good from 99.5, off below 99` for one where less is worse. Between them the step does not count as good and nothing is turned off: its time begins again.
- **Every line but `with` and `logs` has to be there.** A block that leaves one out, has one that Orchard does not know, or does not end cannot be approved. A line that only looks like the beginning of such a block cannot either, so nobody approves a schedule that is none.
- **The flag, the place, each number and the log are linked to the task,** and the owner has confirmed each link, before the approval gives the right. A design can only name them, because its text comes from an agent.
- A design with two flags has two blocks. The same flag twice is refused.

## The end of a flag

`clean up: 14 days after everyone has it` says how the task ends. Without it, a flag that everyone has would stay in the code for ever.

| | What has to be so before |
|---|---|
| **Out of the code** | Everyone had the flag for all of these days, and has it now. No agent works on the task, and no newer design waits for a yes. Then the owner lets an agent take it out: a change like any other, with its checks, its review and the owner's yes. |
| **Live** | That change is merged, and it runs in every place of the task whose artifact type [can tell what it contains](../artifact/README.md#whether-it-contains-a-change). A place that cannot tell holds it, also one that only an agent linked. Without a place that the owner confirmed, the owner says it once for this change. |
| **Delete the flag** | All of that. Orchard opened the flag itself and knows that it did, its artifact type [has a way to delete one](../artifact/README.md#deleting-one-for-good), and where that artifact type says how often the flag is `reads`, that is 0. No other task has the flag in code that can still ask for it, or is linked to the flag without an approved schedule, whoever linked it. Each time the owner taps for exactly this flag. |

A task with such a flag is done when the flag is gone, or when the owner keeps it with a reason. With `stays, because …` it is done once everyone has it. [Decision 020](../../docs/decisions/020-rollout.md#the-end-of-a-flag) says what holds it up.

[cases.json](cases.json) has blocks that Orchard reads, with what it understands, and blocks that it refuses, with why.
