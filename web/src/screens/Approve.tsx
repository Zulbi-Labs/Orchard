import { ReviewRequests, useReviewRequests } from "./ReviewRequests.tsx";
import { TaskActions } from "./TaskActions.tsx";
import { useApprovalLinks } from "./TaskAccess.tsx";
import { useEffect, useLayoutEffect, useState } from "react";
import * as paths from "../api/paths.ts";
import type { Approval, ByItself, CheckCommand, Task } from "../api/types.ts";
import { Button, buttonVariants } from "../components/button.tsx";
import { Tick } from "../components/choice.tsx";
import { Decide, Ways } from "../frame/Bar.tsx";
import { Inert } from "../text/Text.tsx";
import { ofChange, stepIn } from "../ui/changes.ts";
import { madeFrom, nameOf, newerIn, reviewOf, textAt } from "../ui/design.ts";
import { Act } from "../ui/parts.tsx";
import { brings } from "../ui/moved.ts";
import { href } from "../ui/route.ts";
import { same, useShown } from "../ui/shown.ts";
import { canChooseAgain, chosenOf, everyStep, isLapsed, isOn, missingReviewer, switchingOf, type Switched, type Switching } from "../ui/optional.ts";
import { useChange, useDraft, useHost, useRead } from "../ui/use.ts";
import { isSent } from "../ui/way.ts";
import { accountName, count, isRunning, list, stillTemplate } from "../ui/words.ts";
import { EffectList } from "./Wish.tsx";
import { Plan } from "./Begin.tsx";
import { NamedInDesign } from "./ChangeLines.tsx";
import { Starting, starting, startingFacts, startingNames, phasesFor, useStarting, whyNotStarting } from "./ByItself.tsx";
import { ChecksReminder, RequestChecks } from "./ChecksAccept.tsx";
import { commandsOf, OlderChecks, Unread } from "./OlderChecks.tsx";
import { approved as approvedOf, designChanged, DESIGNS, isHeld, LEFT_OUT, leftOut, olderOf, undecided, yesFor } from "./facts.ts";
import { OPTIONAL_CHANGED, Switches } from "./Optional.tsx";
import { useLogReaders } from "./LogReader.tsx";
import { isOver, isReady, Plans, readPlans } from "./MovedFlag.tsx";
import { draftsChanged, OpensDraft, useDrafts, yesTo } from "./OpensDraft.tsx";
import { leadTo } from "./Part.tsx";
import type { TaskView } from "./Task.tsx";
import { Follows } from "./TaskHead.tsx";
import { cn } from "cn";

const CHECKS = "the checks that count for this task";

/** The newest text that the owner approves. Where an agent designs, a newer brief is none. */
const newestOf = (task: Task) => textAt(task, "design").newest?.number ?? 0;

/**
 * What the owner switched for the next approval and did not send yet. `switched` is what counts of it, and `kept` also has what
 * an approval has ended since.
 */
export function useSwitched(task: Task) {
  const [kept, keep] = useDraft<Switching>(switchingOf(task.id));
  const lapsed = kept !== undefined && isLapsed(kept, task.design);
  const set = (switched: Switched | undefined) => keep(switched && { switched, revision: newestOf(task), approval: approvedOf(task) });
  return { kept, lapsed, switched: lapsed ? undefined : kept?.switched, set };
}

/** The same switches as the design. Nothing changes until the new approval. */
export function ChangeReviewers({ view, name }: { view: TaskView; name: string }) {
  const { task } = view;
  const { switched, set } = useSwitched(task);
  const step = task.optional?.find((one) => one.reviewGroup && one.name === name && one.on);
  if (!step || step.fixed || !canChooseAgain(task)) return null;
  return <button type="button" className="link justify-self-start" onClick={() => {
    set(switched ?? {});
    view.design({ at: "design" });
    setTimeout(() => leadTo("approve", "design"));
  }}>Change reviewers</button>;
}

/** What a yes stops, at its tap: the list above can be out of sight, and what is stopped does not come back. */
export const Stops = ({ running }: { running: { name: string }[] }) => running.length > 0 && <p>This stops <Inert text={list(running.map(({ name }) => name))} />, which {running.length === 1 ? "is" : "are"} running now.</p>;

/** Where the owner sends a design back. */
export const ASK_FOR_CHANGES = "ask-for-changes";

