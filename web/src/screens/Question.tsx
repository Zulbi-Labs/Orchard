import { ProjectWait } from "./ProjectLimits.tsx";
import { useEffect, useRef, useState, type ReactNode } from "react";
import * as paths from "../api/paths.ts";
import type { Account, Answer, AskLead as Ask, HelpRequest, Lead, Phase, Task } from "../api/types.ts";
import { Button } from "../components/button.tsx";
import { Choice, Choices } from "../components/choice.tsx";
import { Textarea } from "../components/textarea.tsx";
import { Decide } from "../frame/Bar.tsx";
import { Agent, useAgentSays } from "../talk/Agent.tsx";
import { Doc, Inert, Prose, Said } from "../text/Text.tsx";
import { arrive, writesElsewhere } from "../ui/focus.ts";
import { Act, Field, More, OldWords, Place, Quote, When } from "../ui/parts.tsx";
import { nameOf, textWith } from "../ui/design.ts";
import { lastOfAgent } from "../ui/phases.ts";
import { nextAs } from "../talk/models.ts";
import { go, href } from "../ui/route.ts";
import { useShown } from "../ui/shown.ts";
import { useChange } from "../ui/use.ts";
import { askedWord, count, requestWord } from "../ui/words.ts";
import { AgentWords, BeforeStart, IfNew, NextAgent, NotListed, useWhoGoesOn } from "./AgentLine.tsx";
import { canAskAbout } from "./about.ts";
import { TalkAbout } from "./Ask.tsx";
import { AskAgain, askingFirst } from "./AskAgain.tsx";
import { answering, askedWith, follows, questionChanged, useAnswering, wentOn, wording, type Facts, type ReadBefore } from "./answer.ts";
import { chosenAccount, instructions, isHeld, NO_BRANCHES, notReady, pauseChanged, pauseFor, terms, undecided, whoGets, whyFinal } from "./facts.ts";
import { leadChanged } from "./LeadRun.tsx";
import { Unread } from "./OlderChecks.tsx";
import { Bill } from "./Paid.tsx";
import { draftsOf, NONE, saidTo, useBegun, type Begun, type Wording } from "./said.ts";
import { CLEANS_UP, ranAs } from "../talk/Composer.tsx";
import type { TaskView } from "./Task.tsx";
import { DesignWaits, Follows } from "./TaskHead.tsx";
import { Why } from "./NeedsPerson.tsx";

/** Whether the owner decides on this question now, which needs the bar. While `correcting` that is one the Lead answered. */
export const decides = (r: HelpRequest, phase: Phase, task: Task, correcting: boolean): boolean =>
  phase.yes === r.publication && task.stage !== "dropped" &&
  (r.state === "open" ? r.with === "owner" : r.state === "answered" && r.answer?.kind === "interpretation" && correcting && !whyFinal(r, phase, task));

/** The same for all that its worker asked at once, because one button sends the answers. */
export const decidesAny = (request: HelpRequest, phase: Phase, task: Task, correcting: readonly string[]): boolean =>
  askedWith(request, task).some((one) => decides(one, phase, task, correcting.includes(one.id)));

const anEarlier = ({ designs }: Phase) => (designs ? ", and you sent another one since" : ", an earlier approval");

/** Leads to exactly the text that something is about. */
const TextLink = ({ view, revision }: { view: TaskView; revision: number }) => (
  <>{textWith(view.task, revision).word} <button type="button" className="link" onClick={() => view.design({ rev: revision })}>{nameOf(view.task, revision)}</button></>
);

