# First tasks for Orchard, in Orchard

Each file is a design in the shape the workflows expect. Create a task in Orchard, pick the workflow named here, paste the text and approve it if you agree. Nothing here is approved yet.

| Order | Design | Workflow | Why it comes early |
|---|---|---|---|
| 1 | [Say what a new visitor should do first](first-run.md) | Small change | Small and visible. A good first real run. |
| 2 | [Compare design sections safely](compare-sections.md) | Small change | Needed before the Lead may pass small edits |

## Orchard's own checks, inside Orchard

Give Orchard's own project these checks. Copy the whole table, and paste it in the project's settings under Work, "Paste several checks". Read the fields, then save.

| Name | Command |
|---|---|
| Repository | `node scripts/check-repo.mjs` |
| Contracts | `uv run --python 3.13.12 --locked scripts/check-contracts.py` |
| Skill pack | `uv run --python 3.13.12 --no-project scripts/pack-engineering.py --check` |
| Format | `cargo fmt --all -- --check` |
| Lint | `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings -F unsafe-code` |
| Rust tests | `node scripts/worker-tests.mjs` |
| Web, without a browser | `node web/scripts/check.mjs` |

**A pass here is not the whole suite.** A check runs in a sandbox without a network. The Rust command names every program it leaves out and why. To see that list and the Cargo command without running any tests, use `node scripts/worker-tests.mjs --list`. Browser tests need a browser and a local port too.

If you already have these checks, replace the long `cargo test` command once. The new command finds new programs by itself.

### Adding a Rust test program or a file of rules

In a test program, put these lines beside its `// Guards` line, above the code.

```rust
// Runs with: rights, start
// In Orchard: yes
```

- [The quick check](../../scripts/quick.mjs) chooses groups by the changed files. Use one or more of `rights`, `room`, `accounts`, `start`, `data`, `outside`, and `artifact-types`. Use `any` to run wherever a guard runs, `none` to guard no other file, or e.g. `slow data, start` to run only for strict changes of those areas. A change of the program itself still gets its own tests.
- If a worker cannot run the program, say why, e.g. `// In Orchard: no, Needs a local port`. Give the Cargo test the name of the file without `.rs`.
- A source file in `crates/*/src` that [the table](../../scripts/strict.mjs) does not cover needs e.g. `// Decides: data, rights` above the code. Name one or more of `data`, `rights` and `start`, or write `// Decides: nothing`. Use `--` in SQL and `#` in shell scripts. A line can only add to the table. Changing any of these lines needs strict review. The first review of a new source file outside the table covers all three areas. The repository check flags Rust code marked `nothing` if it uses decision words such as `may_read(`.

### Try a result in the browser

In the settings of Orchard's own project, "Trying a result" gets these values. The page then runs with its mock, so it shows sample data and nothing that a result changed in the Host.

| Field | Value |
|---|---|
| Command that serves the page | `sh -c 'node web/scripts/offline.mjs && cd web && exec node node_modules/vite/bin/vite.js --mode mock'` |
| Address to open | `/#code=orchard-demo` |

