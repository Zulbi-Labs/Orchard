# Artifact types

Each folder is one artifact type, such as pull requests. Orchard knows none of them by name: it reads the folder, and the program in it talks to the source. [The contract](../contracts/artifact/README.md) is all that is needed to write one.

```sh
orchard check-artifact-type artifact-types/<name>
```

An artifact type can have tests of its own in `check.mjs` in its folder. `scripts/check.mjs` runs them, with `--changed` only those of an artifact type that the change touches.

Orchard finds the artifact types here. **Bring in your own by its folder:** Settings, Artifact types, "Add a type", and the full path of the folder. Orchard copies it, so nothing that is written there later runs by itself. None runs before the owner read what it reaches and allowed exactly its files.

The same path again, or another folder with the same `name`, is an update. What the owner agreed to stays in force until they agree to the new files. On its card an artifact type can also be taken out again. The folder itself is never touched.

A folder in `artifact-types/` of the data folder is found too, without a copy. Every change of a file there stops that artifact type until the owner agrees again.