/** What one worker asked at once: a single question, or several with one button. `focus` is for the one that somebody came for. */
export function Questions({ request, phase, view, focus = false, correcting, correct }: {
  request: HelpRequest; phase: Phase; view: TaskView; focus?: boolean; correcting: readonly string[]; correct: (id: string, yes: boolean) => void;
}) {
  const { task } = view;
  const asked = askedWith(request, task);
  const begun = useBegun(asked.filter((one) => decides(one, phase, task, correcting.includes(one.id))));
  // What the owner did to some questions is no news about the others. So the button for those that are left begins anew.
  const read = useRef<ReadBefore>(undefined);
  const [{ round, before }, next] = useState<{ round: number; before?: ReadBefore | undefined }>({ round: 0 });
  const done = (...own: string[]) => {
    if (read.current) read.current = { ...read.current, own: [...read.current.own, ...own] };
    next((now) => ({ round: now.round + 1, before: read.current }));
  };
  const none = begun.length === 0;
  useEffect(() => {
    if (!none) return;
    read.current = undefined;
    next((now) => (now.before ? { round: now.round } : now));
  }, [none]);
  const several = asked.length > 1;
  const send = !none && <Send key={round} before={before} reads={(facts) => { read.current = { facts, own: [] }; }} asked={asked} begun={begun} phase={phase} view={view} done={done} leave={(id) => correct(id, false)} />;
  const all = asked.map((one, i) => (
    <Question key={one.id} request={one} {...(several && { nth: i + 1 })} phase={phase} view={view} focus={focus && one.id === request.id} begun={begun.find(({ request: { id } }) => id === one.id)} correcting={correcting.includes(one.id)} correct={(yes) => correct(one.id, yes)} done={() => done(one.id)}>
      {!several && send}
    </Question>
  ));
  if (!several) return all;
  const open = asked.filter(({ state }) => state === "open").length;
  const [{ id, askedAt, revision, publication }] = asked as [HelpRequest];
  return (
    <section data-questions="" aria-labelledby={`all-${id}`} className="grid scroll-mt-16 grid-cols-[minmax(0,1fr)] gap-5">
      <div>
        <h2 id={`all-${id}`} className="text-title font-semibold">The worker {open > 0 ? "asks" : "asked"} {asked.length} questions</h2>
        <p className="text-sm text-muted-foreground">{open > 0 && open < asked.length && <>{open} still open. </>}Asked <When at={askedAt} />, about <TextLink view={view} revision={revision} />{phase.yes !== publication && anEarlier(phase)}</p>
      </div>
      {all}
      <Place id={`questions ${phase.id}`} />
      {send}
    </section>
  );
}

/** Of several questions, what a button or a field belongs to. The number that says it to the eye stands above. */
const Nth = ({ nth }: { nth: number | undefined }) => (nth === undefined ? null : <span className="sr-only"> (question {nth})</span>);

