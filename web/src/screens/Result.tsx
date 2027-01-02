import { madeCommit, Commit } from "../ui/comparison.tsx";
import { useEffect, useId, useState, type ReactNode } from "react";
import * as paths from "../api/paths.ts";
import type { AfterAcceptance, ChangeReview, Check, Finding, Phase, PhaseResult, ResultDecision, SeenCheck, TakeResult, Task } from "../api/types.ts";
import { Button } from "../components/button.tsx";
import { Changed } from "../components/icons.tsx";
import { Opens, ROW, ROWS } from "../components/row.tsx";
import { Textarea } from "../components/textarea.tsx";
import { Decide, Ways } from "../frame/Bar.tsx";
import { Doc, Inert, Prose, Said } from "../text/Text.tsx";
import { Act, Field, More, OldWords, When } from "../ui/parts.tsx";
import { isReviewer } from "../ui/phases.ts";
import { href } from "../ui/route.ts";
import { both, same, useShown } from "../ui/shown.ts";
import { focusOn, useChange, useDraft, useRead, useWords } from "../ui/use.ts";
import { textAt } from "../ui/design.ts";
import { acceptedByChecks, ChangedTests } from "./ChecksAccept.tsx";
import { afterAccepting } from "../ui/way.ts";
import { accountName, list, short, steeredSays } from "../ui/words.ts";
import { checksChanged, doubt, onlyPassed, useAccept } from "./Accept.tsx";
import { useWriting } from "./textDraft.ts";
import { Effects } from "./Wish.tsx";
import { useWhoGoesOn } from "./AgentLine.tsx";
import { continuing, factsToGoOn, goesOn, namesToGoOn, wentOn } from "./answer.ts";
import { BeforeSending, Counted, OutsideDesign, reviewBy, ReviewOfChange, ReviewSays, SendFindings, useToSend } from "./ChangeReview.tsx";
import { Delivery } from "./Delivery.tsx";
import { approved, designChanged, NO_BRANCHES, olderOf, requestChecksChanged, steeredChanged } from "./facts.ts";
import { Size } from "./Files.tsx";
import { TakesOut } from "./FlagEnd.tsx";
import { titleOfGaps, wentOnSince } from "./findings.ts";
import { useGoesOut } from "./Note.tsx";
import { commandsOf, Unread } from "./OlderChecks.tsx";
import { Proof, showsOf } from "./Proof.tsx";
import { factsOf, isReady, NotNow, SENDS, useProposal, WhatGoes, type Read } from "./PullRequest.tsx";
import { ContinueYourself, GoesOnWith } from "./Question.tsx";
import { saysMore } from "./quick.ts";
import { CheckSign, checksFor, checksOn, ended, signOf, ToMade, WaitsForCheck } from "./Shown.tsx";
import { FindingCard } from "./ReviewText.tsx";
import type { TaskView } from "./Task.tsx";
import { Follows } from "./TaskHead.tsx";
import { TestIt } from "./TestIt.tsx";
import { TryIt } from "./TryIt.tsx";
import { Why } from "./NeedsPerson.tsx";

