import { useContext, useEffect, useEffectEvent, useState } from "react";
import * as paths from "../api/paths.ts";
import type { Note as NoteBody, Phase, Task } from "../api/types.ts";
import { Textarea } from "../components/textarea.tsx";
import { asksFor } from "../talk/Ways.tsx";
import type { Way } from "../talk/way.ts";
import { Act, Field, OldWords } from "../ui/parts.tsx";
import { useNothingShown, useShown, type Shown } from "../ui/shown.ts";
import { useChange, useDraft, useHost, useRead, useSending, useSent, useUnsure, useWords, VoiceContext } from "../ui/use.ts";
import { GOES_ON_SOON } from "../ui/words.ts";
import { designChanged, undecided, worker, workerChanged, yesFor } from "./facts.ts";
import { Outdates } from "./Question.tsx";

/** Whether a note from the owner still reaches a worker of this phase. What is in the way of one that worked before does not keep the next from coming. */
export const takesNotes = (phase: Phase, task: Task) => task.stage !== "dropped"
  && (["working", "stopped", "continue", "result"].includes(phase.status) || phase.run !== undefined && ["ready", "waits", "blocked"].includes(phase.status));

/** Of the words, wherever the owner writes them. */
export const noteKey = (phase: Phase) => `note ${phase.id}`;

interface SentNote { text: string; receipt: string }
interface Told extends SentNote { publication: number; past?: boolean }

/** The decision can disappear while the answer is on its way. */
export function useGoesOut(key: string) {
  const [, tell] = useDraft<SentNote>(`${key} sent`);
  return { goes: (text: string) => (receipt: string) => tell({ text, receipt }), over: () => tell(undefined) };
}

/** A different tap can have left the same words. A rewritten note still needs its original tap to settle it. */
export const hasArrived = (told: SentNote, phase: Phase): boolean => !!told.receipt &&
  (phase.result?.decision?.receipt === told.receipt || [...phase.waiting, ...phase.takenUp].some(({ receipt, text }) => receipt === told.receipt && text === told.text));

/**
 * The words of a note, what a tap rests on, and the tap. It `reaches` nobody without a yes of the owner. While nobody knows
 * whether it arrived, the same words go out as they did, whoever works there by now: for another worker it would be a second note,
 * or it would interrupt that one too. They are other words under another approval, and once the owner has cleared the field.
 */
export function useNote(phase: Phase, task: Task) {
  const design = yesFor(task, phase);
  const outdates = undecided(phase);
  const receiver = worker(phase);
  const host = useHost();
  const { troubles } = useContext(VoiceContext);
  const key = noteKey(phase);
  const [words, write] = useWords(key, `${design?.number}`);
  const change = useChange(`phase ${phase.id}`, true);
  const nothing = useNothingShown();
  const warning = useRead(paths.read.projects).value?.find((one) => one.id === task.projectId)?.limits?.warning;
  const now = useShown(design && { design, receiver, outdates, warning }, { warning: "the project’s token limit", design: designChanged, receiver: workerChanged, outdates: "the result that waits for you" });
  const at = `${paths.phase(phase.id)}/notes`;
  const text = words.text.trim();
  const [told, tell] = useDraft<Told>(`${key} sent`);
  const unsure = useUnsure(at);
  const sending = useSending(at);
  const sent = useSent<NoteBody>(at);
  // Only the page that sent it can repeat the very same tap. For any other one these are new words.
  const [isOld] = useState(told !== undefined && !unsure && !sending);
  // The answer to a tap can be lost. Then its words are here already, and a second tap would end another run with them.
  const arrived = told !== undefined && !change.busy && hasArrived(told, phase);
  const over = () => tell(undefined);
  // The next tap with the same words is a new one, for whoever is at work then.
  const clear = useEffectEvent(() => { if (told?.past) over(); else { if (text === told?.text) write({ text: "" }); over(); } troubles.set(undefined); host.happened(at); });
  useEffect(() => { if (arrived) clear(); }, [arrived]);
  const anew = useEffectEvent(over);
  useEffect(() => { if (isOld && !arrived) anew(); }, [isOld, arrived]);
  const set: typeof write = (next) => {
    // The first try is among what was `sent` only once its answer is lost.
    const under = sent ?? told;
    const moves = next.text?.trim() === "" || under && under.publication !== design?.number;
    // What is on its way can still arrive, and only what the page remembers of it settles that.
    if (moves && sending) {
      if (told) tell({ ...told, past: true });
    } else if (moves) {
      if (told) over();
      host.forget(at);
      troubles.drop(at); // It promises that the same words again are no second note.
    }
    write(next);
  };
  /** The same words go out again as the very same tap, whoever is at work by now, and in the way that was chosen for them. */
  const again = sent?.publication === design?.number && sent?.text === text ? sent : undefined;
  const shown: Shown<NonNullable<typeof now.facts> | { again: typeof again & object }> = again ? { ...nothing, facts: { again } } : now;
  const send = async (was: NonNullable<typeof shown.facts>, { focus, way }: { focus?: string[]; way?: Way } = {}) => {
    if (host.isBusy(at)) return; // Or this would pass for what is on its way.
    const body = "again" in was ? was.again : {
      ...(way === "interrupt" && was.warning && { warning: was.warning }), text, publication: was.design.number, ...was.receiver, ...(was.outdates ? { outdates: was.outdates.id } : {}), ...asksFor(way),
    };
    const onSend = (receipt: string) => tell({ text, publication: body.publication, receipt });
    await change.send<Task, NoteBody>(at, body, { onSend, say: body.interrupt ? `Interrupted. ${GOES_ON_SOON}` : body.steer ? "Sent. The worker reads it at its next step" : "Note left for the worker", shows: paths.read.task(task.id), sent: key, done: over, again: "again" in was, refused: (why) => { if (why.error !== "signed_out") over(); }, ...(focus !== undefined && { focus }) });
    // They let go of an interrupt while it was on its way. If its answer is lost, the same words must not stop anyone again by themselves.
    if (body.interrupt && !host.isBusy(at) && host.draft<Told>(`${key} sent`)?.past) {
      over();
      host.forget(at);
      troubles.drop(at);
    }
  };
  /** Nothing else goes out here before that. It can be from before the owner left this page and came back. */
  const waits = sending && !change.busy ? "What you sent before is still on its way." : undefined;
  return { words, set, receiver, outdates, change, shown, send, again, waits, reaches: design !== undefined };
}

export function Note({ phase, task }: { phase: Phase; task: Task }) {
  const { words, set, receiver, outdates, change, shown, send, again, waits, reaches } = useNote(phase, task);
  if (!reaches) return null;
  return (
    <>
      <OldWords words={words} set={set} />
      <Field label="Note" hint={receiver.working ? "The worker gets it the next time it looks for messages." : "The next worker gets it. This starts nothing."}>
        {(ids) => <Textarea {...ids} rows={3} value={words.text} onChange={(e) => set({ text: e.target.value })} />}
      </Field>
      {outdates && <Outdates />}
      <Act change={change} shown={shown} off={!words.text.trim() ? "Write the note first." : waits ?? (again?.interrupt && `It is not known whether you interrupted the worker with these words. ${receiver.working ? "Send them again from its thread, or change them." : "Change them to leave them as a note."}`)} onAct={(was) => void send(was)}>Leave this note</Act>
    </>
  );
}
