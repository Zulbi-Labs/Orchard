import { ChangeLimit, fullFor, ProjectWait } from "./ProjectLimits.tsx";
import { Commit } from "../ui/comparison.tsx";
import { useEffect, useReducer, useState, type ReactNode } from "react";
import * as paths from "../api/paths.ts";
import type { Loaded } from "../api/host.ts";
import type { Account, CheckNews, Continue, Message, Phase, Start, Task, WouldBring } from "../api/types.ts";
import { Button } from "../components/button.tsx";
import { Tick } from "../components/choice.tsx";
import { Decide } from "../frame/Bar.tsx";
import { Doc, Inert, Said } from "../text/Text.tsx";
import { isSameAgent } from "../talk/models.ts";
import { Became, LateWording, OUTDATED, Reword, type Rewords } from "../talk/Own.tsx";
import { Act, Facts, More, Output, Quote, When } from "../ui/parts.tsx";
import { nameOf } from "../ui/design.ts";
import { lastOfAgent } from "../ui/phases.ts";
import { ProjectName } from "../ui/project.tsx";
import { href } from "../ui/route.ts";
import { useShown } from "../ui/shown.ts";
import { useChange, useHost, useRead, useStatus } from "../ui/use.ts";
import { accountName, afterInterrupt, checkWord, count, GOES_ON_SOON, hasFailed, howItEnded, isGoingOn, isRunning, leadAccepts, list, messageWord, short, silence, sureSilence, whatItDoes } from "../ui/words.ts";
import { AgentLine, useAgent } from "./AgentLine.tsx";
import { ChangeReviewers } from "./Approve.tsx";
import { sentAsks, takesChanged } from "./Asks.tsx";
import { askingFirst } from "./AskAgain.tsx";
import { AskMeInstead, GoesOnAfter, NextAfterLimit } from "./AtLimit.tsx";
import { AskMeFirst, StartsItself, useUsual } from "./ByItself.tsx";
import { accountsChanged, agentChanged, chosenAccount, designChanged, instructions, isHeld, notReady, pauseChanged, pauseFor, terms, yesFor } from "./facts.ts";
import { useTextDraft, useWriting } from "./textDraft.ts";
import { Bill } from "./Paid.tsx";
import { Stuck } from "./Limit.tsx";
import { Why } from "./NeedsPerson.tsx";
import { CheckSign, notesOf, ToMade } from "./Shown.tsx";
import { Wrong } from "./Wrong.tsx";
import type { TaskView } from "./Task.tsx";
import { DesignWaits, Follows } from "./TaskHead.tsx";
import { Stop } from "./TaskWork.tsx";
import { WaitList } from "./Waits.tsx";

/** The accepted results of earlier phases that the next worker is told about. */
function handedOn(task: Task, phase: Phase) {
  return phase.earlier.flatMap((id) => {
    const from = task.phaseDetails.find((p) => p.result?.id === id);
    return from ? [{ id, from: from.name, at: from.result!.decision?.at ?? from.result!.at }] : [];
  });
}
type HandedOn = ReturnType<typeof handedOn>;

function earlierChanged(was: HandedOn, now: HandedOn): string {
  const other = [...now, ...was].filter((r) => !was.some((w) => w.id === r.id) || !now.some((n) => n.id === r.id));
  return `what it is told about: ${list([...new Set(other.map((r) => r.from))])} has another result`;
}

/** `phase` is absent for a worker that runs already. */
function what(task: Task, phase?: Phase): [string, ReactNode][] {
  const yes = phase?.designs ? task.designing?.accepted : task.design.publication;
  const [text, done] = phase?.designs ? ["Brief", "sent"] : [task.designing ? "Design" : "Brief", "approved"];
  return [
    ...(phase?.earlier.length ? [["Is told about", <ul className="list-none">{handedOn(task, phase).map((r) => (
      <li key={r.id}>The result of <Inert text={r.from} />, accepted <When at={r.at} /></li>
    ))}</ul>]] as [string, ReactNode][] : []),
    ...(phase?.save ? [["Newest save", <><Commit task={task} phase={phase} commit={phase.save.commit} />: <Quote text={phase.save.note} /></>]] as [string, ReactNode][] : []),
    ...(phase && !phase.run && phase.baseCommit ? [["Starts at", <>Commit <code>{short(phase.baseCommit)}</code></>]] as [string, ReactNode][] : []),
    ["Works from", yes ? <>{text} {nameOf(task, yes.revision)}, {done} <When at={yes.at} /></> : `Nothing ${done} yet`],
  ];
}

