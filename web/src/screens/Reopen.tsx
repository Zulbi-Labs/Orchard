import * as paths from "../api/paths.ts";
import type { Phase, Reopen as ReopenBody, Task } from "../api/types.ts";
import { Textarea } from "../components/textarea.tsx";
import { Inert } from "../text/Text.tsx";
import { reviewOf } from "../ui/design.ts";
import { Act, Field, OldWords, Quote } from "../ui/parts.tsx";
import { useShown, type Names } from "../ui/shown.ts";
import { useChange, useWords } from "../ui/use.ts";
import { count, isRunning, list, short } from "../ui/words.ts";
import { opening, OPENS, useOpens } from "./Drop.tsx";
import { designChanged, LEFT_OUT, leftOut, yesFor } from "./facts.ts";
import { useGoesOut } from "./Note.tsx";
import { heldResult, StaysSent } from "./PullRequest.tsx";
import type { Ticks } from "./DesignReview.tsx";

/** Of the words for it, wherever the owner began them. */
export const reopenKey = (phase: Phase) => `reopen ${phase.id}`;

const laterThan = (task: Task, phase: Phase) => task.phaseDetails.slice(task.phaseDetails.findIndex((p) => p.id === phase.id) + 1).filter((p) => p.designs === phase.designs);

/** What the owner has to know before a phase is open again whose result they accepted. Nobody knows it until its initiative is `known`. */
export function useReopening(task: Task, phase: Phase, resultId: string) {
  const later = laterThan(task, phase);
  const { known, opens } = useOpens(task);
  // Whoever sends a design back read this version, with what a review says about it.
  const read = phase.designs ? task.designing?.versions.at(-1)?.revision : undefined;
  const readReview = read === undefined ? undefined : reviewOf(task, read)?.review.resultId;
  const { pullRequest: sent } = task;
  return known ? {
    design: yesFor(task, phase), read, readReview, resultId, commit: phase.result?.commit,
    undoes: later.flatMap((p) => (p.result?.decision?.kind === "accepted" ? [{ id: p.result.id, name: p.name, commit: p.result.commit }] : [])),
    closes: task.requests.filter((r) => r.state === "open" && later.some((p) => p.id === r.phaseId)).map((r) => ({ id: r.id, version: r.version, ask: r.ask })),
    saves: later.flatMap((p) => (p.save ? [{ phaseId: p.id, name: p.name, number: p.save.number }] : [])),
    later: later.map((p) => ({ name: p.name, running: isRunning(p) })), opens, leftOut: leftOut(task),
    pull: sent && { state: sent.state, stands: sent.stands, changed: sent.changed, number: sent.number, merged: task.plan.merged.includes(heldResult(task, sent)) },
  } : undefined;
}
type Reopening = NonNullable<ReturnType<typeof useReopening>>;

export const REOPENS: Names<Reopening> = {
  design: designChanged, undoes: "what this undoes", closes: "the open questions that this closes", saves: "the saves that no longer count",
  resultId: "the accepted result", commit: "the accepted commit", later: "what the later phases are doing", opens: OPENS, leftOut: LEFT_OUT,
  pull: "how the pull request stands", read: "the design, which has a newer version", readReview: "the review",
};

export const reopenedAs = (was: Reopening): Omit<ReopenBody, "requestId" | "note"> => ({
  resultId: was.resultId, publication: was.design?.number ?? 0, undoes: was.undoes.map((r) => r.id), closes: was.closes.map(({ id, version }) => ({ id, version })), saves: was.saves.map(({ phaseId, number }) => ({ phaseId, number })), ...opening(was.opens), ...(was.leftOut && { leftOut: was.leftOut.id }),
  ...(was.read !== undefined && { design: { revision: was.read, ...(was.readReview !== undefined && { review: was.readReview }) } }),
});

/** Which of the later phases have to be stopped before. */
export const stopsFirst = ({ later }: Reopening): string | undefined => {
  const running = later.filter((p) => p.running);
  return running.length > 0 ? `Stop ${list(running.map((p) => p.name))} first.` : undefined;
};

