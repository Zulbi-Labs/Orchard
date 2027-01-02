import { useId, useState } from "react";
import type { Read } from "../api/host.ts";
import * as paths from "../api/paths.ts";
import type { AllowsDrafts, EndDrafts, MayDraft, Task, YesToDrafts } from "../api/types.ts";
import { Tick } from "../components/choice.tsx";
import { Inert } from "../text/Text.tsx";
import { Act, More, When } from "../ui/parts.tsx";
import { same, useShown } from "../ui/shown.ts";
import { useChange, useRead } from "../ui/use.ts";
import { Why } from "./NeedsPerson.tsx";

interface Chosen { on: boolean; can: YesToDrafts | undefined }

/** For `useShown`. The tick is the owner's own, and other words beside it are news. */
export const draftsChanged = (was: Chosen, now: Chosen) => (now.on && !same(was.can, now.can) ? "what Orchard would open by itself" : undefined);

/** What the tap sends. */
export const yesTo = ({ on, can }: Chosen) => (on && can ? { drafts: can } : {});

/**
 * The right to open a draft without another tap, which the owner gives with the yes to a design. Without a `path` none can come
 * of it. `loads` until GitHub has said who can read it there. If nobody can ask, the design is approved without it.
 */
export function useDrafts(path: Read<MayDraft> | undefined) {
  const { value: may, refusal } = useRead(path);
  const [chosen, choose] = useState<boolean>();
  const can: YesToDrafts | undefined = may?.says !== undefined && may.shown !== undefined ? { says: may.says, shown: may.shown } : undefined;
  // Lifting a restriction elsewhere must not restore a tick that the owner could no longer see.
  if ((may?.kept && chosen !== false) || (may?.afterYes && chosen === undefined)) choose(false);
  const on = chosen ?? may?.afterYes !== true;
  return { can, on, choose, kept: may?.kept, why: may?.why ?? refusal?.message, loads: path !== undefined && !may && !refusal, facts: { on, can } satisfies Chosen };
}

/** It stands beside the tap that gives it. */
export function OpensDraft({ of: { can, on, choose, why, loads, kept }, busy }: { of: ReturnType<typeof useDrafts>; busy: boolean }) {
  const terms = useId();
  if (loads) return <p role="status" className="text-sm text-muted-foreground">Asking GitHub who can read a pull request there. Nothing is sent.</p>;
  if (kept) return <p><Why text={kept.says} kept={[kept]} /></p>;
  if (!can) return why ? <p className="text-sm text-muted-foreground">No draft opens by itself. <Inert text={why} /></p> : null;
  return (
    <div className="grid grid-cols-[minmax(0,1fr)]">
      {on && <p id={terms}><Inert text={can.says} /></p>}
      <Tick checked={on} {...(on && { about: terms })} disabled={busy} onTick={choose}>Open the work as a draft pull request by itself</Tick>
    </div>
  );
}

/** That the right counts now, and how to end it. */
export function MayStillDraft({ task, of: { number, says, at, reviews } }: { task: Task; of: AllowsDrafts }) {
  const change = useChange();
  const kept = task.kept.find(({ action }) => action === "push" || action === "open");
  const shown = useShown({ number }, { number: "what you allowed" });
  return (
    <More title={kept ? "Draft on hold" : "Opens a draft by itself"}>{() => (
      <div className="grid grid-cols-[minmax(0,1fr)] justify-items-start gap-2">
        {kept ? <p><Why text={kept.says} kept={[kept]} /></p> : <p className="text-sm"><Inert text={says} /></p>}
        <p className="text-sm text-muted-foreground">You said so <When at={at} />. {task.designing ? "A new brief, a new design or a pause ends it." : "A new version of the brief or a pause ends it."}</p>
        {reviews && <StopReviews task={task} number={number} reviews={reviews} />}
        <Act change={change} shown={shown} onAct={(was) => void change.send<Task, EndDrafts>(`${paths.task(task.id)}/end-drafts`, { number: was.number }, {
          say: "Nothing of it goes to GitHub before you accept it", shows: paths.read.task(task.id), focus: "title",
        })}>Stop this</Act>
      </div>
    )}</More>
  );
}

function StopReviews({ task, number, reviews }: { task: Task; number: number; reviews: NonNullable<AllowsDrafts["reviews"]> }) {
  const change = useChange();
  const shown = useShown({ number, reviews }, { number: "what you allowed", reviews: "who may ask for a review" });
  const { reviewers, starts, rounds, answer } = reviews;
  return (
    <>
      <p className="text-sm">Reviews from <Inert text={reviewers.join(", ")} /> · Up to {starts} {starts === 1 ? "start" : "starts"} to read reviews · {reviews.repair ? `Fixes within this design · Up to ${rounds} ${rounds === 1 ? "round" : "rounds"} per conversation · ${answer ? "Replies" : "No replies"}` : answer ? `Up to ${rounds} ${rounds === 1 ? "answer" : "answers"} per conversation` : "No replies"}</p>
      <Act change={change} shown={shown} onAct={(was) => void change.send<Task, EndDrafts>(`${paths.task(task.id)}/end-drafts`, { number: was.number, reviewsOnly: true }, {
        say: reviews.repair ? "Review runs, fixes and replies stopped" : "Review runs and replies stopped", shows: paths.read.task(task.id), focus: "title",
      })}>{reviews.repair ? "Stop review runs, fixes and replies" : "Stop reading reviews"}</Act>
    </>
  );
}