/** One question. With a number it is one of several, and its background is folded away. `children` stand below its fields. */
export function Question({ request: r, nth, phase, view, focus = false, begun, correcting = false, correct, done, children }: {
  request: HelpRequest; nth?: number; phase: Phase; view: TaskView; focus?: boolean;
  /** What the owner began to answer, if they decide on it here. */
  begun?: Begun | undefined;
  correcting?: boolean; correct?: (yes: boolean) => void; done?: () => void; children?: ReactNode;
}) {
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    if (!focus) return;
    // It is drawn anew when somebody answers it in another window.
    if (writesElsewhere()) return;
    arrive(heading.current);
    heading.current?.closest(nth === 1 ? "[data-questions]" : "article")?.scrollIntoView({ block: "start" });
  }, [focus]);

  // The button that was tapped goes.
  const stays = () => heading.current?.focus();
  const one = nth === undefined;
  const current = phase.yes === r.publication;
  const byLead = r.answer?.kind === "interpretation";
  const final = r.state === "answered" && byLead ? whyFinal(r, phase, view.task) : undefined;
  const dropped = view.task.stage === "dropped";
  const canAnswer = begun !== undefined;
  const reworded = r.original !== undefined;
  const own = r.original ?? r;
  const asker = view.accounts?.find(({ id }) => id === r.account);
  const open = r.state === "open" && !dropped;
  const Heading = one ? "h2" : "h3";
  const situation = <p className="text-[.9375rem]/[1.6]"><Inert text={r.situation} /></p>;
  const reading = !canAnswer && <Reading request={r} asked={r} open={open} />;
  const tried = (
    <>
      <p className="text-sm text-muted-foreground">{asker ? <Agent account={asker} of={[phase.run, ...phase.history].find((run) => run?.generation === r.generation && run.accountId === r.account)} /> : <Inert text={r.account} />} asked it <When at={r.askedAt} />, about <TextLink view={view} revision={r.revision} />.</p>
      <Said by="The worker’s goal"><Doc text={own.goal} top={5} /></Said>
      {own.attempts.length > 0 && <Said by="What the worker says it tried"><ul>{own.attempts.map((a, i) => <li key={i}><Prose text={a} /></li>)}</ul></Said>}
    </>
  );

  return (
    <article className={`grid grid-cols-[minmax(0,1fr)] gap-4 ${one ? "" : "scroll-mt-16 border-t border-border pt-4"}`} aria-labelledby={`q-${r.id}`}>
      {one && (!current || r.state !== "open") && (
        <p className="text-sm text-muted-foreground">
          {(r.state === "open" ? requestWord : askedWord)[r.kind]} <When at={r.askedAt} />, about{" "}
          <TextLink view={view} revision={r.revision} />{!current && anEarlier(phase)}
        </p>
      )}
      {r.original && (
        <p className="note">
          <b>The Lead reworded this question.</b> The worker’s own question and options are below. Read both{canAnswer && ", and choose which one you answer"}.
        </p>
      )}
      <Said plain={!reworded} named={!one} lead={reworded ? canAnswer ? "asks" : "says" : undefined} by={reworded ? "The Lead asks" : "The worker asks"}>
        <Heading id={`q-${r.id}`} ref={heading} tabIndex={-1} className={one ? "text-title font-semibold" : "text-[1.0625rem] font-semibold"}>{!one && `${nth}. `}<Inert text={r.ask} /></Heading>
        {one && situation}
        {r.requestedScope && <p><b>Asks to be allowed:</b> <Quote text={r.requestedScope} /></p>}
      </Said>
      {!one && (
        <More title={<>Background<Nth nth={nth} /></>}>{() => (
          <>
            {situation}
            {canAnswer && !byLead && <p className="text-muted-foreground"><b>If you do nothing:</b> <Quote text={begun.asked.safeDefault} /></p>}
            {reading}
            {tried}
          </>
        )}</More>
      )}
      {r.leadNote && <p><b>The Lead says:</b> <Quote text={r.leadNote} /></p>}
      {r.ownerBecause && open && <p className="text-muted-foreground"><b>Why it is with you:</b> <Why text={r.ownerBecause} kept={view.task.kept} /></p>}
      {one && reading}
      {r.original && <Original request={r} own={r.original} open={open} />}
      <Place id={`question ${r.id}`} />
      {canAnswer && (
        <>
          <Fields begun={begun} replaces={byLead} nth={nth} />
          {!one && byLead && <Button variant="outline" className="justify-self-start" onClick={() => { begun.drop(); correct?.(false); stays(); }}>Keep the Lead’s answer<Nth nth={nth} /></Button>}
          {!one && !byLead && begun.touched && <Button variant="outline" className="justify-self-start" onClick={() => { begun.drop(); stays(); }}>Leave it open<Nth nth={nth} /></Button>}
          {children}
          <ToLead request={r} nth={nth} view={view} done={done} />
        </>
      )}

      {r.state === "open" && dropped && <p className="note">Nobody had answered this before the task was dropped.</p>}
      {open && !current && <p className="note">{textWith(view.task, r.revision).word === "design" ? "The design was approved" : phase.designs ? "The brief was sent" : "The brief was approved"} again after this was asked, so it cannot be answered any more.</p>}
      {open && r.with === "lead" && <WithLead request={r} nth={nth} done={done} />}
      {r.state === "closed" && <p className="note"><b>Closed without an answer.</b> <Inert text={r.closedBecause ?? ""} /></p>}
      {r.answer && <Answered request={r} name={nameOf(view.task, r.revision)} />}
      {final ? <p className="text-muted-foreground"><Inert text={final} /></p>
        : byLead && !correcting && r.state === "answered" && correct && <Button variant="outline" className="justify-self-start" onClick={() => { correct(true); stays(); }}>Correct this<Nth nth={nth} /></Button>}
      {one && <More title="What it tried">{() => tried}</More>}
    </article>
  );
}

