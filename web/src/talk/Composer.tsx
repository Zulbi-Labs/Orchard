import { createContext, useContext, useEffect, useEffectEvent, useLayoutEffect, useRef, useState, type MouseEventHandler, type ReactNode, type RefObject } from "react";
import { LONGEST_MESSAGE } from "../api/generated.ts";
import type { Read } from "../api/host.ts";
import type { About, Account, NewAim, Paused, Run, WriteInThread, WriteToLead } from "../api/types.ts";
import { Button } from "../components/button.tsx";
import { ArrowUp, Close, Square } from "../components/icons.tsx";
import { Textarea } from "../components/textarea.tsx";
import { AskAgain, askingFirst, Kept, RunsAs } from "../screens/AskAgain.tsx";
import type { Takes } from "../screens/Asks.tsx";
import { billChanged, chosenAccount, notReady, onClaudePlan, whoGets, type Terms } from "../screens/facts.ts";
import { COPYING } from "../screens/Folder.tsx";
import { Limit } from "../screens/Limit.tsx";
import { billing, ExtraAccess, PaidBy } from "../screens/Paid.tsx";
import { Inert } from "../text/Text.tsx";
import { Act, When } from "../ui/parts.tsx";
import { href, usePlace } from "../ui/route.ts";
import { same, useShown } from "../ui/shown.ts";
import { useGoesOnTyping } from "../ui/focus.ts";
import { isNew, renews } from "../ui/moved.ts";
import { focusOn, useChange, useDraft, useHost, useSending, useStatus, useUnsure, VoiceContext, type Change } from "../ui/use.ts";
import { isHeld } from "../ui/keys.ts";
import { GOES_ON_SOON, isGoingOn, tooLong } from "../ui/words.ts";
import { giveBack, sentAway, toldOf } from "./sent.ts";
import { isWaiting } from "./steps.ts";
import type { Line, Partner } from "./Conversation.tsx";
import { againOf, asksFor, atWorkIn, halfOf, isWay, keyOf, useWays, wayOf, type Ways } from "./Ways.tsx";

// Where the owner writes to an agent. The Lead of a project and the agent of a thread go by the same rules, so there is
// one piece of code for both.

/** Whom one can write to. */
export interface Answers extends Partner {
  is: "Lead" | "agent";
  talk: Read<Line[]>;
  /** What the Host answers with to the owner's words. */
  answers: Read<unknown>;
  /** Where to end the run, and what the Host answers with. */
  stop: { path: string; shows?: Read<unknown> };
}

type Body = WriteToLead & WriteInThread;
/** A receipt identifies what arrived. Only a stored requestId also lets another session repeat the tap. */
export type Told = Omit<Body, "requestId"> & { requestId?: string; receipt?: string; prompt?: string };

/** What the owner writes, and what became of it. */
export interface Written {
  text: string;
  /** Of its draft. */
  key: string;
  set: (text: string | undefined) => void;
  /** The tap that nobody knows the end of. Only the very same one is safe to repeat: with other facts it would be a second message. */
  told: Told | undefined;
  tell: (told: Told | undefined) => void;
}

export function useWritten(key: string): Written {
  const [text = "", set] = useDraft<string>(key);
  const [told, tell] = useDraft<Told>(toldOf(key));
  return { key, text, set, told, tell };
}

/** What the owner wants of the Lead of whichever project they pick. `open` is the tap that nobody knows the end of, and to which project it went. `of` is where the words are if they are part of something else that is kept. */
export function useWish(key: string, of?: Pick<Written, "text" | "set">) {
  const [own = "", keepOwn] = useDraft<string>(key);
  const { text, set } = of ?? { text: own, set: keepOwn };
  const [open, keep] = useDraft<{ project: string; told: Told }>(toldOf(key));
  const to = (project: string): Written => {
    const told = open?.project === project ? open.told : undefined;
    return { key, text: told?.prompt ?? told?.text ?? text, set, told, tell: (told) => keep(told && { project, told }) };
  };
  return { text, set, open, to };
}

/** What a tap is known by. One that makes an initiative has its own name, or the next message in the Lead's thread would end it. */
export const sentAt = (to: Pick<Answers, "talk">, key: string, begins: Begins | undefined): string => (begins ? `${to.talk} ${key}` : to.talk);

