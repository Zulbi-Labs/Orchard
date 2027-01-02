# What an agent needs first

Run from the repository root after the Host tests have built. The first run also downloads the tokenizer and its vocabulary.

```sh
mise exec -- uv run --no-project --with tiktoken==0.12.0 contracts/worker-tools/measure.py
```

The script gets Orchard's prompts, MCP instructions and complete listed tools from the Host. It starts a temporary Host with stand-ins for Small change → Implement, a Lead with one owner request and a thread without files. It includes the first brief and message replies. Paths, timestamps and the base commit have fixed labels. A different design, history, selected skills or command inventory changes the cost. Runner and provider wrappers are outside this comparison. A client that defers tools can pay less up front.

“Before calls” counts the prompt, server instructions and full tool list. Totals also include the two opening replies. Words include JSON names and numbers. Tokens use o200k_base and compact tool JSON including metadata. Repeats count words covered by a run of eight matching words in an earlier component, ignoring case and punctuation. They miss paraphrases and repeats inside a component. Required counts sum each object's own required fields even under optional parents. Fields count each named input path once per tool, including containers.

The prompt and server both say to read the brief and take messages. Workers and Leads also get the recovery rule in the tool, skill and message reply because a summary can lose the original. The old worker message tool explained Lead replies, and the worker skill carried seven commands specific to building Orchard. Those now live with their intended readers. The tool list remains the largest component for each role.

## Where calls go wrong

The last rows count worked examples with one page per read, no interrupts and one item of proof. They count the fields actually written in those examples. Together the three worker paths use 8 tools and 24 distinct input paths. The Lead example uses 6 tools and 16 paths. A thread uses all 4 tools and 3 paths. These examples do not measure production usage or imply that other fields can go away.

- **Build.** Save before evidence, then check messages. If nothing changed, attach proof and finish. Saving again just to acknowledge a new message can make the evidence stale. Pass its ID to finish_phase when handled. A normal implementation sends summary and gaps, even when gaps is empty. `findings` belongs only to a review. If the brief has `findings`, the owner sent them: answer each in `answered`.
- **Ask.** A decision needs the publication in the brief even when its revision differs. At publication 3 and revision 2 send `"subjectRevision":"publication-3"` and say “r2” to the owner. Finish independent work first. A question ends the run even with blocking false.
- **Wait.** Orchard's own checks arrive after a save. For linked pull request checks use read_artifact with look true. If still pending, use the returned reading and event names, including checks_failed and checks_passed_some_skipped. Waiting only for checks_passed can miss both. A linked item can have an older cached reading. A separate fresh read matters. The [recorded GitHub case](../../journeys/artifact-types-that-come-along.rs) exercises a failure.
- **Propose.** The Lead needs both the owner's message number and current workflow IDs. A CSV writer, button and shortcut can all be drafted in one call. An independent task needs `"waits": []`. Each dependent task uses onNew with the other task's key and a reason. Use on for an existing ID. Copy `threadId` into `thread` only for work from a handed-over conversation. Resend every dependency when replacing a list. [The journey](../../journeys/what-is-told.rs) checks both waits before any task exists.
- **Reply.** Conversation numbers belong in answers. News and conversation numbers do not belong in handled. Finish saves notes too, so a Lead needs a separate checkpoint only when work remains.

## Priorities

| Rank | Change | Gain and risk |
|---|---|---|
| 1 | Keep Orchard's own checks in its repository and shorten the worker and Lead skills | Removes repository-specific commands from unrelated tasks. Workers here must read the linked checks. Keep the parity test against the owner's table. |
| 2 | Describe only the relevant role and show how to end or wait | Avoids naming unavailable tools and sending the wrong IDs. Preserve reminders about summaries, untrusted input and irreversible calls. |
| 3 | Return missing fields together and explain wait targets | A decision missing all three extras can be repaired in one retry instead of three. Independent validation failures can still take more calls. |
| 4 | Default the first result part only | Saves one field on a first read. Require explicit waits even on replacement so that forgetting a dependency list cannot present a task as independent. Keep design acceptance, approvals and result gaps explicit. |
| 5 | Defer combining the two startup reads | Could save one call. A brief is repeatable while taking messages leases deliveries. Combining them would need replay and pagination design. |

[Anthropic](https://www.anthropic.com/research/writing-tools-for-agents) recommends evaluating actual tasks and returning actionable errors. [OpenAI](https://developers.openai.com/api/docs/guides/function-calling) recommends using code for known arguments. [GitHub MCP](https://github.com/github/github-mcp-server#tool-configuration) narrows the active catalog by toolset. Orchard already selects by role, so narrow the fields too. The [filesystem server](https://github.com/modelcontextprotocol/servers/tree/main/src/filesystem) batches independent file reads. A single proposal already groups related writes atomically.
