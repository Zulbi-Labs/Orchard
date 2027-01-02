# An artifact type, format 1

An artifact is one thing outside of a task that matters to it: a pull request, a ticket, a document, a feature flag. **An artifact type teaches Orchard about one sort of them, from one folder, without a line of Orchard's code.** Orchard has no artifact type built in. The ones in [`artifact-types/`](../../artifact-types) go the same way as one of a stranger.

```text
switch-file/
  artifact-type.json      its fields, its events, its actions, what it reaches
  main.mjs                a program that answers up to six questions. Any language.
  panel.html              optional: its own interactive panel
  cases/                  recorded questions and answers, for `orchard check-artifact-type`
```

[The example](example) is a whole artifact type. Copy it, change it and run `orchard check-artifact-type <folder>`. [Decision 018](../../docs/decisions/018-artifacts.md) has the reasons.

**What you can rely on, and what not.** Orchard controls its own approvals: no artifact type, panel, agent or text can give one. But an installed program runs with the owner's rights, also while it only looks. Orchard cannot see what it really does. So the owner reads its folder, its command and what it reaches, and allows exactly these files. [How a folder comes in, and an update of it](../../artifact-types/README.md): Orchard runs a copy, so your program can write nothing beside itself that should last, and an update brings a new folder.

For one more release Orchard also reads `kinds/`, `kind.json` and `orchard check-kind`. Move the folder to `artifact-types/`, rename just the description to `artifact-type.json` and use `orchard check-artifact-type`. Keep only one description. In an override, write `artifactType` instead of the old `kind`. Saved text still works.

## artifact-type.json

[The schema](artifact-type.schema.json) is exact. A field that is not in it is refused.