/** What a message to the Lead is about, above the field. `says` is absent until its words are here, and while it is `gone`. `take` takes it away. */
export interface IsAbout { of: Omit<About, "says">; says: string | undefined; gone: boolean; take: () => void }

/** What a connected tool wrote and the owner gives the Lead to read. `gone` once somebody else used it or threw it away. `take` leaves it out. */
export interface WithDraft { number: number; title: string; gone: boolean; take: () => void }

export const THREAD_TASK = "Make a task of this thread.";

/** A thread that goes along with a message to the Lead, as far as the page shows it. `says` is the ID of what tells the owner so. */
export interface HandedOver { id: string; newest: number; says: string }

/** An initiative that the same tap makes for the words. `off` is why it cannot be made like this. */
export interface Begins { aim: NewAim; off: string | undefined }

/** Which account gets the owner's words, and what they read about it. */
export interface Payer {
  account: Account | undefined;
  facts: {
    accounts: Terms[];
    /** The account of the last run, if the owner can choose another one for the next. */
    last?: string | undefined;
    /** The account of the agent at work, if the owner could have chosen another one. */
    reader?: string | undefined;
    /** With which model and effort it starts, if the owner can choose them here. */
    takes?: Takes;
  };
  /** What to call a change of these, for a tap that starts an agent or not. */
  changed: (was: Payer["facts"], now: Payer["facts"], starts: boolean) => string | undefined;
  /** The account to send, of what the owner read. */
  of: (was: Payer["facts"]) => Terms | undefined;
  /** Why it cannot be this one now. */
  off?: string | undefined;
  /** With which model and effort it starts, as the page says it. A tap here can send less than that, or nothing of it. */
  says?: string;
  /** What to send besides, of what the owner read. */
  more?: (was: Payer["facts"]) => Pick<WriteInThread, "asks">;
}

/** The last line across the conversation below its last message. It says what the Lead still gets. */
export const markBelow = (talk: Line[]): number | undefined => {
  const last = talk.at(-1);
  return last && "marks" in last ? last.marks.at(-1)?.n : undefined;
};

/** Up to where the Lead that gets the words remembers. Unlike `markBelow` it stays when somebody writes something below that line. */
const lastMark = (talk: Line[]): number | undefined => talk.flatMap((one) => ("marks" in one ? one.marks : [])).at(-1)?.n;

/** Which run a decision is about. */
export const ranAs = (run: Run | undefined) =>
  run && { generation: run.generation, startedAt: run.startedAt, endedAt: run.endedAt, ending: run.ending, detail: run.detail };

/** Until then the Host refuses another run. That can last until the owner did something, which only the run itself says. */
export const CLEANS_UP = "Orchard still cleans up after the last run. If that takes longer than a minute, the end of its log says why.";

/** The field that `Note` and `Tool` stand in, and whether a tap would send something. */
const In = createContext({ id: "", ready: false });
/** What the owner should know before a tap, such as what it costs. The button names those that `notesOf` finds. */
export const Note = ({ of, children }: { of: "cost" | "limit" | "pause"; children: ReactNode }) => <span id={`${useContext(In).id}-${of}`}>{children}</span>;
export const notesOf = (id: string, account: Account | undefined, paused?: Paused) =>
  [account && (account.billed === "by_use" || account.billed === "unknown" || onClaudePlan(account) || account.extraAccess) && "cost", account?.limit && "limit", paused && "pause"].filter(Boolean).map((of) => `${id}-${of}`).join(" ");

