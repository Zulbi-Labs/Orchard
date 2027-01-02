# What a run can send

The input of each tool that `orchard mcp` offers and that has no contract of its own. The [Host](../../crates/host/src/tools.rs) adds the descriptions, offers a run only the tools of its role and checks every call against the schema here before anything happens.

| Tool | Role | Ends the run |
|---|---|---|
| `get_brief`, with a [part](read_part.schema.json) | every | no |
| `take_messages`, with a [part](read_part.schema.json) | all but whoever reads logs | no |
| [save_progress](save_progress.schema.json) | worker, designer, Lead | no |
| [attach_evidence](attach_evidence.schema.json) | worker | no |
| [request_help](../request-help/README.md) | worker, designer | yes |
| [finish_phase](finish_phase.schema.json) | worker, designer | yes |
| [write_design](write_design.schema.json) | designer | no |
| [read_artifact](read_artifact.schema.json) | worker, designer, Lead | no |
| [link_artifact](link_artifact.schema.json) | both | no |
| [propose_action](propose_action.schema.json) | both | no |
| [create_artifact](create_artifact.schema.json) | both | no |
| [wait_for](wait_for.schema.json) | worker | yes |
| `read_plan`, with a [part](read_part.schema.json) | Lead | no |
| [answer_question](answer_question.schema.json) | Lead | no |
| [pass_up](pass_up.schema.json) | Lead | no |
| [propose_tasks](../proposal/README.md) | Lead | no |
| [read_result](read_result.schema.json) | Lead | no |
| [answer_result](answer_result.schema.json) | Lead | no |
| [reply_to_owner](reply_to_owner.schema.json) | Lead, [thread](../../docs/decisions/017-threads.md) | no |
| [finish](finish.schema.json) | Lead, thread | yes |
| [submit_feedback](../submit-feedback/README.md) | worker, designer, Lead | no |
| [answer_logs](answer_logs.schema.json) | whoever [reads the logs](../../docs/decisions/020-rollout.md#an-agent-reads-the-logs) of a flag | yes |

- **A designer has only the tools that name it.** It works before the owner approved anything, see [022](../../docs/decisions/022-design-phase.md). Whoever reviews its design has the same ones without `write_design`. A new tool is refused there until somebody adds it, so never add one that reaches anybody outside of Orchard.
- No field names a sender, a recipient, a phase or a kind of authority. The Host takes those from the run's token.
- The schema that an agent sees is simpler than the contract, because model providers refuse references and conditions. The tool's description names the conditions, and the Host applies all of them. The [checker](../../crates/host/src/schema.rs) refuses a schema with a keyword that it does not know.
- The listing omits `task` for a worker linking its own artifact and requires it for a Lead. Only workers see `onlyThisPhase`. Threads have no message IDs to mark in `finish`. The Host still reads the original fields.
- `read_plan` never says who is signed in.

[Measure what each role sees](field-notes.md), including the first two replies.

## What evidence shows

`attach_evidence` takes one file of the worker's folder, and for a picture the one from `before`. The Host reads it once and keeps the bytes with that save, so a file that changes later changes nothing.

- **A file counts only as what it holds.** The end of its name says a type, and the content has to be of that type. An SVG is refused, because it is active content. A page is shown only in the [closed frame of a panel](../artifact/README.md#the-panel), and only after a tap. The frame has no network, except that in Safari a page made for it [can still send what it holds](../artifact/README.md#the-panel). A worker may have no network of its own, so the page says that beside the button.
- **No link is followed,** no hard link either, and nothing outside of the folder or in `.git` is read.
- **`.orchard-proof/` is never saved.** A picture in a save would change the commit that it is a picture of, and all evidence would be outdated.
- A picture has at most 10 MB, 40 million pixels and 20,000 on a side, a video 30 MB, a page 5 MB, a text 1 MB. A save has at most 50 pieces of evidence, and all files of a run together 200 MB, with those of a save that it took over. Orchard never deletes them, and takes none when 2 GB or less would stay free on the disk. A chart has at most 2,000 rows.
- [tables.json](tables.json) has cases of how a CSV is read. The Host and the page both follow them.
- What `howToTry` of `finish_phase` says runs nothing. The owner takes it over in the project's settings, see [015](../../docs/decisions/015-try-it.md).

## Things outside

When several artifact types recognise the same address, give `link_artifact` the name in `artifactType` (formerly `kind`). The answer and the list in the brief give the title in `artifactType`.

`read_artifact` and `link_artifact` answer with the same: the number of the reading, its age, `facts`, the events and actions of its [artifact type](../artifact/README.md), and `saidByOthers`. Only a [closed field](../artifact/README.md#fields) is a fact. For an artifact type that can tell it, `contains` says [whether it has what a task merged](../artifact/README.md#whether-it-contains-a-change): `yes`, `no` or `cannot_tell`, which is no yes. The title, other fields, entries and the program's reason for a look that failed stand in `saidByOthers`, because anybody who can write there wrote them. The brief has the title there too. The answer has at most about 12,000 bytes of entries, and says how many it left out. A run reads only what is linked to its own task, and a Lead what is linked to a task of its project. An artifact type that the owner did not agree to is refused, and nothing of it runs.

What changed there comes with `take_messages` in `artifacts`. Each has an ID for `handled`, as a message does. `was` and `is` are the values of a closed field. The title, the values of any other field and the entry stand in `othersWrote`. With `doneHere` no stranger did it: it names the action through Orchard that it came of, and who let that happen.

`propose_action` leaves a [draft](../artifact/README.md#who-may-trigger-it) for the owner. If a rule of theirs lets this agent do it, Orchard looks once more and does it at once, and the answer says how it went. `programSaid` in it can be words of others. A proposal is refused unless `reading` is the present one, so nobody proposes something for a state that they did not see. It is also refused if an input [has to name an entry](../artifact/README.md#an-input-that-names-an-entry) and does not. The same proposal twice is one, and at most ten wait at an artifact. `earlier` in the answer of `read_artifact` says how each stands, and never what the program said about it, because those can be words of others.

`create_artifact` [asks for a pull request](../artifact/README.md#an-agent-asks-for-one) with the work of the task, or of the [one change](../change/README.md) that the step builds. A worker calls it before `finish_phase`. It opens nothing, also if the owner gave the right for it: that counts only once they accepted all of that work.

**`asked` is no `did`.** Some actions only [ask for something](../artifact/README.md#an-action-whose-outcome-comes-later), such as a comment that makes a bot merge. Their state is `asked`, in the answer of `propose_action` and in `earlier`, and `request` beside it says what became of it: `asked`, `running`, `happened`, `failed` or `no_answer`. Orchard follows it itself and tries it again if the owner's rule says so, so an agent never asks twice. It can wait for the news `request.happened`, `request.failed` and `request.no_answer`. Their `request` says what failed and why, and the link to the job stands in `othersWrote`.

`wait_for` saves and ends the run. It is refused before the brief and the messages were read whole, for an artifact whose news does not come to the phase, and for a `reading` that does not exist. Nothing is saved then, and the run goes on.

## The word of a review

Rules of the [Host](../../crates/core/src/review.rs) that no schema can see, about a phase that is a [review](../../docs/decisions/012-who-decides.md#the-word-of-a-review). Whatever does not fit proposes nothing, and the run goes on.

- `finish_phase` needs `review` there, and is refused it in every other phase. `clear` goes only with empty `gaps`, and `findings` needs a finding or a gap.
- `scope` says whether the change stayed inside the approved design, and only the review of a change can have it. `outside` goes only with a part in the list `outside`, and `inside` with none. Without `scope` [the owner decides](../../docs/decisions/012-who-decides.md#whether-the-change-stayed-inside-the-design), and nothing is refused.
- Every review puts what it found into `findings`, and into `gaps` only what it could not check. A finding that weighs more than `small` counts like a gap. Its place has to be in the reviewed commit, and in a file above 2 MB no line can be named.
- `answered` of `write_design` names a finding by the `id` of its review and its `number` there, both from `designSoFar`. Anything else is refused, and nothing is saved.
- `answered` of `finish_phase` does the same for a change, with the `id` and the `number` from `findings` in the brief. Only findings that the owner sent to this phase can be named. The agent's word closes a finding on the page and is no review of the new commit.

## The Lead and a result

If the owner [lets the Lead accept results](../../docs/decisions/012-who-decides.md) of a phase, `take_messages` names each new one in `results`. The Lead reads every part with `read_result` and then answers once with `answer_result`. Omit `part` for the first part.

- **A yes is refused until this run was given every part.** Agent tools cut a long answer without a word, so no part has more than 20,000 bytes. What the worker says of its own work comes last, under names that say so.
- A change with more than 60,000 bytes, a file that is not text, and a change that Orchard cannot read go to the owner.
- `steered` says that somebody also wrote to the agent, or that Orchard cannot tell. Only a run from before version 76 through a plugin can have that.
- A yes counts only if everything that would send the result to the owner is still quiet in the step that stores it. Otherwise nothing is accepted, and the answer says `with: owner` and why. A yes stands. There is no word for accepting despite a check, and none for "no".
- If the worker should change something, the Lead says `leave_to_owner` with `repair`. The owner finds that text in the field of "Send back" and can change it. Nothing reaches a worker without their tap.

## A long answer

Codex and Claude Code are [told to take 500,000 bytes whole](../../crates/runner/README.md#long-answers-from-orchard). For every other tool, and for anything longer, `get_brief`, `take_messages` and `read_plan` come in parts of less than 20,000 bytes. The agent calls without `part` first, and each part names the call that brings the next.

- **All parts belong to one text.** If the brief changed since part 1, the agent is told to begin again. Messages and plan stay as they were at part 1.
- **Nothing ends without the brief, nor before the last part was handed out.** `finish_phase` and `finish` are refused until then, as is a `clear` of `answer_logs`, and no message can be marked as handled or answered. An agent can still ask for help.
- Orchard keeps in memory what was read, so after a restart the agent begins again. That a part was handed out does not prove that a model read it.

## The brief again

An agent tool can replace a long conversation by a summary. The design, the skills and even the prompt can be gone then, and nothing tells Orchard. So the Host ends each answer of `take_messages` and `save_progress` with this sentence, also a repeated one:

> If the exact text of your brief is gone, for example after a summary of this conversation, call get_brief again before you go on.

`get_brief` can be called as often as needed. Within one run it gives the same design, skills and earlier results.

**[An agent that goes on](../../docs/decisions/003-dispatch.md#the-same-agent-goes-on) in its own conversation gets only what is new at first,** if it is certain that the rest arrived there: the owner's order, its last save, its answers, what the checks said and the earlier results. `goesOn` says so. If it calls `get_brief` again, it gets everything from then on. In the next step of its phase it also gets what is new there, and `yours` marks the results that it handed in itself. If the design names [several changes](../change/README.md), `change` says which one the step builds, and what the others are. An agent that takes over from another one in the middle of a phase finds in `toldBefore` what the owner and the Lead said in the steps before.

**A later step hears what was decided in an earlier one.** Beside each earlier result, `told` has the owner's answers and notes that its agents got, with the approval that they are about. It has none from before the present approval and none about work that was undone. That is information, and a permission given there was for that step. What the Lead answered is [left out](../../docs/decisions/003-dispatch.md#the-same-agent-goes-on), unless the owner corrected it: then the owner's answer stands there.
