# 023 · Holding one merge

An owner can [hold a change](../proposals/many-changes.md#the-way-of-one-change) in Orchard. A label on the pull request can also hold it. While either holds, or nobody can tell, every merge waits. This includes a queue request, a retry and a comment that tells a bot to merge. An immediate merge tap is refused with the reason and discarded.

## Which change

- The owner's hold stays on the card where they set it, across commits and changes of address. It counts on every card at the same address now. A previous address creates no link between two changes.
- When the owner deletes a project, only an active hold survives. Orchard keeps who set it and when, and hashes of the card identity and current address so the owner can still remove it. No list of commits is kept.
- A label counts on a card that Orchard still reads. A failure to read it leaves a known hold in place. An entry that is gone, unlinked or only in dropped or archived work no longer supplies a reading. The pull request program recognizes the owner's label words for that repository.
- A hold can be set from an old page. Taking it away names the hold on screen so that a newer hold stays in place.

## After the last hold

A complete reading that began after the release must establish the newest commit and its checks and reviews. A fresh reading can itself establish that a label went away. A merge tap from before the hold cannot be used again. The hold gives no right and ends no approval after a draft.

If an existing rule covers the change, it can now merge by itself. When the owner removes a hold, the page says so before the tap. A draft approval still has to cover that commit and those terms. Without permission the owner decides as usual.

## What a merge needs that nobody taps for

The conditions of a rule are the owner's. These come on top, and no rule can leave them out:

| It needs | It stands at its source | Or in Orchard |
|---|---|---|
| Nobody against it | No reviewer whose wish for changes still counts | No review of these files that found something, unless the owner accepted them all the same, and nothing that was sent back |
| Checked | All checks ended for exactly this commit, and none failed | Only if the source has no check at all: every check of the project passed on these files |
| Reviewed | Somebody who may write there approved exactly this commit | Every review that the workflow asks for found nothing in these files. If it asks for none, the owner accepted them |

- **For a change that Orchard sent, the current result must be accepted in Orchard.** The owner, Lead or checks can accept it where allowed. A rule or bot needs the exact sending and accepted result when it reserves a merge and again before it goes out. A replacement ends that reservation even when the commit stays the same. An approval at the source can satisfy review only. A pull request linked by hand alone still follows its own rule.
- **Taking a result back bars its commit from automatic merging.** Reopening accepted work or sending it back does this. A new run that replaces an undecided result after a note or a failed check leaves the decision to the workflow. A push in progress gives the old commit no right. Until Orchard knows whether the new commit reached GitHub, that one waits too. The next commit needs its own checks and reviews. If the task uses the very same commit again, only the owner's own new acceptance counts. The owner can still merge it with a tap when nothing holds it. A request already with GitHub can still go through and the card says so.
- **Every review counts, not the newest one.** While one that the workflow asks for has not ended with "clear" on exactly this commit, nothing merges it by itself, also with an approval at GitHub. A step that is off or was left out asks for nothing. If the owner accepted a review that found something, the merge waits for their tap.
- **What an agent says about its own work counts for nothing,** and neither does acceptance by the Lead or by the checks.
- An artifact type that says nothing about merges gets no merge by itself, except with both from Orchard.
- The owner's immediate merge tap needs none of this but the hold. They see what is missing before they tap.

The rule is in [core](../../crates/core/src/merging.rs) and what it is asked about in the [store](../../crates/store/src/holds.rs).

## When Orchard checks

A complete reading can report a hold even if the rest of the batch fails or another look follows for parts. An answer rejected as older changes nothing. The store checks the final action and input in the transaction that starts it and once more before sending. A rollout refuses merges.

A draft can change results without changing files. Each sending keeps the results it named, in the same write that changes them. When the owner accepts the same files again without sending, that acceptance goes in the history of just the pull request and commit that already have those files. An older draft has no such record. If its files were taken back and Orchard cannot tell which commit that was, it waits for the owner's new acceptance and says why. A change linked from outside has no such result to check.

A pending merge reserves its place until the last permission. A hold, a stop or a failed last check cancels the reservation in the same write that restores any previous retry. Only the program's own refusal can spend a try before permission. The operation that saw a label keeps its words. Other cards say only that a hold stopped them. Those words never decide what can happen. The cancelled request spends no try. A program that breaks before permission leaves its reason even if it never asked. To keep a broken program from starting over and over, a rule waits five minutes, then fifteen. After three failures for the same action and commit the owner gets one question and can try again. A hold, a pause and stopping Orchard do not count as failures. When an unconfirmed link alone makes a rule ask, a replacement question lasts only as long as the link too. An explicit decline still counts.

The pull request program reads the labels and commit itself just before sending. Orchard can miss a label that comes and goes between readings, or a change after that last look. A hold cannot recall a request already with a bot or a queue. The page shows where to stop one that Orchard knows about.

## One reviewed change

“Accept and merge #42” lets Orchard accept this result if needed, make the draft ready if needed and send one merge when allowed. A hold pauses this confirmation. Releasing the hold gives no permission and a new reading must still allow the next step.

A person can want one change merged without wanting a rule to act on this or any later work. So this tap never answers “Let my rules act”. Rules already in force keep their own permission. If accepting these files lets one of them merge, the owner sees the same warning as for acceptance alone. The tap compares those effects again before accepting. A question about acting on this pull request ends when it merges. Withdrawing the confirmation or changing its terms stops the steps that have yet to leave Orchard. Acceptance and readiness already given stand.

The confirmation names the published change, result, design approval, evidence, required reviews and checks, account, terms, method, commit, target branch and full difference from the merge base. A new tip of the same branch can leave that difference unchanged. Orchard compares it again and lets the repository judge the join. A different branch, head or difference needs another decision. An uncertain answer calls for looking up the receipt, never a second send.

A confirmation above an open change waits for that change to merge. If the merge changes the difference under review, Orchard ends the confirmation and asks again. A squash can leave the difference unchanged. Even then, if a different commit went into the lower change, the owner must see that warning and confirm again. Only this new decision can cover work that Orchard cannot verify was checked together. A rule still waits.

When both the project and the repository report no checks, the owner can approve this one merge without checks. The review says so before the tap. Missing readings never count as an empty list. A rule has no such exception.

Removing the link to the task cancels what has yet to leave Orchard. The task keeps the outcome of a request already sent. A known exit from the merge queue without merging needs a new confirmation. An unknown outcome still waits for the original receipt.
