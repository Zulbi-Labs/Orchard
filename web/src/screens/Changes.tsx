import { ChangeLimit } from "./ProjectLimits.tsx";
import { madeCommit, Commit, comparisonOf, ExactLink } from "../ui/comparison.tsx";
import { useRef, useState, type ReactNode } from "react";
import type { Phase, SentPullRequest, Task } from "../api/types.ts";
import { Button } from "../components/button.tsx";
import { Changed, ChevronRight, Outside, PullRequest as Pull } from "../components/icons.tsx";
import { Opens as Opening, ROW, ROWS } from "../components/row.tsx";
import { PanelLink } from "../frame/SidePanel.tsx";
import { Inert } from "../text/Text.tsx";
import { mergedSay, wholeOf, type OneChange } from "../ui/changes.ts";
import { menuOf, MoreAbout } from "../ui/more.tsx";
import { artifactPanel } from "../ui/tabs.ts";
import { isReviewer, pullsOf } from "../ui/phases.ts";
import { More, Quote, When } from "../ui/parts.tsx";
import { useHandsOver } from "../ui/use.ts";
import { isLast } from "../ui/way.ts";
import { count, isRunning, list } from "../ui/words.ts";
import { DecideTogether } from "./DecideTogether.tsx";
import { ChangeLines } from "./ChangeLines.tsx";
import { Entry, FieldValue } from "./Artifact.tsx";
import type { Opens } from "./Artifacts.tsx";
import { acceptedByChecks } from "./ChecksAccept.tsx";
import { Notes, Others } from "./Asked.tsx";
import { reviewBy, ReviewOfChange } from "./ChangeReview.tsx";
import { delivered } from "./Drop.tsx";
import { groupsOf, wentOnSince } from "./findings.ts";
import { Merged } from "./Merged.tsx";
import { OutsideCard } from "./OutsideCard.tsx";
import { Part } from "./Part.tsx";
import { addressOf, PullRequestPart, standsOf, WhatWasSent } from "./PullRequest.tsx";
import { PrBadge } from "./PullState.tsx";
import { Totals } from "./Files.tsx";
import { isOlder, MadeRows, Result } from "./Result.tsx";
import { Reviews } from "./Review.tsx";
import { asidesOf, ToMade, whoTakes } from "./Shown.tsx";
import { StepBar } from "./StepBar.tsx";
import type { TaskView } from "./Task.tsx";
import { Details } from "./TaskFacts.tsx";
import { Tried } from "./Tries.tsx";

export const CHANGES = "changes";

interface Shows { view: TaskView; artifacts: Opens; bar: Phase | undefined; merges: boolean; free: boolean; named: Phase | undefined; asked: Phase | undefined }

const madeIn = (task: Task, asked: Phase | undefined) => task.phaseDetails.filter((phase) => !phase.designs)
  .filter((phase) => phase.result || phase.save || reviewBy(task, phase.id) || phase !== asked && (phase.waiting.length > 0 || task.requests.some(({ phaseId }) => phaseId === phase.id)));

/** All that this task made. With several changes each has a line, and the work of the one that the page is about stands in its own. */
export function Changes(of: Shows) {
  const { view, artifacts, asked } = of;
  const task: OneChange = view.task;
  const { changesMerged } = wholeOf(task);
  const made = madeIn(task, asked);
  const listed = task.phaseDetails.filter((phase) => made.includes(phase) || !phase.designs && onlyAside(phase));
  const pulls = pullsOf(wholeOf(task)).map((one) => <OutsideCard key={one.linkId} of={one} {...artifacts} />);
  return (
    <Part id={CHANGES} title={task.review ? "Review" : "Changes"} says={task.change ? changesMerged && mergedSay(changesMerged) : listed.length === 0 && "Nothing yet"}>
      {task.review && <Reviews of={task.review} task={task} />}
      {task.change && <DecideTogether key={task.id} task={wholeOf(task)} />}
      {task.change ? <><ChangeLines task={task}><Work {...of} made={made} listed={listed} pulls={null} /></ChangeLines>{pulls}</> : <Work {...of} made={made} listed={listed} pulls={pulls} />}
    </Part>
  );
}

/**
 * What one change made, oldest first: what each step says about it, what Orchard ran on it and what a review found, and above
 * that the pull request. `bar` is the result that the bar at the bottom is about, `merges` is once only its merge is left, `named` the
 * step in the address, `free` says that nothing has that bar, and `asked` the one whose questions stand above.
 */
