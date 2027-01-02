# Bundle, format 1

A bundle is a folder that adds things to Orchard from outside its repository. It holds what a private setup needs and cannot publish. `orchard serve --bundle <folder>` attaches one, and several if repeated. **So far only its packs count. Orchard checks the other parts, lists them as not used and starts none of the programs.** [Decision 010](../../docs/decisions/010-private-extensions.md) has the reasons, and [What would you need](needs.md) is a page to fill in, complete in itself. The [example](example/bundle.json) is fictional.

```text
example/
  bundle.json                                 what the bundle contains
  packs/example-tools-incidents/              a pack: skills and workflows
  extensions/runbook-check/                   an extension: a program that reports
  kinds/incident.json                         replaced, see below
  connectors/incident-desk/                   replaced, see below
```

**[bundle.json](bundle.schema.json)** has `format` (1), `name`, `version`, `description`, and up to four lists: `packs`, `extensions`, `kinds`, `connectors`. A list that is left out is empty. Only what is listed is loaded, so the folder can also hold a README, tests or anything else.

| Part | Format | Runs as a program |
|---|---|---|
| Pack | [Pack](../pack/README.md), unchanged | No |
| Extension | [Extension](../extension/README.md), unchanged | Yes |
| Kind, connector | [Replaced](#something-outside-a-ticket-a-flag-a-pull-request) | Never |

**Names.** The bundle's name has at least two words, such as `example-tools`. Orchard's own packs have one word. So a newer Orchard can never take a name that a bundle uses. A pack in the bundle is named like the bundle or starts with its name and a hyphen. A skill cannot be called like one of Orchard's own, such as `work-on-orchard`. Names on the disk count with their capitals, also on a Mac, because the same bundle has to fit on Linux.

## Something outside: a ticket, a flag, a pull request

**Write an [artifact type](../artifact/README.md), in a folder of its own.** That works today, and `orchard check-artifact-type <folder>` checks it. A bundle cannot bring one yet, so [name its folder to Orchard](../../artifact-types/README.md).

`kinds` and `connectors` in a bundle are an older proposal, which [decision 018](../../docs/decisions/018-artifacts.md) replaced. `check-bundle` still accepts them, by the schemas of [a kind](kind.schema.json) and [a connector](connector.schema.json), of [what it would be asked](read.schema.json) and of [what it would answer](seen.schema.json). Nothing runs them and nothing will, so write no new ones.

## Refused

A bundle fits as a whole or not at all, and Orchard says why in one sentence. The format is looked at first, so a newer bundle is called newer and not broken:

> bundle.json has format 2, and this Orchard reads format 1. Update Orchard, or go back to an older version of the bundle.

[refused.json](refused.json) lists what must be refused. `rule` marks what no schema can see. A refusal never repeats what stands in `token`, because somebody may have pasted one there. Of everything else it repeats a name only if it is one plain word, so a bundle cannot speak as Orchard. Orchard starts all the same, without that bundle. Names of files in the bundle are never links. The bundle's own folder may be reached through one, and Orchard shows the real path.

**To see what is attached,** open Settings, then "Workflows". A folder that was refused comes first, also one given with `--packs`. Below stand the parts that nothing runs and the text of every skill, word for word.

**To check a bundle of your own,** in its own tests or before an update, run this from any folder. It is the only check that counts, because it uses the [rules of the start](../../crates/packs/src/bundle.rs). It changes nothing and starts no program. It exits with 0 if the bundle fits.

```sh
path/to/orchard/target/release/orchard check-bundle path/to/your/bundle
```

## Begin your own

Copy the [example](example/bundle.json) into a new repository, outside of Orchard's. Take away `extensions`, `kinds` and `connectors` with their folders. Give the bundle your own name in `bundle.json`, and rename the pack, its folder and its entry to match. Then check it.