/** They are ticked by themselves while they are open, so an approval says that it leaves them. */
const StaysHere = ({ ticked }: { ticked: number[] }) => ticked.length > 0 && (
  <p>{ticked.length === 1 ? "Finding" : "Findings"} {list(ticked.map(String))} {ticked.length === 1 ? "does" : "do"} not go back with this. <button type="button" className="link" onClick={() => leadTo(ASK_FOR_CHANGES)}>Ask for changes instead</button></p>
);

/** `back` are the findings that are ticked to go back. */
interface Approves { view: TaskView; shown: number; off: string | false; write: (() => void) | undefined; back?: number[]; again?: { leave: () => void } }

/** Where the workflow has a review of the design and none is complete, the owner first says that they want none. */
export function Approve(props: Approves) {
  const [without, setWithout] = useState(false);
  const { task } = props.view;
  if (!task.designing?.needsReview || without) return <Yes {...props} />;
  return <NoReview {...props} go={() => { brings(); setWithout(true); setTimeout(() => leadTo("approve")); }} />;
}

function NoReview({ view: { task }, shown: revision, write, go }: Approves & { go: () => void }) {
  const phase = task.phaseDetails.find(({ id }) => id === task.designing!.needsReview);
  const name = nameOf(task, revision);
  // Nobody can review what the owner wrote in the place of the agent that comes before.
  const canCome = phase && !["blocked", "left_out"].includes(phase.status);
  const reads = phase && isRunning(phase);
  return (
    <section aria-label={`Review ${name}`} id="approve" tabIndex={-1} className="grid max-w-184 grid-cols-[minmax(0,1fr)] gap-3">
      <p><b>No review of this design is complete.</b> {reads ? "An agent is still at work on one." : canCome ? "An agent that did not write it can look for what is wrong or missing in it. You approve it after that."
        : textAt(task, "design").newest && !task.designing!.versions.some(({ wrote }) => wrote) ? "You wrote it yourself, and only a design from an agent can be reviewed so far." : "The step before its review is not done."}</p>
      <Decide about={<span>Design {name}</span>}>
        {write && <Button variant="outline" onClick={write}>Edit the design</Button>}
        <Button variant="outline" onClick={go}>Approve without a review</Button>
        {canCome && <a className={cn(buttonVariants(), "no-underline touch:min-h-touch")} href={href(["tasks", task.id], { phase: phase.id })}>{reads ? "See the review" : phase.status === "asks" ? "Answer its question" : phase.run ? "Review again" : "Have it reviewed"}</a>}
      </Decide>
    </section>
  );
}

/**
 * The yes to a revision: what it brings about, who starts, and the button. One that is approved already can be approved `again`
 * with other parts of its workflow.
 */