function Work({ view, artifacts, bar, merges, free, named, asked, pulls, made, listed }: Shows & { pulls: ReactNode; made: Phase[]; listed: Phase[] }) {
  const { task } = view;
  const { pullRequest } = task;
  const sent = pullRequest?.state === "opened" ? pullRequest : undefined;
  const about = (named?.designs ? undefined : named) ?? made.at(-1) ?? task.phaseDetails.find((phase) => !phase.designs && phase.status !== "left_out");
  return (
    <>
      {sent && <There sent={sent} view={view} artifacts={artifacts} />}
      {/* While it is what the task is at, it stands above with the next tap. Later it only says what became of it. */}
      {pullRequest && (task.stage !== "on_its_way" || delivered(task) !== undefined && task.plan.merged.includes(delivered(task)!)) && <PullRequestPart task={task} project={view.project} quiet free={free} looking={undefined} look={() => undefined} next={undefined} asked={undefined} />}
      {pulls}
      {merges && <MergedYet key={task.id} task={task} />}
      {listed.length === 0 && !task.design.publication && <p className="text-muted-foreground">{`${task.designing ? "Building" : "Work"} begins after you approve the ${task.designing ? "design" : "brief"}.`}</p>}
      {listed.length > 0 && (
        <ul className="grid list-none grid-cols-[minmax(0,1fr)] divide-y divide-border *:py-2 *:first:pt-0 *:last:pb-0">
          {listed.map((phase) => {
            // What waits for the owner is never folded, and neither is what they came for.
            const review = reviewBy(task, phase.id);
            const waits = review && (groupsOf(review).open.length > 0 || groupsOf(review).notFollowed.length > 0 || wentOnSince(task, phase.id, review.commit) !== undefined);
            const open = phase === named || onlyAside(phase) || waits || phase.result && !phase.result.decision || isLast(task, phase) || phase.review === true && !isOlder(task, phase) && phase.result?.review?.word === "findings";
            return <li key={phase.id}><Step phase={phase} view={view} open={open === true} bar={phase === bar} above={phase === asked} /></li>;
          })}
        </ul>
      )}
      {about && task.design.publication && <Details phase={about} view={view} />}
    </>
  );
}

/** With a save or a result, its changes lead to what was set aside too. It may still have saved once: that is not here any more after an earlier step was reopened. */
const onlyAside = (phase: Phase) => !phase.result && !phase.save && asidesOf(phase).length > 0;

/** A merged result starts in the menu. Once shown here, keep the form so it can compare a new result with what the owner saw. */
function MergedYet({ task }: { task: Task }) {
  const merged = task.plan.merged.includes(delivered(task) ?? "");
  const [open, setOpen] = useState(!merged);
  if (!open && !merged) setOpen(true);
  return open && <Merged task={task} />;
}

function Step({ phase, view, open, bar, above }: { phase: Phase; view: TaskView; open: boolean; bar: boolean; above: boolean }) {
  const { result, save } = phase;
  const review = reviewBy(view.task, phase.id);
  // The work can have gone on after the result was sent back.
  const newer = save && save.commit !== result?.commit ? save : undefined;
  const taken = asidesOf(phase).flatMap((one) => whoTakes(one) ?? []);
  const title = <span className="flex flex-wrap items-baseline justify-between gap-x-4"><span id={`made-${phase.id}`} tabIndex={-1}><Inert text={phase.name} /></span><span className="ml-auto text-right text-sm font-normal text-muted-foreground"><Says phase={phase} view={view} /></span></span>;
  const body = () => (
    <Made phase={phase}>
      {newer && <p className="text-muted-foreground">{isRunning(phase) ? "Not finished yet. " : !result && "It did not get to a result. "}The newest save is <Quote text={newer.note} />, <Commit task={view.task} phase={phase} commit={newer.commit} />.</p>}
      {onlyAside(phase) && (
        <div className="grid grid-cols-[minmax(0,1fr)] gap-1">
          <p className="text-muted-foreground">These edits are set aside as unfinished{taken.length ? <>. {taken.join(" ")}</> : ", and no other worker gets them."}</p>
          <ul className={ROWS}>
            {asidesOf(phase).map(({ generation, ref, files }) => (
              <li key={generation}><ToMade what="changes" phase={phase} of={ref} beside={view.beside} className={ROW}><Opening icon={<Changed className="text-muted-foreground" />} title={`Set aside from worker ${generation}`} end={count(files, "file")} /></ToMade></li>
            ))}
          </ul>
        </div>
      )}
      {newer && <MadeRows phase={phase} commit={newer.commit} view={view} />}
      {/* What it does now stands above, and with it what it tried before. */}
      {(view.task.stage === "dropped" || ["result", "done", "left_out"].includes(phase.status)) && <Tried phase={phase} view={view} said={bar} />}
      {!result && review && <ReviewOfChange review={review} view={view} bar={false} />}
      {result && <Result result={result} phase={phase} view={view} bar={bar} />}
      {!above && view.task.stage !== "dropped" && <Notes phase={phase} view={view} />}
      {!above && <Others of={view.task.requests.filter(({ phaseId }) => phaseId === phase.id)} task={view.task} />}
    </Made>
  );
  // It has the bar at the bottom, which would go away with it. So nobody can fold it before they decided.
  if (bar) return <><div className="flex min-h-8 items-center text-base font-semibold *:flex-1 touch:min-h-touch">{title}</div><div className="pt-1 pb-3">{body()}</div></>;
  return <More key={`${phase.id} ${open}`} open={open} title={title} summaryClassName="[&>span]:flex-1">{body}</More>;
}