| Field | Meaning |
|---|---|
| `format`, `name`, `version`, `title`, `icon`, `description` | `name` is `<who>/<artifact type>`, such as `orchard/pull-request` |
| `command` | Program and arguments, never a shell string. `./name` is a file in the folder. No part may name `.git` or `.DS_Store`. |
| `finds` | How the owner names one. `starts` are the beginnings of the texts that Orchard asks this artifact type about. |
| `place` | Optional: `{"title":"Repository","example":"github.com/acme/site"}`. The program then says for each artifact where it is, and the owner can [make exceptions](#what-is-different-for-the-owner) for one place. |
| `settings` | Optional: values that the program needs and only the owner knows, such as a company's names of columns. At most 16, each like an input: `name`, `title`, `type` (any but `long_text`), `values`, `valueTitles`, `atLeast`, `atMost`, and `value` for what counts if the owner says nothing. |
| `fields` | What a reading says, see [below](#fields) |
| `entries` | Sorts of things that people write or do there, such as a comment or a review |
| `events` | [Rules](#events) that Orchard applies to two readings |
| `steps` | Optional. [Its way](#steps) from the beginning to the end, 8 at most |
| `actions` | What can be changed outside, see [below](#actions) |
| `creates` | Optional. It can open a new one, see [Create](#create). |
| `parts` | Optional: `{"title":"Check","outcomes":{"failure":"failed","timed_out":"ran out of time"}}`. The artifact type can follow a [named part](#the-parts-of-a-reading), such as one automatic check. `outcomes` are its words for how a part can end, 32 at most. |
| `contains` | Optional, `true`. The artifact type can say whether one [contains a change](#whether-it-contains-a-change) that was made elsewhere, such as whether what runs somewhere has a merge in it. |
| `draft` | Optional: `{"field":"draft","ever":"was_draft","again":"drafts_again","ends":"make_ready"}`. One of these can be [a draft](#drafts). `field` is a `yes_no` that is true for a draft, `ever` one that is true for everything that was a draft at any time, `again` a `number` that says how often it was made one again, and `ends` the action that makes it none any more. |
| `checks` | Optional. One of these has automatic checks, and the artifact type says [how they stand](#its-checks). |
| `merge` | Optional: one of these can be merged, and the artifact type says what stands in the way. See [A merge](#a-merge). |
| `measures` | Optional, `true`. Each one is a number that its source kept, and the artifact type can say [how it was over a time](#a-number-over-a-time). |
| `logs` | Optional, `true`. Each one is a log that its source kept, and the artifact type can hand over [its text of a time](#a-log-of-a-time). |
| `share` | Optional. How the artifact type gives something [to a share of the people](#a-share-of-the-people), and to nobody. |
| `ends` | Optional. How the artifact type [deletes one for good](#deleting-one-for-good) that everyone has. |
| `moments` | Which [moments](#moments) of a task the program wants to hear |
| `reaches` | What it reads and changes outside of its folder, in words for the owner |
| `token` | Optional. An installed program that prints a token, such as `["gh", "auth", "token"]`. Orchard runs it once for each question. If that fails, the artifact type runs without `ORCHARD_TOKEN`, so say in plain words what it cannot do then, and name the server in the command if it has several sign-ins. If the artifact type talks to several servers, the program has to know whose token that is and gets the others itself. It never sends the token of one server to another. **Only the `token` command can reach a system keyring,** because the program inherits nothing of the owner's session. A sign-in that is kept there fails for the program, so let it say that in plain words. |
| `every` | Seconds between two looks while a linked task is open. 60 if it is not there, 15 at least. |
| `timeLimitSeconds` | For one question. 60 if it is not there. |

## The program

Orchard starts it for one question, writes [one JSON line](question.schema.json) to its standard input and reads [one JSON line for each answer](answer.schema.json). The last line is `{"done":true}`.

An action with `"asksBefore": true` keeps standard input open for the last permission, only for `act`. Read the first line without waiting for the end of input. Finish all slow reads first. If the reading names a stable account ID in `data.account`, Orchard passes it back in `account`. Compare it with the account making this request and keep the same token throughout. The pull request artifact type uses GitHub’s viewer ID. If the account changed, report `{"accountChanged":"reason"}` before asking. A rule can then start over with a new look. An ordinary refusal counts for that version.

For a merge, including a comment that merges, the program can first print `{"prepareMerge":true}` and wait for `{"ready":true}`. This records the action while it checks the hold and commit at the source one last time. Nothing may be sent yet. If it is on hold, report `held`. For a different commit report `refused`.

Immediately before the first write, print `{"mayI":true}` on a line of its own and wait for [the answer](permission.schema.json). Only `{"yes":true}` lets it go ahead. On `{"no":"reason"}`, closed input, timeout or an invalid answer, send nothing and report `refused`. The answer can take over a minute while the database of Orchard is busy, so do not give up before 90 seconds. A program can refuse earlier. Finish all reads before this question, including the check for [a merge hold](#a-merge). Success requires the question even if the work was already done. Other actions still get end of input after the first line.

For a rule, Orchard checks again and saves the operation and decision time together before answering yes. A pause, a stop of Orchard or a fault of its own before that point consumes no try. After that point a lost answer can mean the action happened, so Orchard checks its outcome. A tap is already recorded and still counts during a project pause. Updating an artifact type requires the usual agreement to the files and the rules that depend on them.

- It starts in its own folder. It gets `PATH`, `HOME`, `TMPDIR`, `LANG`, `XDG_CONFIG_HOME`, `GH_CONFIG_DIR`, and `ORCHARD_TOKEN` if `token` is there. It inherits nothing else. With the last two its `gh` finds the same sign-in as the one that Orchard pushes with. If [a right of the owner](#who-may-open-one-without-the-owners-tap) opens something, `create` also gets the one token that Orchard checked and pushed with, as `GH_TOKEN` or for a company's own server as `GH_ENTERPRISE_TOKEN`, so its `gh` answers with that. `ORCHARD_TOKEN` is the same one then, or missing if `token` names another host.
- Orchard compares the files with your yes before each start of the program; this is a look and no lock, so a start that is on its way can still run what changes right then, and an artifact type does not belong in a folder where an agent can write, such as `/tmp`.
- Changed files are noticed everywhere in the folder, but for `.DS_Store`, which the Finder of macOS writes. A folder with `.git` at its top is no artifact type, so copy one out of its repository. It may lie further down in one. If the owner [brings the folder in](../../artifact-types/README.md), Orchard leaves `.git` and `.DS_Store` out of its copy, so such a folder is fine there.
- It says nothing if it does not end well: with another exit code than 0, without `done`, after the time limit, or with more than 4 MiB. That is for the whole answer, which can be about 16 artifacts, so keep each below 256 KiB. Its whole process group ends with it.
- What it writes to standard error is a log for the owner. Never write a token there. Orchard takes the tokens that it knows out of everything that the program says, but it cannot know one that the program changed or got itself.
- Everything that it says is text of others. Orchard drops hidden characters and direction marks.

| Question | It gets | It answers one of |
|---|---|---|
| `find` | `text` | `found` with `id`, `title` and perhaps `link`, `not_mine`, `failed` |
| `look` | `artifacts`, each with its `id` | for each its `id` with `reading`, `unknown` or `gone` |
| `act` | `artifact` with `id` and `version`, `action`, `input`, `operation` | `did`, `refused`, `unsure`, and `held` for an artifact type with [`merge`](#a-merge) |
| `did_it` | the same as `act` | `did`, `did_not`, `unsure` |
| `moment` | `moment`, and `artifact` with `id` and `version` | `proposals`, which can be empty |
| `create` | `place`, `commit` with `id`, `branch` and `base`, `input`, `operation` | `did` with `made`, `refused`, `unsure`. Only an artifact type with `creates` gets it. |
| `end` | `artifact` with `id` and `version`, `operation` | `did`, `refused`, `unsure`. Only an artifact type with [`ends`](#deleting-one-for-good) gets it. |

**Only an artifact type that says so in `artifact-type.json` gets or gives more:**

- With `place`, `found`, `made` and each `reading` can have `place`, one line of 300 characters at most. **It names a repository, a project or a file, with its server,** because `acme/site` alone could be on two of them. Leave it out if you do not know it. With the `place` of `found`, the page names before the link only what the owner let happen there, and without it whatever could happen at any place, also if readings before said none. If the first reading then says another place, that counts as [a renaming](#what-is-different-for-the-owner).
- With `settings`, `act`, `did_it`, `moment` and each artifact of a `look` have `settings`, with all of them filled in for this artifact's place. So two artifacts of one question can have different ones. Until `found` or the first reading names a place, those for everywhere count. If the place has others, Orchard looks a second time before it keeps anything.
- With `parts`, an artifact of a `look` can have `follow`: `[{"name":"acme/merge","version":"9c1d…","own":true}]`, 16 at most. The `reading` then has [`parts`](#the-parts-of-a-reading): what is known about exactly those.
- With `contains`, an artifact of a `look` can have `contains`: `["9c1d…"]`, 16 at most. The `reading` then has [`contains`](#whether-it-contains-a-change): an answer for each of them.
- With `measures`, an artifact of a `look` can have `measure`: `{"from":"2026-12-25T08:00:00Z","until":"2026-12-26T08:00:00Z"}`. The `reading` then can have [`measured`](#a-number-over-a-time).
- With `logs`, an artifact of a `look` can have `logs`: `{"from":"2026-12-25T08:00:00Z","until":"2026-12-26T08:00:00Z","most":200000}`. The `reading` then can have [`logs`](#a-log-of-a-time).
- With `checks`, an artifact of a `look` can have `whyFailed`: `true`. The `reading` then can have [`whyFailed`](#its-checks).
- With `later` at an action, `did` can have `"asked":true`. The change itself [comes later](#an-action-whose-outcome-comes-later) then.

**`find` makes the ID.** Take one that never changes, because the ID and the installed artifact type are what makes an artifact the same one. If a repository can be renamed, its number is the ID and its name is not. The same text after a renaming has to find the same ID.

- **If the source has no such ID,** such as a key in a file, the place is the artifact: the real path without links, and the key. Say in `finds` what counts as the same one. After a move the old place is `gone`, and the owner links the new one.
- **Orchard asks every artifact type whose `starts` fit,** and several can start with `https://`. So say `not_mine` quickly, without asking the source. If no artifact type knows the text, the owner reads what each one says there, so say what is missing: `A flag needs the path of its file, then # and its name.` If the text is surely about your artifact type and only the source fails, say `failed`. If two artifact types find something, the owner chooses, and an agent has to name the artifact type.
- `link` is only for something with a web address. A local source leaves it out, here and in the reading.

## Readings

A look answers with **everything that is so now**. It keeps no notes and reports no events. Orchard compares the reading with the last one and makes the events itself, in one step with storing it. After a crash the next look finds the same difference.

```json
{"id":"/home/kim/shop/new-menu.switch.json","reading":{"title":"New menu","version":"9c1d…",
 "fields":{"state":"on","percent":10,"test":"passed","owner":"Kim"},
 "entries":[{"id":"r1","type":"remark","by":{"id":"kim","name":"Kim"},"text":"Why so slow?","about":"9c1d…"}],
 "data":{"history":[5,10]}}}
```

- **`version`** names the state that an action and an approval are about, such as the head commit. If it changes, a waiting question of an action is out of date. Take it from this artifact and from what it refers to, and not from its neighbours. If two switches in a file share a version, each change of one refuses the owner's tap on the other. While your program writes, it still has to protect the whole file. A version that is shared all the same misleads nobody: a question is out of date too early, and [no rule](#who-may-trigger-it) acts because of it.
- **`changedAt`** is when the source itself last changed the artifact, such as `updatedAt` of a pull request. Give it in each answer or in none, and never fill it with the time of your look. It has to go up with each change of `version`, also with one that brings an earlier version back. Orchard compares it to the millisecond. With it Orchard knows [an old answer](#an-old-answer).
- **`entries` are the newest ones, 200 at most.** If there are older ones, say `"more": true`. So a busy artifact never gets too large to read. If none of them is one that Orchard knows, some may be missing in between, and the page and the agent read that.
- **Entries have no gap.** Nothing that is newer than the oldest one may be missing. If you have to leave some out, leave out the oldest.
- **If the source has no reliable order,** such as remarks that people write anywhere in a file, nobody can say which ones are the oldest. Then leave out none: with more than 200, say `unknown` and why. `more` would hide a new one.
- **An entry has an ID that never changes.** Orchard takes in each one once. If its text is another one later, it was edited, and that is news with the same ID. The news from before keeps the words and the author that it came with. An entry that is not there any more is no news.
- **`by.id` is the account as the source knows it,** never something from a text. `by.name` is only shown. Without `by.id` nobody knows who wrote it, so it is held. It is unique within the artifact type, so if there can be several servers, the server is part of it.
- **`where`** is the place in the artifact, such as `src/menu.ts:12`, and **`replyTo`** the ID of the entry that it answers. If only one of these is another one, that is no news.
- **`about`** is the version that the writer had in front of them. An entry about an older version ends no wait, so leave it out if it counts today all the same, such as an answer.
- **`data`** is only for the panel, 256 KB at most.
- **`{"id":…,"unknown":"why"}`** if it could not be read. The last reading stays, with its age. If the source has a limit, add `"notBefore":"2026-12-25T09:00:00Z"`. Orchard asks about it no earlier, one day at most. **`{"id":…,"gone":"why"}`** only if the source says for sure that it is no more. "Could not read" is unknown and never gone.
- **If the first look says `gone`,** such as a file that was moved right after `find`, the artifact stays linked. Its ID stands in place of the title, the task hears `gone`, and no action can happen. Once it can be read, that is its first reading.

**Each artifact stands for itself.** An answer that does not fit makes only that one unknown. If the whole program fails, Orchard asks about each one alone. Looks at one artifact come one after the other, so an older reading never replaces a newer one.

### An old answer

A source with several copies of its data can answer with an older state after a newer one. The checks that passed for the commit before would then look like those of the new one.

| `changedAt` | What Orchard does |
|---|---|
| **Earlier than before** | It refuses the whole answer. The last reading stays, nothing is news, no wait ends and nothing is done by itself until the next right answer. The page says why. |
| **The same time with another version, or none after there was one** | Nobody can say which one is newer, so it refuses the answer in the same way. |
| Later than before | It is a new state, also if somebody pushed an earlier commit again. |
| The same time and the same version | It is the state now. **Nobody notices an older state here,** such as checks that passed before they were started again, if the source does not move its time with them. |
| Never given | Each answer is the state now, and an old one is news like any other. It can end a wait. |

**After an hour with nothing better,** Orchard takes the state as a first reading, which wakes nobody. The source may have lost its time or set its clock back. A wait on the artifact ends first with “could not be read for an hour”. Neither that reading nor a return from it lets a rule act that still had to ask after a task came back.

**An old answer never says how a [request](#an-action-whose-outcome-comes-later) went.** While a request is unanswered or its failure is unsettled, Orchard keeps the last trusted reading even after the hour. Any pending retry ends then. The owner sees the failure once under “Needs you” and can say what happened or dismiss it. A fresh answer can still prove what happened.

**So give `changedAt` if a field is `perVersion` and the source has it.**

**Orchard sees what is different between two looks, and nothing in between.** If a switch goes off and on again within a minute, nobody hears of it. If that matters, make it an entry, because those stay.

**The first reading is the state and wakes nobody.** The same holds for the first one after the owner allowed changed files of the artifact type, and the page says so. News that waits stays.

## Fields

| `type` | Value | Closed |
|---|---|---|
| `number` | a number up to 2^53 | yes |
| `choice` | one of its `values` | yes |
| `time` | `2026-12-25T08:00:00Z` | yes |
| `yes_no` | `true` or `false` | yes |
| `text` | one line | no |
| `link` | `http` or `https` | no |

For a step from a field, that field has to mean the same thing each time. If it is about whatever comes first in a list, let the action name that one as an input and refuse if another one is first now.

**The values of a choice are Orchard's usual form of name:** lowercase letters, digits and underscores, with a letter first. So translate those of the source, `in-review` to `in_review`, and back again in an action.

`valueTitles` gives the values of a choice words of their own, also in an input: `{"squash":"as one commit"}`. The page, the sentences of actions and rules, and the news show those. Conditions, what is sent and what is stored keep the value. A value without a title stands for itself.

A **closed** field can hold no words of others, so it goes to an agent as a fact, also if a stranger caused it. The others are words of others. `null`, or no value, says that nobody knows it now. Then the last known value stays for the comparison, so a source that fails for a moment makes no news. If "there is none" is news as well, give the field a value for it, such as `none`.

`perVersion` is for what is about one version, such as a test. With a new version it starts as unknown, so a test that fails again is news again.

A closed field can decide whether an action happens by itself, so let it say no more than you know. `approvals` counts only those of people who may approve, and not of everybody who has an account.

## Events

Each has a `name`, what it `says`, and one rule in `when`:

| `when` | Fires if |
|---|---|
| `{"field":"head","changes":true}` | it is another value than the last known one. Without one there is no change. |
| `{"field":"checks","becomes":"failed"}` | it is this one now, and the last known one was not, or there was none |
| `{"field":"errors","risesTo":5}`, `fallsTo` | it is on this side now, and the last known one was not, or there was none |
| `{"entry":"comment"}` | such an entry is new, or was edited |

The field `version` is always there. Each event says at most once per reading what it says, apart from entries, which come one by one.

**The names belong to the artifact type.** They never establish a fact of Orchard's, a permission or a start. Orchard adds two of its own to each artifact type: `gone`, and `gap` if entries may be missing. A reading that has none of its entries and says `"more": true` tells that once, and not at each look.

`suggests` is how a task gets it if nobody chose something else, with the same words as before:

| | Effect |
|---|---|
| `observe` | It is on the page and goes to nobody |
| `batch` | It goes along with the next messages of the task's agent |
| `wake` | It also ends a wait |

An entry that is about an older version than the present one does not end a wait.

## Steps

`steps` say where one is on its way, such as a pull request that is not merged yet. The page draws them as a small bar and knows nothing else about them. An agent does not get them, because the fields say the same.

```json
"steps":[{"title":"On","reached":[[{"field":"state","is":"on"}]]},
 {"title":"For everyone","shows":"percent","reached":[[{"field":"state","is":"on"},{"field":"percent","atLeast":100}]]}]
```

- A step is **reached** once every condition of one of its lists holds. The conditions are those of a [rule](#who-may-trigger-it), so they are about closed fields. What nobody knows is not reached.
- Each step stands for itself, and an earlier one can still be open. **Once the last one is reached, all are:** nobody waits for the checks of what is merged.
- `shows` names a field whose value stands with the step.

## Drafts

**No rule of the owner acts at a draft,** whoever opened it. With `draft` the artifact type says how Orchard can tell.

- **Say all three in each reading: what it is, whether it ever was one, and how often it became one again.** Take the last two from the history that the place itself keeps, and ask for the count of the whole. If you see only a part of a list, or do not know, say `null`. Never say 0 or `false` for what you do not know.
- **What is missing counts as unknown, and no rule acts then either.** The same goes for a number that is smaller than one that was read before, and for a number without `ever`.
- Once it is no draft any more, rules act there only after the owner's yes to exactly that version. If it becomes a draft again, that yes is over. Orchard also remembers drafts itself, but only as a second line. The action in `ends` is such a yes if the owner taps it, and it names what will happen by itself from then on. If somebody else ends the draft, or the version is another one later, the owner says yes on the page.
- So no rule can do what `ends` names, and nobody but the owner does it. It has the field in its [`sets`](#actions). An artifact type with `draft` cannot have [`share`](#a-share-of-the-people), because a schedule moves that by itself.
- **At the address of a pull request, an artifact type without `draft` lets no rule act at all.** Nobody could say there whether it is a draft. The owner can still do everything by a tap.

## A merge

Some things take the work of somebody in, and nobody can take that back. With `merge` the artifact type says how Orchard can tell what stands in the way ([decision 023](../../docs/decisions/023-hold-a-merge.md)).

```json
"merge": {
  "hold": "on_hold", "heldBy": "held_by",
  "underWay": [{"field":"in_queue","is":true}],
  "unopposed": [{"field":"changes_requested","atMost":0}],
  "checked": [{"field":"checks_ended_well","is":true}],
  "noChecks": [{"field":"checks","is":"none"}],
  "reviewed": [{"field":"approvals","atLeast":1}]
}
```

- **`hold` names a `yes_no` field.** While it is `true`, nothing merges, also no tap of the owner. **`null` or no value is no "no":** say it in each reading, or nothing merges either. `heldBy` names a text field with what holds it and who set that. Orchard shows it as words of others.
- **Every action of such an artifact type has [`asksBefore`](#the-program),** because the owner can set a hold in the last moment and can turn any action into one that merges.
- **The program asks its source for a hold and for the version once more as the last thing before it merges,** and does nothing if there is a hold, if it cannot tell, or if it is another version. If somebody holds it, it answers `{"held":{"says":"what holds it, and who set that","version":"the commit it saw"}}` and not `refused`, even if the version changed too. Orchard waits for a fresh reading without the hold before the usual rules can act again. `"merges": true` in `act` says that this one merges. Another action can too, such as a comment that a bot waits for.
- The conditions of `checked`, `noChecks` and `reviewed` have to be about exactly the version of the reading, so Orchard takes only fields with `perVersion` there. An older approval counts for nothing. `unopposed` needs a condition too, because otherwise nobody can tell whether somebody is against it. All of `unopposed`, `checked` and `reviewed` have to hold before anything merges by itself. If those of `noChecks` hold, the checks that Orchard ran on this version count, and its own reviews always do.
- A hold counts on every card with the same current `link`. An owner’s hold stays on the card where they set it even if that card moves.
- If one of `underWay` holds, the source goes on without Orchard, and the page says that a hold there stops nothing.
- Which actions merge is what [021](../../docs/decisions/021-needs-a-person.md#what-counts-as-a-merge-and-as-a-flag) says. Without `merge`, one of them happens by itself only for a version that Orchard sent, checked and reviewed. A hold of the owner in Orchard works for every artifact type. Without `asksBefore` it counts only until the program starts.

### One reviewed pull request

Only `orchard/pull-request` can set `comparison` to true. It must declare `draft`
and `merge` and ask before both `make_ready` and `merge`. Omitting the field or
setting it to false gives the Host no way to confirm a comparison. For an opened change the Host asks
`{"question":"comparison","artifact":{"id":"…","version":"…"},"account":"…"}`.
The program answers with `unknown` and a reason or with `comparison` giving
`repository`, `number`, the target branch `base`, its current commit `tip`, the
merge base `from`, the reviewed commit `head` and whether the repository uses a
merge `queue`. The Host compares the files from `from` to `head`. A new tip on
the same branch may leave those changes untouched.

With that comparison in an `act` question the program checks the same account,
pull request, head, target branch and tip, queue and holds again before it asks
`mayI`. For a merge it checks the reviews, checks and method too. A changed tip
needs a fresh reading. GitHub compares only the head at the write, so a target
can still change between the last reading and the write.

## Whether it contains a change

Merged is not live. Some artifacts carry the changes of others: a deployment, a release, a package, an image. Whoever waits for a change to be there needs an answer about **this** change, and no field can give it, because a field says one thing for everybody. So Orchard names the changes, and the artifact type answers for each.

```json
"contains": [{ "version": "9c1d…", "is": "yes", "says": "Deployment 7 with commit 4e2a… is there, and its history has this change.", "link": "https://…" }]
```

- **What Orchard asks about** are the commits that the merges of the linked tasks made, those of open tasks first and the newest first, 16 at most. A finished task comes later once it had its yes, so that the others get their turn. It asks nothing as long as nothing is merged. A finished task is looked at until the answer is yes, and for 7 days after the last change.
- **`yes` and `no` need proof.** Compare the content or the history, never the time: something newer can lack a change. If several things may be there, a yes holds for each of them and a no for each of them. Everything else is `cannot_tell`, with the reason in `says`. **Whoever acts on a yes treats `cannot_tell` like a no.**
- `says` names what the answer rests on. It is text of others, so the owner reads it and no agent gets it.
- **It is a part of the reading and no question of its own,** so an answer never belongs to another state than the fields beside it, and it has the number of that reading. It counts for that look only. If a later look cannot read the artifact, or it is gone, each answer becomes `cannot_tell`. Whoever wants to act looks anew before that.
- A change that the program leaves out is `cannot_tell`. An answer about one that nobody asked about, or two about the same one, make the reading unusable.
- A change beyond the 16 is `cannot_tell` too, and the last clear answer about it stays for the next comparison. Such a one asks for no look of its own any more once it had its yes.

| Event | `suggests` | When |
|---|---|---|
| `change.arrived` | `batch` | It is a yes now, and the last clear answer was a no, or there was none |
| `change.left` | `wake` | It is a no now, and the last clear answer was a yes. Something was taken back, or an older state is there again. |

Only the tasks hear of it that made this change. `cannot_tell` is no news, and the next clear answer is compared with the last clear one. As with fields, the first reading is the state and no news, and so is the first one after another version of the artifact type. No artifact type can have these names, because of the dot.

## A number over a time

A field says how a number is now. Whoever rests something on it needs to know how it was the whole time, also while the computer slept. So Orchard names a time, and the artifact type answers for that.

```json
"measured": { "highest": 0.08, "lowest": 0.01, "samples": 812, "from": "2026-12-25T08:00:00Z", "until": "2026-12-26T07:59:00Z" }
```

- **`highest`, `lowest` and `samples` are about the whole time that was asked for,** with everything that is known of it. `samples` is how much was measured, such as requests, because 0 errors of 3 requests say nothing. Count only samples known to fall within the requested time. If the first interval may have begun earlier, leave all samples from that interval out of the count, including lines with the same end time. Keep its values in the extremes so a crossed limit still turns the flag off.
- **`from` and `until` are the last part of it in which nothing is missing.** If the source writes a number each minute, a missing minute is a gap, and the part begins after it. `until` is the end of what the source knows, and not the time of now.
- If the source reported no traffic and no values, it can instead say `"measured":{"emptyUntil":"2026-12-25T08:59:00Z"}`. Give the time of its last such report inside the requested interval, after the start and at or before the end. This keeps the source current. It supplies no value, count or time for opening further.
- **Leave `measured` out if you do not know it for sure.** That is unknown and never good.
- Whether a number is good is no matter of the artifact type. It never hears of a limit.
- Orchard keeps none of it with the reading. A look without `measure` has no `measured`.

## A log of a time

An agent can read a log before more people get something. It sees what no number says. So Orchard names a time, and the artifact type hands over what the log has of it.

```json
"logs": { "text": "2026-12-25T08:01:00Z menu: price missing for item 7\n", "whole": true }
```

- **`whole` says that nothing of that time is missing,** neither at its source nor because the text was longer than `most` bytes. If you do not know it for sure, it is `false`. Orchard then takes it for "cannot tell" and lets nobody go on because of it.
- **If it is too long, cut it and say `false`.** A longer text makes the whole answer unknown.
- **No other text quotes the log,** neither a `reason` nor what the program writes to its error output. Orchard keeps those, and only `logs.text` is never stored.
- **Leave `logs` out if nothing is known of that time.** An empty text that is whole says that the log had nothing to say.
- Strangers can have written any line of it. It goes to nobody but the agent that was asked to read it, and Orchard stores none of it. The answer of that agent is kept, and it can quote a line although it is told not to.

## Its checks

Checks of the project run on the owner's computer. Those of its source run elsewhere, on the version that is there. With `checks` the artifact type says how they stand, so that a step can wait for them ([012](../../docs/decisions/012-who-decides.md)).

```json
"checks": { "field": "checks", "none": "none", "running": "checks_running", "failed": "checks_failed", "stopped": "checks_stopped", "notRun": "checks_not_run" }
```

| | Type | What it says |
|---|---|---|
| `field`, `none` | `choice` | How all of them stand together, and its value if there is none at all |
| `running` | `number` | How many are at work or wait for their turn |
| `failed` | `text` | Names of those that said no to the work. Only these go back to the agent. |
| `stopped` | `text` | Names of those that ended without a yes or a no: cancelled, out of time, waiting for a person, or a service that broke. The owner has to look. |
| `notRun` | `text` | Names of those that did not run for this version: skipped, or demanded and never there |

- Put the list of checks in the reading’s data under the name in `checks.field`. A change there starts the ten quiet minutes again, even when the same names still did not run.
- **Each of the fields has `perVersion`,** because a check says something about one version only.
- **An empty text says that there is none for sure.** If the program did not see all of them, the field is unknown. A name that it did see in `failed` stands there all the same.
- **Names are separated by `; `,** so none has that in it. Orchard cuts such a text at 500 characters. Leave out whole names before that, and say how many.
- **`whyFailed` is what each of them said last,** such as the end of its log: `[{"name":"unit","says":"…"}]`, 8 at most. Orchard asks for it once after a version failed, because it can cost a request each. It comes from outside, so it reaches the agent as data. Leave out what you cannot read: twice the same words are a reason to ask the owner.

## A share of the people

A flag, a traffic split or an audience can give something to a part of the people. With `share` the artifact type says which of its fields and actions do that, so whoever moves it needs to know nothing else of the product.

```json
"share": {
  "field": "percent",
  "set": { "action": "roll_out", "input": "percent" },
  "off": { "when": [{ "field": "state", "is": "off" }], "action": "switch", "input": { "state": "off" } }
}
```

- `field` is the share in percent, 0 to 100. If all of `off.when` hold, nobody has it, whatever the field says. If the field has no value, nobody knows the share.
- **`set` gives exactly this share, also if it was off.** Two steps would leave a moment in between in which something else is on.
- **`off` needs nothing that anybody would have to look up first,** because it is for the moment in which something is wrong.
- If `set` has more inputs, whoever uses it has to say them once. Give such an input `startsWith` with the field that shows it, then Orchard notices when somebody changed it.
- Both actions do it at once. One that only [asks for it](#an-action-whose-outcome-comes-later) says nothing about when.
- **Neither may count as a merge.** A schedule asks nobody whether somebody [holds it](#a-merge).
- Orchard uses it for [a flag that opens by a schedule](../rollout/README.md). The artifact type never hears of a schedule.

## Deleting one for good

A flag that everyone has is in nobody's way until somebody deletes it, and nobody can undo that. So it is no action:

```json
"ends": {
  "title": "Delete the flag",
  "says": "Takes the flag and its rule away.",
  "changes": "The flag is no longer there.",
  "protects": "Orchard checks that nobody changed it since you looked.",
  "reads": "reads_today"
}
```

- **Only a tap of the owner for exactly this one asks for it.** It stands beside `actions` and never among them, so no rule, agent, Lead, moment, panel, override or workflow can name it. No action of an artifact type with `ends` can be called `end`, and no setting makes one of this.
- The question is `end`, with the artifact in the version that the owner saw, and an `operation`. If it is another version now, the answer is `refused`.
- **The artifact type always has to answer [`did_it`](#the-program) for it,** with `"action":"end"` and no input, because after a lost answer Orchard asks what happened and never sends it again. Only a receipt for that operation proves who deleted it. If the flag is absent without a receipt, or the source cannot be read, answer `unsure`.
- `reads` names the field of the type `number` with how often it is still read, such as during the last day. Say in the title of the field what is counted. Orchard deletes nothing that is read, and nothing of which this number is missing now. **An artifact type that can never know it leaves `reads` out.** The page then says that nobody can tell.
- It needs `share`. [The end of a flag](../rollout/README.md#the-end-of-a-flag) says what has to be so before.

## News for a task

The owner, the Lead or an agent **links** an artifact to a task, with a word for its role, how each event is wanted, and optionally a phase. The news belongs to the task. When an agent takes its messages, it gets those for its phase: the one that the link names, or else the one at work. After the last phase the owner gets them.

- **Closed fields pass as facts. Entries and events about other fields are held** until the owner sends them, or chose the person who wrote them, for this artifact type. After ten batches in a row that went by themselves the owner is asked again.
- **A batch is settled for exactly the run that got it.** What came since waits for the next one. If the run ends without an answer, the next run gets the batch again, marked as seen before. A late answer of an older run is refused.
- An agent reads all of it as information, never as an order. It gets each entry with its ID, so an action can [take one as an input](#an-input-that-names-an-entry).

### What Orchard did itself

What an action through Orchard changed is no news of a stranger: it asks nobody anything, and it is not new to the owner. The task still hears of it, and a wait ends by it, with `doneHere` that says which action it was and who let it happen. Orchard takes a difference for its own work only in a field that the action `sets`, and only if the value is the one that was sent, or if it holds no words of anybody (a closed field, or an empty one) and nobody else changed the version: it is the one that the program named after the action, or, without a name for it, still the same. Text needs an owner who chose it, by a tap or in a rule for what happens by itself, so what an agent wrote with the right of a rule is held as if somebody else had written it. An entry has to say exactly what was sent. In doubt it is somebody else's, and no agent gets a word of others with `doneHere` but the title.

### Waiting

An agent that has nothing to do until something happens ends its run with [`wait_for`](../worker-tools/wait_for.schema.json). It names the artifact, the events and **the number of the reading that it saw**. Orchard numbers the readings, and [`read_artifact`](../worker-tools/read_artifact.schema.json) gives the number with the state. All that changed since that number counts at once, so nothing gets lost between reading and waiting. Without a first reading no wait is accepted.

- News with `wake` ends the wait 30 seconds after the last one, 5 minutes after the first one at the latest, and never later than the wait itself lasts. This is stored for each phase and holds over a restart. `batch` and `observe` never move it.
- **The end of a wait is not a start.** [Decision 003](../../docs/decisions/003-dispatch.md) says whether an agent starts by itself. Otherwise, and always on a Claude plan, the phase stands under "Needs you" with the news and one tap.
- **No wait lasts for ever.** It ends after 7 days or earlier if the agent said so, when the artifact is gone, when the artifact type was taken away, and when nobody could read it for an hour. The owner sees which it was. Nothing that waits is thrown away.

## Actions

[`artifact-type.json`](artifact-type.schema.json) says what an action needs and what it does:

| Field | Meaning |
|---|---|
| `title`, `says`, `input` | `input` has the same types as fields, with `atLeast` and `atMost` for a number, and `long_text` for one with several lines. With `entries` a text [names an entry](#an-input-that-names-an-entry). With `startsWith` its form begins with the present value of a field of the same type, such as the branch that a merge goes into. With `valuesFrom` a choice offers only those of its `values` that a field of the type `text` names now, with commas in between, such as the ways of merging that a repository allows. If that field is unknown or names none of them, all are there. Only what the owner sends counts. |
| `changes` | One sentence about what is different afterwards. `{percent}` stands for that input. |
| `protects` | One sentence about what cannot have changed since the version that was seen |
| `risk` | What it cannot protect. The owner reads it in each question. Only for Orchard's own artifact type of pull request the form that opens one leaves it out [in the usual case](../../docs/decisions/014-publishing.md#decision). |
| `didIt` | The program answers `did_it` for it |
| `effect` | `comment` only for writing words to people. Use `merge` for a merge and `change` for anything else, including an action that can make another artifact. Missing and unknown values count as `change`. |
| `canAsk` | `true` if somebody else can do something because of this action, such as a bot that reads a comment. Then the page says it where the owner lets an agent do it, and [what stands in for another action](#what-an-action-can-say) is guarded there too. |
| `seenByOthers`, `canBeUndone` | They word the question, and Orchard may suggest a choice by them. They allow nothing. The second is about the state at the source, and not about messages that went out already. |
| `suggests` | Conditions for a [rule](#who-may-trigger-it) |
| `always` | Conditions that stand in every rule, whatever the owner chooses. Name what makes the action wrong without somebody looking, such as a merge that the source calls unstable. The owner's own tap does not need them. |
| `possibleIf` | Conditions without which it cannot work, such as `{"field":"state","is":"open"}` for a merge. If one is known not to hold, the page does not offer the action and says which, and Orchard refuses it, whoever triggers it. They allow nothing, and your program still refuses. |
| `later` | Optional. The action itself can be a [request](#an-action-whose-outcome-comes-later), such as a merge that waits in line. It has `happened`, and perhaps `failed` and `minutes`. |
| `choices` | [Ready-made choices](#ready-made-choices) for "by itself", 4 at most |
| `sets` | The fields that the action changes itself. What is different in them right after it is [its own work](#what-orchard-did-itself), and what is different in the others can be somebody else's. |

**The program has to check the version at the moment of the change, or refuse.** To look first and then write without a condition is not enough if the source can do better, such as a merge that names the head. What it cannot protect stands in `risk`. If the source compares nothing, such as for a comment, look right before and write that into `risk`. For a file that means: take a lock that your own runs respect, compare again right before, and put the new file in place of the old one in one step.

A yes is for exactly one artifact type with these files, one artifact, action, input and version, and one operation. Orchard stores that before the program runs. If the owner has to know something else that the version does not cover, make it an input, such as the branch that a merge goes into. Then the yes is for that too, and the program refuses if it is another one.

**A yes counts for what was seen, and that includes what was done.** Each action that happened is a new reading. If the same action was done at the artifact since the reading that somebody decided on, by a tap or by a rule, the yes is refused and they look again. Then the owner can do it a second time on purpose. A draft of an agent waits for the owner then.

### An input that names an entry

An answer is about one comment, and nobody can read or remember the ID of one. So the input says which [sorts of entries](#readings) it takes, by their `name`:

```json
{ "name": "comment", "title": "Comment", "type": "text", "entries": ["line_comment"] }
```

The program gets the ID of the entry. The owner chooses it from a list with who wrote it, when, where and what, and `{comment}` in `changes` shows them its first words. An agent reads the title of the sort in `entries` of that input, and sends the `id` of an entry with this `sort`.

**The entry has to be one that Orchard has read and that is not known to be gone.** Orchard refuses any other ID, and an entry of another sort, whoever sends it: the owner, an agent, a rule right after its own look, or your own proposal at a moment. A reading has only [the newest ones](#readings), so an older entry can still be named while each reading says `"more": true`. One without `more` is complete, and what it leaves out is gone. If the entry was edited while the owner's question is open, the question says so. Between the last look and the change only your program can check, so do that.


- **`did`** says what happened. For an action that sets a state it is also right if the state was there already. It can name the version after it, and with `made` another artifact that came of it, such as the second try of a build. An action declared as `comment` cannot return `made`. Only the direct answer to a creating action for this task can prove creation of a new artifact. The answer to `did_it` can still identify what to link. That one is linked to the same tasks, and [the owner confirms that](#who-may-trigger-it) before any rule counts for it. `entry` is the ID of what it wrote, such as a comment.
- **`refused`** says why nothing happened. Rules of the source always hold.
- **`held`** says that nothing happened because somebody holds [the merge](#a-merge) at its source. Only an artifact type with `merge` says it. A sentence alone has the same effect as a sentence with the current version.
- **`unsure`** if nobody knows. A program that dies or takes too long was unsure too, and so is every action that ran when Orchard died.

**Words under the owner's name.** A reading can name the account in `actsAs`. Then each question and each record says "appears as Kim". Use a `long_text` input for each comment, answer or review body. Orchard begins agent and artifact type drafts with “From Orchard, for Kim” and a blank line before it saves the preview. It uses the posting account from `actsAs` (the login without @ on GitHub). If that includes explanatory words, give just the account name in `data.postingName`, or null for “From Orchard” alone. Never use local settings or an email. A direct owner submission and words fixed by the owner stay as written.

Send the approved input as it stands and count the whole text toward the limit. If the reading gives a stable ID in `data.account`, compare the `account` on `act` before writing. Refuse a mismatch. Keep the operation mark separate and check it and the posting account on `did_it`, even for older or edited comments. The visible line proves nothing.

An entry that an action wrote is no news for the task that it came from, so an automatic answer cannot set off the next one. Other tasks hear of it as [Orchard's own work](#what-orchard-did-itself).

**Orchard never repeats an unsure action.** If the action has `didIt`, Orchard asks with the same `operation`. `did` is proof that it happened. `did_not` is proof that it did not and that it cannot happen later. "Not found" alone is no proof, and neither is a state that looks as before, because somebody may have taken the change back. Without a trace of the operation in the source, leave `didIt` out. A local file can hold that trace: write the ID of the operation into it in the same step as the change, such as in a comment. If it is there, that proves `did`. If it is not, say `unsure`, because somebody may have taken it out. Anything else stays unsure, and the owner decides. A second try is a new question that names the risk of doing it twice.

### Who may trigger it

For each project and action the owner chooses, with the same words as for [accepting results](../../docs/decisions/012-who-decides.md):

| | |
|---|---|
| **Only me** | The start. What an agent wants is a draft. |
| **The Lead may** | The project's Lead, if all conditions hold. Otherwise it is a draft. |
| **The worker may** | The same for the agent of the linked task |
| **By itself** | As soon as all conditions hold |

This is the same for each artifact type and each action. Orchard knows no path of its own for a merge, and a choice for one action never covers another one.

**A draft waits for the owner.** They can change its input, send it or decline it. With another input it is the owner's.

**An exception** for one artifact or one task counts instead of the choice for the project, and the one for the artifact counts first. Where the project has no choice of its own, the owner's for [one place or everywhere](#what-is-different-for-the-owner) counts.

- **Conditions** can stand with each of the last three. They compare closed fields: `{"field":"checks","is":"passed"}`, `atLeast`, `atMost`. A time is no condition in format 1. `suggests` counts only once the owner saved it. `always` of the action is in each rule, stands in its sentence, and nobody can take it away. By itself needs at least one, and `always` counts.
- **The input is part of the rule.** Each one is fixed (`is`), or within limits (`atLeast`, `atMost`), or a step from a field: `{"from":"percent","step":10,"atMost":50}`. For the Lead and the worker it can also be open, such as the text of a comment. An optional one with a limit has to be there, because only the artifact type knows what it means without it. By itself, an input is fixed or a step.
- **Right before, Orchard looks once more** and acts for exactly that version, in the same way as after a tap. No other action through Orchard comes in between. It also looks at once after the owner saved a rule of this artifact type, if the source allows it. Unknown, missing or older than this look means that the condition does not hold.
- **A rule rests on the fields that it names,** in its conditions and its steps. By itself it acts again only after one of them had another value, and what its own action changed does not count. So a new version alone never sets it off, such as somebody's change to the text of a switch, or to another one that shares its version. What the owner did with a tap counts here as if the rule had done it. A `perVersion` field is about its version, so a test that passed for the next version is another value.
- **By itself it happens at most once for each version of an artifact,** whatever came of it, also if Orchard died in between. Only a request that failed is [tried again](#trying-again). To go on in steps, the rule says after how many hours, such as one step a day. That limit holds for an agent too.
- **It counts only for artifacts that the owner linked.** If an agent linked one, the owner has to confirm the link first. Otherwise a comment could talk an agent into linking somebody else's pull request, and the rule would merge it. **The same goes for what an action made,** whoever triggered that: nobody read then what the rules let happen at the new one, which can be at another place. Its page says which action at which artifact made it, and what can happen by itself after the yes.
- **Only the owner sets, changes or ends a rule,** on Orchard's page. If a file of the artifact type changes, its rules rest until the owner says yes to them again. A paused project fires none. One tap ends all rules of a project.
- **After ten actions in a row at one artifact without a tap of the owner,** rules allow nothing there until the owner did something there: a tap, an answer to a draft or about an unsure action, or another rule for it. What came of an action goes on with its count. So two programs cannot answer each other for ever.
- **Every rule waits for the first approval of the task, including a merge.**

  | | By itself | The Lead, the worker |
  |---|---|---|
  | The result of the whole task is accepted | Rules continue on an artifact this task created. On existing artifacts Comment and Change end. The owner can do a blocked action once by hand if it is still possible. Declared merges keep their own checks. | ends, what they want is a draft |
  | The task was dropped, its initiative is complete or the project was archived | ends | ends |
  | The artifact is not linked to the task any more | ends | ends |

  An artifact that Orchard matched later counts as existing. A finished task cannot get a new grant. Opening the work again requires a fresh grant on existing artifacts. A creation receipt for a pull request counts while it stays open and linked. The right of the Lead and the worker also ends with their run, even in the middle of a look.
- **Each action keeps who or which rule allowed it,** with the words of the rule at that time.

**This holds for what goes through Orchard.** An agent that has a sign-in of its own outside can act past it. The page says so where the owner chooses.

An action starts no agent. What it changes can end a wait, and then decision 003 counts.

### Ready-made choices

An artifact type can offer whole conditions under one name. Orchard shows them above "own conditions", in the artifact type's words, and knows nothing of what they mean:

```json
"choices": [
  { "name": "as_soon_as_possible", "title": "As soon as it can",
    "says": "Once all checks ended without a failure, the reviews that GitHub demands are there and nobody wants changes. If GitHub demands no review, it merges without one.",
    "conditions": [{ "field": "checks_ended_well", "is": true }] },
  { "name": "all_agreed", "title": "When all reviewers agreed",
    "says": "The same, and everybody who was asked has approved exactly this content. A comment is no approval.",
    "conditions": [{ "field": "checks_ended_well", "is": true }, { "field": "approvals", "atLeast": 1 }, { "field": "asked_without_approval", "atMost": 0 }] }
]
```

- **`always` counts besides,** and the sentence of the rule names all conditions. For the merge that is GitHub's word that it is ready, and nobody who wants changes.
- The owner picks one for everywhere, for one place, project, task or artifact. The start stays "Only me". In an override it is `"when":"all_agreed"`, and `conditions` beside it count too.
- An input that the choice leaves open is asked for below it, and begins with the artifact's present value.
- A saved rule keeps the name and the conditions of that moment. If the artifact type changes them, its files changed, and the rule rests.
- **The page says what it waits for now,** with every condition that does not hold and its present value: "Waits for: 2 people who were asked and have not approved." During a request it says since when, which try it is and when the next one comes. It needs no agent, and goes on after a restart, because it is worked out from the last look and what is stored.

## An action whose outcome comes later

A comment asks a bot to merge, and a job does it or fails. **The program's `did` then only means that it was asked.** An action is a request if its override has `later`, or if it has `later` in `artifact-type.json` and the program answered `"asked":true`.

```json
"later": {
  "part": "acme/merge",
  "also": ["acme/merge-smoke"],
  "happened": [{ "field": "state", "is": "closed" }, { "part": "acme/merge", "is": "passed" }],
  "minutes": 60,
  "flaky": ["timed_out", "acme/merge-smoke"],
  "real": ["action_required"]
}
```

| Key | |
|---|---|
| `part` | The part that tells how it went, by its exact name |
| `also` | Other parts of the same request. They only tell why. |
| `happened` | What proves it, all together. Without it: `part` passed. For what stands in, `later.happened` of the action whose place it takes proves it too, so a real merge always counts. |
| `failed` | Fields that prove the failure, if there is no part |
| `minutes` | Until there is no answer, 60 if it is not there |
| `flaky`, `real` | [Why it failed](#trying-again): outcomes of the artifact type, or names in `also` |

It needs `part` or `happened`. In `artifact-type.json` it has only `happened`, `failed` and `minutes`, because an artifact type cannot know the names of parts. **Prefer a part.** Fields tell that something is so and rarely that it failed. No text of a bot is ever read for it: a comment is words of others.

### States

| | |
|---|---|
| `asked` | The program did its part. Nobody answered yet. |
| `running` | A run of `part` that is new since the request is at work |
| `happened` | `happened` holds in a look after the request |
| `failed` | No run of `part` that is new since the request is at work, and the newest of them did not pass. Or `failed` holds, or the program [refused](#trying-again). |
| `no_answer` | `minutes` are over, and a look after that found no end. It says whether no run began, one began and never ended, or one passed and the change is not there. If the answer has no `parts`, the last known run stays and it says that nobody can tell. So it does if the artifact is gone, or if nobody could read it for an hour. |

`happened` is looked at first. **`no_answer` is no failure.** An answer that comes later still counts. The owner can also say how it went, as for an action that nobody is sure about.

**Nowhere does such an action read as `did`.** Its state on the page, in `earlier` of `read_artifact`, in the answer of `propose_action` and for a panel is `asked`, and `request` beside it has the state above. A panel gets `{"state":"asked","says":…}` for `orchard/suggest`. A task that waits for a merge still goes only by the repository or by the owner's word, [as before](../../docs/decisions/014-publishing.md). If a bot squashes the work itself and closes the pull request, that proves nothing there, and the owner says it.

### The parts of a reading

```json
"parts": [{ "name": "acme/merge", "version": "9c1d…", "run": "4711", "state": "failed", "outcome": "timed_out", "link": "https://…" }]
```

`state` is `running`, `passed`, `failed` or `skipped`, and `outcome` one of the artifact type's. The answer has every run of the names in `follow` for that `version`, the newest 20 for each. A name without a run is missing. **If the program cannot tell for sure, it leaves `parts` out,** and nobody knows.

- **`run` is another one for each new run,** also for a second try of the same job. If the source gives each message its own number, that is fine too. Orchard keeps the runs that it saw in the look right before the request, and only others count.
- **Look for each name at that version, without a filter.** The pull request artifact type leaves some checks out of `checks`, because GitHub does not count them. A part has to be there all the same.
- **`own` says that the part only reports about a request that stands in for an action.** Leave it out of every field that says whether the content is fit, such as `checks`, `not_passed` and `merge`, unless the source itself demands it. Otherwise a failed merge job makes GitHub call the pull request unstable, `always` does not hold, and no second try is ever possible. If you cannot tell whether that part is the only reason, leave the field as it is.
- GitHub runs a workflow that a comment starts [for the default branch](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#issue_comment), so its job is not among the checks of the pull request. The bot has to set a commit status there. Without one, only fields and `minutes` are left.

### Trying again

**Only a rule "by itself" repeats a request, and only one for an action with `later`.** An ordinary comment is never repeated. `again` in `who` says how often: `{"tries":3,"minutes":5}`. That is also what counts without it, and the sentence of the rule says it. `tries` counts all asks for one version, also those of the owner and of agents. The pauses are 5, 15 and 45 minutes, each three times the last, one day at most. An agent that may ask has the same limit, and a further ask is a draft.

**A definite no is a failed try too.** If the program answers `refused` for an action with `later`, nothing was changed, and that counts as one of the tries. It may say so only if the source itself said no, or if it never asked. Whatever leaves that open is `unsure` and is not repeated.

What Orchard does after `failed`, in this order:

1. **Another version is there.** The count begins anew, and the next ask is about the new one.
2. **`real` names the outcome or a failed part of `also`.** No second try. The task's agent gets the news.
3. **Otherwise it waits for the pause and looks again.** It asks again only if this is the same version, every condition holds, `always` too, it did not happen meanwhile, and no run of any part that `later` names is at work, old or new. A condition of the rule about `part` itself, such as "is missing", is only for the first ask.
4. **A condition does not hold.** If it is about a part that is missing or runs, Orchard goes on waiting. That uses up no try, and the page says for what. If it is about anything else, such as a failed test, a conflict or a reviewer who wants changes, that is a real reason, and the agent gets the news at once. It counts before everything that only holds a try up, in whatever order the rule names them.
5. **Whatever else only holds it up,** such as a run of somebody else, parts that nobody can tell or an artifact that nobody can read, is waited for as well. For all of it together there is one deadline: `minutes` after the try was due Orchard tells the agent once, and still goes on when nothing is in the way.
6. **All tries are used up.** It stands under "Needs you" with each try, its outcome and its link. One tap asks again and begins a new count.

**A next try is bound to what allowed it:** the resulting action with the artifact type's files, the place, and the rule or override that let it happen. If one of them is another one, it is cancelled, and the page says which. That also holds as soon as nobody knows for sure where the artifact is, if the place was known before or the action [is another one at some place](#what-is-different-for-the-owner). For this version only a tap asks again then. A pause only holds it up.

If `flaky` names the outcome, the page says "looks like a fault of the machines". If neither list names it, it says "nobody can tell why", and the limit is the same. If both do, it is `real`.

**A missing job is started by its own action.** `run_ci` in [the example](overrides/acme.json) runs by itself while `acme/e2e` is missing, and the merge waits for that part. Both are rules, so nothing here knows what a job is.

**What is never repeated by itself:** a request without an answer, an action that nobody is sure about, and anything while the project is paused or [ten actions in a row](#who-may-trigger-it) are reached. Each try counts as one of the ten. **"By itself at most once for each version" has this one exception.** After a failure, a new version is a new reason, also if the fields of the rule are the same as before.

### New content, a crash, two at once

- **A change before the bot runs.** Orchard compares the version right before it asks, and cannot do that for the bot. If a stand-in has no `{version}` in a fixed text, its question and the sentence of its rule say: "“Merge” then happens with whatever is there when it runs." With `{version}` they say that only the bot can compare it.
- **Orchard itself sends no later commit** to a pull request while a request that stands in for an action, or the artifact type's own such as a merge in line, is open there. It stays the artifact type's own if the owner only changes its `minutes`, or gives it another name. The page says why, and after `no_answer` the owner first says how it went. The other way round, nothing is asked while a commit is being sent. A request with a name of its own, such as "Run CI", holds nothing up: the commit may be its repair.
- **A new version meanwhile.** Orchard goes on following the request for the old one with `follow`, whose `version` stays the old one. A field that is `perVersion` says nothing about it then, and neither does a part of the new version. The others, such as `state` and `in_queue`, still count. If that decides nothing, it ends as `no_answer`. Until it has ended, there is no other request. If it then happens, the page and the news say that the content changed after it was asked, and name both versions.
- **A crash before the answer to `act`** leaves the action unsure, as today. `did_it` with the same operation decides. `did` makes a request that was asked at that time, with the runs that Orchard kept before it. `did_not` is a try that failed. **Without a trace it stays unsure and waits for the owner,** also if Orchard died before the comment was written, or the answer of the merge queue was lost. Nothing promises more.
- **A crash later** changes nothing. State, deadline and next try are stored, and the next look goes on. What ended while Orchard was off is found then. A deadline that passed meanwhile counts only after that look.
- **No task is linked any more.** Orchard goes on looking until the request has an end, and asks for nothing more there.
- **Two at once.** For one artifact and action only one can be open: unsure, `asked`, `running` or `no_answer`. A second one is refused with the time of the first. "Try again" after `no_answer` is the owner's tap and names the risk of doing it twice, and from then on only the newer one is followed. If a run of a part that `later` names is at work, and nobody asked for it through Orchard, a request waits for its end, and a tap is refused with its link. **What stays:** a run that begins only after the next ask, but belongs to an earlier try or to somebody outside of Orchard, looks like one of the newest request. Its outcome counts for that one.

### News

| Event | `suggests` | When |
|---|---|---|
| `request.happened` | `observe` | The artifact type has its own event for the change |
| `request.failed` | `wake` | Orchard will not try again by itself now: a real reason, no rule, or the last try |
| `request.no_answer` | `batch` | Once. It also stands under "Needs you". |

No artifact type can have these names, because of the dot. They can be chosen in `link_artifact` and `wait_for` like others. The action, the state, `why` (`real`, `flaky`, `unknown`, `last_try`, `waits`), the outcome and the names of the parts are facts. **The link to the job and every text of the source stand in `othersWrote`.** A failure that Orchard tries again itself is on the page only. Whether an agent starts is up to [decision 003](../../docs/decisions/003-dispatch.md), as for any news.

The change itself comes as news like any other, without `doneHere`: Orchard only asked for it.

## Create

An action needs something that is there. `creates` is for what is not:

```json
"creates": {
  "from": "commit",
  "title": "Open a pull request",
  "says": "Opens it from the accepted commit, which Orchard has pushed.",
  "input": [
    { "name": "title", "title": "Title", "type": "text" },
    { "name": "text", "title": "Text", "type": "long_text" },
    { "name": "draft", "title": "As a draft", "type": "yes_no" }
  ],
  "changes": "A pull request with the title {title} is open.",
  "risk": "Mails about it cannot be taken back.",
  "seenByOthers": true, "canBeUndone": false
}
```

**`from` is only `commit` for now, and then the input is exactly these three.** Something that needs no commit, such as a ticket or a message, gets another word there later. Its name is `create`, so an artifact type with an action of that name cannot have `creates`. It stands in no list of actions, so no rule for actions counts for it. [Who may open one](#who-may-open-one-without-the-owners-tap) is a setting of its own. [What is different for the owner](#opening-a-new-one) at one place counts for it too.

**Orchard keeps the push. The artifact type never gets the code.** It gets one question, only after the branch is there:

```json
{"format":1,"question":"create","place":"github.com/acme/site","commit":{"id":"9c1d…","branch":"orchard/new-menu","base":"main"},"input":{"title":"New menu","text":"…","draft":true},"operation":"…"}
```

It answers `did` with `made` (`id`, `title`, `link` and the same `place`), `refused` or `unsure`. It says `refused` if it knows no such place. With `did` it promises nothing: **Orchard looks at the place itself** whether a pull request has this branch and this commit, and only that counts. After a lost answer the artifact type gets no second question before ten minutes are over, also if the owner taps "Finish".

| After a stop | What Orchard does |
|---|---|
| Before the push, or in it | The owner taps "Finish". Orchard pushes the same commit with the same ID, or finds it there. |
| Before the answer to `create` | Looks. Found: it goes on. Not found: that proves nothing for ten minutes, and "Finish" is refused until then. After that the owner decides. |
| Opened, but not linked | Asks `find` with the address, and links what has **exactly this address as its `link`**. Anything else is not linked, and neither is an `id` that Orchard already knows with another address. Only this is repeated, each time later, once an hour in the end. |

**First Orchard stores the pull request that it looked at itself, and then it links it** with the role "The pull request of this work". From then on its news comes to the task, and the choices for this artifact type count for it. The task shows one card for both. Until then the card says that Orchard does not follow it yet. A link that the owner ended never comes back by itself.

**The link is confirmed if the yes that opened it named the artifact type and it is what the owner sent,** also if `gh` opened it. When Orchard first saw it, it was open, had exactly the commit that was sent, and was a draft or none as the owner said. With another commit on top, or without the draft, the page says what is there, and the link waits for the owner's word, so no rule acts there. **The same goes if somebody else may have opened it.** After a lost answer, or if somebody was faster, the right branch and commit prove nothing. It counts as the owner's if the `link` in `made` has its number, or if the owner's account opened it with exactly the title and text that were sent. The same goes if the yes named no artifact type, because none was allowed at that moment or the pull request is older than this. If it named one that may not run right now, Orchard waits for that one and asks no other.

**A later commit keeps that yes,** also if nobody has linked the first one yet. The page names before each of these taps what a rule lets happen by itself then.

**Who opens it stands in the project's settings:** an artifact type that can, or GitHub's program `gh`. Without a choice it is the only allowed artifact type that can, and otherwise `gh`. An artifact type whose program finds no sign-in refuses, and Orchard never takes the other way by itself. If the owner chooses another one after they read what would be sent, nothing is sent, and "Finish" is refused too. The same goes if how the artifact type opens it became another one: its files, its settings there, or what the owner changed about it. **Orchard compares all of this once more right before the artifact type or `gh` is asked,** because the push before it can take minutes. Then the branch is there and nothing is opened, and the page says so and offers to send it anew. If the owner chose an artifact type that may not run right now, nobody opens one either.

### An agent asks for one

There is nothing to send before the result is accepted, and by then the worker's run is over. So a wish waits, and not the agent. The tool is `create_artifact`, for a worker and the Lead. It opens nothing and does not end the run.

| Input | |
|---|---|
| `task` | Only for a Lead, and required then. A Lead can ask only for work that somebody handed in. |
| `change` | Only for a Lead, and required if the design names [several changes](../change/README.md): the name of one. A worker asks for the change that it builds. |
| `input` | A list of `name` and `value`, as in `propose_action`: `title`, `text`, `draft`. What is left out is what the owner would see without the wish. A name that the owner fixed is refused. |
| `why` | One sentence for the owner |

There is no `artifactType`, because the owner chose who opens one. The answer has `state`: `waits` (for the acceptance), `asks` (the owner), `sending`, `opened` with `artifact` and `link`, `declined` or `old` with `why`. It never says "opened" for something that is only asked for.

- **The owner sees it where they decide:** under "Needs you" once the whole task is accepted, on the page of the task, and in the form of their own Create. The words of the agent stand there as the agent's. One tap puts Orchard's own in their place.
- **Its words do nothing.** Orchard takes apart what calls people, closes issues or skips checks, before it keeps them.
- **The same wish twice is one,** and another one of the same task takes its place. Whoever then asks for the first one again, as after a lost answer, hears `old`. Once something was sent, the answer says how that went.
- **It is about what this run hands in.** It is out of date, says so and cannot be sent if the result is sent or taken back, another run works on it, other files were accepted in the end, the task is dropped, or the place, who opens it there or how changes, also if the owner hides it.
- **The owner's no holds for the task,** or for that one of its changes. No right of theirs opens anything for it, whatever files come later, until they send something themselves or let the right count there again. Whoever asks for the same files again hears `declined`. After something new was accepted it can be asked for anew, and that waits for the owner's tap.
- **Putting away what is out of date decides nothing.** The tap is refused if it is not out of date any more.

### Who may open one without the owner's tap

The project's settings have the choices of every action: only me, the Lead, the worker, by itself. **The owner says yes to one sentence that Orchard writes.** It names the repository, the branch, who can read it, the author, the account that opens it, whether it is a draft, whose words are in it, and what can then happen by itself. The Lead or the worker still has to ask. By itself means every task. The right is there only for an artifact type that has its token from `gh` or none, because Orchard has to know whose it is.

It opens one only for a result that was accepted after the yes, or that somebody asked for since, and only the first one of a task. [Decision 014](../../docs/decisions/014-publishing.md#a-right-that-the-owner-can-give) has what else has to hold. If something speaks against it, nothing leaves, and it waits for the owner with the reason. **Orchard asks once more after the push, right before it opens anything.** If the owner said no, changed the right or paused the project in that time, the branch is there and nothing is opened. An override cannot give this right, because it knows no place, no readers and no author: `who` of `create` can only be `owner` there.

## What is different for the owner

A company calls a column "Shipped", merges only through its bot, or wants one repository handled in another way. **No artifact type has to know that.** The owner says it in an override: one JSON text for one artifact type, with [this schema](override.schema.json) and no code. This one is whole:

```json
{
  "format": 1,
  "artifactType": "orchard/pull-request",
  "defaults": { "actions": {
    "create": { "starts": { "draft": true } },
    "run_ci": { "title": "Run CI", "does": "comment", "with": { "text": "/ci run" } },
    "close": { "hide": true }
  } }
}
```

[A ticket](overrides/ticket.json) has other names of columns, and one project has others again. The artifact type of that ticket does not exist. [Acme’s Jira](overrides/jira-acme.json) does the same for [one that does](../../artifact-types/jira-ticket). [A made-up company "Acme"](overrides/acme.json) merges only by a comment to its bot, and starts one job itself if it is missing. It also begins each [new one](#opening-a-new-one) as a draft.

An override can name, hide, fill in and allow the actions, add some, name the fields and their values, and fill in the settings. Nothing else of an artifact type can be changed: not its fields' meaning, `always`, `possibleIf`, `protects`, `risk`, what it reaches or its program.

### Layers

| | Where it stands | |
|---|---|---|
| 1 | `artifact-type.json` | The start |
| 2 | `defaults` | Everywhere |
| 3 | `places.<place>` | One repository, project or file |
| 4 | The [choice on the page](#who-may-trigger-it) for a project, a task, an artifact | Only for who may trigger what |

**The narrowest that says something counts, value by value.** `with`, `starts`, `later`, `settings` and `valueTitles` go key by key. `who` counts as a whole, because half of a permission is none that somebody gave. **If a narrower layer names another `does`, that action begins anew:** nothing of `title`, `says`, `with`, `starts`, `later` and `who` comes from the wider ones.

The page says where each value comes from, such as "from you, everywhere" or "from you, for github.com/acme/handbook".

- If an artifact type has `place` and an artifact says none, the defaults still name and fill in the actions, but nothing in the override lets anybody but the owner act there. An exception for the place could forbid it. **An action that is another one at some place, or that is hidden there, then happens by no rule at all,** also by one of the project and also if the owner saved it just now. The owner can still do it, and the question says that nobody knows for sure where this is.
- **When an artifact moves, all automatic actions wait for the owner to confirm its new place**, even actions that are the same everywhere. This includes a first reading that disagrees with `found`. The page lists what can happen after confirmation. If the source stops naming a place, there is nothing to confirm and automatic actions wait. Returning to the last confirmed place needs no tap. The owner can still act by hand.
- If no artifact is from a place that the override names, the page says so. That finds a wrong spelling.

### What an action can say

| Key | |
|---|---|
| `hide` | Nobody can see or trigger it: page, panel, agent, rule or moment. `false` in a narrower layer brings it back. |
| `title`, `says` | Other words |
| `does` | The action of the artifact type that really runs |
| `with` | Inputs that are fixed. The question shows them, and nobody can change them there. In a text, `{version}` stands for the version that the yes is about, such as `/merge {version}` for a bot that compares it. |
| `starts` | Values that a form begins with, and that count if an agent leaves the input out |
| `who` | Who may trigger it, with the words of the [page](#who-may-trigger-it): `may`, `conditions`, `input`, `everyHours`, `when` for a [ready-made choice](#ready-made-choices) and `again` for how often a request is [tried again](#trying-again) |
| `later` | The action is a [request](#an-action-whose-outcome-comes-later) |

**In `who`, a condition can also be about a part** by its exact name: `{"part":"acme/e2e","is":"missing"}`. The states are `missing`, `running`, `passed`, `failed` and `skipped`, for the present version. `missing` holds only if the program answered about it, and otherwise nobody knows. The page shows such a condition and does not offer it, because the artifact type cannot know the names.

An action has a name of its own, such as `run_ci`. Then it is one more. Or it has **the name of an action of the artifact type and another `does`. Then it stands in for that one,** and nobody can reach the real one there, also not under another name.

**What stands in has to meet what both need.** For `merge` with `"does":"comment"`:

- `always` and `possibleIf` of `merge` and of `comment` hold together. So a rule can only let it happen while GitHub calls it ready and nobody wants changes.
- The question shows the `risk` of both, and `protects` of the one that runs. `seenByOthers` holds if one has it, `canBeUndone` only if both have it.
- `suggests` and `choices` are those of `merge`, and its `later.happened` proves the request too.
- The question also names each of `always` that is not so now, or that nobody knows, such as "“Can it be merged” is “not yet” now." The owner can act all the same.
- **No program can compare the content for a bot.** So the question and the rule say: "“Merge” then happens with whatever is there when it runs." With `{version}` in a fixed text they say that only the bot can compare it.
- **Its words are no way around it.** If an agent may write comments, it could write `/merge` itself. So whatever an agent sends with the same order in it is a draft for the owner, whatever the rule for comments says, and the draft says: "The worker wrote words that do the same as “Merge”." That holds for the same `does` and for every other action with `canAsk`, such as an answer. Whose action the words belong to makes no difference: one that stands in, one of the artifact type whose text the owner filled in, or one with a name of its own, such as `run_ci`, also if the agent may trigger that one: then it triggers `run_ci`, where `everyHours` and the conditions count. **An order is known by its command, such as `/merge`, by whom it mentions, such as `@acme-bot`, and by the first word of its line, such as `bors`.** Whatever else stands in it does not matter, nor where in the text it is, such as in a quote or a comment of HTML, nor upper and lower case or signs that nobody sees. That makes some drafts too many, and misses no order. A bot can know other words for the same thing, so the page says where the owner lets agents comment: "With “Write a comment” an agent can also give orders to bots that listen there."

### Opening a new one

[`creates`](#create) is an action with the name `create`, with `title`, `says`, `with`, `starts` and `hide`, everywhere or for one place, and its program gets the `settings` of that place. The place is the repository that the project's work goes to, and GitHub itself confirms its name before each question. If it is called something else there now, nothing is sent.

- **Hidden, or an entry that does not fit any more, means that nobody opens one there,** also not `gh` in its place. That stays so while the files of the artifact type changed or cannot be read. The owner can still choose `gh` in the project's settings.
- `with` can fix `draft`, `title` and `text`, and `starts` say what they begin with. These are the owner's own words, so Orchard takes none of them apart, and the page names each that would call somebody or close an issue. `{version}` is refused, because nothing is there yet.
- Nothing can stand in for it, and no action can have `"does":"create"`. `who` can only be `owner`, because [this right](#who-may-open-one-without-the-owners-tap) names a place, its readers and an author.
- **It is no request,** so it has no `later`, and nothing opens one a second time by itself. If nobody knows how it went, Orchard [looks there](#create), so the owner is not asked whether it happened.

### Where it is kept, and the owner's yes

Orchard keeps the text in its own data, never in a project and never beside the artifact type. Settings, Artifact types, the type, "Show the file" takes a file or a pasted text and gives the present text back as a file. **Orchard does not watch the file that it came from.**

Before the yes, the page shows the whole text and in words what it changes: each action that is new, stands in, is hidden or can happen without a tap, and for which tasks something would happen at once. The yes is for exactly this text and names the override that it takes the place of, so two open pages cannot undo each other.

"Everywhere" and "In github.com/acme/site" under "Who may trigger it" write only `who` into the same text, with the same question. So there is one place for it, and no second list of rules.

**One tap still ends all rules of a project.** For each action that the override allows somebody, it saves "Only me" for that project.

Taking all of it away has the same look first and is a yes to the files of the artifact type too, because older rules can act again.

**Refused, with the line and the reason, also at a hidden action:** an artifact type that is not there; a name that is none of the artifact type; `does` that names an action of the override, or one that something stands in for there; a value that the input or setting does not take; `places` without `place`; a condition on a field that is not closed; by itself with an input that has no value, or without a condition; a condition in `who` on the `part` or `also` of a stand-in, because it only reports about itself; `later` for an action without `canAsk` or `later`; a `part` without `parts` in `artifact-type.json`; `who.again` without `later`; more than 64 KiB, more than 32 actions, or two places that differ only in upper and lower case.

### After an update of the artifact type

The override stays. The page that asks for the yes to the new files shows it beside them, and that yes is for both. **An entry that does not fit any more rests alone, with the reason,** such as "The artifact type has no action `comment`." or a condition on a field that is gone. If it stood in for `merge`, there is no merge here until the owner repairs it. Orchard never falls back to the real one, because that one could be exactly what the company forbids. If nobody can read the text at all any more, every action of the artifact type rests.

A yes to an action, and a rule for it, rests on the digest of the artifact type's files. **If the override says something about this action at this place, it is the digest of those files and of the resulting action together,** without `who`. The settings that are other ones there belong to each action, because its program gets them. So another text for "Merge" lets the rules about merging rest, and no other rule. What readings are compared with stays the digest of the files alone.

## Moments

`linked`, `unlinked`, `phase_started`, `result_ready`, `result_accepted`, `task_done`, `task_dropped`. Orchard tells the artifact types that asked, for each artifact that is linked to that task. Each moment has an ID, and names the task, the phase and the version.

The program can answer with `proposals`: an action, its input and why. Each is a card for the owner, and [a rule](#who-may-trigger-it) can never come from one. Orchard may ask about a moment again after a crash, so give the same answer for the same ID. If it gives no answer, Orchard asks five times in all, each time later. The same proposal for the same version is not made twice, also if the owner said no to it. It goes away when its reason is over: the task was dropped, the result was sent back or replaced, the version is another one, or the link is gone. What you propose because a task was dropped or a link ended stays until the owner takes the task up or links it again. `phase_started` comes once for a phase, and not for each run that goes on with it. A moment never waits for an artifact type, and an artifact type cannot stop one. So never use it to clean up.

## The panel

`panel.html` is one file with its own markup, styles and scripts, 1 MB at most. Orchard shows it in a closed frame: an origin of its own, no network, no access to the page, its sign-in, other artifacts or other frames. Without a panel Orchard draws the fields and entries. The fields always stand beside it, so a panel can add to them but never hide them.

**A panel cannot approve.** No message of it means yes, and nothing that it draws counts for anything. It names no artifact, because Orchard knows whose panel it is. It cannot see who may trigger an action, and it cannot set it. The frame always says whose panel it is.

### What it can say

Both sides use `postMessage` with JSON-RPC 2.0. The words are a part of [MCP Apps 2026-01-26](https://github.com/modelcontextprotocol/ext-apps), so a panel can use its library, and two are Orchard’s own. A panel sends [one of these](panel.schema.json), and anything else is refused:

| Method | Effect |
|---|---|
| `ui/initialize` | The first word. The answer has `hostContext`, with `theme` (`light` or `dark`) and `styles.variables`, the colors, fonts and corners of Orchard under the names of MCP Apps |
| `ui/notifications/initialized` | It is ready. Orchard sends the artifact |
| `orchard/suggest` with `{"action":"set_percent","input":{"percent":25}}` | Orchard opens **its own** question outside of the frame, with this input filled in. The answer comes once the owner decided |
| `orchard/look` | Orchard looks again, once in ten seconds at most |
| `ui/open-link` with `{"url":"https://…"}` | Orchard asks whether to open it. The address has to stand in the artifact: as a `link`, or as a whole text anywhere in `data` |
| `ui/notifications/size-changed` with `{"height":420}` | How high it wants to be. Orchard follows once, before it shows the panel, up to a limit. After that nothing around the frame moves because of it, and a longer panel scrolls. The owner can make it larger while there is more of it. So go on saying the height when it changes |
| `ping` | An empty answer |

The smallest beginning. Orchard answers the first line, and then the panel sends the last one, which has no `id`:

```json
{"jsonrpc":"2.0","id":1,"method":"ui/initialize"}
```

```json
{"jsonrpc":"2.0","id":1,"result":{
  "protocolVersion":"2026-01-26","hostInfo":{"name":"orchard","version":"1"},
  "hostCapabilities":{"openLinks":{},"experimental":{"orchard/suggest":{},"orchard/look":{}}},
  "hostContext":{"theme":"light","locale":"en-GB","platform":"web","displayMode":"inline","availableDisplayModes":["inline"],
    "containerDimensions":{"width":412,"height":416},
    "styles":{"variables":{
      "--color-background-primary":"light-dark(#ffffff, #1a2923)","--color-background-secondary":"…","--color-background-tertiary":"…",
      "--color-text-primary":"…","--color-text-secondary":"…","--color-border-primary":"…","--color-border-secondary":"…","--color-ring-primary":"…",
      "--font-sans":"…","--font-mono":"…","--border-radius-sm":"6px","--border-radius-md":"8px","--border-radius-lg":"12px"}}}}}
```

```json
{"jsonrpc":"2.0","method":"ui/notifications/initialized"}
```

Each color has both themes in it, so set `color-scheme` to `theme`, or the light one always counts.

**A message of a panel has 65,536 characters at most,** counted over all of it as JSON, with `jsonrpc`, `id` and `method`. A larger one does nothing, and is answered with an error if it has an `id`. What Orchard sends has no such limit: the artifact alone can hold 256 KB of `data`.

`orchard/suggest` and `ui/open-link` only work right after a tap or a key in the panel. A suggestion can name a `draft` that waits for the owner, and Orchard then opens that one. Its answer is `{"state":"did","says":"…"}`. `state` is `did`, `asked`, `refused`, `unsure` or `declined`. `asked` is no `did`: the change [comes later](#an-action-whose-outcome-comes-later) or not at all, so show it as asked for, and read the artifact for what became of it. If Orchard did not open its question at all, the answer is an error with a sentence.

### What it hears

| Method | When |
|---|---|
| `ui/notifications/tool-input` | Once, before the first artifact. It is empty |
| `ui/notifications/tool-result` | First, and after each look. `params.structuredContent` is the artifact |
| `ui/notifications/host-context-changed` | The theme or the size changed |

The artifact:

```json
{
  "title": "new-menu", "link": "https://…", "version": "v7", "state": "known", "readAt": "2026-12-25T09:30:00Z",
  "fields": { "percent": 10 },
  "entries": [{ "id": "c1", "sort": "Comment", "text": "…", "by": "Kim", "at": "…", "link": "https://…", "place": "src/menu.ts:12", "replyTo": "c0", "edited": false, "ours": false }],
  "news": [{ "event": "changed", "says": "The switch was changed", "at": "…", "version": "v7", "was": 5, "is": 10 }],
  "drafts": [{ "id": "…", "action": "set_percent", "input": { "percent": 25 }, "why": "…" }],
  "actions": { "set_percent": { "input": { "percent": 10 } } },
  "data": {}
}
```

`state` is `new`, `known`, `unknown` or `gone`. With `unknown` everything else is from `readAt`, so a panel should not show it as new. A field without a value is absent. `entries` have the newest `at` first. Those without a time come in no order that you can rely on, so sort them yourself, such as by `place`. `data` is what the program gave, and `null` without it. `news` are the newest 20 [events](#events) that Orchard made, the newest first. With an entry, `entry` is its ID. It may be closed and opened at any time, so what the owner types in it can be lost.

**`actions` has every action that the owner has here, with what Orchard’s own question about it begins with at this place.** That is the owner’s value if they chose one, or else what the artifact type says. An action that they hid is absent, and so is an input that has no first value or that is [fixed](#what-is-different-for-the-owner). So do not make up a value that only counts in some places, such as the way to merge: take it from here, or leave it out, and Orchard fills in the same. An older Orchard sends no `actions`, and a panel that does not know them can go on as before. Whatever a panel suggests only stands in the question. It never takes the place of a fixed value, and the owner sees it before anything happens.

### How to write one

- **Scripts stand in `<script>` elements of the file.** Orchard allows exactly those. `onclick="…"`, `eval`, scripts added later and an `import` do not run. Pictures and fonts are `data:` addresses.
- **Write `<script type="module">`.** In any other script names such as `top`, `status` and `name` belong to the browser already, and one that takes them ends with an error or does something else.
- **An action about one entry begins at that entry.** Put its button there and suggest it with the entry's ID. If its input [names an entry](#an-input-that-names-an-entry), Orchard's own question has a list to choose another one from.
- **Text of others is data.** Use `textContent`, never `innerHTML`.
- **Orchard’s green and amber are not among the colors.** They mean “Orchard” and “needs you”, so a panel uses its own or none.
- **It works with the keyboard, at 320 pixels and in both themes.** The owner may be on a phone.
- **Draw first, then say how high it is.** Only the last height before Orchard shows the panel counts, which is a moment after `ui/notifications/initialized`. A panel out of sight has time until it says its first height or somebody sees it.
- **A new `tool-result` can come at any time.** Compare it with the last one and draw only what is different. If everything is drawn anew, the owner loses what they try out, and the keyboard its place.
- **A suggestion can wait.** For five seconds after a tap somewhere else on the page nobody can tell where the last tap was. Orchard then shows a line that the panel wants something, and its question only after a tap on that.
- **It says its first word within six seconds.** Otherwise, and if it sends more than 60 messages in a second, takes the keyboard while the owner types elsewhere or hangs the page, Orchard closes it and does not open it by itself again.
- **Before the owner’s tap nothing has happened.** So its buttons say “Suggest” or end with “…”, and never “Done”.

[The panel for pull requests](../../artifact-types/pull-request/panel.html) is a whole one to begin with.

### What the frame cannot close

Tests try every way out that we know, in Chrome and in Safari’s engine ([the list](../../web/tests/panel/trial.ts)). In Chrome nothing got out. **In Safari a panel that is made for it can still send what it shows to somebody else**: over WebRTC from a frame inside its frame, or by opening a connection to a name it chose. It can also take the page back in its history. It can reach nothing but its own artifact there either, and it can do nothing in Orchard. Its program could send the same anyway, because it runs with the owner’s rights. So the page says it where the owner agrees to an artifact type.

## Who decides

| | Artifact type | Agent | Lead | Owner |
|---|---|---|---|---|
| Attach an artifact type and allow its program | | | | yes |
| Link, and choose what is wanted | | for its own task | for its project | yes |
| Propose an action | in a moment | for its own task | for its project | yes |
| Let one action happen | | if the owner chose so | if the owner chose so | yes |
| Ask for a new one | | for its own task | for its project | |
| Let a new one be opened | | if the owner chose so | if the owner chose so | yes |
| Set a rule | | | | yes |

## Try it

`orchard check-artifact-type <folder>` checks the files and plays the [cases](case.schema.json) in `cases/` against the program, without Orchard's data and without the network. Each case has steps, and each step a question, the answers and, for a look, the events that Orchard makes of it.

- `files` are written to an empty folder before the step, and `{folder}` in every text is that folder. A text is the content as it is, an object is written as JSON with its fields in any order, and `null` takes the file away, which fails if it is not there. For a file that is missing from the start, leave it out. In `filesAfter` a text has to be the same, an object is compared as JSON, and `null` means that there is no such file. What files cannot show, such as a link or a lock, needs a test of your own.
- **Requests to the outside are recorded too.** If `ORCHARD_OUTSIDE` is there, the program sends each request to `$ORCHARD_OUTSIDE/<the whole address>`, such as `http://127.0.0.1:4000/https://api.example.com/items/7`. It gets the answer that stands in `outside`. Each answer is for one request. If the same one is sent twice, the first gets the first answer. A request that is not there fails the case, and so does one that was not sent. Without `method` it is a `GET`. `sends` is what has to be in the JSON that it sends, and other fields may be there too. Orchard itself never sets this variable.
- Programs in `cases/bin` come first in `PATH`, for an artifact type that uses a command line tool. **They also do what a case cannot say,** such as the time of a file or one that is too large to write down: give one the name of the program in `command`, such as `python3`. It reads the question, prepares the files that it names, and hands the question to the real program by its full path.
- `HOME` is an empty folder, so a case never rests on what is on your computer. If your `node` or `python3` is a small script that looks for the real one in your home, name the folder of the real one in `PATH`. `ORCHARD_TOKEN` is `a-recorded-token`.
- An input that [names an entry](#an-input-that-names-an-entry) is checked in `act` and in proposals once the case has looked at that artifact, against what its looks have read and what is not known to be gone.
- `events` are those of all artifacts of a look. Without it the case says that there are none.
- The artifact type passes if every case fits, and if there is one for each of these: `find`, a reading, an `unknown`, each event, each moment, for each action a `did` and a `refused` for an older version, for `creates` a `did` and a `refused`, for `ends` both and a `did_it` with and without a deletion (a source without receipts can answer `unsure` after a deletion if the preceding step did it for that ID, version and operation, with no intervening file changes), and for one with `didIt` that question once after it happened, with `did`, and once without a trace of it, with `did_not` or `unsure`. With `contains` it also needs each of the three answers, `change.arrived` and `change.left`. With `measures` it needs `measured` once, and once a time of which it knows nothing, without it. With `logs` it needs a whole log, one that is not whole, and once a time of which it knows nothing, without it. With `checks` it needs `whyFailed` once.

A yes from `check-artifact-type` says that Orchard and the artifact type understand each other. It does not say that the artifact type is harmless.

## What an artifact type supports

Format 1 optionally names the service (one line of up to 30 characters, excluding
“Orchard”) and declares `supports`. See the [recorded proposal](readings/outside-git.json)
and [pull request](readings/pull-request.json). Only the examples wrap a manifest,
optional question and answers in one object.

* `family` selects a view. A change request can have form `pull_request`, a work
  item `ticket` or `incident`, and a configuration `feature_flag`. Conversations,
  log sources, rollout plans, rollouts and custom types need no form.
* `state.field` names a choice. Optional `final` lists terminal values and
  `again` names a numeric count of verified reopenings. Use only the current
  fields. Absent or unfamiliar means unknown.
* A local entry event can have role `review_requested`. Give each request a
  stable entry ID, a verified person or team in `for` if known and `about` only
  for a known version. Pending reviewers use `subject` and `requested` independently.
* `supports.parts` lists the sections of `reading.details.parts`. This is
  independent of followed check runs in `reading.parts`. Complete and partial
  carry items. Unsupported, denied and unknown carry none. An omitted section
  is unknown. Only complete with no items proves absence. Targets have unique
  local IDs. Discussion refers to entries in this answer.
* Give `voterType` alongside `voter` when the source identifies a `person`,
  `team` or `app`. Without it the page shows the ID alone. Only a matching
  type and ID can join a vote to a request or a display name.
* Mark a vote `counts: "yes"` only when the source identifies it as this
  person’s eligible current position for the given version. Mark history and
  ineligible votes `"no"`. Order proves nothing. On GitHub a current request
  for changes still counts after a push and keeps its original revision.
  An approval must be for the current head. A check on a test merge of the
  reading’s current head and declared basis may give `testMerge: true` with
  the actual test commit as its version.
* If access to the whole source is refused, answer `unknown` with `denied: true`.
  Orchard withholds the saved contents until an authorized reading. An outage
  leaves the previous reading visible with its age. If only one section is
  refused, give that section status `denied`. A comparison can also report
  this refusal. It hides the saved section until an ordinary reading restores it.
  A refused discussion also withholds its comments from pending delivery.
* Only return a diff when `look.artifacts[].diff` asks for that exact version.
  Optional `supports.basis` names a text field holding the exact comparison
  revision. Without this declaration, the version alone identifies the comparison.
  Keep `actsAs` stable and distinct across accounts. Budget the entire answer
  within 256 KiB and report partial if cut.
* Display data grants no rights. Stage input bindings remain reserved and refused.
