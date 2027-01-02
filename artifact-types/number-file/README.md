# Number in a file

One number over time, in a file that another program on this computer writes, such as the share of requests that failed. It is for tests, for the demo, and for whoever can export a number but has no artifact type for its source. [artifact-type.json](artifact-type.json) says what it reads, for an owner. **It only reads.**

One line for each measurement, and new ones at the end:

```json
{"time":"2026-12-25T08:01:00Z","value":0.04,"count":120}
```

- `time` is the end of what was measured. **The line is about the time since the one before it,** if that is no longer ago than the setting "Seconds between two lines at most". Otherwise there is a gap, and nobody knows how the number was in it.
- `value` is the number, and `count` how much was measured for it, such as requests. If nothing happened, write `"value":null,"count":0`, so that it is no gap.
- A last line without an end is one that is being written, so it is not there yet. **Any other line that cannot be read makes the whole file unknown,** because a line that is left out could be the bad one.

[`highest` and `lowest`](../../contracts/artifact/README.md#a-number-over-a-time) include a line that begins before the step, so it can still turn the flag off. Only lines known to begin at or after the start count toward the minimum. Until one of those has a value, no time counts toward opening further. Each value counts the same, also one with few requests, so choose what one line sums up. A file can have 64 MB.
