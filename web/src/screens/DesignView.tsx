import { useContext, useEffect, useId, useMemo, useState } from "react";
import { cn } from "cn";
import { LONGEST_DESIGN } from "../api/generated.ts";
import * as paths from "../api/paths.ts";
import type { AcceptBrief as Sending, NewRevision, Phase, Task } from "../api/types.ts";
import { Button, buttonVariants } from "../components/button.tsx";
import { Segmented } from "../components/segmented.tsx";
import { Decide } from "../frame/Bar.tsx";
import { PanelLink } from "../frame/SidePanel.tsx";
import { Doc, Inert, Prose, Said } from "../text/Text.tsx";
import { compare, condense, type Row } from "../ui/lines.ts";
import { nameOf, textAt, type TextAt } from "../ui/design.ts";
import { Act, Field, More, Place, Wait, When } from "../ui/parts.tsx";
import { chosenOf, everyStep, switchingOf, type Switched, type Switching } from "../ui/optional.ts";
import { href } from "../ui/route.ts";
import { same, useNothingShown, useShown } from "../ui/shown.ts";
import { designPanel } from "../ui/tabs.ts";
import { useChange, useHost, useRead, useSent, useTapped, VoiceContext } from "../ui/use.ts";
import { accountName, count, isRunning, list, ONLY_YOU, tooLong } from "../ui/words.ts";
import { AcceptBrief, sendsBrief } from "./AcceptBrief.tsx";
import { Approve, ASK_FOR_CHANGES, useSwitched } from "./Approve.tsx";
import { Others } from "./Asked.tsx";
import { WithChips } from "./Chip.tsx";
import { OneOf } from "./Choices.tsx";
import { ReviewLine, ReviewPart, useTicks } from "./DesignReview.tsx";
import { LeftToOwner, OPTIONAL } from "./Optional.tsx";
import { leadTo } from "./Part.tsx";
import { Reopen } from "./Reopen.tsx";
import type { TaskView } from "./Task.tsx";
import { Details } from "./TaskFacts.tsx";
import { YesFollows } from "./TaskHead.tsx";
import { textKey, useTextDraft, useWriting, type TextDraft } from "./textDraft.ts";

type Mode = "changes" | "all";

/** A browser draws this many lines at once without a pause. More of them wait for a tap. */
const MOST = 2000;

/** The revision in the address, if any, and the one in front of the owner. */
interface Reading {
  revision: number | undefined;
  shown: number | undefined;
  read: (n: number) => void;
  canSwitch: boolean;
}

interface Shows { view: TaskView; at: TextAt; reading: Reading; exact: boolean; bar: boolean }

/**
 * A brief or a design, and what the owner decides about it, or its `exact` text. What is being read keeps its place, so that no other
 * revision takes it unseen. Something else can have the `bar`, and then this is only for reading.
 */
export function DesignView(of: Shows) {
  const { task } = of.view;
  return textAt(task, of.at).newest ? <Text {...of} /> : <NoDesign {...of} />;
}

/** Its agent writes it. The owner can do that too, so nobody depends on an agent. */
function NoDesign({ view, bar }: Shows) {
  const { task } = view;
  const [draft, setDraft] = useTextDraft(task, "design");
  const write = useWriting(task, "design");
  if (draft && bar) return <Editor view={view} at="design" draft={draft} setDraft={setDraft} saved={() => view.design({ at: "design" })} />;
  return (
    <div className="grid justify-items-start gap-3 font-sans text-base">
      <Place id="design" />
      <p className="text-muted-foreground">No design yet. Nothing is built before you approve it.</p>
      {task.stage !== "dropped" && <Button variant="outline" onClick={() => { write(); view.design({ at: "design" }); }}>{draft ? "Go on with my design" : "Write the design yourself"}</Button>}
    </div>
  );
}

