import { useState } from "react";
import * as paths from "../api/paths.ts";
import type { Account, HandleReviews, Upstream, YesToDrafts } from "../api/types.ts";
import { Tick } from "../components/choice.tsx";
import { Inert } from "../text/Text.tsx";
import { same } from "../ui/shown.ts";
import { useRead } from "../ui/use.ts";
import { OneOf } from "./Choices.tsx";
import type { PickedStep } from "./StepAgents.tsx";

interface Selection { shown: string; reviews: HandleReviews }

/** The owner's choice is local to the exact draft, builder and list of writers on screen. */
export function useReviewRequests(draft: YesToDrafts | undefined, upstream: Upstream | undefined, step: PickedStep | undefined, accounts: Account[] | undefined, tries: number) {
  const account = accounts?.find((one) => one.id === step?.takes.accountId);
  const can = draft && upstream && step && account && account.starts === "balanced"
    && (account.kind === "stand_in" || (account.kind === "codex" && account.billed === "plan"))
    && (account.budget === "left" || account.budget === "no_limit");
  const kind = useRead(can ? paths.read.kinds : undefined).value?.attached.find((one) => one.id === "orchard/pull-request" && one.agreedAt !== undefined);
  const people = kind?.people.filter((one) => one.id.startsWith(upstream?.host + "/") && /^[1-9]\d*$/.test(one.id.split("/")[1] ?? ""));
  const [choice, choose] = useState<Selection>();
  const shown = JSON.stringify([draft, upstream?.repository, step?.input, account?.signedIn, kind?.shown, people, tries]);
  if (choice && (!can || !same(shown, choice.shown))) choose(undefined);
  if (!can || !people?.length) return undefined;
  const reviews: HandleReviews = choice?.shown === shown ? choice.reviews : {
    phaseId: step.phaseId, accountId: account.id, reviewers: [], starts: 3, rounds: 3, answer: false,
  };
  const change = (part: Partial<HandleReviews>) => {
    const next = { ...reviews, ...part };
    if (!next.repair) delete next.repair;
    choose(next.reviewers.length ? { reviews: next, shown } : undefined);
  };
  return { reviews, people, change, tries, name: account.name, repository: upstream.repository };
}

const counts = (length: number) => Array.from({ length }, (_, i) => ({ value: String(i + 1), name: String(i + 1) }));

export function ReviewRequests({ of, busy }: { of: ReturnType<typeof useReviewRequests>; busy: boolean }) {
  if (!of) return null;
  const { reviews, people, change, tries, name, repository } = of;
  const { reviewers, starts, rounds, answer } = reviews;
  return (
    <fieldset disabled={busy} className="grid min-w-0 gap-2">
      <legend>Let <Inert text={name} /> read reviews on <Inert text={repository} /></legend>
      {people.map(({ id, name }) => (
        <Tick key={id} checked={reviewers.includes(id)} onTick={(yes) => change({ reviewers: yes ? [...reviewers, id] : reviewers.filter((one) => one !== id) })}>
          From <Inert text={name} />
        </Tick>
      ))}
      {!!reviewers.length && <>
        <div className="flex flex-wrap items-center gap-2">Up to <OneOf label="Maximum starts on this draft to read reviews" value={String(starts)} options={counts(10)} onChange={(n) => change({ starts: Number(n) })} className="w-auto" /> {starts === 1 ? "start" : "starts"} to read reviews on this draft</div>
        {tries > 0 && <Tick checked={reviews.repair === true} onTick={(repair) => change({ repair })}>Fix small requests within this design · Reopens accepted work and uses the task’s tries</Tick>}
        <Tick checked={answer} onTick={(answer) => change({ answer })}>Post the builder’s answers on the pull request</Tick>
        {(answer || reviews.repair) && <div className="flex flex-wrap items-center gap-2">Up to <OneOf label={reviews.repair ? "Maximum rounds per conversation" : "Maximum answers per conversation"} value={String(rounds)} options={counts(3)} onChange={(n) => change({ rounds: Number(n) })} className="w-auto" /> {reviews.repair ? (rounds === 1 ? "round" : "rounds") : (rounds === 1 ? "answer" : "answers")} per conversation</div>}
      </>}
    </fieldset>
  );
}