/** The messages that no worker of this phase has now. What one got says so in its conversation. */
export const Waiting = ({ phase, task, title, messages = phase.waiting, children }: { phase: Phase; task: Task; title: string; messages?: Message[]; children?: ReactNode }) => {
  const rewords = notesOf(phase, task);
  const waits = messages.filter((one) => !one.hasIt);
  return <><Told messages={waits} title={title} of={phase} rewords={rewords}>{children}</Told><LateWording to={rewords} here={waits.map(({ id, first = id }) => first)} handled={[...phase.takenUp, ...phase.waiting.filter((one) => one.hasIt)]} /></>;
};

/** What was said to a phase, whole and in order. */
function Told({ messages, title, of, rewords, children }: { messages: Message[]; title: string; of: Phase; rewords?: Rewords; children?: ReactNode }) {
  return messages.length > 0 && (
    <section className="grid grid-cols-[minmax(0,1fr)] gap-1 font-sans text-base">
      <h3 className="font-semibold">{title}</h3>
      {children}
      <Messages all={messages} of={of} rewords={rewords} />
    </section>
  );
}

const Messages = ({ all, of, rewords }: { all: Message[]; of: Phase; rewords?: Rewords | undefined }) => (
  <ul className="grid list-none grid-cols-[minmax(0,1fr)] gap-2">
    {all.map((m) => <li key={m.id}>{m.check ? <Ended check={m.check} of={of} /> : <Said by={messageWord[m.kind]}><Doc text={m.text} top={5} /></Said>}{m.outdated && <p className="text-sm">{OUTDATED}</p>}{m.fate && rewords && <><p className="text-sm text-muted-foreground"><Became fate={m.fate} written={m.at} run={of.run} atWork={isRunning(of)} over={rewords.over} /></p><Reword message={m.id} first={m.first} text={m.text} fate={m.fate} to={rewords} /></>}</li>)}
  </ul>
);

/** How a check ended, and why. Which commit it was stands under the details, unless it was another one than theirs. */
const Ended = ({ check: { name, state, commit, output }, of: { result, save } }: { check: CheckNews; of: Phase }) => (
  <>
    <p className="flex items-baseline gap-2"><span className="self-center"><CheckSign state={state} /></span><span><b><Inert text={name} /></b>: <span className={state === "fail" ? "text-destructive" : undefined}>{checkWord[state].toLowerCase()}</span>{commit !== (result ?? save)?.commit && ", on an older version"}</span></p>
    {output && <div className="pl-6"><Output text={output} state={state} /></div>}
  </>
);

/** So many of what a worker marked as handled stand open. The rest is folded, and nothing is left out. */
const WHOLE = 3;

/** What the plan says beside the design. The owner approves it with the design. */
export function Plan({ task, as: Heading = "h3" }: { task: Task; as?: "h2" | "h3" }) {
  const { flag, waits } = task.plan;
  return (flag !== undefined || waits.length > 0) && (
    <section className="grid grid-cols-[minmax(0,1fr)] gap-1 font-sans text-base">
      <Heading className="font-semibold">What the plan says</Heading>
      {flag !== undefined && <p>It ships behind the flag <code><Inert text={flag} /></code>.</p>}
      <WaitList task={task} />
    </section>
  );
}

/** More of them say no more, and the next worker gets all of them. */
const MOST = 5;

function Files({ names }: { names: string[] }) {
  return (
    <>
      <ul className="pl-4.5">{names.slice(0, MOST).map((name) => <li key={name}><code><Inert text={name} /></code></li>)}</ul>
      {names.length > MOST && <p>And {count(names.length - MOST, "more file")}.</p>}
    </>
  );
}