/** The field with what stands in its frame. A key sends like the button at `tap`, but not where a finger types. `undo` lets go of what was sent. `waits` says that a tap sends something also without words. `ways` is what can happen with them while an agent works, or once it has ended. With a `draft` the key sends also without words. */
export function Field({ id, label, placeholder, written: { text, set, told }, busy, tap, tools, above, undo, ways, waits = false, draft = false, begins, children }: {
  /** What else goes out with the words and stands elsewhere on the page. */ begins?: Begins | undefined;
  above?: ReactNode; ways?: Pick<Ways, "sendOther" | "clicks" | "says"> & { sendUsual?: () => void }; undo?: MouseEventHandler<HTMLButtonElement>; waits?: boolean; draft?: boolean; id: string; label: string; placeholder: string; written: Pick<Written, "text"> & { told: unknown; set: (text: string | undefined) => void }; busy: boolean; tap: RefObject<HTMLButtonElement | null>; tools: ReactNode; children: ReactNode;
}) {
  const place = usePlace();
  const field = useRef<HTMLTextAreaElement>(null);
  useGoesOnTyping(field, place);
  // The key does not send later by itself: who answers and what that costs may not have been on the page yet. So the page says that it did nothing.
  const [lost, lose] = useState<{ text: string; why: string }>();
  // Words can come from elsewhere, such as from another window beside those of a tap that got lost. While that tap was open,
  // nobody could write what goes with them either.
  const [words, beside, open] = [text.trim(), JSON.stringify(begins?.aim), told !== undefined];
  // The button can also do something else with them by then, or because of what another window chose. The owner's own tap can
  // bring that, and so can their first letter after a tap that got lost.
  const known = useRef<{ words: string; beside: string | undefined; open: boolean; says?: string | null | undefined }>({ words, beside, open });
  useLayoutEffect(() => {
    const was = known.current, says = tap.current?.textContent;
    const areOther = words !== "" && (words !== was.words || was.open && beside !== was.beside);
    const doesOther = (words !== "" || draft) && was.says !== undefined && says !== was.says && (was.open || isWay(says));
    if ((areOther || doesOther) && tap.current) renews(tap.current);
    known.current = { words, beside, open, says };
  });
  return (
    <div data-slot="words" className="grid grid-cols-[minmax(0,1fr)] gap-1 rounded-lg border border-input bg-popover p-1.5 focus-within:border-primary focus-within:ring-1 focus-within:ring-primary">
      {above}
      <Textarea ref={field} id={id} rows={1} aria-label={label} placeholder={placeholder} disabled={busy || told !== undefined} value={text} onChange={(event) => { known.current.words = event.target.value.trim(); lose(undefined); set(event.target.value || undefined); }}
        className="max-h-[40dvh] min-h-9 touch:min-h-touch resize-none border-0 bg-transparent px-2 py-1.5 text-lg outline-none"
        onKeyDown={(event) => {
          if (event.key !== "Enter" || event.shiftKey || event.nativeEvent.isComposing || matchMedia("(pointer: coarse)").matches) return;
          event.preventDefault();
          if (!(text.trim() || draft) || event.repeat) return;
          // Both keys go by what the button says, so neither sends what a tap would not.
          const button = tap.current;
          const why = button?.getAttribute("aria-disabled") !== "false" ? "Send was off when you pressed Enter, so nothing was sent."
            : isNew(button) ? "The page had just changed here when you pressed Enter, so nothing was sent." : undefined;
          lose(why === undefined ? undefined : { text, why });
          if (why !== undefined) return;
          if (ways && isHeld(event)) ways.sendOther();
          else if (ways?.sendUsual) ways.sendUsual();
          else button!.click();
        }} />
      {told !== undefined && !busy && <p className="px-2 text-sm touch:pb-2">It is not known whether this arrived. If you send it again, it does not arrive twice. <button type="button" className="link" onClick={undo}>Change it</button></p>}
      {lost?.text === text ? <p role="status" className="px-2 text-sm">{lost.why}</p> : ways?.says && <p role="status" className="px-2 text-sm">{ways.says}</p>}
      <div {...ways?.clicks} onClickCapture={(event) => { lose(undefined); ways?.clicks.onClickCapture(event); }} className="flex flex-wrap items-end gap-2 [&_.act]:ml-auto [&_.act]:justify-items-end">
        <div className="flex min-w-0 flex-1 basis-24 flex-wrap items-center gap-x-2 text-sm text-muted-foreground [&_.truncate_.inert]:whitespace-nowrap"><In value={{ id, ready: waits || told !== undefined || text.trim() !== "" }}>{tools}</In></div>
        {children}
      </div>
    </div>
  );
}

/** The one button beside the owner's words. It always says what a tap does, though it shows only a sign. */
export const ROUND = "size-8.5 p-0 aria-disabled:border-transparent aria-disabled:bg-muted touch:min-w-touch";
export const SEND = <><ArrowUp /><span className="sr-only">Send</span></>;

/**
 * The field and its button, below a conversation. `tools` says who answers. `done` puts away what else belonged to a
 * message that arrived. `back` brings back what a message was about that did not arrive, because its words are there again.
 */