/** What a phase made, for the owner to decide: what it says, what shows it, what changed, and what follows a yes. */
export function Result({ result, phase, view, bar = true }: {
  result: PhaseResult; phase: Phase; view: TaskView;
  /** Whether it has the bar at the bottom. Without it, it can only be read. */
  bar?: boolean;
}) {
  const { task } = view;
  const checks = checksFor(result.commit, phase);
  const on = checksOn(result.commit, phase);
  const current = task.design.publication?.number === result.publication;
  const overtaken = ["working", "stopped", "continue", "left_out"].includes(phase.status);
  const open = !result.decision;
  const shows = showsOf(phase.evidence.filter((one) => one.commit === result.commit && (one.current || (result.decision && one.resultId === result.id))));
  const [testing, setTesting] = useState(false);
  const waits = open && current && !overtaken && task.stage !== "dropped";
  const withLead = waits && result.offer?.with === "lead";
  const found = result.findings ?? [];
  const grouped = task.changeReviews?.some((one) => one.phaseId === phase.id && one.reviewerIds && one.resultId === result.id);
  const reviewed = reviewBy(task, phase.id);
  const review = reviewed?.resultId === result.id ? reviewed : undefined;
  const why = task.stage === "dropped" ? "You had not decided about this before the task was dropped."
    : phase.status === "left_out" ? "You went on without this phase, so nobody decides about this any more."
    : current && overtaken ? "The next worker first handles what you wrote after this was made. Then it proposes a result again."
    : !current ? `The ${textAt(task, "design").word} was approved again after this was made, so it cannot be accepted. Continue the work, and the next worker brings it up to date.` : undefined;
  return (
    <section aria-labelledby={`r-${phase.id}`} className="grid grid-cols-[minmax(0,1fr)] gap-5">
      <h2 id={`r-${phase.id}`} tabIndex={-1} className="sr-only">Result of <Inert text={phase.name} /></h2>
      {open && why && <p className="note">{task.stage !== "dropped" && <b>Outdated. </b>}{why}</p>}
      {review ? <ReviewOfChange review={review} view={view} bar={bar && waits} /> : (
        <>
          {result.review && <ReviewSays task={task} review={result.review} commit={result.commit} phase={phase} accounts={view.accounts} />}
          <Said plain by="What the worker says it made"><Doc text={result.summary} top={3} /></Said>
        </>
      )}
      {/* Also from a review that went back since, or from another one of the same commit. */}
      {(result.outside ?? []).filter((one) => one.resultId !== review?.resultId).map(({ resultId, phaseId, parts }) => (
        <OutsideDesign key={resultId} parts={parts} by={resultId === result.id ? "the reviewer" : <>a review in <Inert text={task.phaseDetails.find((one) => one.id === phaseId)?.name ?? "another step"} /></>} />
      ))}
      {result.steered && (
        <p className={result.steered.word === "yes" ? "" : "text-sm text-muted-foreground"}>
          <Inert text={steeredSays(result.steered)} />
          {result.steered.word === "yes" && <>{" "}<ToMade what="talk" phase={phase} beside={view.beside} className="font-semibold text-primary">See the log</ToMade></>}
        </p>
      )}
      {/* Before anything technical. What an earlier result showed is no proof of this one. */}
      {result.decision?.kind !== "sent_back" ? <Proof evidence={shows} />
        // How the phase goes on has to be on the screen then.
        : shows.length > 0 && <More title="What the worker showed">{() => <Proof evidence={shows} />}</More>}
      <TryIt result={result} phase={phase} view={view} waits={waits} />
      {!review && !grouped && found.length > 0 && <Findings found={found} phase={madeCommit(task, phase, result.commit)} commit={result.commit} older={!waits && isOlder(task, phase)} />}
      {!review && !grouped && result.gaps.length > 0 && (
        <div className={waits ? "note grid grid-cols-[minmax(0,1fr)] gap-2" : ""}>
          <p className="font-semibold">{result.review ? titleOfGaps(result.review.word, found) : "What the worker did not show"}</p>
          <ul className="pl-4.5">{result.gaps.map((gap, i) => <li key={i}><Prose text={gap} /></li>)}</ul>
          {waits && result.testIt && (
            <p><Button variant="link" className="h-auto px-0" onClick={() => { setTesting(true); focusOn(`test-${phase.id}`); }}>See how to test it yourself</Button></p>
          )}
        </div>
      )}
      <div>
        <MadeRows phase={phase} commit={result.commit} view={view} waits={open} />
        <div className="grid grid-cols-[minmax(0,1fr)] gap-1 pt-2 text-sm text-muted-foreground empty:hidden">
          {on?.all.length === 0 && <p>{on.then ? "This task had no checks then, so nothing but the worker’s word supported this result." : "This task has no checks, so nothing but the worker’s word supports this result."}</p>}
          {!result.decision && result.requestChecks?.passed && <p><Inert text={result.requestChecks.says} /></p>}
          {task.stage !== "dropped" && <WaitsForCheck phase={phase} commit={result.commit} project={view.project} />}
          {open && view.projectUnread && <Unread />}
          {open && olderOf(task, view.project) && <p>The project has other checks now. This task keeps those from its first approval, and you can compare them under Checks.</p>}
        </div>
      </div>
      {result.decision ? <Decided result={result} phase={phase} view={view} />
        : withLead ? <WithLead result={result} phase={phase} task={task} />
        : waits && (bar ? <Decision result={result} phase={phase} view={view} checks={checks} review={review} /> : <p><a className="font-semibold text-primary" href={href(["tasks", task.id], { phase: phase.id })}>Decide about this result</a></p>)}
      {waits && result.testIt && <TestIt task={task} result={result} how={result.testIt} phase={phase} open={testing} onOpen={setTesting} />}
    </section>
  );
}