const these = (names: string[]) => (names.length === 1 ? "this file" : "these files");

/** What others merged since. It comes into the work only if the owner wants it. */
function Newer({ of, phase, wanted, onWant }: { of: Loaded<WouldBring>; phase: Phase; wanted: boolean; onWant: (yes: boolean) => void }) {
  const { value, refusal } = of;
  if (!value && !refusal) return <p className="text-muted-foreground">Orchard is looking at what others merged since.</p>;
  if (value?.commits === 0) return null;
  if (refusal?.error === "blocked") {
    return <p className="border-t border-border pt-3">The newest base branch cannot come into this work now. <Inert text={refusal.message} /></p>;
  }
  return (
    <div className="grid grid-cols-[minmax(0,1fr)] gap-1 border-t border-border pt-3">
      {value
        ? <p><code><Inert text={value.branch} /></code> has {count(value.commits, "commit")} that this work does not include.</p>
        : <p>The base branch has commits that this work does not include. Nobody knows whether they fit: <Inert text={refusal!.message} /></p>}
      <Tick checked={wanted} onTick={onWant}>Bring them into this work first</Tick>
      {value && (value.conflicts.length > 0 ? (
        <>
          <p>They conflict with this work in {these(value.conflicts)}. If you bring them in, the next worker gets both sides and solves that first:</p>
          <Files names={value.conflicts} />
        </>
      ) : phase.save
        ? <p>No file conflicts. That does not prove that both work together, so the next worker would check it.</p>
        : <p>Nothing was saved, so the next worker would simply start there.</p>)}
      {value && value.takenBack.length > 0 && (
        <>
          <p>Somebody took work of this task out of the base branch again, in {these(value.takenBack)}. If you bring them in, it is gone here too. The next worker hears of it, and brings back what the task still needs:</p>
          <Files names={value.takenBack} />
        </>
      )}
    </div>
  );
}