/** It folds once it is decided, also by a tap elsewhere. Its line then has the focus. */
function Made({ phase, children }: { phase: Phase; children: ReactNode }) {
  const box = useRef<HTMLDivElement>(null);
  useHandsOver(box, `made-${phase.id}`);
  return <div ref={box} className="grid w-full grid-cols-[minmax(0,1fr)] gap-5">{children}</div>;
}

/** How a step stands, in the line that opens it. */
function Says({ phase, view: { task } }: { phase: Phase; view: TaskView }): ReactNode {
  const { result, save } = phase;
  const review = reviewBy(task, phase.id);
  if (!result && review) return <>An earlier version, <Commit task={task} phase={phase} commit={review.commit} /></>;
  if (!result) {
    if (!save) return phase.status === "left_out" ? "Left out" : onlyAside(phase) && "Set aside";
    const by = madeCommit(task, phase, save.commit);
    const label = `Save ${save.number}`;
    return by ? <ExactLink panel={comparisonOf(by, save.commit)}>{label}</ExactLink> : label;
  }
  const found = result.findings?.length ?? 0;
  if (result.review) return <>{isReviewer(task, phase) && isOlder(task, phase) ? "An earlier version" : result.review.word === "clear" ? "Clear" : found ? count(found, "open finding") : "Findings"}{result.review.scope === "outside" && ", outside what you approved"}, <Commit task={task} phase={phase} commit={result.commit} /></>;
  const { decision } = result;
  return <>{decision ? decision.kind === "accepted" ? `Accepted by ${decision.byChecks ? "Orchard" : decision.leadSaid === undefined ? "you" : "the Lead"}` : "Sent back" : result.offer?.with === "lead" ? "With the Lead" : result.checksFirst ? "Orchard looks at its checks" : "Not decided yet"}, <Commit task={task} phase={phase} commit={result.commit} /></>;
}

/** Of so many fields only those that an artifact type has an opinion about. The rest stands with the artifact itself. */
const MOST = 6;

