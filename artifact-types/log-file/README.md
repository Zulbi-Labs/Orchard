# Log in a file

What a program on this computer writes about itself, for an agent that reads it before a flag opens further. It is for tests, for the demo, and for whoever can write a log into a file but has no artifact type for its source. [artifact-type.json](artifact-type.json) says what it reads, for an owner. **It only reads.**

An entry begins with its time in UTC, and the lines after it without a time belong to it:

```text
2026-12-25T08:01:00Z menu: price missing for item 7
    at price (menu.js:12)
2026-12-25T08:02:30.250Z menu: shown
```

**A time is whole only if nothing of it can be missing:**

- The file has an entry from its beginning or before. Otherwise somebody may have begun a new file since.
- No two entries are further apart than the setting "Minutes without an entry at most", and the last one is no further from the end of the time. **A program that died is as quiet as one that has nothing to say,** so let yours write a line now and then.
- The text fits into what Orchard asks for. Otherwise the newest entries are handed over, and it is not whole.

A last line without an end is one that is being written, so it is not there yet. A file can have 64 MB.
