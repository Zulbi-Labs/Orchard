import { useId, type ReactNode } from "react";
import type { Read } from "../api/host.ts";
import type { ChangeNote, ChangeWords, Fate, Run } from "../api/types.ts";
import { Button } from "../components/button.tsx";
import { Textarea } from "../components/textarea.tsx";
import { aboutPlace } from "../screens/about.ts";
import { AboutChip, ThreadNamed } from "../screens/Chip.tsx";
import { type Approved, designChanged } from "../screens/facts.ts";
import { Inert, InertLinked } from "../text/Text.tsx";
import { Act } from "../ui/parts.tsx";
import { href } from "../ui/route.ts";
import { useShown } from "../ui/shown.ts";
import { focusOn, useChange, useDraft } from "../ui/use.ts";
import { howItEnded, isGoingOn, tooLong } from "../ui/words.ts";
import type { Line } from "./Conversation.tsx";
import { Time } from "./Time.tsx";

// What became of the owner's words to an agent, and what the owner can still do with them. The Host says both.

/** An agent is told once for all that waits then, whatever way each of them was sent. A try that did not reach it takes nothing back from an earlier one. */
const before = (written: string, at: string | undefined) => at !== undefined && Date.parse(written) <= Date.parse(at);

/** Completes the line that says when the owner wrote it. `run` is the newest one. `over`: nobody gets it again, because the step is done. */
export function Became({ fate, written, run, atWork, over = false }: { fate: Fate; written: string; run: Run | undefined; atWork: boolean; over?: boolean | undefined }) {
  const { state, at } = fate;
  switch (state) {
    case "waits": return atWork && before(written, run?.hears?.toldAt) ? "On its way. The agent reads it at its next step"
      : atWork && before(written, run?.hears?.notToldAt) ? <><b className="font-semibold text-foreground">Not delivered.</b> <Inert text={run!.hears!.notTold!} /> It waits in line</>
      : atWork || isGoingOn(run) ? "Waits in line" : run?.endedAt && run.endedAt > written ? `Not read. The agent ${howItEnded(run)}` : "Not read yet";
    case "got": return <>The agent got it{at && <> at <Time at={at} /></>}</>;
    case "read": return <>Read{at && <> <Time at={at} /></>}</>;
    case "unsure": case "may_work": return <>An agent got it{at && <> at <Time at={at} /></>}. Nobody knows whether it read it{state === "may_work" && ", and it is not certain yet that it has ended"}{over ? ". This step is done" : ". Your words wait for whoever works next"}</>;
    case "unknown": return `Nobody knows whether an agent got it. ${over ? "This step is done" : "Your words wait for whoever works next"}`;
    case "taken_back": return "You took it back";
  }
}

/** Beside a note from before the current brief or design. To agents the Host says which of them counts. */
export const OUTDATED = "Said before your newest yes, or before earlier work was reopened. Where it differs, what you said yes to counts.";

/** A message of the owner, with what they sent along. */
export function OwnWords({ message }: { message: Line }) {
  return (
    <>
      {"about" in message && message.about && <p className="text-sm text-muted-foreground">About <AboutChip about={message.about} else={<a className="text-primary" href={href(...aboutPlace(message.about))}><Inert text={message.about.says} /></a>} /></p>}
      <p><InertLinked text={message.text} /></p>
      {message.outdated && <p className="text-sm">{OUTDATED}</p>}
      {"thread" in message && message.thread && <p className="text-sm">With the thread <ThreadNamed id={message.thread.threadId} else={<a className="text-primary" href={href(["threads", message.thread.threadId])}><Inert text={message.thread.begins} /></a>} /></p>}
      {"draft" in message && message.draft && <p className="text-sm">With the draft <a className="text-primary" href={href(["drafts", String(message.draft.number)])}><Inert text={message.draft.title} /></a> of <Inert text={message.draft.tool} /></p>}
      {"initiative" in message && message.initiative && <p className="text-sm">For the initiative <a className="text-primary" href={href(["initiatives", message.initiative.initiativeId])}><Inert text={message.initiative.name} /></a></p>}
    </>
  );
}

/** Where a change of the owner's words goes, and what the Host answers with. */
export interface Rewords { warning?: string | undefined; path: string; /** Where an agent at work ends and goes on with one that waits. */ interrupts: string; shows?: Read<unknown> | undefined; over?: boolean; /** The words count under the one that the owner saw. */ design?: Approved | undefined; /** The Host takes no longer words there. */ longest?: number }

/** `first` is the ID that the message had before it got other words, if those gave it another one. */
interface Mine { message: string; first?: string | undefined; text: string; fate: Fate; to: Rewords }

/** What the owner is writing in place of one message, by the first ID of that. There is one at a time for each address, so it is found again whatever becomes of the message. */
interface Draft { message: string; was: string; text: string; design?: Approved | undefined }
const useRewording = ({ path }: Rewords) => useDraft<Draft>(`change ${path}`);

/** A note to a phase counts under the approval on screen, and other messages have none. */
const under = (design: Approved | undefined) => design && { publication: design.number };

