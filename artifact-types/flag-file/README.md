# Local flagd flag

Python 3.9+ on macOS or Linux with a filesystem supporting atomic exchange.
No packages, service or account. From this folder, try a disposable copy.

```sh
folder=$(mktemp -d)
cp example.json "$folder/flags.json"
printf '{"format":1,"question":"find","text":"%s/flags.json#menu"}\n' "$folder" | python3 -B main.py
printf '{"format":1,"question":"look","artifacts":[{"id":"%s/flags.json#menu"},{"id":"%s/flags.json#banner"}]}\n' "$folder" "$folder" | python3 -B main.py
python3 -B check.py
```

Use the absolute path followed by the last `#` and the percent-encoded key
(`#` in a key becomes `%23`, `%` becomes `%25`). The canonical path and key
identify a slot. A symlink resolves once. Repointing it cannot redirect an
approved write. A symlink substituted at the canonical path is unknown.
Hard links are refused because replacing one name would split the file.
Moving the file removes the old slot. Link the new path explicitly. Reusing
the old path and key reuses that slot, so unlink before repurposing it.

## What the numbers mean

Uses flagd's [definitions](https://flagd.dev/reference/flag-definitions/),
[JSON schema](https://flagd.dev/schema/v0/flags.json) and
[fractional specification](https://flagd.dev/reference/specifications/custom-operations/fractional-operation-spec/?h=targeting).
Supports flag maps and arrays. This is a focused reader, not a schema validator.
Use well-formed flagd files with single-line names. Flags too large for panel
data are unknown. A disabled flag uses the caller's fallback. Even at 100%,
a bucket weight describes the rule, not observed traffic.

Only a direct fractional rule with distinct known buckets, literal nonnegative
integer weights (omitted means one) and an implicit seed, simple var or cat
is summarized. Other rules show as more complex. The first bucket supplies
`variant` and `percent`. The panel shows the weights in the rule. An enabled
flag can serve its default when the rule gives no answer. A zero weight for
that default leaves its share unknown, including for a rollout.

Setting any share keeps
the other buckets in proportion, refusing unrepresentable weights or an
ambiguous redistribution from 100%. Changing weights can reassign users.

For the example, save an owner rule on **Reach more people in steps** with
state on, targeting fractional, variant fixed to `new` and percent
`{"from":"percent","step":10,"atMost":95}`. Choose the interval in Orchard.
The action checks the name, position, state and direction again. A repeating
decimal may need a manual share first.

**The version is the one of the flag, not of its file.** It covers everything
that stands at the flag and the rules in `$evaluators` that it refers to, also
through one another, and the `flagSetId` of the whole file, which says for whom
its flags are, unless the flag has one of its own. So several flags can share a
file, each with a schedule of its own, and an edit of one does not make a tap on
another outdated. Spaces, the order of keys and the other `metadata` of the file
are no change of a flag. A flag that somebody sets back has the version from
before, and a rule by itself acts once for each version.

**A rollout by its schedule** uses *Give a variant to a share of people* and *Switch the flag*, see `share` in
[the contract](../../contracts/artifact/README.md#a-share-of-the-people). The rule has to divide people already
and name the new variant first, because the share in a reading is that of the first one. If an answer
gets lost, a fresh reading can confirm the requested setting. The old version could mean that somebody
restored the flag, so the program answers `unsure` and the increase waits for the owner.

Task completion offers to remove a fully allocated split and make its winner
the default. Static flags need no cleanup. Orchard deduplicates cards.

**Deleting a flag** takes it with its rule out of the file and changes no other
byte. Shared rules in `$evaluators` stay, because another flag may use them.
Only the owner's tap for [the end of a flag](../../contracts/rollout/README.md#the-end-of-a-flag)
asks for it. The file does not say whether an app still reads the flag, so the
card says that this is unknown.

**A file that is absent says nothing about its flags,** because somebody can have moved it. So the
flag counts as unknown and not as gone, which would end the work on it for good.

The panel compares consecutive readings while open. No history, operation
receipts or annotations are written to flagd. An uncertain write stays uncertain.

## Concurrent edits

This guard is about the whole file, whichever flag an edit is for, because a
save replaces all of it. If somebody saves another flag meanwhile, the artifact type reads
the file again and makes its edit there, five times at most. If this flag is
another one by then, or the file never rests, it refuses. Use an owner-controlled directory. Writers cooperating with this artifact type take
an exclusive flock on the parent directory before reading through replacement.
Before writing content the artifact type tests two empty temporary files in that folder.
It uses [renameatx_np](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/man/man2/rename.2)
with [RENAME_SWAP](https://github.com/apple-oss-distributions/xnu/blob/main/bsd/sys/stdio.h)
on macOS and glibc renameat2 with RENAME_EXCHANGE on Linux. An unsupported
exchange refuses the edit with no fallback to a less safe save.
The writer prepares and syncs a sibling, compares the original bytes and file
identity again and exchanges names atomically. It preserves group and mode.
An editor ignoring the lock can still race. If the displaced file differs,
the answer is unsure and names the recovery copy. Inspect both before continuing.
An open descriptor can receive later writes after the old inode is unlinked.
There is no unconditional guarantee against such writers. Crashes may leave
a hidden sibling. Extended attributes and ACLs are not copied.