/** What the worker wrote before the Lead put other words in its place. Never folded away. */
function Original({ request, own, open }: { request: HelpRequest; own: Wording; open: boolean }) {
  return (
    <Said by="The worker asked it like this">
      <p><b><Inert text={own.ask} /></b></p>
      <p><Inert text={own.situation} /></p>
      <Reading request={request} asked={own} open={open} />
    </Said>
  );
}

/** An option and its consequence are the agent’s words. No answer opens the requested scope. */
function Suggestion({ request, asked }: { request: HelpRequest; asked: Wording }) {
  if (!asked.recommendation) return null;
  const lead = request.original !== undefined && asked === request;
  const says = request.requestedScope === undefined ? "suggests" : "wrote";
  return <p className="max-w-184 text-muted-foreground"><b>{lead ? "The Lead" : "The worker"} {says}:</b> <Quote text={asked.recommendation} /></p>;
}

function Reading({ request, asked, open }: { request: HelpRequest; asked: Wording; open: boolean }) {
  return (
    <>
      {asked.options.length > 0 && (
        <ul className="w-full list-none divide-y divide-border rounded-md border border-border pl-0!">
          {asked.options.map((o) => (
            <li key={o.responseId} className="px-3 py-2"><b className="block font-semibold"><Inert text={o.label} /></b><span className="block text-sm text-muted-foreground"><Inert text={o.consequence} /></span></li>
          ))}
        </ul>
      )}
      <Suggestion request={request} asked={asked} />
      {open && <p className="text-muted-foreground"><b>If nobody answers:</b> <Quote text={asked.safeDefault} /></p>}
    </>
  );
}

/** What was answered, with what the chosen option said would follow. `none` says that none of the options was it. */
function Chosen({ answer: a, none = false }: { answer: NonNullable<HelpRequest["answer"]>; none?: boolean }) {
  return (
    <>
      <p>{none && a.responseId === undefined && <><b>None of the options.</b> </>}<Quote text={a.label} /></p>
      {a.consequence && <p className="text-muted-foreground"><b>What that means:</b> <Quote text={a.consequence} /></p>}
    </>
  );
}

function Answered({ request: r, name }: { request: HelpRequest; name: string }) {
  const a = r.answer!;
  const lead = a.kind === "interpretation";
  return (
    <div className="grid grid-cols-[minmax(0,1fr)] gap-1 " id={`a-${r.id}`} tabIndex={-1}>
      <p>
        <b>{lead ? "The Lead answered" : `Your decision for ${name}`}</b>{" "}
        <span className="text-muted-foreground"><When at={a.at} /></span>
      </p>
      {r.original && <p className="text-muted-foreground">{a.wording === 1 ? "This answers what the worker asked in its own words." : "This answers the Lead’s wording."}</p>}
      <Chosen answer={a} none={(a.wording === 1 ? (r.original ?? r) : r).options.length > 0} />
      {a.note && <Said by={lead ? "Its note" : "Your note"}><Doc text={a.note} top={5} /></Said>}
      {lead && <p className="text-muted-foreground"><b>Based on:</b> {a.basis ? <Quote text={a.basis} /> : "It did not say."}</p>}
      {lead && <p className="text-muted-foreground">This is the Lead’s reading of what you approved. You did not decide it.</p>}
      {r.corrected && (
        <p className="text-muted-foreground">
          <b>Replaced the Lead’s answer:</b> <s><Quote text={r.corrected.label} /></s>{r.corrected.note && <> <s><Quote text={r.corrected.note} /></s></>} <When at={r.corrected.at} />
        </p>
      )}
    </div>
  );
}