export function Composer({ to, talk, written, id, label, placeholder, tools, done, back, change, ...send }: {
  to: Answers; /** Absent until it is here. */ talk: Line[] | undefined; written: Written; id: string; label: string; placeholder: string; tools: ReactNode; back?: (about: IsAbout["of"]) => void;
} & Omit<Sending, "tap" | "focus" | "ways">) {
  const { key, told, tell, text } = written;
  const { troubles } = useContext(VoiceContext);
  const host = useHost();
  const at = sentAt(to, key, send.begins);
  const unsure = useUnsure(at);
  const sending = useSending(at);
  const { online } = useStatus();
  const tap = useRef<HTMLButtonElement>(null);
  const ways = useWays(key, tap, send.payer.account, to.atWork ? atWorkIn(to.stop.path, to.run) : undefined, written.text, written.text.trim() === "" && send.draft === undefined && !send.thread);
  const sent = useEffectEvent((about: IsAbout["of"] | undefined) => done?.(about));
  // The answer to a tap can be lost. What it wrote is then in the conversation, and nothing is left to send.
  const arrived = told !== undefined && !change.busy && talk?.findLast((one) => one.from === "owner" && one.n > told.newest && isWhatWasSent(one, told));
  const { next } = send;
  useEffect(() => {
    if (!arrived) return;
    // The next tap with the same words is a new one.
    host.happened(at);
    sentAway(host, key, toldOf(key));
    troubles.set(undefined);
    sent(told.about);
    next?.(arrived);
  }, [host, at, key, arrived, told, troubles, next]);
  // After a reload the page only has what it wrote down. Whoever lets go of it wrote that down too.
  useEffect(() => {
    const { requestId, receipt: _receipt, prompt: _, ...sent } = told ?? {};
    if (requestId !== undefined && !host.isUnsure(at) && !host.isBusy(at)) host.recall(at, sent, requestId);
  }, [host, at]);
  // Without its ID another session cannot repeat the very same tap, so it promises nothing. What did not arrive is the owner's to change again.
  // While the page finds out whether the session is over it decides nothing: the choice to interrupt would be left without its tap.
  const over = online && told !== undefined && !change.busy && !arrived && talk !== undefined && !unsure && !sending;
  const changing = useRef<HTMLButtonElement>(null);
  const anew = useEffectEvent(() => {
    const edit = changing.current !== null && changing.current === document.activeElement;
    changing.current = null;
    giveBack(host, key, told);
    tell(undefined);
    if (edit) focusOn(id);
  });
  useEffect(() => { if (over && !host.isUnsure(at)) anew(); }, [host, at, over]);
  const before = useRef(told);
  useEffect(() => {
    const was = before.current;
    before.current = told;
    if (was?.about && !told && text) back?.(was.about);
  }, [told, text, back]);
  // What was sent goes out again as it was, whatever was opened since.
  const about = told ? told.about && { ...told.about, sent: true } : send.about && !send.about.gone && { ...send.about.of, says: send.about.says, sent: false };
  // The very same tap goes out again, so there is nothing to choose, whatever was chosen since.
  const again = told !== undefined && !change.busy;
  // Beside the prompt for something else the owner would not see what they stop.
  const below = send.without === undefined && send.thread === undefined;
  return (
    <section aria-label={`Write to the ${to.is}`}>
      <Field id={id} label={label} placeholder={placeholder} written={written} begins={send.begins} busy={change.busy} tap={tap} above={<>
        {about && <Chip id={`${id}-about`} says={about.says} {...(!about.sent && !change.busy && { take: send.about!.take })} />}
        {send.draft && <DraftChip id={`${id}-draft`} draft={send.draft} sent={told !== undefined || change.busy} />}
      </>} tools={tools} draft={send.draft !== undefined} ways={again ? ways.again(wayOf(told)) : ways} undo={(event) => { changing.current = event.currentTarget; host.forget(at); }} waits={!!send.thread || below && !to.atWork && !isGoingOn(to.run) && Boolean(talk?.some(isWaiting))}>
        {/* What was on screen belongs to one conversation. In the prompt for a new task the owner picks another. */}
        {below && (to.atWork || isGoingOn(to.run)) && <Stop key={`${to.stop.path} ${to.run?.generation}`} to={to} focus={id} />}
        <Send key={to.stop.path} to={to} talk={talk ?? []} written={written} change={change} tap={tap} focus={id} ways={ways} {...send} {...(done && { done })} />
      </Field>
    </section>
  );
}