function Text({ view, at: part, reading, exact, bar }: Shows) {
  const { task } = view;
  const { design, designing } = task;
  const { word, newest, revisions, yes } = textAt(task, part);
  const latest = newest!;
  // Only one that the owner approves says what an approval changes.
  const edit = part === "design" ? design.edit : undefined;
  const done = part === "brief" ? "sent" : "approved";
  const of = part === "design" && designing ? "Version" : "Revision";
  const named = (n: number) => nameOf(task, n);
  const dropped = task.stage === "dropped";
  const { revision, canSwitch } = reading;
  const shown = reading.shown ?? latest.number;
  const [opened] = useState(latest.number);
  const [draft, setDraft] = useTextDraft(task, part);
  const begin = useWriting(task, part);
  const { kept, lapsed, switched, set: setSwitched } = useSwitched(task);
  const [picked, pick] = useState<Mode>();
  const [full, setFull] = useState(0);
  const revisionId = useId();
  const ticks = useTicks(task, shown);
  const isLatest = shown === latest.number;
  const approved = yes?.revision === shown;
  // Against the one that has the owner's yes, or else the version before.
  const since = !isLatest || approved ? undefined : yes ? yes.revision : part === "design" && designing ? revisions.at(-2)?.number : undefined;
  const fetched = useRead(isLatest ? undefined : paths.read.revision(task.id, shown));
  const text = isLatest ? latest.text : fetched.value?.text;
  const before = useRead(since === undefined ? undefined : paths.read.revision(task.id, since));
  const old = before.value?.text;
  const rows = useMemo(() => (since === undefined || old === undefined || text === undefined ? undefined : condense(compare(old, text))), [since, old, text]);
  const mode = exact ? "exact" : since === undefined ? "all" : picked ?? (yes ? "changes" : "all");
  const written = revisions.find((r) => r.number === shown);
  const version = designing?.versions.find((one) => one.revision === shown);
  const read = (n: number) => {
    reading.read(n);
    setFull(0);
    view.design({ at: part, rev: n, ...(exact && { read: "exact" }) });
  };
  const write = () => {
    begin();
    reading.read(latest.number);
    view.design({ at: part });
  };

  const optional = part === "design" ? task.optional : undefined;
  const chosen = (by: Switched) => chosenOf(optional ?? [], by, true, everyStep(task));
  // The owner's own approval chose just that, and is no news to them.
  const missed = part === "design" && lapsed && !same(chosen(kept!.switched), chosen({}));
  const isOver = part === "design" && lapsed && approved && !missed;
  useEffect(() => { if (isOver) setSwitched(undefined); }, [isOver]);

  if (draft && revision === undefined && bar) {
    return <Editor view={view} at={part} draft={draft} setDraft={setDraft} saved={read} />;
  }

  const again = canSwitch && bar && switched !== undefined;
  const lines = text === undefined ? 0 : text.split("\n").length;
  const total = mode === "changes" ? (rows?.length ?? 0) : mode === "all" ? lines : 0;
  const cut = total > MOST && full !== shown;
  const waits = mode === "changes" ? before : fetched;
  const off = mode === "changes" && !rows ? "Off until both revisions have loaded." : cut && "Show the whole text first.";
  // Building began from the approved design, so nobody can say yes to another brief.
  const over = part === "brief" && design.publication !== undefined;
  // Whatever became of them, they say why the design is as it is. Before there is one, they stand with what is asked.
  const asked = part === "design" && designing ? task.requests.filter(({ phaseId }) => task.phaseDetails.some(({ id, designs }) => designs && id === phaseId)) : [];
  const drafts = version?.wrote && task.phaseDetails.find(({ id }) => id === version.wrote!.phaseId);
  const atWork = part === "design" && designing !== undefined && !design.publication && task.phaseDetails.some((phase) => phase.designs && isRunning(phase));
  const { result: handedIn } = drafts || {};
  const asks = bar && !dropped && !design.publication && !atWork;
  const canAsk = isLatest && asks && handedIn !== undefined && drafts && drafts.status === "done";
  const reviewAgain = isLatest && asks ? designing?.reviewAgain : undefined;
  return (
    <div className="grid grid-cols-[minmax(0,1fr)] gap-4 font-sans text-base">
      {(revisions.length > 1 || approved || !isLatest || version) && (
        <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 text-sm text-muted-foreground">
          <p>
            {approved ? <b className="font-semibold text-done">{part === "brief" ? "Sent" : "Approved"} {named(shown)}</b>
              : <b className="font-semibold">{named(shown)}, {isLatest ? over ? "never sent" : `not ${done} yet` : yes && shown < yes.revision ? "an older revision" : "not the newest"}</b>}
            {approved ? <> by you, <When at={yes.at} /></> : version?.wrote ? (
              <>, written by <Inert text={accountName(view.accounts, version.by)} />, <When at={version.at} /></>
            ) : written && (
              // Only the owner saves one. That does not say who wrote it.
              <>, saved by you{written === design.revisions[0] && task.draftedBy !== undefined && <> from a draft by <Inert text={task.draftedBy} /></>}, <When at={written.at} /></>
            )}
          </p>
          {revisions.length > 1 && (
            <div className="flex min-w-0 max-w-full flex-wrap items-center gap-2 font-normal">
              <label htmlFor={revisionId}>{of}</label>
              <OneOf id={revisionId} label={of} align="end" className="w-auto font-semibold" value={String(shown)} onChange={(next) => read(Number(next))}
                options={[...revisions].reverse().map(({ number }) => {
                  const marks = [...(number === yes?.revision ? [done] : []), ...(number === latest.number ? ["newest"] : [])];
                  return { value: String(number), name: `${named(number)}${marks.length > 0 ? ` (${marks.join(", ")})` : ""}` };
                })} />
            </div>
          )}
        </div>
      )}
      <Place id={part} />
      {version && <ReviewLine task={task} revision={shown} />}
      {version && !version.forBrief && !approved && <p className="note">It was written for an earlier brief than the one that you sent.</p>}
      {!isLatest && (
        <p className="note" role="status">
          {named(latest.number)} is the newest {part === "design" && designing ? "version" : "revision"}{latest.number > opened ? " and was saved after you opened this" : ""}.{" "}
          <button type="button" className="link" onClick={() => read(latest.number)}>Read {named(latest.number)}</button>
        </p>
      )}
      {draft && over && <Unsaved text={draft.text} design={named(design.publication!.revision)} drop={() => { setDraft(undefined); leadTo(part); }} />}
      {draft && !over && (
        <p className="note">
          You have an edit of {named(draft.after)} that is not saved. <button type="button" className="link" onClick={write}>Go on with my edit</button>
        </p>
      )}
      {isLatest && !approved && edit && edit.protectedSections.length + edit.otherSections.length > 0 && (
        <p className={edit.protectedSections.length ? "note" : "text-sm text-muted-foreground"}>
          {edit.protectedSections.length > 0 && (
            <><b>{edit.protectedSections.length === 1 ? "A protected section" : "Protected sections"} changed: <Inert text={list(edit.protectedSections)} />.</b> Read the change closely. It alters what you agreed to. </>
          )}
          {edit.otherSections.length > 0 && <>{edit.protectedSections.length ? "Also changed" : "Changed"}: <Inert text={list(edit.otherSections)} />. </>}
        </p>
      )}
      {mode === "exact" ? <p className="text-muted-foreground">This is its exact text, every sign as it is stored. <button type="button" className="link" onClick={() => view.design(revision === undefined ? { at: part } : { at: part, rev: revision })}>Read it as usual</button></p>
        : since !== undefined && <Segmented aria-label="How to read it" value={mode} onValueChange={pick} className="justify-self-start" options={{ changes: `What changed since ${named(since)}`, all: `All of ${named(shown)}` }} />}
      {mode === "changes" ? (rows ? <Compared rows={cut ? rows.slice(0, MOST) : rows} /> : <Wait of={waits} what={named(since!)}>{() => null}</Wait>)
        : text === undefined ? <Wait of={waits} what={named(shown)}>{() => null}</Wait>
        : mode === "exact" ? <pre className="exact"><Inert text={text} /></pre>
        : <div className="max-w-184 text-[.9375rem]/[1.6] [&_*]:max-w-none"><WithChips><Doc text={cut ? text.split("\n", MOST).join("\n") : text} top={3} /></WithChips></div>}
      {cut && (
        <div className="note">
          <p>{count(total - MOST, "more line")} {total - MOST === 1 ? "is" : "are"} not shown yet.</p>
          <Button variant="outline" className="mt-2" onClick={() => setFull(shown)}>Show all of it</Button>
        </div>
      )}
      {approved && (optional || (canSwitch && task.limits?.changed)) && !again && (
        <section aria-label={OPTIONAL} className="grid max-w-184 grid-cols-[minmax(0,1fr)] justify-items-start gap-2">
          {optional && <h3 className="font-semibold">{OPTIONAL}</h3>}
          {missed && (
            <p className="note" role="status">
              <b>{named(shown)} was approved since you switched something here.</b> What you switched does not count any more. Below is what that approval chose.{" "}
              <button type="button" className="link" onClick={() => setSwitched(undefined)}>Dismiss</button>
            </p>
          )}
          {optional && <LeftToOwner word={word} of={optional} steps={everyStep(task)} />}
          {canSwitch && <Button variant="outline" onClick={() => { setSwitched(switched ?? {}); view.design({ at: part }); setTimeout(() => leadTo("approve", part)); }}>{task.limits?.changed ? "Review what changed" : "Change this"}</Button>}
        </section>
      )}
      {again && <Approve key={`again ${shown}`} view={view} shown={shown} off={off} write={undefined} again={{ leave: () => { setSwitched(undefined); view.design({ at: part }); } }} />}
      {!bar && text !== undefined && <p><PanelLink panel={designPanel(task, part, isLatest ? undefined : shown)} className="inline-flex min-h-8 items-center text-primary touch:min-h-touch">Keep it open beside the task</PanelLink></p>}
      {drafts && isLatest && <FromAgent phase={drafts} view={view} />}
      {asked.length > 0 && isLatest && <Others title="Questions and answers" of={asked} task={task} />}
      {version && <ReviewPart view={view} revision={shown} ticks={canAsk ? ticks : undefined} />}
      {canAsk && <div id={ASK_FOR_CHANGES} tabIndex={-1}><More title={ticks.numbers.length > 0 ? `Ask for changes, with ${count(ticks.numbers.length, "finding")}` : "Ask for changes"}>{() => <Reopen phase={drafts} task={task} resultId={handedIn.id} ticks={ticks} />}</More></div>}
      {reviewAgain && <p><a className={cn(buttonVariants({ variant: "outline" }), "text-foreground no-underline touch:min-h-touch")} href={href(["tasks", task.id], { phase: reviewAgain })}>Have {named(shown)} reviewed{version?.review && " again"}</a></p>}
      {isLatest && !approved && !dropped && !over && !bar && (atWork ? <p className="text-muted-foreground">Its agents still work on it. You decide once they are done.</p>
        : <p><Button variant="outline" onClick={() => view.design({ at: part })}>Decide about {named(shown)}</Button></p>)}
      {isLatest && !approved && !dropped && !over && bar && (part === "brief" ? <AcceptBrief key={shown} view={view} off={off} write={draft ? undefined : write} />
        : <Approve key={shown} view={view} shown={shown} off={off} write={draft ? undefined : write} back={canAsk ? ticks.numbers : []} />)}
      {isLatest && approved && !dropped && !over && !draft && !again && <p><Button variant="outline" onClick={write}>Edit the {word}</Button></p>}
    </div>
  );
}