/** All that the tap takes back, in words. `asked`: a review is there, so the next one is the owner's choice. */
export function Undoes({ of, task, designs, asked = false }: { of: Reopening; task: Task; designs: boolean; asked?: boolean }) {
  const { later, undoes, closes, saves, opens, leftOut: left } = of;
  const stops = stopsFirst(of);
  return (
    <>
      {later.length > 0 && (
        <p className="note">
          <Inert text={list(later.map((p) => p.name))} /> {designs ? `comes again after the next version of the design${asked ? ", if you want it" : ""}` : "will wait until you accept this phase again, and then work from the new commit"}.
          {stops && <> <Inert text={stops} /></>}
        </p>
      )}
      {undoes.length > 0 && !designs && (
        <p className="note"><b>This undoes what you accepted:</b> <Inert text={list(undoes.map((r) => `${r.name} at ${short(r.commit)}`))} />.</p>
      )}
      {left && <p className="note">You went on without <Inert text={list(left.phases)} />. That was for the work you accepted, so reopening brings {left.phases.length === 1 ? "it" : "them"} back.</p>}
      {closes.length > 0 && (
        <>
          <p>It closes {count(closes.length, "open question")} without an answer:</p>
          <ul className="pl-4.5">{closes.map((r) => <li key={r.id}><Quote text={r.ask} /></li>)}</ul>
        </>
      )}
      {saves.length > 0 && <p className="note">What <Inert text={list(saves.map((s) => `${s.name} saved up to save ${s.number}`))} /> no longer counts. It started from the commit you are reopening.</p>}
      {opens && <p className="note">Its initiative <Inert text={opens.name} /> is complete. Reopening this phase opens it again.</p>}
      {task.pullRequest && <StaysSent task={task} sent={task.pullRequest} />}
    </>
  );
}

/**
 * Opens a phase again whose result was accepted. Everything after it waits then. One that designs only has to do with what comes before
 * the approval, and what the owner `ticks` in its review goes back with their words.
 */
export function Reopen({ phase, task, resultId, ticks }: { phase: Phase; task: Task; resultId: string; ticks?: Ticks | undefined }) {
  const key = reopenKey(phase);
  const { goes, over } = useGoesOut(key);
  const [words, set] = useWords(key, resultId);
  const change = useChange(`phase ${phase.id}`);
  const { designs } = phase;
  const of = useReopening(task, phase, resultId);
  const shown = useShown(of, REOPENS);
  return (
    <>
      {of && <Undoes of={of} task={task} designs={designs === true} asked={ticks?.review !== undefined} />}
      {ticks?.says && <p className="note">Its agent reads this first: <b>{ticks.says}</b></p>}
      <OldWords words={words} set={set} />
      <Field label="What should change?" hint={designs ? "Its agent gets this note. Sending it back starts nothing." : "The next worker gets this note. Reopening starts nothing."}>
        {(ids) => <Textarea {...ids} rows={3} value={words.text} onChange={(e) => set({ text: e.target.value })} />}
      </Field>
      <Act change={change} shown={shown} off={!words.text.trim() && !ticks?.says && (designs ? "Tick a finding, or write what should change." : "Write the note first.")} onAct={(was) => {
        const note = [ticks?.says, words.text.trim()].filter(Boolean).join("\n\n");
        void change.send<Task, ReopenBody>(paths.phase(phase.id) + "/reopen", { ...reopenedAs(was), note }, {
          onSend: goes(note), say: `${designs ? "The design is sent back" : `${phase.name} is open again`}. Nothing has started.`, shows: paths.read.task(task.id), sent: ticks ? [key, ticks.draft] : key, done: over, refused: over, focus: "title",
        });
      }}>{designs ? "Send it back" : <>Reopen <Inert text={phase.name} /></>}</Act>
    </>
  );
}