/** A matching line from another session says nothing about this tap. */
export const received = (one: Line, { requestId, receipt }: { requestId?: string; receipt?: string }): boolean =>
  one.receipt !== undefined && one.receipt === (requestId ?? receipt);

/** A changed line needs an explicit retry to see where the tap went. */
export const isWhatWasSent = (one: Line, sent: Pick<Told, "requestId" | "receipt" | "text" | "draft" | "newInitiative" | "thread">): boolean =>
  // Only a tap and a line both from before receipts have to go by the words alone.
  (received(one, sent) || (one.receipt === undefined && sent.requestId === undefined && sent.receipt === undefined)) &&
  (!sent.thread || ("thread" in one && one.thread?.threadId === sent.thread.threadId && one.thread.newest === sent.thread.newest)) &&
  (sent.draft === undefined ? one.text === sent.text : "draft" in one && one.draft?.number === sent.draft && (!sent.text || one.text === sent.text)) &&
  (!sent.newInitiative || ("initiative" in one && one.initiative?.name === sent.newInitiative.name));
/** The initiative that the owner wants it in, also if the same tap made that. */
export const madeFor = (one: Line | undefined): string | undefined => (one && "initiative" in one ? one.initiative?.initiativeId : undefined);

/** A draft that goes along. All of it can be read below the field. */
export function DraftChip({ id, draft: { title, gone, take }, sent }: { id: string; draft: WithDraft; sent: boolean }) {
  return (
    <p className="flex max-w-full items-center gap-1 justify-self-start rounded-md bg-muted pl-2.5 text-sm">
      <span id={id} className="my-1 line-clamp-2 min-w-0"><span className="text-muted-foreground">With the draft</span> <Inert text={title} />{gone && !sent && <b>, which is not here any more</b>}</span>
      {sent ? <span className="w-1.5" /> : <Button variant="ghost" size="icon" className="size-7 shrink-0 touch:size-touch" aria-label="Do not send the draft" title="Do not send the draft" onClick={take}><Close /></Button>}
    </p>
  );
}
/** Why nothing goes out with a draft that somebody used meanwhile. */
export const DRAFT_GONE = "The draft is not here any more. Take it away to send only your words.";

/** What the message is about. The Lead gets the very same words. */
function Chip({ id, says, take }: { id: string; says: string | undefined; take?: () => void }) {
  return (
    <p className="flex max-w-full items-center gap-1 justify-self-start rounded-md bg-muted pl-2.5 text-sm">
      <span id={id} className="my-1 line-clamp-2 min-w-0"><span className="text-muted-foreground">About</span> {says === undefined ? "…" : <Inert text={says} />}</span>
      {take ? <Button variant="ghost" size="icon" className="size-7 shrink-0 touch:size-touch" aria-label="Do not send what it is about" title="Do not send what it is about" onClick={take}><Close /></Button> : <span className="w-1.5" />}
    </p>
  );
}

/** Is only there while this run is at work, so the first tap always stops it: no earlier run is left to have changed. */
function Stop({ to: { is, run, stop }, focus }: { to: Answers; focus: string }) {
  const change = useChange(undefined, true);
  const shown = useShown(run && { generation: run.generation }, { generation: "which run this is" });
  return (
    <Act className={ROUND} hush="all" change={change} shown={shown} onAct={(was) =>
      void change.send(stop.path, was, { say: `The ${is} was stopped`, focus, ...(stop.shows && { shows: stop.shows }) })}><Square className="fill-current" /><span className="sr-only">Stop</span></Act>
  );
}

interface Sending {
  payer: Payer;
  paused?: Paused | undefined;
  focus: string;
  change: Change;
  tap: RefObject<HTMLButtonElement | null>;
  off?: string | undefined;
  /** What happens with the words while an agent works. What was sent goes out as it was. */
  ways: Ways;
  /** The ID of what says which files go out with it, if the agent gets any. */
  reads?: string | undefined;
  thread?: HandedOver;
  about?: IsAbout | undefined;
  /** Goes out also without words. */
  draft?: WithDraft | undefined;
  /** In which initiative the owner wants what they ask of a Lead. */
  initiative?: { id: string; name: string; off?: string | undefined } | undefined;
  begins?: Begins | undefined;
  /** Why nothing goes out without words, also if older messages wait. */
  without?: string;
  done?: (about: IsAbout["of"] | undefined) => void;
  /** Where the owner goes afterwards, if they are still here. It gets what stands in the conversation now. */
  next?: (arrived: Line | undefined) => void;
}