/** What the agent that wrote the newest design says about it. */
function FromAgent({ phase, view }: { phase: Phase; view: TaskView }) {
  const { result } = phase;
  return (
    <>
      {result && (
        <section aria-label="What its agent says" className="grid max-w-184 grid-cols-[minmax(0,1fr)] gap-2">
          <Said plain by="What its agent says about it"><Doc text={result.summary} top={3} /></Said>
          {result.gaps.length > 0 && <><p className="font-semibold">What it leaves open</p><ul className="pl-4.5">{result.gaps.map((gap, i) => <li key={i}><Prose text={gap} /></li>)}</ul></>}
        </section>
      )}
      <Details phase={phase} view={view} />
    </>
  );
}

/** The only copy of an edit that came too late, so it goes with a second tap. */
function Unsaved({ text, design, drop }: { text: string; design: string; drop: () => void }) {
  const [leaving, setLeaving] = useState(false);
  return (
    <div className="note grid grid-cols-[minmax(0,1fr)] justify-items-start gap-3">
      <p>You approved design {design} since, so this edit of the brief cannot be saved any more. Its text is here to copy.</p>
      <textarea aria-label="Your edit that was not saved" className="design-text" rows={12} readOnly value={text} />
      <Button variant="outline" onClick={() => (leaving ? drop() : setLeaving(true))}>{leaving ? "Yes, throw my edit away" : "Throw my edit away"}</Button>
    </div>
  );
}