function WithLead({ request: r, nth, done }: { request: HelpRequest; nth: number | undefined; done?: (() => void) | undefined }) {
  return (
    <div className="grid grid-cols-[minmax(0,1fr)] justify-items-start gap-3 border-t border-border pt-3">
      <p><b>The Lead is looking at it.</b> It answers, or passes it to you.</p>
      <TakeOver request={r} nth={nth} focus={`q-${r.id}`} done={done} />
    </div>
  );
}

function TakeOver({ request: r, nth, focus, done }: { request: HelpRequest; nth: number | undefined; focus: string; done: (() => void) | undefined }) {
  const change = useChange(`question ${r.id}`);
  const shown = useShown({ question: wording(r) }, { question: questionChanged });
  return (
    <Act change={change} shown={shown} onAct={(was) => void change.send<Task, { requestId: string; version: number }>(paths.request(r.id) + "/take", { version: was.question.version }, {
      say: "The question is yours now", shows: paths.read.task(r.taskId), focus, ...(done && { done }),
    })}>Answer it myself<Nth nth={nth} /></Act>
  );
}

const bare = (text: string) => text.trim().replace(/\.$/, "");

/** The one option that the recommendation begins with. Else its words stand below, and none is marked. */
function suggestedOf({ options, recommendation }: Wording): number {
  const says = recommendation?.trim().toLowerCase() ?? "";
  const all = options.flatMap(({ label }, i) => { const own = label.trim().toLowerCase(); return own && says.startsWith(own) && !/^[\p{L}\p{N}]/u.test(says.slice(own.length)) ? [i] : []; });
  return all.length === 1 ? all[0]! : NONE;
}

/** What the owner chooses and writes for one question. The button that sends it stands elsewhere. */
function Fields({ begun: { request: r, asked, own, words, none, write, answerOwn }, replaces, nth }: { begun: Begun; replaces: boolean; nth: number | undefined }) {
  const free = asked.options.length === 0;
  const reply = r.requestedScope !== undefined;
  const suggested = reply ? NONE : suggestedOf(asked);
  const text = (label: string, rows: number) => (
    <Field label={<>{label}<Nth nth={nth} /></>}>
      {(ids) => <Textarea {...ids} rows={rows} value={words.text} onChange={(e) => write({ text: e.target.value })} />}
    </Field>
  );
  return (
    <>
      {r.original && (
        <fieldset>
          <legend className="font-semibold">Which one you answer<Nth nth={nth} /></legend>
          <Choices>
            {([[false, "What the Lead made of it", r.ask], [true, "What the worker asked", r.original.ask]] as const).map(([which, name, ask]) => (
              <Choice key={name} group={`${r.id} wording`} checked={own === which} onChoose={() => answerOwn(which)} title={name}><Quote text={ask} /></Choice>
            ))}
          </Choices>
        </fieldset>
      )}
      {reply && <p className="note">Your reply can’t give the tool more access, so anything it blocked will probably stay blocked.</p>}
      {!free && (
        <fieldset>
          <legend className={replaces ? "font-semibold" : "sr-only"}>{replaces ? "Your answer instead" : "Your answer"}<Nth nth={nth} /></legend>
          <Choices cards>
            {asked.options.map((o, i) => (
              <Choice key={i} group={r.id} checked={words.choice === i} onChoose={() => write({ choice: i })} title={
                reply ? <>Reply <Quote text={o.label} /></> : <><Inert text={o.label} />{i === suggested && <> <span className="rounded-sm bg-accent px-1.75 py-0.5 text-sm text-primary">Suggested</span></>}</>
              }><Inert text={o.consequence} /></Choice>
            ))}
            <Choice group={r.id} checked={words.choice === NONE} onChoose={() => write({ choice: NONE })} title="Something else" />
          </Choices>
        </fieldset>
      )}
      {!(suggested >= 0 && asked.recommendation && bare(asked.recommendation) === bare(asked.options[suggested]!.label)) && <Suggestion request={r} asked={asked} />}
      {nth === undefined && !replaces && <p className="max-w-184 text-muted-foreground"><b>If you do nothing:</b> <Quote text={asked.safeDefault} /></p>}
      <OldWords words={words} set={write} />
      {/* It stays while the owner writes in it, also if other options took their choice away. */}
      {none ? text("Your answer in your own words", 2) : (words.choice !== undefined || words.old !== undefined || words.text !== "") && text("Add a note (optional)", 1)}
    </>
  );
}