/**
 * Sends the owner's message, and starts an agent with the same tap unless one is at work. Without words it only starts
 * one, for the messages that wait. Of all that can change meanwhile only another payer or reader stops a tap.
 */
export function Send({ to, talk, payer, paused, written, focus, change, tap, off: not, ways, reads, thread, about, draft, initiative, begins, without, done, next }: { to: Answers; talk: Line[]; written: Written } & Sending) {
  const host = useHost();
  const { account } = payer;
  const { run, atWork } = to;
  const at = sentAt(to, written.key, begins);
  // The inbox can be ahead of what is read here, which still says that it is at work: nothing to decide on yet.
  const starts = !atWork;
  const text = written.text.trim() || (thread ? THREAD_TASK : "");
  // Until there is something to send, nobody decides about anything, so nothing can change under them but the bill.
  const idle = !text && !draft && (without !== undefined || isGoingOn(run) || thread !== undefined || !(starts && talk.some(isWaiting)));
  const silent = () => undefined;
  // What a start costs is nothing to a message that starts none. So the bill stands still during a run, and one that came meanwhile has to be read after it.
  const payee = payer.of(payer.facts), [bill, keep] = useState(payee);
  if (!same(bill, payee) && (starts || bill?.id !== payee?.id)) keep(payee);
  const shown = useShown(account ? {
    warning: to.rewords?.warning, payer: payer.facts, bill: starts ? payee : bill, run: { working: !starts, ...ranAs(run) }, newest: talk.at(-1)?.n ?? 0, pause: paused && { pause: paused.number }, thread: thread && { newest: written.told?.thread?.newest ?? thread.newest },
    about: about && { ...about.of, says: about.says }, mark: markBelow(talk), draft: draft && { number: draft.number },
    initiative: initiative && { id: initiative.id, name: initiative.name }, begins: begins?.aim,
  } : undefined, {
    warning: "the project’s token limit", payer: (was, now) => (idle ? undefined : payer.changed(was, now, starts)), bill: billChanged,
    // How the last run ended stands in the conversation.
    run: silent, newest: silent,
    // A line across the conversation says it too.
    mark: silent,
    // To open another thing or to take it away is the owner's own tap. That its words come is no change, but that it is gone is one.
    about: (was, now) => (idle || written.told || !was?.says || !now || was.says === now.says || was.taskId !== now.taskId || was.id !== now.id ? undefined : "what your message is about"),
    // Its words never change. That it is gone holds the tap up.
    draft: silent,
    // A tap here starts only this one.
    pause: silent,
    // What was sent goes out again as it was, and the page names what is newer beside it. If the Host refuses that, the newer
    // one is a change like any other.
    thread: (was, now) => (idle || was?.newest === now?.newest ? undefined : "the thread, which has a new message"),
    // This they write themselves, right here.
    begins: silent,
    // Which one it is they choose themselves, right here.
    initiative: (was, now) => (idle || was?.id !== now?.id || was?.name === now?.name ? undefined : "the name of the initiative"),
  });
  const off = tooLong("The message", text, LONGEST_MESSAGE) ?? (idle ? without ?? "Write your message first."
    : !written.told && about && !about.gone && about.says === undefined ? "Off until what it is about has loaded."
    : !written.told && draft?.gone ? DRAFT_GONE
    : initiative?.off !== undefined ? initiative.off
    : !written.told && begins?.off !== undefined ? begins.off
    : !starts ? undefined
    : isGoingOn(run) && !written.told ? "You interrupted it. You can write more once it goes on."
    : (account && notReady(account)) ?? payer.off ?? not);
  // Also while nothing is written, when nobody has to read a change: words can come and go out in one moment. A pause and the
  // end of a run ask nobody to confirm them, but the owner has to be able to see that this starts an agent, and where.
  const who = whoGets(payer.of(payer.facts), payer.says, payer.more?.(payer.facts), lastMark(talk), about && !about.gone && about.says, thread?.newest, initiative?.name, starts, isGoingOn(run), paused?.number, keyOf(ways));
  // An empty field shows no words that would go out, so the button says it.
  const says = thread && !written.text.trim() ? "Send thread" : idle ? undefined : starts && account?.limit ? "Try anyway" : text || draft ? undefined : "Send it now";
  const was = written.told && !change.busy ? wayOf(written.told) : undefined;
  const half = was ? againOf(was, ways) : written.told && !change.busy ? undefined : halfOf(ways);
  return (
    <Act change={change} shown={shown} off={off} retry={written.told !== undefined && !change.busy} hush={idle} look="go" button={tap} who={who} {...half} {...(says ? { size: "sm" as const } : !half && { className: ROUND })} {...(starts && askingFirst(account))} {...(starts && reads !== undefined && COPYING)}
      about={[(written.told ? written.told.about : about && !about.gone) && `${focus}-about`, notesOf(focus, account, starts ? paused : undefined), starts && reads, thread?.says, draft && `${focus}-draft`].filter(Boolean).join(" ")} onAct={(was) => {
      const by = payer.of(was.payer);
      if (!by) return;
      const way = written.told ? undefined : ways.take();
      if (!written.told && !way) return;
      const tapped: Told = written.told ?? {
        ...((starts || way === "interrupt") && was.warning && { warning: was.warning }), ...(text && { text }), ...(thread && { requestId: host.newId(), ...(!written.text.trim() && { prompt: "" }) }), ...asksFor(way), ...chosenAccount(by), ...(starts && payer.more?.(was.payer)), generation: was.run.generation ?? 0, working: was.run.working, newest: was.newest, ...(was.mark !== undefined && { mark: was.mark }), ...was.pause,
        ...(text && was.about?.says !== undefined && { about: { ...was.about, says: was.about.says } }),
        ...(thread && was.thread && { thread: { threadId: thread.id, newest: was.thread.newest } }),
        ...(was.draft && { draft: was.draft.number }),
        ...(was.initiative && { initiative: was.initiative.id }),
        ...(was.begins && { newInitiative: was.begins, requestId: host.newId() }),
      };
      const { requestId, receipt: _receipt, prompt: _prompt, ...told } = tapped;
      if (requestId !== undefined) host.recall(at, told, requestId);
      const over = () => written.tell(undefined);
      void change.send<unknown, Body>(to.talk, told, {
        at, onSend: (receipt) => { if (text || draft) written.tell(requestId ? tapped : { ...tapped, receipt }); },
        say: told.interrupt ? `${begins ? "The initiative is there. " : ""}Interrupted. ${GOES_ON_SOON}` : begins ? `The initiative is there. The Lead ${starts ? "has started with your words" : "gets your words when it has finished what it does now"}` : starts ? `The ${to.is} has started and gets your message` : told.steer ? `Sent. The ${to.is} reads it at its next step` : `Sent. The ${to.is} gets it when it has finished what it does now`, shows: to.answers, focus, done: () => { sentAway(host, written.key, toldOf(written.key)); done?.(told.about); },
        // Without an ID the page lets go of it after signing in, see `anew`. One with an ID would stay unknown, though a first one that nobody looked at did not happen.
        refused: (why) => {
          if (why.error === "signed_out" && requestId === undefined) return;
          giveBack(host, written.key, tapped);
          over();
        }, again: written.told !== undefined,
        copies: starts && reads !== undefined, ...(next && { next: (said) => next(Array.isArray(said) ? (said as Line[]).findLast((one) => one.from === "owner" && received(one, tapped)) : undefined) }),
      });
    }}>{half?.children ?? says ?? SEND}</Act>
  );
}

/** All there is to know of who answers, behind the button that names them. `below` the field, `Tool` has said already as whom it runs. */
export const Known = ({ account, below = false }: { account: Account; below?: boolean }) => (
  <>
    {!below && <><RunsAs account={account} /><p><a className="text-primary" href={href(["accounts"])}>About <Inert text={account.name} /></a></p></>}
    <Limit account={account} />
    <Kept account={account} />
    <AskAgain key={account.id} account={account} useful={Boolean(account.asking) && !account.needsRestart} />
  </>
);

/** Who answers, in one line below the field: the button that names them, and what the owner has to know before a tap. */
export function Tool({ account, children }: { account: Account | undefined; children: ReactNode }) {
  const { ready } = useContext(In);
  return (
    <>
      {children}
      {account && (billing(account) || account.extraAccess) && <Note of="cost"><PaidBy account={account} /><ExtraAccess account={account} /></Note>}
      {ready && account?.runsAs !== undefined && <span><Inert text={account.runsAs} /></span>}
      {account?.limit && <Note of="limit">Used up, probably until <When at={account.limit.until} />.</Note>}
    </>
  );
}