/** Another wording, or none, for as long as no agent got it. The buttons in `children` stand beside these, unless the owner is writing. */
export function Reword({ children, ...mine }: Mine & { children?: ReactNode }) {
  const { message, first = message, text, fate, to } = mine;
  const id = useId();
  const [draft, set] = useRewording(to);
  if (draft?.message === first) return <Editor id={id} message={message} draft={draft} set={set} text={text} to={to} late={!fate.mayChange && (draft.text.trim() === text ? HAS_THEM : TOO_LATE)} />;
  return (fate.mayChange || fate.mayTakeBack) && (
    <div className="flex flex-wrap justify-end gap-1.5">
      {/* What the owner began to write elsewhere is not thrown away for this. */}
      {fate.mayChange && !draft && <Button variant="outline" size="sm" onClick={() => { set({ message: first, was: text, text, design: to.design }); focusOn(id); }}>Change</Button>}
      {fate.mayTakeBack && <TakeBack {...mine} />}
      {children}
    </div>
  );
}

const TOO_LATE = "An agent has the earlier words already. Copy these into a new message.";
/** The change arrived and only its answer was lost. Nobody may be told to send the words again. */
const HAS_THEM = "Your message has these words already.";
const AWAY = "The message that you were changing does not wait any more. Look whether an agent got these words before you copy them into a new one.";

/** The ID that a message had first. It keeps it, whatever words it gets. */
export const idOf = ({ first, id, n }: Line) => first ?? id ?? `${n}`;
/** Messages that the owner sees, so a new wording stands with them. */
const hereIn = (all: Line[]) => all.flatMap((one) => (one.fate && one.fate.state !== "taken_back" ? [idOf(one)] : []));

/** Whether there is a new wording whose message is not here any more. */
export function useIsLate(to: Rewords, all: Line[]): boolean {
  const [draft] = useRewording(to);
  return draft !== undefined && !hereIn(all).includes(draft.message);
}

/** A new wording whose message is not `here` any more, or not among `all` that are, because it was handled or taken back meanwhile. `handled` are those that the page still knows. */
export function LateWording({ to, all = [], here = hereIn(all), handled = [] }: { to: Rewords; all?: Line[]; here?: string[]; handled?: { id: string; first?: string; text: string }[] }) {
  const id = useId();
  const [draft, set] = useRewording(to);
  const hasThem = draft && handled.some(({ id, first = id, text }) => first === draft.message && text === draft.text.trim());
  return draft && !here.includes(draft.message) && <Editor id={id} message={draft.message} draft={draft} set={set} text={draft.was} to={to} late={hasThem ? HAS_THEM : AWAY} />;
}

function TakeBack({ message, text, to: { path, shows, design } }: Mine) {
  const change = useChange();
  // The words stand right above it. Those that the owner just gave them come a moment later and must not stop it.
  const shown = useShown({ text, design }, { text: () => undefined, design: () => undefined });
  return (
    <Act size="sm" change={change} shown={shown} onAct={(was) =>
      void change.send<unknown, ChangeWords | ChangeNote>(path, { message, was: was.text, ...under(was.design) }, { say: "You took your message back", ...(shows && { shows }) })}>Take back</Act>
  );
}

/** `late` is why these words cannot take the place of the others any more. They stay until the owner lets go of them. */
function Editor({ id, message, draft, set, text, to: { path, shows, design, longest = Infinity }, late }: { id: string; message: string; draft: Draft; set: (draft: Draft | undefined) => void; text: string; to: Rewords; late: string | false }) {
  const change = useChange();
  const shown = useShown({ text, design }, { text: "your message", design: designChanged }, { text: draft.was, design: draft.design });
  // Nothing can be sent then, so there is nothing to read first either.
  const tooLate = useShown({ text, design }, { text: () => undefined, design: () => undefined });
  const says = draft.text.trim();
  const off = late || (!says ? "Write something, or take the message back." : says === text ? "These are the same words." : tooLong("The message", says, longest));
  return (
    <div className="ml-auto grid w-full max-w-4/5 grid-cols-[minmax(0,1fr)] gap-1.5">
      <Textarea id={id} rows={2} aria-label="Your message" value={draft.text} disabled={change.busy} onChange={(event) => set({ ...draft, text: event.target.value })} className="max-h-[40dvh]" />
      <div className="flex flex-wrap items-start justify-end gap-1.5">
        <Button variant="outline" size="sm" focusableWhenDisabled disabled={change.busy} onClick={() => set(undefined)}>{late ? "Throw these away" : "Leave it as it was"}</Button>
        <Act size="sm" look="go" change={change} shown={late ? tooLate : shown} off={off} onAct={(was) =>
          void change.send<unknown, ChangeWords | ChangeNote>(path, { message, was: was.text, text: says, ...under(was.design) }, { say: "Your message has its new words", sent: `change ${path}`, ...(shows && { shows }) })}>Change it</Act>
      </div>
    </div>
  );
}