/** Start the first worker of a phase, or continue with the next one. */
export function Begin({ phase, view }: { phase: Phase; view: TaskView }) {
  const { task, accounts, project } = view;
  const held = isHeld(task, project);
  const change = useChange(`phase ${phase.id}`);
  const last = phase.run;
  // After a run it is that one's, and a new run is news of its own.
  const whyNot = (account: Account) => account.commandWarning ? undefined : notReady(account);
  const known = useUsual(view, whyNot, phase);
  const { usual, sure } = known;
  // Whoever goes on in this phase with the same account is asked for the same.
  const agent = useAgent(`${phase.id} ${last?.generation ?? 0}`, known, last ? undefined : project, accounts, lastOfAgent(task, phase));
  const { accountId: chosen } = agent;
  const newer = last && phase.newerBase;
  const would = useRead(newer ? paths.read.newerBase(phase.id, newer, phase.save?.number ?? 0) : undefined);
  const [wanted, want] = useState(false);
  const brings = wanted && newer !== undefined && would.value?.commits !== 0 && would.refusal?.error !== "blocked";
  // Without the project nobody knows whether it is paused. If the Host refuses to name it, it still refuses a start that needs that.
  const shown = useShown(accounts && sure && (project || view.projectUnread) ? {
    warning: project?.limits?.warning,
    pause: pauseFor(project, task),
    design: yesFor(task, phase),
    newer,
    base: phase.baseCommit,
    reads: phase.designs && phase.review ? task.designing?.versions.at(-1)?.revision : undefined,
    plan: task.plan.version,
    worker: last && { generation: last.generation, ending: last.ending, endedAt: last.endedAt, detail: last.detail },
    save: phase.save && { number: phase.save.number, commit: phase.save.commit, note: phase.save.note },
    aside: last?.setAside,
    kept: last?.kept,
    earlier: handedOn(task, phase),
    agent: last ? undefined : usual,
    takes: agent.takes,
    waiting: instructions(phase.waiting),
    without: phase.startsWithout?.says,
    accounts: accounts.map(terms),
  } : undefined, {
    warning: "the project’s token limit",
    pause: pauseChanged,
    design: designChanged,
    base: (was, now) => (was && now ? `the commit it starts at, from ${short(was)} to ${short(now)}` : "the commit it starts at"),
    newer: () => (wanted ? "what others merged since" : undefined),
    reads: "the design that is reviewed, which has a newer version",
    plan: "what this task waits for",
    worker: "the last worker",
    save: (was, now) => (was && now ? `the newest save, from save ${was.number} to save ${now.number}` : "what is saved"),
    aside: "the edits that were set aside",
    kept: "the folder that was kept",
    earlier: earlierChanged,
    agent: agentChanged(agent),
    takes: takesChanged,
    waiting: "what the next worker is told",
    without: (_, now) => (now === undefined ? undefined : "which merged code it may not get"),
    accounts: (was, now) => accountsChanged(was, now, chosen ?? ""),
  });
  const account = accounts?.find((a) => a.id === chosen);
  const goer = lastOfAgent(task, phase);
  // Its files begin anew, but not what it knows.
  const remembers = goer && isSameAgent(goer, chosen, agent.takes?.asks);
  const aside = last?.setAside;
  const verb = last ? "Continue" : "Start";
  const reviews = phase.id === task.designing?.reviewAgain ? nameOf(task, task.designing.versions.at(-1)!.revision) : undefined;
  // Whoever finished has said all about what they read. If one ended before that, the owner reads how.
  const anew = last && last.ending !== "finished" ? undefined : reviews;
  const full = fullFor(project, task.id);
  const off = full ??
    (phase.handoffBlocked ? "Not possible yet. The reason is above."
    : phase.yes === 0 ? phase.designs ? "Send the brief first." : `Approve the ${task.designing ? "design" : "brief"} first.`
    : !phase.baseCommit && phase.baseProblem ? "Not possible yet. The reason is above."
    : !phase.baseCommit ? "Off until it is known which commit this starts at."
    : agent.keepsUnknown ? `Choose a model for ${phase.name}.`
    : !account ? "Choose an agent first."
    : whyNot(account) ? whyNot(account)
    : account.budget === "spent" ? "This account’s budget is used up."
    : brings && !would.value && !would.refusal ? "Off until it is known what comes in."
    : undefined);

  // It waits for the owner only if they can do something about it here.
  const itself = task.startsItself?.holds && task.startsItself.phaseIds.includes(phase.id) ? task.startsItself : undefined;
  const { goesOn } = phase;
  // It ended well with a design that is still to be read, so only the owner can want another one.
  const drafted = phase.designs ? task.designing?.versions.at(-1) : undefined;
  const sent = phase.status === "continue" && last?.ending === "finished" && drafted?.forBrief && drafted.wrote?.phaseId === phase.id && drafted.wrote.generation === last.generation ? drafted : undefined;
  if (last && isGoingOn(last)) {
    return (
      <section className="grid grid-cols-[minmax(0,1fr)] gap-3" aria-label={`Continue ${phase.name}`}>
        <h2 id={`begin-${phase.id}`} tabIndex={-1} className="text-title font-semibold">You interrupted the worker</h2>
        {last.interrupted?.why ? <p className="note">
          <Inert text={last.interrupted.why} />{last.interrupted.projectLimit && <> · <ChangeLimit projectId={task.projectId} /></>}
        </p> : <p role="status">{GOES_ON_SOON}</p>}
        <Waiting phase={phase} task={task} title="It gets this first" />
        <Decide><Stop phase={phase} task={task} word /></Decide>
      </section>
    );
  }
  // What keeps it from starting by itself is said with that, and not twice.
  const tries = goesOn?.stuck ?? itself?.stuck;
  const after = phase.afterLimit;
  if (after?.next === "goes_on" && !after.stuck) {
    return (
      <section className="grid grid-cols-[minmax(0,1fr)] gap-3" aria-label={`Continue ${phase.name}`}>
        <h2 id={`begin-${phase.id}`} tabIndex={-1} className="text-title font-semibold"><GoesOnAfter phase={phase} task={task} accounts={accounts} held={held} /></h2>
        {phase.handoffBlocked && <p className="note"><Inert text={phase.handoffBlocked} /></p>}
        <Waiting phase={phase} task={task} title="It gets this first" />
        <AskMeInstead phase={phase} task={task} />
      </section>
    );
  }
  if (goesOn?.holds && !goesOn.stuck) {
    return (
      <section className="grid grid-cols-[minmax(0,1fr)] gap-3" aria-label={`Continue ${phase.name}`}>
        <h2 id={`begin-${phase.id}`} tabIndex={-1} className="text-title font-semibold"><Inert text={goesOn.says} /></h2>
        {held && <p>Not before the project or this task goes on.</p>}
        {phase.handoffBlocked && <p className="note"><Inert text={phase.handoffBlocked} /></p>}
        <Waiting phase={phase} task={task} title="It gets this first" />
        <AskMeFirst task={task} number={goesOn.number} focus={`begin-${phase.id}`} />
      </section>
    );
  }
  return (
    <section className="grid max-w-184 grid-cols-[minmax(0,1fr)] gap-3" aria-label={`${verb} ${phase.name}`}>
      <h2 id={`begin-${phase.id}`} tabIndex={-1} className="text-title font-semibold">{anew ? `Have ${anew} reviewed` : sent ? `You sent ${nameOf(task, sent.revision)} back` : last ? <>The last worker {hasFailed(last) ? <Wrong>{howItEnded(last)}</Wrong> : howItEnded(last)}</> : <><Inert text={phase.name} /> {full || project?.limits?.warning ? "is waiting" : "can start"}</>}</h2>
      {phase.handoffBlocked && phase.handoffBlocked !== tries && <p className="note"><Inert text={phase.handoffBlocked} /></p>}
      {!phase.baseCommit && phase.baseProblem && <p className="note"><Inert text={phase.baseProblem} /></p>}
      {(!tries || tries !== (full ?? project?.limits?.warning)) && <ProjectWait project={project} task={task.id} />}
      {itself && <StartsItself task={task} accounts={accounts} />}
      {(tries || after?.stuck || phase.handoffBlocked || last?.atLimit || phase.status === "stopped" || last && hasFailed(last)) && <ChangeReviewers view={view} name={phase.name} />}
      {task.startsItself && !task.startsItself.holds && <p className="text-muted-foreground"><Inert text={task.startsItself.says} /></p>}
      {/* What follows the owner’s own answer needs no choice of a budget, only what is left of one. */}
      {goesOn && (goesOn.stuck ? <Stuck projectId={task.projectId} taskId={task.id} kept={task.kept} what="It could not go on yet:" says={goesOn.stuck} account={accounts?.find((a) => a.id === goesOn.accountId && a.budget === "spent")} /> : <p className="note"><Inert text={goesOn.says} /></p>)}
      {goesOn?.holds && <AskMeFirst task={task} number={goesOn.number} focus={`begin-${phase.id}`} />}
      {after?.says !== undefined && <p className="note"><Why text={after.says} kept={task.kept} /></p>}
      {phase.asksAt !== undefined && <p className="note">Orchard asks you at <When at={phase.asksAt} />, after the reset. If you do not want to wait, continue with another account or model.</p>}
      {phase.limitIsOver && <p className="note">That limit no longer applies. You can continue now.</p>}
      {after?.next === "taps" && after.says === undefined && <p className="note">You chose <Inert text={accountName(accounts, after.accountId)} /> as the backup for this limit. It starts only when you tap.</p>}
      {after?.stuck && <>{after.stuck !== (full ?? project?.limits?.warning) && <p className="note"><b>Orchard could not go on yet with <NextAfterLimit phase={phase} task={task} accounts={accounts} />: </b><Inert text={after.stuck} /> It tries again by itself.</p>}<AskMeInstead phase={phase} task={task} /></>}
      {reviews && <p>{anew && `An agent reads ${anew} from the beginning. `}You can also <button type="button" className="link" onClick={() => view.design({ at: "design" })}>approve {reviews} as it is</button>.</p>}
      {last && (
        <>
          {!anew && (last.endedAt || last.detail) && <p>{last.detail && <Inert text={last.detail} />} {last.interrupted && <Inert text={afterInterrupt(last)!} />} {last.endedAt && <span className="text-muted-foreground"><When at={last.endedAt} /></span>}</p>}
          {!anew && <p>
            {remembers ? phase.save
              ? <>The same agent goes on from save {phase.save.number}{brings && " together with what others merged since"}, if it can. Then it remembers what it did.</>
              : <>Nothing was saved, so the files are those of {brings ? "the newest base branch" : "the beginning"}. The same agent goes on, if it can. Then it remembers what it did.</>
              : phase.save
              ? <>The next one starts from save {phase.save.number}{brings && " together with what others merged since"}.</>
              : `Nothing was saved, so the next one starts from ${brings ? "the newest base branch" : "the beginning"}.`}
          </p>}
          {aside && (
            <p className="note">
              {count(aside.files, "file")} changed {phase.save ? "after that save" : `and ${aside.files === 1 ? "was" : "were"} not saved`}. {aside.files === 1 ? "It is" : "They are"} set aside
              as unfinished, and the next worker does not get {aside.files === 1 ? "it" : "them"}.{" "}
              <ToMade what="changes" phase={phase} of={aside.ref} beside={view.beside} className="text-primary">See what was set aside</ToMade>
            </p>
          )}
          {last.kept && (
            <p className="note">
              Something it left could not be saved. Its folder is kept in <code><Inert text={last.kept} /></code>, and the next worker does not get it. Files that the project ignores can be missing there.
            </p>
          )}
        </>
      )}
      {newer && <Newer of={would} phase={phase} wanted={wanted} onWant={want} />}
      <Waiting phase={phase} task={task} title="The next worker gets this first" />
      <DesignWaits view={view} />
      <AgentLine does={whatItDoes(task, [phase])} accounts={accounts} of={agent} phase={phase} whyNot={whyNot} />
      {account?.commandWarning && account.why && <p role="status" className="note"><Inert text={account.why} /> You can try once with the sandbox on.</p>}
      <Plan task={task} />
      {phase.startsWithout && (
        <p className="note">
          <Inert text={phase.startsWithout.says} />
          {/* Only a first worker starts from the base branch. Whatever goes on from earlier work does not get it by that. */}
          {!last && phase.id === task.phaseDetails.find(({ designs }) => designs === phase.designs)?.id && " If you bring the merge into the base branch first, the worker gets that code."}
        </p>
      )}
      {held && <p className="note"><b><ProjectName of={project!} /> is paused.</b> With this tap this task goes on, and the others stay paused.</p>}
      <More title="What it gets">{() => (
        <>
          <Facts rows={what(task, phase)} />
          {account && <Bill account={account} />}
          <Told messages={phase.takenUp.slice(-WHOLE)} title="The next worker can also read this" of={phase}>
            <p className="text-sm text-muted-foreground">A worker before it marked this as handled. You have not accepted a result since.</p>
            {phase.takenUp.length > WHOLE && (
              <More title={`${phase.takenUp.length - WHOLE} earlier ${phase.takenUp.length - WHOLE === 1 ? "one" : "ones"}`}>{() => <Messages all={phase.takenUp.slice(0, -WHOLE)} of={phase} />}</More>
            )}
          </Told>
          {phase.leadAcceptsIf && <p className="text-muted-foreground">{leadAccepts(phase.leadAcceptsIf)} <a className="text-primary" href={href(["projects", task.projectId, "accepts"])}>Change who accepts</a></p>}
        </>
      )}</More>
      {phase.designs && !phase.review && <ByHand view={view} />}
      {phase.id === task.designing?.needsReview && <p className="text-muted-foreground">You can also read the design and <button type="button" className="link" onClick={() => view.design({ at: "design" })}>approve it without a review</button>.</p>}
      <Decide next={<Follows view={view} />}><Act look={account?.limit || account?.commandWarning || project?.limits?.warning ? "plain" : "go"} change={change} shown={shown} off={off} {...askingFirst(account)} onAct={(was) => {
        const on = was.accounts.find((a) => a.id === chosen);
        if (!was.design || !was.base || !on) return;
        const start = { ...(was.warning && { warning: was.warning }), ...chosenAccount(on), ...(on.ready?.commandWarning && { commandWarning: on.ready.commandWarning }), ...sentAsks(was.takes), publication: was.design.number, plan: was.plan, generation: was.worker?.generation ?? 0, baseCommit: was.base, earlier: was.earlier.map((r) => r.id), waiting: was.waiting.map((m) => m.id), ...(was.reads !== undefined && { design: was.reads }), ...was.pause };
        const then = { say: `${on.name} is working on ${phase.name}.${agent.receipt(on.name)}`, shows: paths.read.task(task.id), sent: agent.draft, next: () => view.open() };
        if (!was.worker) return void change.send<Task, Start>(paths.phase(phase.id) + "/start", { ...start, ...(agent.keeps && { keep: true }) }, then);
        void change.send<Task, Continue>(paths.phase(phase.id) + "/continue", {
          ...start, save: was.save?.number ?? 0, ...(was.aside ? { setAside: was.aside.ref } : {}),
          ...(brings && was.newer ? { newerBase: was.newer } : {}),
        }, then);
      }}>
        {/* The way will stand behind it: "Start with Claude Code of the whole team". */}
        <span>{account?.limit || account?.commandWarning || project?.limits?.warning ? "Try anyway" : anew ? `Review ${anew}` : verb}{account && <> with <Inert text={account.name} /></>}</span>
      </Act></Decide>
    </section>
  );
}