/** The files of one exact commit, which open beside the task. */
export function ChangesRow({ phase, commit, view }: { phase: Phase; commit: string; view: TaskView }) {
  const by = madeCommit(view.task, phase, commit);
  const { value } = useRead(by && paths.read.changes(by.id, commit));
  if (!by) return <span className={ROW}>Changes</span>;
  return <ToMade what="changes" phase={by} of={commit} beside={view.beside} className={ROW}><Opens icon={<Changed className="text-muted-foreground" />} title="Changes" end={value && <Size of={value} />} /></ToMade>;
}

/** What changed and what Orchard ran on it, each in one line. */
/** `waits`: somebody decides about it now, so what failed stands out. Orchard handles the rest by itself. */
export function MadeRows({ phase, commit, view, waits = false }: { phase: Phase; commit: string; view: TaskView; waits?: boolean }) {
  const on = checksOn(commit, phase);
  const state = worst(on?.all ?? []);
  const then = on?.then && (on.then.kind === "accepted" ? "When accepted: " : "When sent back: ");
  return (
    <ul className={ROWS}>
      <li><ChangesRow phase={phase} commit={commit} view={view} /></li>
      <li><ToMade what="checks" phase={phase} of={commit} beside={view.beside} className={ROW}><Opens icon={<CheckSign state={signOf(state, on?.then)} />} title="Checks" end={<span className={waits && state === "fail" ? "text-destructive" : undefined}>{then}<Inert text={on ? checksSay(on.all) : "Not known any more"} /></span>} /></ToMade></li>
    </ul>
  );
}

/** Whether a review looked at something older than what the task has now. Nobody knows then which of its findings still hold. */
export function isOlder(task: Task, phase: Phase): boolean {
  return isReviewer(task, phase) && phase.result !== undefined && wentOnSince(task, phase.id, phase.result.commit) !== undefined;
}

const WORST: Check["state"][] = ["fail", "running", "waiting", "cancelled", "skipped", "unknown", "pass"];
const worst = (checks: Check[]): Check["state"] => WORST.find((state) => checks.some((check) => check.state === state)) ?? "waiting";
const checksSay = (checks: Check[]): string => doubt(checks) ?? (checks.length === 0 ? "None" : checks.length === 1 ? "The one that must pass did" : `All ${checks.length} that must pass did`);

/** The Host sorts them and has looked at each place. What stands there is the reviewer's word. */
function Findings({ found, phase, commit, older }: { found: Finding[]; phase: Phase | undefined; commit: string; older: boolean }) {
  const needsDiff = found.some((one) => one.place !== undefined);
  const changes = useRead(needsDiff && phase ? paths.read.changes(phase.id, commit) : undefined).value;
  const all = (
    <ul className="grid w-full list-none grid-cols-[minmax(0,1fr)] gap-2.5">
      {found.map((finding, i) => (
        <li key={i}><FindingCard finding={finding} phase={phase} changes={changes?.of === commit ? changes : undefined} /></li>
      ))}
    </ul>
  );
  return (
    <section aria-label="Review findings" className="grid grid-cols-[minmax(0,1fr)] gap-2.5">
      {/* Nothing says yet which of them somebody repaired. All that is known is that the work went on. */}
      {older ? <More title={`Found in an earlier version (${found.length})`}>{() => all}</More>
        : <><h3 className="font-semibold">What the reviewer found ({found.length})</h3>{all}</>}
    </section>
  );
}

/** The owner lets the Lead accept such a result. It needs nothing from them now, and they can still have it. */
function WithLead({ result, phase, task }: { result: PhaseResult; phase: Phase; task: Task }) {
  const change = useChange(`phase ${phase.id}`);
  const shown = useShown({ result: result.id }, { result: "the result" });
  return (
    <div className="grid grid-cols-[minmax(0,1fr)] justify-items-start gap-2 border-t border-border pt-3">
      <p><b>The Lead is looking at this.</b> You let it accept such a result. It accepts this one, or leaves it to you and says why.</p>
      <Act change={change} shown={shown} onAct={(was) => void change.send<Task, TakeResult>(paths.phase(phase.id) + "/result/take", { resultId: was.result }, {
        say: "This result is yours to decide", shows: paths.read.task(task.id), focus: `r-${phase.id}`,
      })}>Decide it myself</Act>
    </div>
  );
}

