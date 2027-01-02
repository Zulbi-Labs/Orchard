# Web client

The page shows what the Host says and asks the Host to change things. It has no authority.

Run in `web`, after `mise exec --`: `pnpm dev:mock` opens the page on a made-up story and prints the code, with every component at `/components/`. `node scripts/check.mjs` runs types, unit tests and the build. `pnpm test:browser` runs against the mock, `pnpm test:host` against the real Host. `pnpm test:panel` tries every way out of a panel's frame, in Chrome and in Safari's engine. On Linux that engine needs libraries of the system. Without them it is named as not tried, and a check on a Mac always tries it.

One worker plays the tests of `tests/browser` in one page after the other, because a new one took a seventh of their time, and gets another page after ten, because Chrome keeps the earlier ones in memory. Playwright takes back what a test did there, and `staysAsItWas` in [`orchard.ts`](tests/browser/orchard.ts) the rest. A test that changes something else in the browser needs a line there and one in `fresh.spec.ts`.

## The Host's words

- Change the contract in [`types.rs`](../crates/host/src/types.rs) and run `pnpm contract` to refresh the editor after a Rust change. Installation and page commands generate `src/api/generated.ts` automatically, so leave it out of commits and never edit it or `fixtures/host` by hand.
- Only [`host.ts`](src/api/host.ts) talks to the Host. Read with `useRead`, change with `useChange`, and never show success before the answer. Do not take something as missing before the read that names it is here.
- A state that the page does not know counts as no answer ([`known.ts`](src/api/known.ts)). A new read needs its line there.
- Only the Host's inbox says that something needs the owner. Never work that out from other facts.

## A tap means what was on screen