/** An agent that designs can fail, reach a limit or end without a design. The owner needs none to go on. */
function ByHand({ view }: { view: TaskView }) {
  const [draft] = useTextDraft(view.task, "design");
  const write = useWriting(view.task, "design");
  return <p className="text-muted-foreground">You can also <button type="button" className="link" onClick={() => { write(); view.design({ at: "design" }); }}>{draft ? "go on with the design that you began" : view.task.designing?.design ? "change the design yourself" : "write the design yourself"}</button>.</p>;
}

/**
 * That a tool wrote nothing for minutes. No event says so, because nothing happens, so this looks at the clock by
 * itself. While nobody knows whether Orchard is still there, it says nothing and looks again soon.
 */
export function Silence({ of, lastSign }: { of: string; lastSign: string }) {
  const host = useHost();
  const { online } = useStatus();
  const [, look] = useReducer((times: number) => times + 1, 0);
  const now = host.time();
  const sure = now === undefined ? undefined : sureSilence(lastSign, now);
  useEffect(() => {
    if (!online) return undefined;
    const timer = setTimeout(look, sure === undefined ? 2000 : sure < 0 ? -sure : 60_050 - (sure % 60_000));
    return () => clearTimeout(timer);
  });
  const minutes = sure !== undefined && silence(sure);
  return minutes && (
    <p className="text-muted-foreground">
      No sign of <Inert text={of} /> for {minutes}. That can be normal, because a long command gives none.
    </p>
  );
}

export function StopNow({ phase, task, cancel }: { phase: Phase; task: Task; cancel: () => void }) {
  const change = useChange(`phase ${phase.id}`);
  const run = phase.run!;
  // The save number is left out on purpose. A worker saves often, and stopping must not wait for that.
  const shown = useShown(
    { run: { generation: run.generation, accountId: run.accountId }, saved: phase.save !== undefined },
    { run: "which worker this is", saved: "what is saved" },
  );
  return (
    <div className="grid grid-cols-[minmax(0,1fr)] gap-3">
      <p id={`stop-${phase.id}`} tabIndex={-1}>
        {phase.save
          ? "Everything up to its last save is kept. Anything newer is set aside as unfinished."
          : "It has not saved anything yet. What it did so far is set aside as unfinished."} What it used so far still counts, on your plan or on the bill.
      </p>
      <div className="btns">
        <Act look="stop" change={change} shown={shown} onAct={(was) => void change.send(paths.phase(phase.id) + "/stop", { generation: was.run.generation }, {
          say: `${phase.name} was stopped`, shows: paths.read.task(task.id), focus: "title",
        })}>Stop now</Act>
        <Button variant="outline" onClick={cancel}>Keep working</Button>
      </div>
    </div>
  );
}