const FIRST = { choice: "Choose an answer", text: "Write your answer" };

/** One button for every question that the owner answered here. Those that they left open wait for another tap, or for the Lead. */
function Send({ asked, begun, phase, view, before, reads, done, leave }: {
  asked: HelpRequest[]; begun: Begun[]; phase: Phase; view: TaskView; before: ReadBefore | undefined; reads: (facts: Facts) => void; done: (...own: string[]) => void; leave: (id: string) => void;
}) {
  const [only] = begun as [Begun];
  const several = asked.length > 1;
  // A single one has the button also while its answer is missing.
  const ready = several ? begun.filter(({ missing }) => !missing) : begun;
  const replaces = ready.some(({ request }) => request.state === "answered");
  const change = useChange(several ? `questions ${phase.id}` : `question ${only.request.id}`);
  const of = { asked, answers: ready.map(({ request }) => request.id), phase, task: view.task, project: view.project, accounts: view.accounts, replaces };
  const { next, later, account, receives } = follows(of);
  const who = useWhoGoesOn(of, next, account);
  const shown = useAnswering(of, before);
  const { facts } = shown;
  const waits = account && (isHeld(view.task, view.project) || notReady(account) !== undefined || account.budget === "spent");
  useEffect(() => { if (facts) reads(facts); }, [facts]);
  // A question that the owner began and did not finish is no question that they leave open.
  const half = several ? begun.find(({ touched, missing }) => touched && missing) : only;
  const off = half?.missing ? `${FIRST[half.missing]}${several ? ` to question ${asked.findIndex(({ id }) => id === half.request.id) + 1}` : ""} first.`
    : ready.length === 0 ? `${FIRST[begun.every(({ missing }) => missing === "text") ? "text" : "choice"]} first.` : undefined;
  const label = !several ? undefined : ready.length === 0 ? "Send answers" : `Send ${count(ready.length, "answer")}`;
  const again = label ?? (only.request.requestedScope !== undefined ? "Send reply and run again" : "Answer and continue");
  const answers = ready.length > 1 ? "answers" : "answer";
  const stays = asked.filter(({ id, state }) => state === "open" && !of.answers.includes(id));
  const act = (read: NonNullable<typeof shown.facts>) => {
    const said = ready.flatMap((one) => saidTo(one, read.questions.find(({ id }) => id === one.request.id)!) ?? []);
    const [first, ...others] = said;
    if (!first || said.length < ready.length) return;
    void change.send<Task, Answer>(paths.request(first.id) + "/answer", answering(read, next, [first, ...others], replaces), {
      say: (now) => {
        const what = said.length > 1 ? `${said.length} answers` : "Answer";
        if (read.receiver.working) return `${what} sent to the worker.`;
        return `${what} recorded. ${next === "continues" ? wentOn(now, phase) : ""}`.trim();
      }, shows: paths.read.task(view.task.id), sent: ready.flatMap(({ request }) => Object.values(draftsOf(request.id))), done: () => done(...said.map(({ id }) => id)),
      focus: (now) => [...now.requests.filter((one) => stays.some(({ id }) => id === one.id) && one.state === "open" && one.with === "owner").map(({ id }) => `q-${id}`), `a-${first.id}`],
      // While others are open, all of them stay where they are.
      ...(!view.beside && stays.length === 0 && { next: () => go(href(["tasks", view.task.id], { phase: phase.id, question: asked[0]!.id }), { replace: true }) }),
    });
  };
  return (
    <>
      {next === "loads" && view.projectUnread && <Unread />}
      <Decide next={<Follows view={view} />} {...(several && { about: <span>{ready.length} of {begun.length} ready{next === "continues" && <>, then <Inert text={phase.name} /> {waits ? "waits" : "goes on"}</>}</span> })}>
        {!several && replaces && <Button variant="outline" onClick={() => { only.drop(); leave(only.request.id); }}>Keep the Lead’s answer</Button>}
        {next === "loads" && <Act look="go" change={change} shown={shown} off={view.projectUnread ? NO_BRANCHES : "Off until its account has loaded."} onAct={() => undefined}>{again}</Act>}
        <Act who={who} look={next === "loads" ? "plain" : "go"} second={next === "loads"} change={change} shown={shown} off={off} onAct={act}>
          {several && next === "loads" ? "Send without continuing" : next === "continues" ? again : label ?? "Answer"}
        </Act>
      </Decide>
      {replaces && undecided(phase) && <Outdates />}
      {receives && <p className="text-muted-foreground">The worker is at work and gets your {answers}.</p>}
      {next === "older" && !receives && <p className="text-muted-foreground">Another worker went on since this was asked. The next one gets your {answers}.</p>}
      {next === "waits" && !receives && (
        <p className="text-muted-foreground">
          {ready.length > 0 && stays.length > 0 && <>{count(stays.length, "question")} {stays.length === 1 ? "stays" : "stay"} open. </>}
          {later === "continues" && <><Inert text={phase.name} /> goes on once you give the last answer.{stays.some((one) => one.with === "lead") && " If the Lead gives it, you continue yourself."}</>}
        </p>
      )}
      {later === "asks" && !receives && <ContinueYourself phase={phase} account={account} when="when it asked" last={next === "waits"} />}
      {next === "continues" && account && <GoesOnWith account={account} phase={phase} view={view} />}
    </>
  );
}