/** Why a result that the checks could have accepted waits for the owner. */
function WhyNotByChecks({ because }: { because: string | undefined }) {
  return because !== undefined && <p className="note"><b>Why Orchard did not accept this by itself:</b> <Inert text={because} /></p>;
}

/** Why a result that the Lead could have accepted waits for the owner. The Lead's words are only its own. While `returning`, those for the worker stand in the field. */
function WhyYours({ offer, kept, returning }: { offer: PhaseResult["offer"]; kept: Task["kept"]; returning: boolean }) {
  if (!offer?.because) return null;
  return (
    <div className="note grid grid-cols-[minmax(0,1fr)] gap-2">
      <p><b>Why you have this, and not the Lead:</b> <Why text={offer.because} kept={kept} /></p>
      {offer.note && <Said lead="asks" by="What the Lead wrote"><Doc text={offer.note} top={5} /></Said>}
      {offer.repair && !returning && <Said by="What the Lead would ask the worker to change"><Doc text={offer.repair} top={5} /></Said>}
    </div>
  );
}

function Decided({ result, phase, view: { task, accounts } }: { result: PhaseResult; phase: Phase; view: TaskView }) {
  const d = result.decision!;
  const repair = result.offer?.repair;
  return (
    <div className="grid grid-cols-[minmax(0,1fr)] gap-2">
      <p><b>{d.kind === "accepted" ? "Accepted" : "Sent back"}</b> <span className="text-muted-foreground">by {d.byChecks ? (result.requestChecks && !result.requestChecks.passed ? "Orchard" : "Orchard, because every check passed") : d.leadSaid === undefined ? "you" : <>the Lead on <Inert text={accountName(accounts, d.by)} /></>}, <When at={d.at} /></span></p>
      {d.byChecks && d.byChecks.tests.length > 0 && <p className="text-sm text-muted-foreground"><ChangedTests tests={d.byChecks.tests} /></p>}
      {result.requestChecks && <p className="text-sm text-muted-foreground"><Inert text={result.requestChecks.says} /></p>}
      {d.leadSaid !== undefined && <Said lead="says" by="Why the Lead accepted it"><Doc text={d.leadSaid} top={3} /></Said>}
      {d.checks && <ChecksThen then={d.checks} now={checksOn(result.commit, phase)?.all ?? []} />}
      {/* Until the next worker takes it, the note stands with whatever else that one gets first. */}
      {d.note && !(task.stage !== "dropped" && phase.waiting.some((m) => m.text === d.note)) && <Said by={d.kind === "accepted" ? "What you tested yourself" : d.note === repair ? "With the note, in the Lead’s words" : "With the note"}><Doc text={d.note} top={3} /></Said>}
      {repair && d.note !== repair && <Said by="What the Lead would have asked the worker to change"><Doc text={repair} top={3} /></Said>}
      {d.kind === "accepted" && phase.delivery && <Delivery task={task} phase={phase} />}
    </div>
  );
}

/** Only if they are not the ones that stand above. */
function ChecksThen({ then, now }: { then: SeenCheck[]; now: Check[] }) {
  const stands = (was: SeenCheck) => now.some((c) => c.name === was.name && c.state === was.state && c.attempt === was.attempt);
  if (then.length === now.length && then.every(stands)) return null;
  const said = then.map((c) => `${c.name} (${ended(c).toLowerCase()})`);
  return <p className="text-sm text-muted-foreground">{then.length ? <>The checks at that moment: <Inert text={list(said)} />.</> : "This task had no checks at that moment."}</p>;
}

/** What the owner tried themselves, for one result. */
const useTested = (phase: Phase, result: PhaseResult) => useWords(`tested ${phase.id}`, result.id);