/** The pull request as GitHub has it. */
function There({ sent, view, artifacts: { open } }: { sent: SentPullRequest; view: TaskView; artifacts: Opens }) {
  const { task } = view;
  const matches = task.artifacts.filter(({ artifact }) => artifact.id === sent.artifactId);
  const linked = matches.length === 1 ? matches[0] : undefined;
  const { artifact, conversations, conversationCount, conversationsUnread } = linked ?? {};
  const shown = conversations?.length ?? 0;
  const total = conversationCount ?? shown;
  const titleOfReviews = (shown < total ? `${shown} of ` : "") + count(total, "review conversation");
  const title = <><Inert text={sent.title} /> <span className="font-normal text-muted-foreground">#{sent.number}</span></>;
  const [files, added, removed] = ["files", "added", "removed"].map((key) => artifact?.fields.find(({ name }) => name === key)?.value);
  const { steps: byChecks, notices } = acceptedByChecks(task);
  const address = addressOf(sent);
  const state = standsOf(task, sent);
  // What a step of its bar says already is not said twice.
  const fields = artifact?.fields.filter(({ name, tone, value }) => tone !== undefined && value !== undefined && !artifact.steps.some(({ shows }) => shows === name)).slice(0, MOST) ?? [];
  return (
    <section aria-labelledby="there" className="grid grid-cols-[minmax(0,1fr)] rounded-lg border border-border [&_li:last-child>a]:rounded-b-lg">
      <div className="flex min-h-13 flex-wrap items-center gap-x-2.5 px-4 py-2">
        <Pull className="size-4 shrink-0" />
        <h3 id="there" {...(artifact && menuOf(artifactPanel(task.id, artifact.id)))} className="min-w-0 flex-[1_1_14rem] truncate text-base font-semibold">{artifact ? <ExactLink panel={artifactPanel(task.id, artifact.id)}>{title}</ExactLink> : title}</h3>
        {state && <PrBadge state={state} />}
        {address && <a href={address} target="_blank" rel="noopener noreferrer" className="inline-flex min-h-8 items-center gap-2 px-1 text-sm font-semibold text-foreground no-underline hover:underline touch:min-h-touch">GitHub <Outside className="size-3.5" /></a>}
        {artifact && <MoreAbout about={artifactPanel(task.id, artifact.id)} name={sent.title} className="size-touch" />}
        {artifact && <Button {...menuOf(artifactPanel(task.id, artifact.id))} variant="ghost" size="icon" aria-label="All about this pull request" onClick={() => open(artifact.id)}><ChevronRight /></Button>}
      </div>
      {sent.allowedBy && <p className="px-4 pb-2 text-sm text-muted-foreground">{!sent.beforeYes ? "Opened by rule" : byChecks.length === 0 ? "Opened by itself. You have not accepted this work yet." : <>Opened by itself. Orchard accepted <Inert text={list(byChecks)} />{notices.length === 0 && ", because every check passed"}. You accept the work at the end.</>}</p>}
      {artifact && <div className="px-4 pb-3"><StepBar of={artifact} /></div>}
      <ul className={`${ROWS} border-b-0 [&_a]:px-4`}>
        {fields.map((field) => <li key={field.name} className="flex min-h-11 items-center justify-between gap-3 px-4 py-2"><span className="min-w-0"><Inert text={field.title} /></span><span className="min-w-0 text-sm"><FieldValue field={field} /></span></li>)}
        {artifact && typeof files === "number" && (
          <li><PanelLink className={ROW} panel={artifactPanel(task.id, artifact.id)} {...menuOf(artifactPanel(task.id, artifact.id))}>
            <Opening icon={<Changed className="text-muted-foreground" />} title="Changes" end={typeof added === "number" && typeof removed === "number" ? <Totals files={files} added={added} removed={removed} /> : count(files, "file")} />
          </PanelLink></li>
        )}
      </ul>
      {(shown > 0 || conversationCount !== undefined || conversationsUnread) && (
        <div className="px-4 pb-2">
          {conversationsUnread && <p className="note">{shown ? "Some review conversations are unavailable." : "Cannot read review conversations now."}</p>}
          {!shown && conversationCount !== undefined && <p>{conversationsUnread ? "Last seen · " + count(total, "review conversation") : titleOfReviews}</p>}
          <More key={sent.artifactId} hidden={!shown} title={titleOfReviews + (conversations?.some((one) => one.needsOwner) ? " · Needs you" : "")}>{() => conversations?.map(({ id, resolved, outdated, partial, comments, place, assessment, needsOwner, projectLimit, answered }) => (
            <section key={id} className="grid min-w-0 gap-2">
              <h4 className="font-semibold">{resolved ? "Resolved" : "Open"}{outdated && " · Line changed"}{answered && " · Answered"}{!comments.length ? " · Comments unavailable" : partial && " · Some comments missing"}</h4>
              {!comments.length && place && <code className="wrap-anywhere"><Inert text={place} /></code>}
              {projectLimit && <p className="note"><Inert text={projectLimit} /> · <ChangeLimit projectId={task.projectId} /></p>}
              {needsOwner && <p className="note"><b>Needs you</b> · <Inert text={needsOwner} /></p>}
              {assessment && !answered && <p><b>Builder</b> · <Inert text={assessment} /></p>}
              {comments.map((comment) => <Entry key={comment.id} entry={comment} outside />)}
            </section>
          ))}</More>
          {artifact?.readAt && <p className="text-sm text-muted-foreground">Last read <When at={artifact.readAt} /></p>}
        </div>
      )}
      <div className="px-4"><WhatWasSent sent={sent} task={task} /></div>
    </section>
  );
}