/** What was taken out and what came, line by line. */
export function Compared({ rows }: { rows: Row[] }) {
  return (
    <div className="compared overflow-clip rounded-lg border border-border py-1">
      {rows.map((row, i) => {
        if (row.kind === "gap") return <p key={i} className="my-1 border-y border-dashed border-border px-3 py-1.5 text-sm text-muted-foreground">{count(row.lines, "line")} without a change</p>;
        const body = <Inert text={row.line.text || " "} />;
        if (row.line.kind === "added") return <ins key={i} className={`${LINE} bg-done-soft`}><span className="text-xs leading-5 font-semibold text-done">Added</span>{body}</ins>;
        if (row.line.kind === "removed") return <del key={i} className={`${LINE} bg-destructive-soft`}><span className="text-xs leading-5 font-semibold text-destructive">Removed</span>{body}</del>;
        return <div key={i} className={LINE}><span className="hidden sm:block" />{body}</div>;
      })}
    </div>
  );
}

const LINE = "grid grid-cols-[minmax(0,1fr)] px-3 py-0.75 no-underline sm:grid-cols-[4.5rem_minmax(0,1fr)]";

type Saving = Omit<NewRevision, "requestId">;

function Editor({ view, at, draft, setDraft, saved }: {
  view: TaskView; at: TextAt; draft: TextDraft; setDraft: (draft: TextDraft | undefined) => void; saved: (revision: number) => void;
}) {
  const { task } = view;
  const host = useHost();
  const key = textKey(task, at);
  const change = useChange(at, true);
  const { designing } = task;
  const { word, newest, revisions, yes } = textAt(task, at);
  const isDesign = word === "design";
  const latest = { number: newest?.number ?? 0, text: newest?.text ?? designing?.template ?? "" };
  const named = (n: number) => nameOf(task, n);
  const [leaving, setLeaving] = useState(false);
  // While nobody knows whether it was saved, the same text goes out as it did. The newest revision can be this very text by then.
  const path = `${paths.task(task.id)}/design`;
  const sent = useSent<NewRevision>(path);
  // The Host counts both texts together, so what goes out names the newest of both, and this is the one that the owner wrote it from.
  const startOf = ({ after }: Saving) => (designing ? revisions.findLast(({ number }) => number <= after)?.number ?? 0 : after);
  const fromHere = sent && Boolean(sent.isDesign) === isDesign && startOf(sent) === draft.after ? sent : undefined;
  // The same words for another brief are another design.
  const again = fromHere?.text === draft.text && fromHere.accepted === draft.accepted ? fromHere : undefined;
  const { troubles } = useContext(VoiceContext);
  const isNow = (one: Saving | undefined) => one !== undefined && latest.number === one.after + 1 && latest.text === one.text;
  const arrived = isNow(fromHere) && !again;
  const tapped = useTapped<NewRevision>(path);
  // What the owner saved themselves is no news to them, and neither is what became of the other text.
  const news = (what: string) => (_: number, now: number) => (now === latest.number && isNow(tapped) ? undefined : what);
  const shown = useShown({ after: draft.after, latest: latest.number, all: task.design.latest.number }, { after: news("the revision you started from"), latest: news("the newest revision"), all: () => undefined });
  const nothing = useNothingShown();
  // Their own save changes nothing about what they had switched for the text before it. A newer revision than theirs is still news.
  const keepsSwitched = (from: number, to: number) => {
    const at = switchingOf(task.id), switching = host.draft<Switching>(at);
    if (switching?.revision === from) host.setDraft(at, { ...switching, revision: to });
  };
  useEffect(() => {
    // Whatever the owner typed since goes on from it, as after an answer.
    if (!arrived) return;
    host.forget(path);
    troubles.drop(path);
    keepsSwitched(draft.after, latest.number);
    setDraft({ ...draft, after: latest.number });
  });
  // The same for a tap that also sent it. It can show here before its answer comes, or without one.
  const sending = sendsBrief(task);
  const lost = useSent<Sending>(sending), sentNow = useTapped<Sending>(sending);
  // Another window can have saved the same words without a yes, or something newer since. So the yes itself has to be the one of this tap.
  const isYesOf = (one: Omit<Sending, "requestId"> | undefined) => at === "brief" && one?.text !== undefined && yes?.number === one.accepted + 1 && yes.revision === one.newest + 1;
  const older = useRead(isYesOf(lost) && yes!.revision !== latest.number ? paths.read.revision(task.id, yes!.revision) : undefined);
  const yesText = yes?.revision === latest.number ? latest.text : older.value?.text;
  const begun = isYesOf(lost) && yesText === lost!.text ? yes!.revision : undefined;
  useEffect(() => {
    if (begun === undefined) return;
    host.forget(sending);
    troubles.drop(sending);
    // The owner chose meanwhile to go on from a newer one.
    if (draft.after !== lost!.revision) return;
    if (draft.text !== yesText) return setDraft({ ...draft, after: begun });
    setDraft(undefined);
    view.open();
  });
  // Their own save is no news, but what somebody saved after that is, also while nobody knows what became of theirs.
  const isOwn = isNow(fromHere) || begun === latest.number || isYesOf(sentNow) && yes!.revision === latest.number && latest.text === sentNow!.text;
  const behind = latest.number > draft.after && !isOwn;
  const before = useRead(behind && draft.after > 0 ? paths.read.revision(task.id, draft.after) : undefined);
  const start = !behind ? latest.text : draft.after === 0 ? designing?.template : before.value?.text;
  // It stays the owner's text, but Orchard would keep it as a design for the other brief.
  const accepted = at === "design" ? designing?.accepted : undefined;
  const another = accepted !== undefined && accepted.number !== draft.accepted;
  const untouched = draft.text === start;
  // The owner says that the words of the newest one fit the brief that they accepted since.
  const fitsAnew = isDesign && !another && designing?.versions.at(-1)?.forBrief === false;
  const same = untouched && !fitsAnew;
  // One from before there was an end can still be corrected, but not grow.
  const long = tooLong(`The ${word}`, draft.text, Math.max(LONGEST_DESIGN, latest.text.length));
  const save = (body: Saving) => {
    // The Host answers a repeat with the task as it is by then, which can have a newer revision, or a yes to this one.
    const [from, number] = [startOf(body), body.after + 1];
    const [done, is] = [at === "brief" ? "sent" : "approved", `Saved as a new ${isDesign ? "version" : "revision"}`];
    return void change.send<Task, NewRevision>(path, body, {
      say: (now) => (textAt(now, at).yes?.revision === number ? `${is}, and ${done} since.` : `${is}. It is not ${done} yet.`),
      shows: paths.read.task(task.id), sent: key, focus: at,
      // Whatever the owner typed meanwhile goes on from the revision that was just saved.
      done: () => {
        keepsSwitched(from, number);
        const more = host.draft<TextDraft>(key);
        if (more?.after === from) host.setDraft(key, { ...more, after: number });
      },
      next: () => { if (!host.draft(key)) saved(number); },
    });
  };
  const words = isDesign ? "Save as a new version" : "Save as a new revision";
  const why = same ? draft.after === 0 ? "Nothing is written yet." : "Nothing changed yet." : behind ? "First look at the newer revision above." : another ? "First look at the brief that you sent since." : long;
  const leave = (
    <Button variant="outline" onClick={() => (untouched || leaving ? setDraft(undefined) : setLeaving(true))}>
      {leaving && !untouched ? "Yes, throw my edit away" : untouched ? "Stop editing" : "Discard my edit"}
    </Button>
  );
  const button = again ? <Act key="save" look="go" change={change} shown={nothing} onAct={() => save(again)}>{words}</Act>
    : <Act key="save" look="go" change={change} shown={shown} off={why} onAct={(was) => save({ text: draft.text, after: was.all, ...(isDesign && { isDesign: true, ...(draft.accepted !== undefined && { accepted: draft.accepted }) }) })}>{words}</Act>;
  return (
    <div className="grid grid-cols-[minmax(0,1fr)] gap-4 font-sans text-base">
      <h3 className="text-title font-semibold">{draft.after === 0 ? "Your own design" : <>Editing {named(draft.after)}</>}</h3>
      <Place id={at} />
      {behind && (
        <div className="note" role="status">
          <p>{named(latest.number)} was saved while you were editing. Your text below does not include it.</p>
          {start !== undefined && <More title={`See what ${named(latest.number)} changed`}>{() => <Compared rows={condense(compare(start, latest.text), 0).filter((row) => row.kind === "line").slice(0, MOST)} />}</More>}
          <button type="button" className="link" onClick={() => setDraft({ ...draft, after: latest.number })}>I included what I need. Save mine after {named(latest.number)}</button>
        </div>
      )}
      {another && !again && (
        <div className="note" role="status">
          <p>You sent brief {named(accepted.revision)} after you began this design. Once you save it, it counts as a design for that one. <PanelLink panel={designPanel(task, "brief", accepted.revision)} className="link">Read brief {named(accepted.revision)}</PanelLink></p>
          <button type="button" className="link" onClick={() => setDraft({ ...draft, accepted: accepted.number })}>My text fits brief {named(accepted.revision)}</button>
        </div>
      )}
      {!(at === "brief" && yes) && <p>{at === "brief" ? "Saving starts nothing. No agent designs before you send it."
        : yes ? "Saving keeps work on the approved revision." : "Saving does not approve it. Building waits for your approval."}</p>}
      <Field label={word === "design" ? "Design" : "Brief"} hint={at === "brief" && designing ? undefined : ONLY_YOU}>
        {(ids) => <textarea {...ids} className="design-text" rows={26} value={draft.text} onChange={(e) => setDraft({ ...draft, text: e.target.value })} />}
      </Field>
      {at === "brief" && yes ? <AcceptBrief view={view} off={why || false} edit={{ key, text: draft.text, leave, only: button }} /> : (
        <Decide next={<YesFollows task={task} to={at} />}>{leave}{button}</Decide>
      )}
    </div>
  );
}