/** For the menu of the task. What stands here is part of the acceptance, once the owner gives it. */
export function Tested({ phase, result, reads, close }: { phase: Phase; result: PhaseResult; reads: boolean; close: () => void }) {
  const [tested, set] = useTested(phase, result);
  return (
    <>
      <OldWords words={tested} set={set} />
      <Field label="What did you test yourself?" hint={`It stays with the result once you accept it${reads ? "" : ", and goes into the text of the pull request"}.`}>
        {(ids) => <Textarea {...ids} rows={4} value={tested.text} onChange={(e) => set({ text: e.target.value })} />}
      </Field>
      <Button onClick={close}>Done</Button>
    </>
  );
}

/** Of the words that send a result back. */
export const backKey = (phase: Phase) => `back ${phase.id}`;
/** Has the ID of a result while the owner is on their way to it with such words, from the thread of its worker. */
export const asksKey = (phase: Phase) => `asks ${phase.id}`;

type Way = "open" | "draft" | "only";

/**
 * The tap that accepts a result, and with it sends exactly what stands here, or the words that send it back. What is
 * in the way of a pull request is in the way of nothing else.
 */
function Decision({ result, phase, view, checks, review }: { result: PhaseResult; phase: Phase; view: TaskView; checks: Check[]; review: ChangeReview | undefined }) {
  const id = useId();
  const { task, project } = view;
  const commands = commandsOf(view);
  const [returning, setReturning] = useState<string>();
  const back = returning === result.id;
  const [asks, asked] = useDraft<string>(asksKey(phase));
  useEffect(() => {
    if (asks === undefined) return;
    if (asks === result.id) setReturning(asks);
    asked(undefined);
  }, [asks, asked, result.id]);
  const key = backKey(phase);
  const [words, set] = useWords(key, result.id);
  const { goes, over } = useGoesOut(key);
  // The Lead's words are for this result only, so they are no draft. What the owner makes of them is one.
  const repair = result.offer?.repair ?? "";
  const [edited, setEdited] = useState<string>();
  const note = words.text || (edited === result.id ? "" : repair);
  const [tested, setTested, forgetTested] = useTested(phase, result);
  const own = tested.text.trim();
  // Only after the last one is there something to send.
  const after = afterAccepting(task, result.id);
  const final = after !== undefined;
  const last = final && !after?.hasWork && project?.upstream !== undefined;
  const one = useProposal(task, project, { accepting: result.id, on: last, tested: own });
  // After a no to a pull request nothing proposes one, until the owner chooses it again.
  const [chose, choose] = useState<{ about: string; only: boolean }>();
  const only = chose?.about === result.id ? chose.only : last && task.saidNo !== undefined;
  const sends = last && !only && !one.refusal;
  const choice = sends ? isReady(one) && one.draft ? "sendDraft" : "send" : only ? "onlyAccept" : "accept";
  const effects = (shown: AfterAcceptance | undefined) => shown?.[choice].map(({ fact }) => fact) ?? [];
  const exposure = (shown: AfterAcceptance | undefined) => effects(shown).find(({ kind }) => kind === "exposure");
  const behind = final && exposure(after);
  const write = useWriting(task, "design");
  // Where that ends, the page is at another step already.
  const change = useChange("task");
  const { run } = phase;
  const account = view.accounts?.find((a) => a.id === run?.accountId);
  // Before the project is there, nobody knows whether a pause holds it or which branches it goes on from.
  const loaded = view.accounts !== undefined && project !== undefined;
  const follows = goesOn(run?.generation ?? 0, phase, account, loaded);
  const who = useWhoGoesOn(back ? { task, phase, project } : undefined, follows, account);
  const older = olderOf(task, project);
  const about = useShown(commands && {
    result: { id: result.id, commit: result.commit, publication: result.publication, summary: result.summary, gaps: result.gaps, findings: result.findings, outside: result.outside, scope: result.review?.scope },
    design: approved(task), after: final ? after : undefined,
    checks: checks.map(({ name, state, attempt }) => ({ name, state, attempt })),
    claims: phase.evidence.map(({ claim, observed, commit, current, point, file, before, chart }) => ({ claim, observed, commit, current, point, chart, files: [file?.id, before?.id] })),
    accepted: acceptedByChecks(task), checksLeft: result.checksLeft,
    steered: result.steered, requestChecks: result.requestChecks, branch: phase.branch, ...commands,
    ...factsToGoOn(phase, task, project, view.accounts),
    takesOut: task.takesOut,
  }, {
    result: (was, now) => (was.id === now.id ? "the words of the result" : `the result, from commit ${short(was.commit)} to ${short(now.commit)}`),
    accepted: "which steps Orchard accepted", checksLeft: "why Orchard did not accept this by itself",
    design: designChanged, after: (was, now) => !same(exposure(was), exposure(now)) ? "who gets the change" : was?.endsWith === now?.endsWith && was?.hasWork === now?.hasWork && same(effects(was), effects(now)) ? undefined : "what accepting does",
    checks: (was, now) => (onlyPassed(was, now) ? undefined : checksChanged(was, now)), claims: "the worker’s claims", steered: steeredChanged, requestChecks: requestChecksChanged, branch: "the branch",
    // Where the project loads only later, its checks are news only if they are others than the ones that count.
    takesOut: "which flag it takes out of the code",
    commands: (was) => (was || older ? "the checks that count for this task" : undefined), present: (was) => (was || older ? "the checks of the project" : undefined),
    ...namesToGoOn(back, textAt(task, "design").word),
  });
  const sending = useShown<Read>(isReady(one) ? factsOf(one.of) : undefined, SENDS);
  const all = both(about, sending);
  const shown = sends ? all : about;
  type Was = Pick<NonNullable<typeof about.facts>, "result" | "checks" | "after">;
  const send = (was: Was, body: Pick<ResultDecision, "decision" | "note" | "despiteChecks" | "continues" | "sends">, say: string | ((now: Task) => string), sent: string) => {
    void change.send<Task, ResultDecision>(paths.phase(phase.id) + "/result", {
      resultId: was.result.id, commit: was.result.commit, publication: was.result.publication, checks: was.checks,
      ...(body.decision !== "send_back" && { effects: effects(was.after), finishes: !!was.after }), ...body,
    }, { ...(body.decision === "send_back" && { onSend: goes(body.note!) }), say, shows: paths.read.task(task.id), sent, done: () => { if (body.decision !== "send_back") forgetTested(); else over(); }, refused: over, next: () => view.open() });
  };
  const accept = (was: Was & Partial<Read>, more: Pick<ResultDecision, "despiteChecks"> = {}) => {
    const goes = sends && isReady(one) && was.sends ? one.body(was as Was & Read) : undefined;
    const decision = only ? "only_accept" : "accept";
    send(was, { decision, ...more, ...(own && { note: own }), ...(goes && { sends: goes }) },
      goes ? "Accepted, and Orchard is sending it" : task.review ? "Review accepted" : `Accepted commit ${short(was.result.commit)}`, goes ? one.key : `tested ${phase.id}`);
  };
  const leave = () => { yes.leave(); setReturning(undefined); focusOn(`r-${phase.id}`); };
  // It can appear where the tap was that led here. The rest of a double click does not take that back.
  const goBack = <Button variant="outline" onClick={(tap) => { if (tap.detail < 2) leave(); }}>Go back</Button>;
  // What the owner chose to have repaired comes before a yes to it as it is.
  const toSend = useToSend(task, review);
  const label = !sends ? (task.review ? "Accept review" : toSend > 0 ? "Accept anyway" : "Accept") : isReady(one) && one.of.sends.onto ? `Accept and send it to #${one.of.sends.onto}` : isReady(one) && one.draft ? "Accept and open a draft" : "Accept and open the pull request";
  const yes = useAccept({ id: `d-${phase.id}`, shown, checks, label, accept });
  const next = !final ? <Follows view={view} />
    : !project || sends && !isReady(one) ? null
    : after && <>
      <Effects after={after} tap={choice} />
      {behind && <div className="flex flex-wrap gap-x-4">
        <a className="link" href={href([])}>Wait</a>
        <button type="button" className="link" onClick={() => { write(); view.design({ at: "design" }); }}>Propose a separate flag</button>
      </div>}
    </>;
  const sendsBack = review && toSend > 0 && !back ? review : undefined;
  const says = result.offer?.because || result.checksLeft || saysMore(result) || own || tested.old || sendsBack || (last && !back && !only);

  // The address can have led to another step, or the page can be scrolled to one.
  const exact = <><span><Inert text={phase.name} />,</span><span>commit <Commit task={task} phase={phase} commit={result.commit} /></span></>;
  let dock: ReactNode;
  if (back) {
    dock = (
      <Decide about={exact} above={(
        <>
          <OldWords words={words} set={set} />
          <Field label="What should change?" hint={!repair ? undefined : note === repair ? "The Lead wrote this. You can change it. The worker gets what stands here when you send it." : "The worker gets your words. Those of the Lead stay with the result."}>
            {(ids) => <Textarea {...ids} id={ids.id} autoFocus rows={repair ? 5 : 3} value={note} onChange={(e) => { setEdited(result.id); set({ text: e.target.value }); }} />}
          </Field>
          {follows === "asks" && <ContinueYourself phase={phase} account={account} when="when it made this" />}
          {follows === "continues" && account && <GoesOnWith account={account} phase={phase} view={view} />}
        </>
      )}>
        {goBack}
        <Act who={who} look="go" change={change} shown={about} off={follows === "loads" ? (view.projectUnread ? NO_BRANCHES : "Off until its account has loaded.") : !note.trim() && "Write what should change."} onAct={(was) =>
          send(was, { decision: "send_back", note: note.trim(), ...(follows === "continues" && continuing(was)) },
            (now) => `Sent back. ${follows === "continues" ? wentOn(now, phase) : ""}`.trim(), key)}>Ask for changes</Act>
      </Decide>
    );
  } else if (yes.asked) {
    dock = (
      <Decide about={exact} above={yes.asked} next={behind ? next : null} showNext={!!behind}>
        {goBack}
        <Act {...yes.act} change={change} shown={shown} off={sends && isReady(one) && one.off} />
      </Decide>
    );
  } else {
    // What failed is repaired, unless the owner knows better. The filled button stands last.
    const failed = checks.some((c) => c.state === "fail");
    const plain = failed || toSend > 0;
    const changes = review && toSend > 0 ? <SendFindings review={review} view={view} focus={`r-${phase.id}`} />
      : <Button variant={failed ? "default" : "outline"} onClick={() => setReturning(result.id)}>Ask for changes</Button>;
    const button = (
      <Act {...yes.act} look={plain ? "plain" : "go"} change={change} shown={shown} off={sends && isReady(one) && one.off} late="Still asking GitHub…" />
    );
    const ways: Partial<Record<Way, string>> = {
      open: isReady(one) && one.of.sends.onto ? `Accept and send it to #${one.of.sends.onto}` : "Accept and open the pull request",
      ...(isReady(one) && !one.of.sends.onto && one.always("draft") === undefined && { draft: "As a draft" }), only: "Only accept",
    };
    dock = (
      <Decide about={review && toSend > 0 ? <Counted review={review} task={task} /> : exact} next={next} showNext={final}>
        {!plain && changes}
        {last && !one.refusal ? (
          <Ways<Way> plain={plain} of={ways as Record<Way, string>} value={!sends ? "only" : isReady(one) && one.draft && ways.draft ? "draft" : "open"} onValue={(way) => {
            choose({ about: result.id, only: way === "only" });
            if (way !== "only" && isReady(one) && ways.draft) one.write({ draft: way === "draft" });
          }}>{button}</Ways>
        ) : button}
        {plain && changes}
      </Decide>
    );
  }
  return (
    <>
      {says && (
        <section aria-labelledby={id} className="grid grid-cols-[minmax(0,1fr)] gap-4">
          <h3 id={id} className="sr-only">Before you decide</h3>
          <WhyYours kept={view.task.kept} offer={result.offer} returning={back} />
          <WhyNotByChecks because={result.checksLeft} />
          {saysMore(result) && <p className="note"><Inert text={result.requestChecks!.says} /></p>}
          {(own || tested.old) && <><OldWords words={tested} set={setTested} />{own && <Said by="What you tested yourself"><Doc text={own} top={4} /></Said>}</>}
          {sendsBack && <><BeforeSending review={sendsBack} view={view} /><p><Button variant="link" className="h-auto px-0 touch:min-h-touch" onClick={() => setReturning(result.id)}>Send the review back to its reviewer</Button></p></>}
          {last && !back && !only && (isReady(one) && sends ? <WhatGoes task={task} project={project} one={one} busy={change.busy} folded /> : <NotNow of={one}><b>You can accept it now, but not open a pull request with it.</b>{" "}</NotNow>)}
        </section>
      )}
      <TakesOut task={task} />
      {dock}
    </>
  );
}