function Yes({ view, shown: revision, off, write, back: ticked = [], again }: Approves) {
  const { task, project, projectUnread, accounts } = view;
  const [later, setLater] = useState(false);
  const change = useChange("task");
  const [alone, moveAlone] = useState(false);
  // An older revision has no right of its own, because only the newest one can be read for that. The one that counts keeps its own.
  const isNewest = revision === textAt(task, "design").newest?.number;
  const plans = !again && isNewest ? task.rolloutPlans?.plans ?? [] : [];
  const wrong = isNewest ? task.rolloutPlans?.wrong : undefined;
  const moves = isReady(plans) && !alone;
  const readers = useLogReaders(task, plans, accounts);
  // Without a yes for it nobody would watch such a flag any more, so the Host refuses that.
  const watched = moves || again ? [] : task.rollouts.filter(({ can }) => can.includes("off"));
  const { kept, lapsed, switched = {}, set: setSwitched } = useSwitched(task);
  // Who designs is not started or stopped by a choice here: from this yes on, nobody designs any more.
  const steps = everyStep(task).filter((step) => !("designs" in step && step.designs));
  const { designing } = task;
  const { word } = textAt(task, "design");
  const name = nameOf(task, revision);
  const chosenFor = (optional = task.optional ?? []) => chosenOf(optional, switched, task.design.publication !== undefined, steps);
  const optional = chosenFor();
  const behind = isNewest ? task.behind : undefined;
  const names = isNewest ? task.namesChanges : undefined;
  // Nobody works any more on what this design takes out.
  const named = new Set(names?.changes.flatMap(({ id, merged }) => (id === undefined || merged ? [] : [id])));
  const out = new Set(names?.out.flatMap(({ id }) => task.changes?.find((one) => one.id === id)?.phaseIds ?? []));
  const on = steps.filter((step) => isOn(optional, step) && !out.has(step.id));
  const links = useApprovalLinks(task);
  const rollouts = moves && !readers.off ? readPlans(plans, readers.takes).map((plan) => plan.reader) : undefined;
  const host = useHost();
  const path = paths.read.approvalPlan(task.id, {
    revision, optional: optional ?? [], access: links.facts.access, ...(rollouts && { rollouts }),
  }, ...steps.filter((step) => !isOn(optional, step)).map(({ id }) => id));
  const preview = useRead(path);
  const plan = preview.value;
  const waiting = plan !== undefined && plan.effects === undefined;
  useEffect(() => {
    if (!waiting || !plan.busy) return;
    const timer = setInterval(() => void host.again(path), 2000);
    return () => clearInterval(timer);
  }, [host, path, waiting, plan?.busy]);
  const open = plan?.open ?? [];
  const effects = plan?.effects ?? [];
  const happensAnyway = ({ fact }: typeof effects[number]) => fact.kind === "merge" && !fact.then.length;
  const anyway = effects.filter(happensAnyway);
  const due = effects.filter((one) => !happensAnyway(one));
  const copies = (plan?.copies ?? []).map(({ title, steps: ids }) => ({
    title, steps: ids.flatMap((id) => steps.find((step) => step.id === id) ?? []),
  }));
  const phases = phasesFor(task, plan?.available ?? []);
  const selectedIds = new Set([...open, ...copies.flatMap((copy) => copy.steps.map(({ id }) => id))]);
  const selected = steps.filter(({ id }) => selectedIds.has(id));
  const drafts = useDrafts(project?.upstream && isSent(task) ? paths.read.mayDraft(task.id) : undefined);
  const itself = useStarting(view, phases.filter(({ id }) => selectedIds.has(id)), undefined, !!(drafts.on && drafts.can && !drafts.kept), { design: names, open, copies, plan });
  const builder = selected.findLast((step) => "readOnly" in step && !step.readOnly);
  const step = itself.chosen.all.find((one) => one.phaseId === builder?.id && itself.chosen.phaseIds.includes(one.phaseId));
  const reviews = useReviewRequests(!later && !again && !copies.length && (task.changes?.length ?? 1) === 1 && drafts.on && !drafts.kept ? drafts.can : undefined, project?.upstream, step, accounts, itself.chosen.tries);
  const known = commandsOf({ task, project, projectUnread });
  const { publication, edit, latest } = task.design;
  // The Host says it of the newest text, which can be a brief.
  const untouched = revision === latest.number ? task.design.untouched : undefined;
  const asks = new Map(task.requests.map((r) => [r.id, r]));
  const now = {
    limits: task.limits,
    ...links.facts,
    revision, newest: latest.number, text: textAt(task, "design").newest?.text, publication: approvedOf(task), accepted: designing ? yesFor(task, DESIGNS) : undefined, plan: task.plan.version,
    sections: edit && [edit.protectedSections, edit.otherSections],
    ...startingFacts(task, project, accounts, itself.usual, itself.agent.takes, phases, itself.chosen.all),
    // Before the first approval the task has none of its own.
    checks: publication && known?.commands,
    // The same revision again has no `edit`, and closes them too.
    closes: (edit?.closes ?? task.requests.filter((r) => r.state === "open").map((r) => r.id)).map((id) => ({ id, ask: asks.get(id)?.ask, version: asks.get(id)?.version ?? 0 })),
    running: publication || designing ? task.phaseDetails.filter((p) => p.status === "working").map((p) => ({ id: p.id, name: stepIn(task, p), accountId: p.run!.accountId, generation: p.run!.generation })) : [],
    results: publication ? task.phaseDetails.flatMap((p) => { const r = undecided(p); return r ? [{ id: r.id, name: stepIn(task, p) }] : []; }) : [],
    effects: { choices: [switched, links.facts.access, rollouts], lines: effects }, leftOut: leftOut(task), names, behind,
    skipped: (task.changes ?? []).filter(({ id, state }) => (names ? named.has(id) : state !== "merged" && state !== "out")).flatMap(({ id }) => leftOut(ofChange(task, id)) ?? []), optional: task.optional, found: reviewOf(task, revision), unread: designing?.needsReview,
    drafts: drafts.facts, reviews: reviews?.reviews.reviewers.length ? reviews.reviews : undefined,
    rollouts: plans.map(({ says, shown, before, missing }) => ({ says, shown, before, missing })), wrong, readers: readers.takes,
  };
  const { chosen, agent: { draft, picked, keeps, receipt } } = itself;
  const [refused, setRefused] = useState(false);
  const { closes, running, results } = now;
  // One that this approval switches off does not come back, nor one of a change on which nothing more is built.
  const back = [...new Set([names && named.size === 0 && names.changes.length > 0 ? undefined : now.leftOut, ...now.skipped].flatMap((one) => one?.phases ?? []))].filter((name) => on.some((step) => step.name === name && open.includes(step.id)));
  const starts = itself.phases.length > 0;
  const begins = starts && !later;
  // What they switched rests on the brief of that moment. If that is another one now, they read this first, also after they were on another page.
  const before = kept && (lapsed || kept.revision !== newestOf(task)) ? { ...now, revision: kept.revision, publication: kept.approval } : undefined;
  // The agent beside the tap is there at once, and does not take the place of a list under the finger.
  const shown = useShown(plan?.effects && known && !drafts.loads && (itself.sure || !begins) ? now : undefined, {
    revision: (was) => `the ${designing ? "design" : "revision"}, which was ${nameOf(task, was)} when you switched something here`, newest: (_, now) => (now === designing?.brief.number ? "the brief, which has a newer revision" : "the newest revision"), text: "the text",
    publication: (was, now) => `${designChanged(was, now)}${lapsed ? ", so what you had switched here does not count any more" : ""}`, accepted: designChanged, plan: "what this task waits for", sections: "which sections differ",
    // Where the project loads only later, its checks are news only if they are others than the ones that count.
    checks: (was) => (was || olderOf(task, project) ? CHECKS : undefined), ...startingNames(chosen, picked), ...(publication && { checkCommands: () => undefined }), ...(!begins && { agent: () => undefined, takes: () => undefined }),
    closes: "the open questions that this closes", running: "the work that this stops", results: "the results that this makes outdated", leftOut: LEFT_OUT, skipped: LEFT_OUT, names: "what becomes of its changes", behind: "the flag for this change", optional: OPTIONAL_CHANGED, found: "what the review found", unread: (was, now) => (was && !now ? "that a review of it is complete" : "that no review of it is complete"),
    limits: "the actions this task allows",
    ...links.names,
    effects: (was, now) => same(was.choices, now.choices) ? "what approving does" : undefined, drafts: draftsChanged, reviews: () => undefined,
    rollouts: "what Orchard would do with a flag", wrong: "what Orchard reads of the flags in it", readers: (was, now) => (moves ? readers.news(was, now) : undefined),
  }, before);
  const hasRead = before !== undefined && shown.facts !== undefined && !shown.changed.length;
  useLayoutEffect(() => { if (hasRead) setSwitched(lapsed ? undefined : switched); }, [hasRead]);
  // The owner's own tap just below is no news to them. Whatever else changed still is.
  const [taken, setTaken] = useState<CheckCommand[]>();
  const { changed, round, read } = shown;
  const own = taken && same(taken, now.checks) && same(changed, [CHECKS]);
  useLayoutEffect(() => {
    if (!own) return;
    read(round);
    setTaken(undefined);
  }, [own, read, round]);
  // A step that was switched on in a phase that is off again is no news.
  const nothingNew = !task.limits?.changed && again && same(optional, chosenOf(task.optional ?? [], {}, true, steps));
  const missing = missingReviewer(task.optional, optional);
  const notYet = (!plan && (preview.refusal ? "Reload to see which steps can start." : "Reading which steps can start.")) || missing || (behind && !behind.shown ? "Check the flag and where it runs." : closes.some((r) => r.ask === undefined) ? "Off until every question it closes has loaded." : names?.wrong !== undefined ? "Off until the list of its changes can be read." : wrong !== undefined ? "Off until the schedule of its flag can be read." : watched.length > 0 ? `Off until ${watched.length === 1 ? "that flag is" : "those flags are"} off, or yours.` : off || moves && readers.off || nothingNew && "Nothing is switched yet.");
  const approve = (was: typeof now, startsItself?: ByItself) => {
    setRefused(false);
    void change.send<Task, Approval>(paths.task(task.id) + "/approve", {
      ...(was.behind?.shown && { behind: was.behind.shown }),
      ...(was.limits?.shown && { limits: was.limits.shown }),
      ...(was.access.length && { access: was.access }),
      ...(was.effects.lines.length > 0 && { effects: was.effects.lines.map(({ fact }) => fact) }),
      revision: was.revision, newest: was.newest, publication: was.publication?.number ?? 0, ...(was.accepted && { accepted: was.accepted.number }), plan: was.plan, closes: was.closes.map(({ id, version }) => ({ id, version })),
      stops: was.running.map(({ id, generation }) => ({ phaseId: id, generation })), outdates: was.results.map((r) => r.id), ...(was.leftOut && { leftOut: was.leftOut.id }),
      ...((was.names || was.skipped.length > 0) && { changes: { named: (was.names?.changes ?? []).map(({ name, id, merged }) => ({ name, ...(id !== undefined && { id }), ...(merged && { merged }) })), out: (was.names?.out ?? []).map(({ id, pullRequest, unfinished }) => ({ id, ...(pullRequest !== undefined && { pullRequest }), ...(unfinished && { unfinished }) })), leftOut: was.skipped.map(({ id }) => id) } }),
      // It can be about a version before, and the page says so.
      ...(was.found && { review: was.found.review.resultId }),
      ...(was.unread && { withoutReview: true }),
      ...(startsItself && was.reviews && { reviews: was.reviews }),
      ...(startsItself && { startsItself }), ...(was.optional && { optional: chosenFor(was.optional) }), ...(moves && { rollouts: readPlans(was.rollouts, was.readers) }), ...yesTo(was.drafts),
    }, {
      say: (now) => `Approved ${designing ? `design ${name}` : name}. ${startsItself ? (now.startsItself?.says ?? "It has started.") + receipt(agent?.name ?? "") : "Nothing has started."}`,
      shows: paths.read.task(task.id), sent: [draft, `steps ${task.id}`], done: () => { setSwitched(undefined); readers.drop(); }, next: () => view.open(), refused: () => setRefused(startsItself !== undefined),
    });
  };
  const agent = accounts?.find((a) => a.id === chosen.accountId);
  const next = itself.phases.find(({ id }) => open.includes(id));
  const first = selected.find(({ id }) => id === next?.id) ?? copies[0]?.steps[0];
  const follows = next?.name ?? (first && copies[0] && first.name + " of “" + copies[0].title + "”");
  const without = designing?.needsReview !== undefined;
  const older = designing?.versions.find((one) => one.revision === revision)?.forBrief === false;
  const after = waiting && !notYet ? <p role="status">Orchard can’t tell what approving will do right now.{plan.busy && " Trying again…"}</p> : effects.length > 0 && <>
    {due.length > 0 && <EffectList title="After you approve" items={due} />}
    {anyway.length > 0 && <EffectList title="Happens anyway" items={anyway} />}
  </>;
  const button = (
    <Act look="go" change={change} shown={shown} about={untouched && "untouched"} off={notYet || waiting && "Waiting for the approval preview." || begins && whyNotStarting(project, chosen, accounts)} onAct={(was) => {
      if (!begins) return approve(was);
      const itself = starting(was, chosen, keeps);
      if (itself) approve(was, { ...itself, ...(keeps && { keep: true }) });
    }}>{begins ? designing && !again ? <span>Approve {without ? "without a review" : "the design"} and start <Inert text={first?.partOf ?? first?.name ?? "work"} /></span> : <span>Approve and start{agent && !chosen.agents.length && <> with <Inert text={agent.name} /></>}</span>
      : starts ? without ? "Approve without a review, start later" : "Approve, start later" : `Approve ${name}${without ? " without a review" : again ? " again" : ""}`}</Act>
  );
  return (
    <section aria-label={`Approve ${name}`} id="approve" tabIndex={-1} className="grid max-w-184 grid-cols-[minmax(0,1fr)] gap-3">
      <TaskActions limits={task.limits} choices={optional} />
      {task.workflowVersion && <p><Inert text={task.workflowVersion} /></p>}
      {task.optional && <Switches word={word} of={task.optional} steps={steps} switched={switched} approved={publication !== undefined} disabled={change.busy || before !== undefined} set={setSwitched} />}
      {newerIn(task) === "brief" && <p className="note">This builds {name}, which was made from {madeFrom(task, revision)}. Brief {nameOf(task, designing!.brief.number)} is not part of it, and you can no longer send it after this.</p>}
      {older && newerIn(task) !== "brief" && <p className="note">This builds {name}, which was made from {madeFrom(task, revision)}. Brief {nameOf(task, designing!.brief.number)} is not part of it.</p>}
      {closes.length > 0 && (
        <>
          <p>Approving closes {count(closes.length, "open question")} about {publication ? nameOf(task, publication.revision) : "the brief"}, without an answer:</p>
          <ul className="pl-4.5">{closes.map((r) => <li key={r.id}>{r.ask === undefined ? "A question that has not loaded" : <Inert text={r.ask} />}</li>)}</ul>
        </>
      )}
      {running.length > 0 && (
        <>
          <p><b>Approving stops work that is running now:</b></p>
          <ul className="pl-4.5">{running.map((p) => <li key={p.id}><Inert text={p.name} /> on <Inert text={accountName(accounts, p.accountId)} />. {!steps.some(({ id }) => id === p.id) ? "Nobody designs any more after this." : !on.some(({ id }) => id === p.id) ? "It is left out from now on." : begins && chosen.phaseIds.includes(p.id) ? "It then goes on by itself, with the agent below." : "It waits until you continue it."}</li>)}</ul>
        </>
      )}
      {results.length > 0 && <p>The result of <Inert text={list(results.map((p) => p.name))} /> becomes outdated and can no longer be accepted.</p>}
      {links.lines}
      {back.length > 0 && <p>You went on without <Inert text={list(back)} />. That was for {again ? "your last approval" : `the ${word} before this one`}, so approving brings {back.length === 1 ? "it" : "them"} back.</p>}
      {behind?.says.map((text, i) => <p className="note wrap-anywhere" key={i}><Inert text={text} /></p>)}
      {names?.wrong !== undefined && <p className="note"><b>Orchard cannot read the changes that this {word} names:</b> <Inert text={names.wrong} /></p>}
      {names && names.wrong === undefined && !again && <NamedInDesign of={names} word={word} starts={begins} />}
      <Plan task={task} />
      {wrong !== undefined && <p className="note"><b>Orchard cannot read the schedule of a flag in this {word}:</b> <Inert text={wrong} /></p>}
      {plans.length > 0 && (
        <>
          <Plans task={task} plans={plans} readers={readers} decided={alone} />
          {isReady(plans) ? <Tick checked={!alone} onTick={(yes) => moveAlone(!yes)}>Let Orchard move {plans.length === 1 ? "this flag" : "these flags"} by {plans.length === 1 ? "this schedule" : "these schedules"}</Tick>
            : watched.length === 0 && <p className="text-sm text-muted-foreground">You can approve the {word} now and say yes to this later, under Rollout.</p>}
        </>
      )}
      {watched.length > 0 && <p className="note"><b>Orchard still watches <Inert text={list(watched.map(({ flag }) => flag))} />, and somebody can have {watched.length === 1 ? "it" : "them"}.</b> After this approval nobody would. Turn {watched.length === 1 ? "it" : "them"} off or move {watched.length === 1 ? "it" : "them"} yourself first, under Rollout.</p>}
      {again && task.rollouts.some((one) => !isOver(one) && one.state !== "done") && <p>What you agreed to for {task.rollouts.length === 1 ? "the flag" : "its flags"} stays as it is. You can change that under Rollout.</p>}
      {projectUnread && <Unread />}
      <OlderChecks task={task} project={project} focus="approve" taken={setTaken} />
      {begins && <Starting task={task} accounts={accounts} held={isHeld(task, project)} all={selected} of={itself} />}
      <OpensDraft of={drafts} busy={change.busy} />
      <ReviewRequests of={reviews} busy={change.busy} />
      {untouched && <p id="untouched" className="note"><Inert text={stillTemplate(untouched, word)} /></p>}
      <Decide showNext={!!after} about={<span>{designing ? "Design" : "Brief"} {name}{moves && <>, and Orchard moves {plans.length === 1 ? <Inert text={plans[0]!.flag} /> : `${plans.length} flags`}</>}</span>} next={after || !again && <Follows view={view} begins={follows} />}
         above={(running.length > 0 || ticked.length > 0 || (begins && (chosen.checksAccept || chosen.requestChecks))) && <>
           {begins && chosen.checksAccept && <ChecksReminder choice={itself.accepts.choice} />}
           {begins && chosen.requestChecks && <RequestChecks />}
           <Stops running={running} /><StaysHere ticked={ticked} /></>}>
        {again ? <Button variant="outline" onClick={again.leave}>Leave it as it is</Button> : write && <Button variant="outline" onClick={write}>Edit the {word}</Button>}
        {starts ? <Ways of={{ now: "Approve and start", later: "Approve, start later" }} value={later ? "later" : "now"} onValue={(way) => setLater(way === "later")}>{button}</Ways> : button}
      </Decide>
      {refused && <p className="note"><b>The {word} is not approved yet.</b> Choose another agent, or approve it and start later.</p>}
    </section>
  );
}