/** From a question to the Lead: to talk about it, or to have it answered. */
function ToLead({ request: r, nth, view, done }: { request: HelpRequest; nth: number | undefined; view: TaskView; done: (() => void) | undefined }) {
  const lead = view.project?.lead;
  // It can be the words of somebody else, so the Host keeps it from every Lead.
  if (!lead || !canAskAbout(view.task, "question")) return null;
  const passedUp = r.leadNote !== undefined || r.original !== undefined;
  return (
    <>
      <TalkAbout project={view.task.projectId} about={{ kind: "question", taskId: view.task.id, id: r.id }} beside={view.beside}>Talk to the Lead about it<Nth nth={nth} /></TalkAbout>
      {r.state === "open" && !passedUp && <More title={<>Ask the Lead instead<Nth nth={nth} /></>}>{() => <AskLead request={r} nth={nth} view={view} lead={lead} done={done} />}</More>}
    </>
  );
}

/** Why the next start is the owner's own. */
export const ContinueYourself = ({ phase, account, when, last = false }: { phase: Phase; account: Account | undefined; when: string; last?: boolean }) => (
  <p className="text-muted-foreground">{last ? "After the last answer" : "Then"} you continue <Inert text={phase.name} /> yourself, because {!account ? "its account is not here any more"
    : account.plugin !== undefined ? <>nothing starts on <Inert text={account.name} /> any more. Choose another account there</>
    : <><Inert text={account.name} /> may work for somebody else now than {when}</>}.</p>
);

/** Who goes on after the tap, and what is in the way. */
export function GoesOnWith({ account, phase, view }: { account: Account; phase: Phase; view: TaskView }) {
  const why = notReady(account);
  const held = isHeld(view.task, view.project);
  const goesOn = lastOfAgent(view.task, phase);
  return (
    <>
      <ProjectWait project={view.project} task={view.task.id} />
      <p className="text-muted-foreground"><Inert text={phase.name} /> goes on{held && " once the project does"} with <NextAgent account={account} asks={phase.run?.asks} goesOn={goesOn} />.</p>
      <IfNew account={account} asks={phase.run?.asks} goesOn={goesOn} />
      <NotListed account={account} asks={phase.run?.asks} goesOn={goesOn} alone />
      <DesignWaits view={view} />
      <Bill account={account} />
      <BeforeStart account={account} />
      {why !== undefined && <p className="note">It waits until this is solved: <Inert text={why} /></p>}
      {account.budget === "spent" && <p className="note"><Inert text={account.name} /> has used up what you allowed. It waits until you <a href={href(["accounts"])}>allow it more</a>.</p>}
      {phase.startsWithout && <p className="note"><Inert text={phase.startsWithout.says} /></p>}
    </>
  );
}

