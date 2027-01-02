# Orchard glossary

A **Space** owns access and data. A durable **Project** has one home Space and a **Project Lead** responsible for priorities, coordination and escalation. A Project can span repositories or cover one domain of a monorepo. An **Initiative** groups work toward an exit criterion, optionally with a target date. A **Task** delivers one outcome and can belong directly to a Project.

## What actually runs?

Take the Orchard Project, its engineering pack Initiative and a task to decide whether to package the skills.

| Term | Meaning | Example |
|---|---|---|
| Workflow | Versioned recipe applied to a task | [Council review](../packs/engineering/workflows/council.md) |
| Change, or line in the data | One pull request of a task, with the steps that build it ([decision 024](decisions/024-several-changes.md)) | The alarms in the data come first, then the page that shows them |
| Phase | A unit of work with an owner, inputs and completion criteria | Challenge the candidate |
| Subphase | A phase with a parent, independently assignable, waitable or retryable | Review authority boundaries |
| Observation | What was seen, with a subject revision and evidence | The response preserved the old reader |
| Checkpoint | A place where work waits for a [yes or a no](decisions/012-who-decides.md) | Accept the result of Implement |
| Run (attempt) | One execution of a phase or subphase under a resolved profile | A reviewer starts, loses access, and stops. Retrying creates a second run. |
| Recovery point | Committed work state, known effects and outstanding deliveries sufficient for a safe resume | Restore the fixture after a crash without reposting a comment |
| Gate | Policy deciding whether an action can proceed | Hold packaging until discovery is proven |
| Wait | One step of a task that starts only when one [point](decisions/009-waiting.md) of another task is reached | Implement waits until the installer is merged |

Split off a subphase when someone needs to own, wait on or retry that work separately. Otherwise record an observation. A run may produce several observations or none. A passing observation alone cannot restore work or authorize an action.

## Execution and context

- The **engine** proposes transitions. The **Host** checks identity, permissions and current state before committing effects. A **daemon** is a long-running Host. A **client** can show several authorized Hosts.
- An **agent** performs a role through a **harness**. A **thread** is its conversation. A **profile** selects a model, harness, tools and constraints. A **handoff** changes who continues work while retaining the task's durable state.
- A **skill** teaches a method. A **pack** distributes content. An **extension** adds behavior through a contract. A **bundle** is a private folder that holds any of these for one setup ([decision 010](decisions/010-private-extensions.md)).
- An **artifact** is something outside, such as a pull request or a flag. A folder with an **artifact type** says how to read it and what can be done there. A **link** ties it to a task and says which of its news the task gets ([decision 018](decisions/018-artifacts.md)). **Evidence** ties an observation to a claim. A **decision** records a choice. A **grant** permits a scoped action.
- **Intake** collects candidate work. The **Inbox** shows items that deserve attention. **Help** asks for a resolution in current work. **Feedback** identifies something to improve in future work.