The code belongs in the address. With `/` alone, the page asks for a one-time code that no terminal shows you. The packages come from the [downloads you prepared](#prepare-the-downloads-once).

### When to run what

Install the web packages once with `mise exec -- pnpm --dir web install --frozen-lockfile`. Outside Orchard's sandbox, run `mise exec -- node scripts/near.mjs` and focused tests locally while you work.

**When `node scripts/merge.mjs status` shows a queue, push a draft pull request early.** A heavy `--changed` check holds up other work on the same computer behind `heavy.lock`. [GitHub runs the affected jobs](#github-starts-the-checks) in parallel and repeats new and changed Rust and Playwright cases twenty times. Use [`scripts/try.mjs`](#try-single-tests-at-github) for single tests at GitHub or `--whole <number>` for the whole change.

| When | Who | What |
|---|---|---|
| A pull request without a queue | [GitHub starts it](#github-starts-the-checks) | `mise exec -- node scripts/check.mjs --quick --browser`, [the quick check](#the-quick-check) |
| To see what would run, for a small job that isn't heavy, or when the queue or GitHub is unavailable | Its author | `mise exec -- node scripts/check.mjs --changed`. Add `--list` to see the plan without running it. It compares with `origin/main`, so fetch that first. For a step of a stack, name the branch below it after `--changed`. Who changes the page or its tests adds `--browser`. |
| Before handing over the final commit with a queue | Its author | [Try the whole change](#try-single-tests-at-github) once, at the top if several go in together. A choice of files can miss a failure elsewhere. |
| What differs on a Mac | Its author, on a Mac | `mise exec -- node scripts/check.mjs --mac`. On a Mac `--changed` runs that part by itself where the change needs it, and on Linux it says so. |
| A reviewed pull request | The keeper of `main` | [`node scripts/merge.mjs queue <number>`](#merge-a-change), or `merge <number>` without a queue |
| Everything on a Mac, once a night | The Lead | `mise exec -- node scripts/check.mjs` |
| The Mac's part of a pull request that alters how an agent starts, and of `main` | The keeper of `main` | `mise exec -- node scripts/merge.mjs mac <number> --at-github`, `mac main --at-github`, or `mac <commit> --at-github` for an older state of `main`. [GitHub's Macs](#the-macs-part-at-github) play it. Without the last word it plays on your own Mac. |
| `main`, after each merge | [GitHub starts it](#github-starts-the-checks) | `mise exec -- node scripts/check.mjs --browser` |

- **If you changed a page or an answer it reads**, run all of `web/tests/host` at GitHub on both desktop and phone before handing over the final commit. A change to one answer can break a different page.
- **A test runs on Linux only, unless it says that a Mac has to run it too.** A mark belongs to one test: one that can really end in another way there, because of the sandbox, processes, ports, locks, rights, links or spellings of files, the system's own git or Safari, where no other marked test shows the same already. A whole file has one only if nearly every test in it needs it. When in doubt about the sandbox, about ending processes or about locks, mark it. [`on-a-mac.mjs`](../../scripts/on-a-mac.mjs) shows the marks. The repository check refuses one that nobody would heed, one for a whole file in which nothing differs by system, and code that differs without a marked test.
- `--list` only says what a check would run and what not.
- A checkout never shares its Cargo target folder with another. Cargo compares only times, so a check could run the other one's code without a word.
- Nothing runs again only because `main` moved, and nobody takes in `main` unless Git reports a conflict.
- **Play no test under load on purpose while the whole suite of `main` runs on the same computer.** Its result then says nothing.
- If several agents share a computer, only one heavy job runs at a time. The full check is one. `--changed` is not, unless its first line says so. On Linux the full check runs beside them, [in the lane](#the-lane).
- What touches the runner, a sandbox or a shell command needs its own tests on both a Mac and Linux before it is merged. `--changed` runs only on the system it is on, and Linux names the files that a Mac has to try.
- The Rust tests run in one queue, each in a process of its own, so no test can count on another one of its file. `mise exec -- node scripts/rust-tests.mjs -- -p orchard-host --test sign-in` runs a part of them the same way.
- On a Mac a check also runs the tests of a panel's closed frame if the change needs them, without `--browser`. Elsewhere Safari's engine may not start, and then the check names it as left out.
- To build the Host and one of its journeys together, start with the journey, for example `mise exec -- cargo test --locked -p orchard-host --test sign-in --no-run`. If you need the binary first for that test, use `mise exec -- cargo build --locked -p orchard-host --features tokio/process`. The tests use Tokio's process support. Matching it from the start avoids rebuilding dependencies with a second set of features. Keep the minimal and release builds separate.
- A changed journey runs alone, and a changed part of several journeys runs all of those.
- `--changed` leaves out `killed-host` where that seldom matters, because it takes the longest. It says so and names the command.
- `--changed` names the browser tests that fit. Add `--browser` to run them too. Which files need what is a table in [`what-to-check.mjs`](../../scripts/what-to-check.mjs). What stands in no row needs everything.

**After a change to the sandbox, to the tests or to the lists above,** commit it and run the table the way Orchard does. Outside the sandbox everything can pass while a check inside it fails. It prepares its own downloads and prints a result for each check.

```sh
mise exec -- cargo test -p orchard-runner --test self_check as_the_host -- --ignored --nocapture
```

With `as_a_worker` instead of `as_the_host`, it runs the same commands in the sandbox of a Codex worker, except the contract check, which a worker cannot run. That needs Codex and asks no model.

### Merge a change

**When `node scripts/merge.mjs status` shows a queue**, builders use [tries](#try-single-tests-at-github) while waiting. After the review below, the keeper runs `mise exec -- node scripts/merge.mjs queue <number>` from current `main`. It requests the entry check with the `check` label and asks for auto-merge at the reviewed head. GitHub checks the affected jobs on the joined commit, including earlier entries, and runs the whole suite after each merge. See the [queue decision](../decisions/005-join.md#the-merge-queue). For a failure that passed twenty times, run `node scripts/merge.mjs chance <joined commit>` to open or renew its issue, including when a previous issue blocked the change.

If GitHub’s test merge still has old workflows, `queue` stops before requesting the check. Update the branch with current `main`, wait for GitHub to refresh the test merge and ask again. A clean merge made by Git keeps the reviews.

After an hour with `main` red, only a repair may enter. Take in the red commits and run `mise exec -- node scripts/merge.mjs queue <number> --repairs "<how>"`. It writes the explanation on the pull request. Each gate checks that somebody with write access gave it for this head and these red commits.

Use plain branches and never `gh stack`. The queue needs auto-merge, which a grouped pull request cannot use, and GitHub rebases the upper branches at the first merge, voiding their reviews.

Independent changes go in alone. Changes that build on each other, such as several data steps, may go in together only when separate merges would just repeat joins and checks. Keep a separate review for each part. Aim the top pull request at `main`, read and try it as a whole, then close each lower pull request with “Goes in with #…” naming the top one.

**While the queue is off**, use the quick check and manual merge below. Never request auto-merge until the queue and required check are both active.

[`merge.mjs`](../../scripts/merge.mjs) merges one pull request into `main` and refuses with one sentence that says what is missing. Run it in a copy that stands at `origin/main`. `status` shows what is in the way of each open one, and which commit of `main` passed everything, among the last 50.

`merge` and `mac` take only an open pull request from a branch of this repository, opened by somebody who may write to it. `mac` also takes `main` and each commit that `main` itself once was at, but none from inside a branch that was merged. Do not name one from before 2026-12-27: most have no Mac's part yet, and they leave files behind that stop the next run. Without `--at-github`, `mac` runs that code on your own computer. If GitHub does not answer, that is a no. Somebody else's work comes in on a branch of your own, once you have read it.

1. **The author** pushes. Without the queue, the quick check must pass on the last commit.
2. **A reviewer** who did not write it reads it and leaves a comment that begins like this. In the second line they answer whether it alters what may start, who may do what or how data is kept, also by a test that asks for less:

   ```text
   Review at <the whole ID of the commit> by <who>: nothing open
   Strict: no
   ```

   **Count only what blocks in the first line.** Block a change that can lose data, act without permission, start or merge the wrong work, break a main function, mislead the owner or weaken a test or guard against any of these. If in doubt, block and say why.

   List everything else under **For later**, one line per point with its place. Leave those repairs for another change so they do not hold up the merge.

   The second line has nothing but `no` or the areas, and the reasons stand below it. Each area that it names counts, also behind a "no". Afterwards `node scripts/merge.mjs status <number>` says if it was read as more than the files ask for.

   Any other end than "nothing open" stops the merge until the same reader says "nothing open" of that commit or a later one. So does every other comment, because it may say no. This includes comments on lines of code. Begin yours with "Answer" if it says nothing against the merge. When nothing blocks, follow any explanation in a review or answer with a blank line and "Nothing open." on its own line.

3. **The keeper of `main`** queues it, or merges it by hand without the queue.

| It is | Then it also needs |
|---|---|
| strict, by its files or because somebody said so | `Strict review at …` in the first line and `Strict: data, rights, start` in the second, with those that it alters. Its quick check runs every test that guards these, without a limit of time. Of the scripts that decide what merges their own tests run anyway. |
| strict for `start` | The Mac's part |
| a repair, after `main` was red for more than an hour | `--repairs "<how>"`, and the commit where the fault began. Nothing else merges then. |

- [`strict.mjs`](../../scripts/strict.mjs) says which files make a change strict. Who sees that one is and the files do not say so puts the line `Strict: rights` into the text of the pull request, then takes the label `check` off and puts it on again.
- A new file in `crates/` counts as all three, and afterwards by its place in that table.
- **If your change made `main` red,** you repair it. If that takes long, take the change out of `main` first and bring it again later, with a new review and quick check.
- **A failed quick check stops the merge,** whoever made the fault. Nothing passes yet because `main` has it too, and a failed test of the areas above never will.
- A review and the Mac's part also count after `main` was merged in without a conflict. After anything else somebody reads the pull request again, and the Mac's part runs again. It also does once somebody pushed over the branch, so merge `main` and do not force. A commit on which a test failed in the Mac's part stays red: `mac` names the tests and does not run them again there. Only a commit with the repair helps, and the Mac's part has to pass there or later before the change merges, also if it needs none. If it says "No result", run it again. Without the queue the quick check must cover the last commit.
- **Data:** raise `VERSION` in `crates/store/src/lib.rs` with every change of the schema, with the name of the change behind it in the same line. If Git reports a conflict there, take in `main` and the next free number.
- [The decision](../decisions/005-join.md#one-change-at-a-time) has the reasons and the price.

### The quick check

`check.mjs --quick` answers in about ten minutes whether a branch is likely to be right. It runs the formatting, the types and lint of what changed, the new and changed tests, and then as many others as find time, in this order:

1. the new and changed tests, each once, however long they take
2. the others that stand nearest to the change, or in a changed file
3. `right-repository`, `sign-in` and two files against a real Host with every change of the Host or the store, because these small ones found something again and again. Tests against a real Host that expect words which the change altered on the page. The closed frame of a panel with every change that can reach it.
4. the tests that guard what the change touches: rights, the sandbox, accounts, saved data and whatever goes outside. Those programs come first that take the least.
5. the new and changed tests [several times](#new-tests-run-several-times), if all else passed

[`budget.mjs`](../../scripts/budget.mjs) decides what finds time shortly before each step begins, from how long each test took on that computer.

- [`quick.mjs`](../../scripts/quick.mjs) says which tests guard what. A file that nobody knows gets all of them. A new program of tests runs with every change that has guards, until it has a place there too, also among those that guard nothing.
- **It names what it left out:** `NO TIME for` with the number of tests in each file, the six guards that take too long for each branch, and the guards of the page on the screen of a phone. The whole check of `main` runs all of them.
- **It says how many of the new and changed tests it repeated.**
- **It can take longer than ten minutes** if Cargo builds for long, because the tests get at least four after that, if a change touches many tests, and if it is [strict](#merge-a-change). The result says how long it took, and each step.
- [The decision](../decisions/005-join.md#a-quick-check-on-a-branch) has the reasons and the price.

### A test that failed once

A whole check runs each test that failed again, in at least five copies at once, after everything else. Its report begins with `The verdict:` and names what is real first. [The decision](../decisions/005-join.md#a-test-that-failed-once) says what stays red anyway.

| It says | What to do |
|---|---|
| `FAILED: 1 test failed again, which is real` | Repair the change or the test. |
| `FAILED: 1 test passed in all tries, and still counts` | Look why it counts. Then `node scripts/merge.mjs chance <commit>` opens its issue, or adds to it. Repair the test. |

- **Each test has one issue for good,** with the label `chance`. A later failure is added there, and a closed one opens again. The last line of its text is for the scripts.
- After two days without a repair each report lists it as late.
- The check of `main` stays red, but one that is `Red by chance only` stops no merge. `node scripts/merge.mjs chance main` opens the issues of what it says.
- Only tests of Rust and of the page run again. Another step that fails has no names of tests to try.
- In a joint check outside the queue, a test may fail by chance only if `MAY_BE_CHANCE` in [`chance.mjs`](../../scripts/chance.mjs) has its file. Those are ten files about looks and focus. A test about what a tap decides or starts, or about a stranger's text, goes into another file.
- In the queue, even a guard or a test the change brings or alters may pass after twenty clean tries. At most three distinct named Linux failures qualify and an open issue for any of them stops the merge. A Mac failure stays red.
- A test of Rust that hangs is stopped after 15 minutes and has failed.

### Pictures of failed page tests

A failure leaves a screenshot and a light trace even when the test passes on retry. The closed frame keeps only a screenshot because tracing can stall the test of an endless loop. Use `pnpm --dir web exec playwright show-trace <trace.zip>` to read a trace.

- In a Linux check on GitHub, download `failed-*` from the run within seven days. Only steps with played data can contribute. [The collector](../../scripts/failed-pages.mjs) excludes real Host tests, and traces exclude attachments.
- On the owner's runner the step after the result names a folder beside the log. It keeps up to 300 MB per check for seven days and 2 GB in total, removing the oldest first.
- Running by hand leaves the files in `web/test-results` until the next check.

### The lane

On Linux [`lane.mjs`](../../scripts/lane.mjs) runs one whole check at a time and protects it from the other agents. For a commit of your own, in a worktree that nobody changes meanwhile:

```sh
mise exec -- node scripts/lane.mjs --branch <name> --commit "$(git rev-parse HEAD)" -- node scripts/check.mjs --browser
```

| It ends with | Which means |
|---|---|
| 0 | Passed |
| 75 | Replaced by a check of the same branch that was started later. Neither a pass nor a failure. |
| 76 | No result: stopped, cut or not started |
| Another number | Failed |

- **On 16 processors** the page tests have 0 to 5, everything else in the check 6 to 13, and 14 and 15 stay free for builders. The page tests against a real Host go to whichever of the two is free first. With fewer than 16 nothing is divided.
- **Builders** start a small job with [`scripts/light`](../../scripts/light), which keeps to the free processors while a check runs, and a heavy one behind `heavy.lock`. Six small ones run at once, three while a check runs or less than 7 GB of memory is available, and one below 5 GB. The lane waits for neither.
- **What the check leaves running** is named in its output and stopped. That changes no result.
- **Not enforced, because it would need rights:** who starts something in another way can still use the lane's processors. T3 Code's agents then get what the lane leaves there, but a program from outside of your systemd shares them evenly. Nobody divides memory or the disk.

### Try single tests at GitHub

With the queue on, `mise exec -- node scripts/try.mjs --whole 123` tries pull request 123 as it would join the current `main`. Add `--mac` for a change to how agents start. The change must be open, from this repository, by someone with write access. A conflict or a changed head or base needs a new try. Read the joined commit and result from `WHOLE`. For single tries read the counts on the `TRIED` line, since GitHub can show green when tests failed.

Two whole tries can run at once, each with up to ten Linux jobs. The queue has first claim on Linux and on the optional Macs. If the places are taken or a whole try is cancelled to make room, ask again later.

If the places of your own computer are taken, [`try.mjs`](../../scripts/try.mjs) plays single tests on one of GitHub's. Push the commit first, to a branch without a pull request or to a draft. Then start one of these in the background, go on with something else and read its few lines once it ended:

```sh
mise exec -- node scripts/try.mjs journeys/answer-once.rs
mise exec -- node scripts/try.mjs "journeys/one-tap.rs it_works" --times 5
mise exec -- node scripts/try.mjs web/tests/browser/ask.spec.ts --project phone --times 5
mise exec -- node scripts/try.mjs "scripts/merge.test.mjs nothing merges that is a draft"
```

- **It is no check.** It writes nothing at the commit, and no merge counts it. Whatever it says, the change still needs the checks for merging.
- Nobody has to ask GitHub how far it is. The script waits, until the next hour if everybody together asked GitHub too much, and ends with 0 if nothing failed, 1 if something did, 2 if the order was wrong and 3 without a result. It names the failed tests, and each name that fitted no test, which is no result. The whole log is in `~/.cache/orchard/tries`.
- At most 16 single tries run at once for everybody. None begins while the running checks may want all of GitHub's computers. When check jobs wait, the youngest tries give up as many places as needed and start again by themselves. The whole of `main` counts only with the computers that it has, because it holds its other jobs back on purpose. `node scripts/try.mjs --waits` says how many tries of a computer had to wait for checks, and how long.
- What needs more than 4 processors still needs your own computers. What differs on a Mac needs one, or [the whole Mac's part at GitHub](#the-macs-part-at-github).

### The Mac's part at GitHub

```sh
node scripts/merge.mjs mac <number> --at-github
```

It works from any computer, returns at once and names the run. Several changes can play at the same time, and those that find no Mac wait at GitHub. One change takes 13 to 16 minutes if its four Macs are free.

| The status `Mac` names GitHub's Macs and says | Then |
|---|---|
| `Passed the Mac's part: …` | It counts for the merge as one from the owner's Mac. With "Not tried there" the end of the log names tests that only an owner's Mac proves. If the change touches what they are about, play the part there too, without `--at-github`. |
| `Failed: …` | The commit stays red. The end of the log of the run's job `Result` shows what failed, and the log of the part's own job all that it said. To look at it by hand, run the test on a Mac of your own. |
| `No result: not tried there: …` | A test says that it cannot try something on GitHub's Macs, and nobody has decided that this may be missing. Play the part on an owner's Mac, and see [the decision](../decisions/005-join.md#githubs-macs-play-the-macs-part). |
| `No result: …` and anything else | Start it again with the same command. Do not start only the failed jobs again at GitHub, because that gives no result. |

- `node scripts/wait.mjs run <number>` waits for its end without asking GitHub much. It says only whether the run ended well. The status at the commit says more.
- [The decision](../decisions/005-join.md#githubs-macs-play-the-macs-part) says who may write this result and why `merge.mjs` believes it.

### GitHub starts the checks

**With the queue on**, GitHub checks the affected jobs on each pull request from this repository, including drafts. New and changed Rust and Playwright cases get twenty repetitions. A matching [single try](#try-single-tests-at-github) with `--times 20` can supply them. The keeper [requests entry](#merge-a-change) after review. The queue checks the join, runs each case at least once and repeats any that lack proof on that exact tree. Every push to `main` starts a separate full check.

**Without the queue**, GitHub checks pull requests into `main` on [its own computers](../decisions/005-join.md#githubs-own-computers-check-pull-requests). A push to a draft needs the label `check`. Marking it ready starts nothing. A newer push stops the older check.

Watch the pull request in T3 Code with `watch_pull_request` and end your turn. Elsewhere use `node scripts/wait.mjs pull <number>` or `node scripts/wait.mjs run <number>` in the background. Avoid loops and `--watch` because everyone shares GitHub's hourly limit.

| The status `Linux` | Which means |
|---|---|
| success | Passed. With `repeated 12 of 40` it found no time to repeat the others, and with `all of data, rights` it ran every test that guards these. It names whether the Mac's part matters for the change, which never runs there. After a change that nothing with tests reads, such as one of documents, it says `0 tests, because this change needs none`. |
| failure | Failed. `gh run view <run> --log-failed` shows which steps and tests, with the end of each. At `main` it begins with `Red, and real` or `Red by chance only`. |
| error | No result: replaced or stopped. Neither a pass nor a failure. |
| open, `So far: …` | It still runs, and says what failed first or that only the repeats are left. |
| open, or none | Nobody checked it yet, or the runner refused it, was stopped, or lost it. The job `Check` says which. `gh pr checks` ends with 0 if a job was cancelled before it began, so go by the status. |

- The job `Result` names any missing part. Each part has its own log. A new step of `check.mjs` needs a place in [`divide.mjs`](../../scripts/divide.mjs), or every divided check stops.
- A pull request from a fork cannot pass. Read it, push it to a branch here and open a pull request from that.
- **Without a queue, `main` is red if one of its two whole runs is,** and only a later pass of the same one ends that. `merge.mjs status` names which it is. "On GitHub's computers" means the run "GitHub's computers" of that commit: its job `Result` has the failed tests, and the job of the part has their whole output.
- **Whether both played the same:** `mise exec -- node scripts/github/names.mjs <commit>` writes the tests of each run with how they ended into a file, and says what stands in only one of them. The sums in the status can match although the tests differ. `light` always differs, because GitHub's computers have too few processors. The tests of Orchard as a service are only there, and it says so without counting them.
- To check again, take the label `check` off and put it on again, or start the run again at GitHub, with all of its jobs. Only the failed ones give no result on GitHub's own computers.

### New tests run several times

A test that fails now and then costs most in `main`, where it stands in the way of everybody. So the change that brings or changes a test repeats it, and one failure is a failure:

| What | How often |
|---|---|
| A new or altered page test, on both screen sizes | 20 times with the queue on, otherwise 10 with `--browser` |
| The page tests with the name of a changed part of the page, such as `hand-over` for `HandOver.tsx` | 3 times, with `--browser` |
| A new or altered Rust test | 20 times with the queue on, otherwise 5 |

- **A test is altered if anything in its file that decides how it runs is:** its own lines, the loop or group around it, a function or value that it names, also through another one, or what runs before each test. Comments and imports between the tests do not count. Inside of one every line does, and in a text also a blank one and how deep each stands, because a program in another language can stand there. A changed helper in another file does not count, nor one that a type of the code has only for its tests.
- **The branch that brings a test repeats it,** in its own check: first the new ones, then those whose own lines differ, and last those that only use what changed in their file. One that merely moved, also to another file, needs none.
- **Only the quick check can run out of time for repetitions.** What found no time to repeat is counted in the status and named behind `Repeated:` in the result.

### Prepare the downloads once

A check cannot download anything. Do this once in your own copy of Orchard, and again when `Cargo.lock`, `web/pnpm-lock.yaml` or `scripts/check-contracts.py.lock` changes. `<project>` is the ID in the address of the project's page.

```sh
prepared="$HOME/Library/Application Support/Orchard/prepared/<project>"
mkdir -p "$prepared"
mise install
mise exec -- cargo fetch --locked
mise exec -- env XDG_CACHE_HOME="$prepared" pnpm --dir web fetch --store-dir "$prepared/pnpm-store"
mise exec -- pnpm --dir web install --frozen-lockfile
UV_CACHE_DIR="$prepared/uv" mise exec -- uv run --python 3.13.12 --locked scripts/check-contracts.py
```

Orchard copies that folder for each check. Cargo reads its downloads from your own `~/.cargo`, without writing there.

A worker does not get that folder. It installs the web packages from pnpm's usual store, which the last but one command fills, and cannot run the contract check. The [worker instructions](worker.md) list the same seven commands, and the repository check compares the two lists.