/** Said before the owner writes to a worker whose result they have not decided on. */
export function Outdates() {
  return <p className="note">This makes the result that waits for you outdated. The next worker handles your words first, and then proposes a result again.</p>;
}

function AskLead({ request: r, nth, view, lead, done }: { request: HelpRequest; nth: number | undefined; view: TaskView; lead: Lead; done: (() => void) | undefined }) {
  const change = useChange(`question ${r.id}`);
  const account = view.accounts?.find((a) => a.id === lead.accountId);
  const { run } = lead;
  const starts = lead.status !== "working";
  const agent = starts ? nextAs(lead.asks) : undefined;
  const { says } = useAgentSays(starts ? account : undefined, { of: agent, inSentence: true });
  const pause = pauseFor(view.project);
  const who = whoGets(account && terms(account), says, starts, pause);
  const shown = useShown(account && {
    warning: starts ? view.project?.limits?.warning : undefined, question: wording(r), lead: terms(account), working: lead.status === "working", waiting: instructions(lead.waiting),
    run: ranAs(run), pause,
  }, {
    warning: "the project’s token limit", question: questionChanged,
    // If it is at work, asking starts nothing, so what a start costs changes nothing here. Another account is another reader.
    lead: (was, now) => (!starts && was.id === now.id ? undefined : leadChanged(was, now)),
    working: "whether the Lead is at work", waiting: "the other questions that the Lead gets",
    run: "the last run of the Lead",
    // One at work gets it, whatever is paused.
    pause: (was, now) => (starts ? pauseChanged(was, now) : undefined),
  });
  const off = starts && lead.isEnding ? CLEANS_UP : account && notReady(account);
  return (
    <div className="grid grid-cols-[minmax(0,1fr)] justify-items-start gap-3">
      <p className="text-muted-foreground">
        {starts
          ? <>Asking starts it with {account ? <AgentWords account={account} of={agent} /> : <Inert text={lead.accountId} />}.</>
          : "It is at work now and gets this question too. Nothing else starts."}
      </p>
      {starts && <ProjectWait project={view.project} />}
      {starts && account && <NotListed account={account} asks={lead.asks} />}
      {lead.waiting.length > 0 && (
        <>
          <p className="text-muted-foreground">It also has {count(lead.waiting.length, "other question")} that {lead.waiting.length === 1 ? "waits" : "wait"}:</p>
          <ul className="pl-4.5">{lead.waiting.map((m) => <li key={m.id}><Quote text={m.text} /></li>)}</ul>
        </>
      )}
      {starts && account && <Bill account={account} />}
      {starts && account && <BeforeStart account={account} />}
      {starts && account && <AskAgain key={account.id} account={account} useful={Boolean(account.asking) && !account.needsRestart} />}
      <Act who={who} change={change} shown={shown} off={off} {...(starts && askingFirst(account))} onAct={(was) =>
        void change.send<Task, Ask>(paths.request(r.id) + "/ask-lead", {
          ...(was.warning && { warning: was.warning }), version: was.question.version, ...chosenAccount(was.lead), generation: was.run?.generation ?? 0,
          working: was.working, waiting: was.waiting.map((m) => m.id), ...was.pause,
        }, {
          say: "The Lead is looking at it", shows: paths.read.task(view.task.id), ...(done && { done }),
          // Of several, the owner goes on with the next one that is theirs.
          focus: nth === undefined ? "title" : (now) => [...askedWith(r, now).filter((one) => one.state === "open" && one.with === "owner"), r].map(({ id }) => `q-${id}`),
        })}>{starts && account?.limit ? <>Try anyway with <Inert text={account.name} /></> : "Ask the Lead"}<Nth nth={nth} /></Act>
    </div>
  );
}