- Every decision goes through `useShown` and `Act`. Give `useShown` all facts that the decision rests on, and send only what `onAct` hands you. A confirmation uses `useConfirmed`. Only the tap that takes another model or effort for the Lead on the same account goes without them ([003](../docs/decisions/003-dispatch.md)): the Host compares what was there before, no other account can pay for it, and the button shows what was taken.
- The name, icon, color, default agent and limits of a project use `usePreference`. These are the only automatic writes in project settings. Keep a draft per field in the tab and compare it with a fresh project read before retrying. Keys and executable settings still need a tap.
- When the answer to a tap was lost, nobody knows whether it happened. The page says so, looks first, and never sends it again by itself.
- What can start an agent also rests on the project's pause: `pauseFor` and `pauseChanged` in [`facts.ts`](src/screens/facts.ts). What a pause holds is never amber.
- Only another account, or a newer message in a thread that is handed over, stops a tap that sends words to an agent. How its last run ended stands in the conversation ([017](../docs/decisions/017-threads.md#the-conversation)).
- `Act` takes no tap for half a second after the page moved it, and none that began on something else or while it stood elsewhere or did something else ([`moved.ts`](src/ui/moved.ts)). A phone gives the tap to whatever is under the finger when it goes up. In browser tests `click` taps again, as a person would, and `page.mouse` and `presses` do not. A plain button that can do something else at the same place asks `beganBefore` and `beganOn`, and takes no Enter that is still held down.
- Text that the owner types belongs in `useDraft` or `useWords`, never in `useState`: each update of Orchard ends the sessions and loads the page again. Answers to a worker outlive that, in the storage of their tab ([`kept.ts`](src/api/kept.ts)).
- A new task and a new initiative are a prompt to the Lead, and [`ToLead.tsx`](src/screens/ToLead.tsx) is its only field. A test that only needs a task asks the Host with `newTask`.
- Put a `Place` beside anything that can be refused.
- What takes the focus by itself, such as a page or an answer, goes through [`focus.ts`](src/ui/focus.ts). Else the owner types into nothing. Only a tap moves it directly.

## The page of a task

- It keeps one shape from the first question to the end: the timeline, what is asked, the brief, the design if an agent makes one, the changes, the rollout. Nothing has to be opened to understand where the task stands. Only what has a bar of its own opens in the panel beside it.
- What is open in that panel are tabs. The address has the one that is seen, and the settings of this browser keep the others for each task or project ([`tabs.ts`](src/ui/tabs.ts)). A tab has one or two words, and all of its name in the title ([`OpenTabs.tsx`](src/screens/OpenTabs.tsx)). Escape and Back close the panel or go back a tab, and never lose one. The browser keeps the steps to a tab that was closed, so `passBy` in [`route.ts`](src/ui/route.ts) goes past them.
- Nothing that the owner chooses there opens a window in the middle. A choice from a list is a `SearchMenu` on its button. What needs words is a `Thing` in [`OnTask.tsx`](src/screens/OnTask.tsx), beside the task. A yes that belongs to a button elsewhere is a `Question` on it.
- Which steps make up a phase is said once, in `phasesOf` ([`phases.ts`](src/ui/phases.ts)). The workflow says it (`partOf`), and a flat list is one phase. Whose agent goes on with a step only the Host knows (`sameAgent`). Never work that out from `sharesAgent` or the last run.
- Brief and design are two texts with a yes each. Which revision is which, and how each is called, is said once in [`design.ts`](src/ui/design.ts). A tap about a step sends that step's `yes`, never the number of the approval, because both count from 1 ([022](../docs/decisions/022-design-phase.md)). Which review stands with a version is said there too, and whether another one can be left out only the Host says (`reviewAgain`).
- What the review of a change found, what the owner chooses and what is sent is worked out once, in [`findings.ts`](src/screens/findings.ts). The two views of it, beside the code and in the code, only arrange the same [`Finding`](src/screens/ChangeReview.tsx). So a test of a rule plays in both. The note that the tap sends never has a word of the reviewer.
- The steps of an artifact's bar come from its artifact type (`steps` in `artifact-type.json`) and the Host says which are reached. The page knows none by name.
- The thread of a reviewer is not offered, because what counts is what it found. An address that names it still opens it.
- Without room for both, a panel has the place of the page and the task stays behind it, unseen ([`routes.tsx`](src/routes.tsx)). What the owner read there still counts, so a newer result has to be read. Its effects are off, and tests see its elements unless they ask for visible ones.

## A conversation

[`talk`](src/talk/Conversation.tsx) is one component for a thread, the Lead and the log of a phase, on a page and in a panel.

- The pages call each of them a "thread", and never a conversation.
- It knows no tool. What a tool's lines mean is decided in the [runner](../crates/runner/src/step.rs), once and before they are stored.
- Its rows keep their keys while more comes in at both ends. A row with another key closes what the owner opened in it.
- How words go to an agent at work is decided in [`Ways.tsx`](src/talk/Ways.tsx), for all three fields and only at the tap that sends. No choice is kept, and no way is ever swapped for Interrupt. What a tool cannot do is in `cannot` of its account, and what this one run cannot in its `hears`. Which run the owner saw is kept beside their words, because a field can go away and come back while another run begins, and only a message that names the run changes it. What waits stands in the [`Tray`](src/talk/Tray.tsx) and so not in the list of the conversation.
- The field of a step stays when its agent has ended, because an interrupt can lead to a result within a second. `nowTakes` in [`TaskWork.tsx`](src/screens/TaskWork.tsx) says what its words can do then. They go along to a result or to Reopen, and only the button there sends them.
- What a message to the Lead is about stands in the panel's address. [`about.ts`](src/screens/about.ts) and the Host's `says_about` make the same words, so change both.
- Only rows near the screen are drawn, and `overflow-anchor` is off there, because the page itself holds what one looks at in its place.

## Chips and the menu of a thing

- A thing that Orchard knows (a ticket, a pull request, a deployment, a flag, a task, a thread) is a [`Chip`](src/screens/Chip.tsx) wherever it is named in a text, on Home and in a conversation. What it says comes only from the Host's reads ([`chips.ts`](src/ui/chips.ts)). A text gives the address and nothing else, and only the very same address counts. Any other address stays text. Use real panel links for known artifacts and exact comparisons. Keep the full version, both ends and the original file name in file addresses. Never guess among matches or replace missing work with newer work. Outside links go through [`OpenLink.tsx`](src/screens/OpenLink.tsx). Show an unverified destination in full beside its action. Open a validated web address directly in a new tab with no opener or referrer. A request from an isolated frame still needs its own tap and question. Put `WithChips` around a conversation or a design, and never around what the owner has to see exactly as it is, such as a comparison.
- The state stands before the title, because a title comes from outside and could look like a state.
- Nothing in a chip is a box of its own (`flex`, `block`), or a copied sentence breaks into lines. Its address is in it, one pixel wide: Chrome copies nothing out of a box without any width.
- What has `menuOf` gets the shared menu ([`ThingMenu.tsx`](src/screens/ThingMenu.tsx)) by right click and by key, and needs `MoreAbout` beside it for a phone. An entry there calls the function that the page has for it. The menu decides nothing. A drawer needs its own `MenuArea` with a `near`, or it hides what was refused. What a tap in the menu is about is how it stood when the menu opened.
- Not there yet: people, dates and documents would each be one more case of `Known` in `Chip.tsx`, and typing @ would put the address of a thing into the text.

## Text and looks

- Let the control say what it does. Use “Queue” without “It gets this when it has finished.” Keep its full name for screen readers.
- Keep a short line only when it affects the choice, such as “This deletes the folder”, “Everyone can read it”, “Paid by use” or “Choose a model first”. Say what failed and how to recover, for example “Could not connect. Try again.”

- Draw every text that Orchard did not write with `Inert`, or `Doc` for a design. Never set HTML, never make a link of it, and never use it as a card's title. The one exception is an address that Orchard knows, as a chip.
- Code in a change gets its colors from [`useColors`](src/text/colors.ts) and is drawn by `ChangedLine`, wherever its lines stand. The worker behind it says only how long each part is, so no failure can change or lose a character. It is a worker because the code is a stranger's and can hold up an expression without an end: then the page stops it. `@pierre/diffs` broke the content policy 54,125 times in a change of 10,000 lines.
- The Host serves a strict content policy: no inline styles or scripts, no `style` props, nothing from another address.
- Colors, type and shadows come from [`theme.css`](src/theme.css). Green is Orchard and what one can do, amber only means that something needs the owner and comes with `Sign` or `Glyph` from [`Glyph.tsx`](src/frame/Glyph.tsx), except in `PaceSign` for "Over pace", as the owner chose, blue is being worked on. A theme changes no color with a meaning. Only `data-states` does, for owners who see red and green alike: there done is blue and working violet. So every state takes its color from `theme.css` and has a sign or a word too. [`styles.css`](src/styles.css) is the old look. Delete its rules with the screens that use them.
- Write a time with `When` or `useClock`, and words for states in [`words.ts`](src/ui/words.ts). People do not know "generation" or "publication".
- An address is a promise. Never take one away from [`routes.tsx`](src/routes.tsx). Change the page only with `href` and `go`.
- A link to a setting of a project goes through `toSettings` ([`groups.ts`](src/ui/groups.ts)), because only one group is seen at a time. What the owner begins in a group has its draft in `written` of [`ProjectSettings.tsx`](src/screens/ProjectSettings.tsx), or nobody sees from another group that it is not saved.
- [`look.ts`](src/ui/look.ts) runs before anything is drawn, so it imports nothing.
- [`sw.js`](public/sw.js) must never keep a page or an answer, or a later version could not replace it.

## The panel of an artifact type

A stranger's page in a closed frame ([`Panel.tsx`](src/screens/Panel.tsx), [the contract](../contracts/artifact/README.md#the-panel)). It only asks. Every question it leads to is the page's own.

- Nobody can see from outside whether a tap was in the frame. So `useTap` takes only one that cannot have been elsewhere, and everything else becomes a line that the owner may look at.
- The frame's policy is [the Host's](../crates/host/src/panel/policy.txt), and the mock and the trial read the same file. Whoever changes it runs `test:panel`: Safari has no `connection-allowlist`, so holes that Chrome closes twice are open there.
- In Safari a panel that never ends takes the page with it. So [`stuck.ts`](src/ui/stuck.ts) remembers which one was open. [`kept.ts`](src/api/kept.ts) keeps words for a new task or initiative across tabs. Project preference drafts, begun answers, task notes and requests for changes stay only in their tab, until the owner sends them, clears them or signs out.

## Tests against the real Host

- New behavior between page and Host gets its browser test in `tests/host`. The mock stays for what it has, and for states that the Host reaches only by luck or after hours. We do not move the old tests, because each one would cost 0.56 s more CPU against the real Host.
- [`tests/host`](tests/host/orchard.ts) puts [a proxy](tests/host/proxy.ts) between page and Host. A test breaks the connection there, with `loseAnswers`, `slow`, `stop`, `dropStreams` and `endSessions`.
- The proxy closes each connection after its answer. Chrome sends a change again by itself when a connection breaks that it used before, and `sent` would show taps that nobody made.
- `test.use({ prepared: true })` begins with the demo as its stand-ins left it: a result, a question, a task to continue and a design to approve. [`prepare.rs`](../crates/host/examples/prepare.rs) plays it once per worker (about 6 s) at that worker's own place, because the data names the project's folder and works nowhere else. Find its tasks by title. Their IDs can differ, because the stand-ins work side by side.
- Take `start` in place of `orchard` only if the test is about the port, the cookie or who may ask.

## Packages

- A test wants a permissive license for every installed package. So Vite stays on 7, because 8 brings in `lightningcss` (MPL-2.0), and [`tailwind.ts`](scripts/tailwind.ts) stands in for Tailwind's plugin for the same reason. The accessibility check in [`orchard.ts`](tests/browser/orchard.ts) is our own.
- Components are copied from shadcn/ui on Base UI. Leave out `lucide-react`, `cmdk` and `tw-animate-css`. We tried TanStack Router and took it out, because it needed as much code of ours beside it.
- No package may run a script during the installation unless `pnpm-workspace.yaml` allows it.
- A unit test opens no port, because a check of Orchard runs it in a sandbox that allows none. After an update of pnpm, try [`offline.mjs`](scripts/offline.mjs) with the [self check](../docs/first-tasks/README.md#orchards-own-checks-inside-orchard) and `ORCHARD_CHECK="node web/scripts/check.mjs"`.
