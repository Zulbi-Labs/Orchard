import { cn } from "cn";
import { type ComponentProps, type ReactNode, useId } from "react";
import * as paths from "../api/paths.ts";
import type { Account, FlagEnd, LetMove, MoveRollout, NumberIs, ReadPlan, Rollout, RolloutDoes, RolloutPlan, RolloutStep, StepIs, Task } from "../api/types.ts";
import { Check, ChevronRight } from "../components/icons.tsx";
import { Sign } from "../frame/Glyph.tsx";
import { Inert } from "../text/Text.tsx";
import { textAt } from "../ui/design.ts";
import { menuOf, MoreAbout } from "../ui/more.tsx";
import { Act, More, Place, When } from "../ui/parts.tsx";
import { useCard } from "../ui/settings.ts";
import { artifactPanel } from "../ui/tabs.ts";
import { useShown } from "../ui/shown.ts";
import { useChange, useRead } from "../ui/use.ts";
import { KindIcon } from "./Artifact.tsx";
import { tapped, type Opens } from "./Artifacts.tsx";
import { sentAsks, type Takes } from "./Asks.tsx";
import { approved } from "./facts.ts";
import { EndOf } from "./FlagEnd.tsx";
import { LogsBefore, LogsNow, type LogReaders, ReadsBefore, useLogReaders } from "./LogReader.tsx";
import { useStanding } from "./TaskHead.tsx";
import { ChangeLimit, fullFor } from "./ProjectLimits.tsx";
import { Why } from "./NeedsPerson.tsx";

const CARD = "grid scroll-mt-16 grid-cols-[minmax(0,1fr)] gap-3 rounded-lg border border-border px-4 py-2.5";
export const flagHeading = (id: string) => `flag-${id}`;

const barOf = (is: StepIs | undefined, still: boolean) => (is === "over" ? "bg-done" : is === "now" ? (still ? "bg-input" : "bg-working") : "bg-border");
const SAYS: Record<StepIs, string> = { over: "over", now: "now", next: "not reached" };

/** The steps of a schedule as one bar, and after a thin line how the flag goes away again. What nobody approved yet has none that is reached. */
function Steps({ steps, flag, still, end }: { steps: RolloutStep[]; flag: string; still: boolean; end?: FlagEnd | undefined }) {
  const goes = end && !end.kept ? [
    { name: "Out of the code", is: end.outOfCode, line: true },
    { name: "Delete the flag", is: end.deleted, line: false },
  ] : [];
  return (
    <ol aria-label={`Steps of ${flag}`} className="flex w-full list-none flex-wrap gap-x-1 gap-y-2 text-xs">
      {steps.map(({ share, lasts, is }, i) => (
        <li key={i} aria-current={is === "now" ? "step" : undefined} className={cn("flex-1", goes.length ? "min-w-9" : "min-w-12")}>
          <span aria-hidden="true" className={cn("mb-1 block h-1.25 rounded-full forced-colors:border", barOf(is, still))} />
          <span className={cn("block wrap-anywhere", is === "now" ? "font-semibold text-foreground" : "text-muted-foreground")}>{is === "over" && <Check className="mr-0.5 inline size-3 text-done" />}{share}</span>
          <span className="block wrap-anywhere text-muted-foreground">{lasts}</span>
          {is && <span className="sr-only">, {SAYS[is]}</span>}
        </li>
      ))}
      {goes.map(({ name, is, line }) => (
        <li key={name} aria-current={is === "now" ? "step" : undefined} className={cn("flex-1", line ? "ml-1 min-w-14 border-l border-input pl-2" : "min-w-12")}>
          <span aria-hidden="true" className={cn("mb-1 block h-1.25 rounded-full forced-colors:border", barOf(is, end?.asks === true || end?.wrong === true))} />
          <span className={cn("block wrap-anywhere", is === "now" ? "font-semibold text-foreground" : "text-muted-foreground")}>{name}</span>
          <span className="sr-only">, {SAYS[is]}</span>
        </li>
      ))}
    </ol>
  );
}

/** The same without words, for a card that is folded. Its line says in words where the flag is. */
function SmallBar({ of: { steps, end, state } }: { of: Rollout }) {
  const goes = end && !end.kept ? [end.outOfCode, end.deleted] : [];
  return (
    <span aria-hidden="true" className="flex w-20 shrink-0 gap-0.5 sm:w-28">
      {[...steps.map(({ is }) => is), ...goes].map((is, i) => <span key={i} className={cn("h-1.25 flex-1 rounded-full forced-colors:border", i === steps.length && "ml-1", barOf(is, state !== "opens" && end?.asks !== false))} />)}
    </span>
  );
}

const NUMBER: Record<NumberIs, string> = { good: "Good", between: "Not good", crossed: "Limit crossed", unknown: "Not known" };

const SAID: Record<Exclude<RolloutDoes, "off">, string> = {
  pause: "Paused", go_on: "It goes on", yes: "It goes on", leave: "You move this flag yourself now",
};

function answer(what: RolloutDoes, id: string) {
  if (what !== "off") return SAID[what];
  return (task: Task) => task.rollouts.find((one) => one.id === id)?.now ?? "Orchard did not say whether the flag is off.";
}

/** Whether Orchard has nothing to do with the flag any more, so only the flag itself says how far it is. */
export const isOver = ({ state }: Rollout) => state === "replaced" || state === "left" || state === "over";

/** Whether somebody can have the flag, nobody watches it, and the owner did not say how it goes on. */
const isUnwatched = ({ state, can }: Rollout) => state === "over" && can.includes("leave");

/** Whether a card is about something that is wrong, or that somebody has to look at. */
const isWrong = ({ state, end, placeWarning }: Rollout) => state === "off" || state === "stands" || end?.wrong === true || placeWarning !== undefined;

/**
 * One flag that Orchard moves by the schedule of the design: where it is, why, and the ways to stop it. Among several,
 * one that needs nobody is a line until somebody opens it.
 */
export function MovedFlag({ task, of, accounts, alone, chosen, open, to }: { task: Task; of: Rollout; accounts: Account[] | undefined; alone: boolean } & Opens) {
  const { id, artifactId, flag, state, steps, share, was, now, since, numbers, moves, notEnough, cleanUp, says, by, at, can, paused, logs, nextAt, end } = of;
  const project = useRead(paths.read.projects).value?.find((one) => one.id === task.projectId);
  const wait = fullFor(project, task.id) ?? project?.limits?.warning;
  const held = logs && wait && now === `The log reader waits. ${wait}`;
  const source = end && state === "done" ? task.artifacts.find(({ artifact }) => artifact.id === artifactId)?.artifact.theirs : undefined;
  const title = source ? `${flag} at ${source}` : flag;
  const asks = useAsking(task).some((one) => one.id === id);
  const [unfolded, unfold] = useCard(`flag ${id}`, alone || asks || isWrong(of));
  const heading = flagHeading(id);
  const change = useChange();
  const taking = useChange();
  const moving = { change, off: taking.busy && "Wait until Orchard answers about taking over.", hush: true };
  // Stopping counts whatever changed on screen since.
  const stops = useShown({ id }, { id: "which flag this is" });
  const does = (what: RolloutDoes) => ({ id: which, ...was }: { id: string; shown?: string }) => void (what === "leave" ? taking : change).send<Task, MoveRollout>(paths.rollout(which), { does: what, ...was }, { say: answer(what, which), shows: paths.read.task(task.id), focus: heading });
  const gone = isOver(of);
  const leaves = <Rests key={String(paused)} of={of} change={taking} off={change.busy && "Wait until Orchard answers about the flag."} hush onAct={does("leave")}>Move it myself</Rests>;
  const over = state === "done" || gone;
  const fold = (
    <button type="button" aria-expanded={unfolded} aria-label={`${unfolded ? "Fold" : "Open"} ${flag}`} onClick={() => unfold(!unfolded)} className="-ml-1.5 grid size-8 shrink-0 cursor-pointer place-items-center rounded-md text-muted-foreground hover:bg-hover hover:text-foreground touch:size-touch">
      <ChevronRight className={cn("size-4 transition-transform duration-100", unfolded && "rotate-90")} />
    </button>
  );
  if (!unfolded) {
    const summary = of.placeWarning ?? (end && state === "done" ? end.now : now);
    return (
      <section aria-labelledby={heading} className="flex min-h-11 flex-wrap items-center gap-x-2.5 rounded-lg border border-border px-4 py-1">
        {fold}
        <h3 id={heading} tabIndex={-1} className="max-w-1/2 min-w-0 truncate font-semibold outline-none"><Inert text={title} /></h3>
        <SmallBar of={of} />
        <p className="min-w-40 flex-1 truncate text-sm text-muted-foreground">{asks ? <Sign state="rollout"><Inert text={summary} /></Sign> : <Inert text={summary} />}</p>
      </section>
    );
  }
  return (
    <section aria-labelledby={heading} className={CARD}>
      <div className="flex min-h-8 flex-wrap items-center gap-x-2.5 gap-y-1">
        {fold}
        <KindIcon icon="flag" />
        <h3 id={heading} tabIndex={-1} className={cn("min-w-0 flex-1 wrap-anywhere font-semibold outline-none", source && "basis-36")}>
          <a {...menuOf(artifactPanel(task.id, artifactId))} href={to(artifactId)} onClick={(event) => tapped(event, artifactId, open)} aria-current={artifactId === chosen || undefined} className="text-foreground no-underline hover:underline touch:-my-3.5 touch:py-3.5"><Inert text={flag} /></a>
          {source && <span className="block text-sm font-normal text-muted-foreground"><Inert text={source} /></span>}
        </h3>
        <MoreAbout about={artifactPanel(task.id, artifactId)} name={flag} className="size-touch shrink-0" />
        {!gone && <span className="shrink-0 text-sm">{state === "done" && (!end || end.over) ? <span className="flex items-center gap-1"><Check className="size-4 text-done" />Done</span> : share === undefined ? "Not known who has it" : <>{share} have it{was && `, was ${was}`}</>}</span>}
      </div>
      {!gone && <Steps steps={steps} flag={flag} still={state !== "opens"} end={end} />}
      {end && state === "done" ? <EndOf task={task} taskId={task.id} of={of} end={end} heading={heading} chosen={chosen} open={open} to={to} /> : <p><Why text={now} kept={of.kept && [of.kept]} />{held && <> · <ChangeLimit projectId={task.projectId} /></>}<Due at={nextAt} />{since && <span className="text-sm text-muted-foreground"> Since <When at={since} />.</span>}</p>}
      {of.placeWarning && (
        <p role="status" className="note">
          <Inert text={of.placeWarning} />{of.placeReadAt && <> Last read <When at={of.placeReadAt} />.</>}
        </p>
      )}
      {numbers.length > 0 && !over && (
        <ul aria-label="Numbers" className="grid list-none gap-1 text-sm">
          {numbers.map((one) => (
            <li key={one.artifactId} className="flex flex-wrap items-baseline justify-between gap-x-4">
              <span><a {...menuOf(artifactPanel(task.id, one.artifactId))} href={to(one.artifactId)} onClick={(event) => tapped(event, one.artifactId, open)} className="text-foreground"><Inert text={one.title} /></a><MoreAbout about={artifactPanel(task.id, one.artifactId)} name={one.title} className="size-touch align-middle" /> <span className="text-muted-foreground"><Inert text={one.limits} /></span></span>
              {one.is && <span><b className="font-semibold">{NUMBER[one.is]}</b>{one.value && <span className="text-muted-foreground">, <Inert text={one.value} /></span>}</span>}
            </li>
          ))}
        </ul>
      )}
      {logs && !gone && <LogsNow task={task} of={of} logs={logs} accounts={accounts} focus={heading} open={open} to={to} />}
      {notEnough && !over && <NotEnough why={notEnough} />}
      {(can.includes("pause") || can.includes("go_on") || can.includes("off")) && (
        <div className="flex flex-wrap items-start gap-2">
          {can.includes("go_on") && <Rests of={of} look="first" {...moving} onAct={does("go_on")}>Go on</Rests>}
          {can.includes("pause") && <Act {...moving} shown={stops} onAct={does("pause")}>Pause</Act>}
          {can.includes("off") && <Act look="stop" {...moving} shown={stops} second={can.includes("go_on") || can.includes("pause")} onAct={does("off")}>Turn off for everyone</Act>}
        </div>
      )}
      {isUnwatched(of) && <div><p>{STAYS}</p>{leaves}</div>}
      <More title="Moves and what you agreed to">{() => (
        <div className="grid justify-items-start gap-3 text-sm">
          {moves.length > 0 && (
            <ol className="grid w-full list-none gap-1">
              {moves.map((one) => <li key={one.actionId}><b className="font-semibold">{one.says}</b> <span className="text-muted-foreground"><When at={one.at} />{one.why && <>. <Inert text={one.why} /></>}</span></li>)}
            </ol>
          )}
          {logs && <LogsBefore task={task} logs={logs} accounts={accounts} focus={heading} />}
          <p><Inert text={says} /> <span className="text-muted-foreground"><Inert text={by} /> agreed <When at={at} />.</span></p>
          <p className="text-muted-foreground">Cleaning up: <Inert text={cleanUp} /></p>
          {can.includes("leave") && !isUnwatched(of) && <div><p>{LEAVES}</p>{leaves}</div>}
        </div>
      )}</More>
    </section>
  );
}

const HOW_FAR = "how far the flag is, or whether it is paused";

function useFlagShown(id: string, shown: string) {
  return useShown({ id, shown }, { id: "which flag this is", shown: HOW_FAR });
}

/** A tap that rests on where the flag is. It begins to be read with this pause or without one, so the owner's own is no news here. */
function Rests({ of: { id, shown: mark }, ...rest }: { of: Rollout } & Omit<ComponentProps<typeof Act<{ id: string; shown: string }>>, "shown">) {
  return <Act {...rest} shown={useFlagShown(id, mark)} />;
}

const Due = ({ at }: { at: string | undefined }) => at !== undefined && <span className="text-sm text-muted-foreground"> Due <When at={at} />.</span>;

const STAYS = "If you move it yourself, it stays as it is now, and Orchard does not ask about it again.";

/** Turning off always applies to this rollout. Taking over needs the exact state the owner read. */
export function ResolveFlag({ taskId, of, focus }: { taskId: string; of: Pick<Rollout, "id" | "shown" | "can">; focus: string }) {
  const change = useChange();
  const taking = useFlagShown(of.id, of.shown);
  const stops = useShown({ id: of.id }, { id: "which flag this is" });
  const does = (what: "off" | "leave") => ({ id, ...was }: { id: string; shown?: string }) =>
    void change.send<Task, MoveRollout>(paths.rollout(id), { does: what, ...was }, { say: answer(what, id), shows: paths.read.task(taskId), focus });
  const leave = of.can.includes("leave");
  if (!leave && !of.can.includes("off")) return <Place id={change.place} />;
  return (
    <>
      {of.can.includes("off") && <Act look="stop" change={change} second={leave} shown={stops} onAct={does("off")}>Turn off for everyone</Act>}
      {leave && <Act shown={taking} change={change} onAct={does("leave")}>Move it myself</Act>}
    </>
  );
}

export const LEAVES = "Taking over leaves the flag as it is. Orchard stops watching it.";

export const NotEnough = ({ why }: { why: string }) => <p className="note"><b>Turning it off is not enough:</b> <Inert text={why} /></p>;

/** The flags of a task that wait for an answer of the owner. Only the inbox says which. */
function useAsking(task: Task): Rollout[] {
  const about = useStanding(task)?.about.filter(({ kind, section }) => kind === "rollout" && section === "needs_you") ?? [];
  return task.rollouts.filter(({ id }) => about.some((item) => item.id === `${task.id}:rollout:${id}`));
}

export function FlagsAsk({ task, lead }: { task: Task; lead: () => void }) {
  // While it is being turned off it asks nothing yet, so its question then is new and changed under nobody's finger.
  return useAsking(task).map((of) => (of.end && of.state === "done"
    ? <EndAsks key={`${of.id} end`} of={of} end={of.end} lead={lead} />
    : <FlagAsks key={`${of.id} ${of.asks !== undefined}`} task={task} of={of} lead={lead} />));
}

/** What to do about its end is decided at the card, where everything stands that it rests on. */
const EndAsks = ({ of: { flag }, end, lead }: { of: Rollout; end: FlagEnd; lead: () => void }) => (
  <div role="group" aria-label={`Flag ${flag}`} className="grid grid-cols-[minmax(0,1fr)] justify-items-start gap-2">
    <p className="font-semibold"><Sign state="rollout">The flag <Inert text={flag} /> waits for you</Sign></p>
    <p><Inert text={end.now} /></p>
    <button type="button" className="link min-h-8 touch:min-h-touch" onClick={lead}>See the flag</button>
  </div>
);

function FlagAsks({ task, of, lead }: { task: Task; of: Rollout; lead: () => void }) {
  const { id, flag, now, nextAt, asks, notEnough, can, shown: mark } = of;
  const change = useChange();
  const shown = useShown({ id, asks: asks?.id, now, shown: mark }, { id: "which flag this is", asks: "what is asked", now: "why it stands still", shown: HOW_FAR });
  const unwatched = isUnwatched(of);
  return (
    <div role="group" aria-label={`Flag ${flag}`} className="grid grid-cols-[minmax(0,1fr)] justify-items-start gap-2">
      <p className="font-semibold"><Sign state="rollout">{unwatched ? <>Nobody watches the flag <Inert text={flag} /></> : <>The flag <Inert text={flag} /> waits for you</>}</Sign></p>
      <p><Why text={now} kept={of.kept && [of.kept]} /><Due at={nextAt} /></p>
      {notEnough && <NotEnough why={notEnough} />}
      {unwatched ? <p>{STAYS} {task.stage === "dropped" && "Take the task up again if Orchard shall move it."}</p> : !asks?.yes && <p>It goes on by itself once that is over. {can.includes("leave") && LEAVES}</p>}
      <div className="flex flex-wrap items-start gap-2">
        {!asks?.yes && <ResolveFlag taskId={task.id} of={of} focus={flagHeading(id)} />}
        {asks?.yes && <Act look="go" change={change} shown={shown} onAct={(was) => void change.send<Task, MoveRollout>(paths.rollout(was.id), { does: "yes", asks: was.asks!, shown: was.shown }, { say: SAID.yes, shows: paths.read.task(task.id), focus: flagHeading(id) })}>{asks.yes}</Act>}
        <button type="button" className="link min-h-8 touch:min-h-touch" onClick={lead}>{unwatched && mayLetMove(task) && task.rolloutPlans?.plans.some(({ again }) => again === id) ? "Read it and allow it again" : "See its numbers and steps"}</button>
      </div>
    </div>
  );
}

/** What a design asks for, in Orchard's words and not in those of whoever wrote it. */
export function Plans({ task, plans, readers, decided = false }: { task: Task; plans: RolloutPlan[]; readers: LogReaders; /** The owner moves them themselves, so nobody has to read. */ decided?: boolean }) {
  return plans.map((plan, i) => <PlanOf key={plan.flag} plan={plan}>{plan.logs && !decided && plan.missing.length === 0 && <ReadsBefore task={task} flag={plan.flag} logs={plan.logs} agent={readers.agents[i]} takes={readers.takes[i]} of={readers} />}</PlanOf>);
}

function PlanOf({ plan: { flag, steps, says, missing, cleanUp }, children }: { plan: RolloutPlan; children: ReactNode }) {
  const heading = useId();
  return (
    <div role="group" aria-labelledby={heading} className={CARD}>
      <h3 id={heading} className="font-semibold wrap-anywhere">Rollout of <Inert text={flag} /></h3>
      <Steps steps={steps} flag={flag} still />
      <p><Inert text={says} /></p>
      <p className="text-sm text-muted-foreground">Cleaning up: <Inert text={cleanUp} /></p>
      {missing.length > 0 && (
        <div className="note">
          <b>Orchard cannot move it yet:</b>
          <ul className="pl-4.5">{missing.map((one) => <li key={one}><Inert text={one} /></li>)}</ul>
        </div>
      )}
      {children}
    </div>
  );
}

/** What the owner read of each. What its artifact type does is known once nothing is missing, and only then there is a yes. */
export const readPlans = (plans: { says: string; shown?: string | undefined; before?: string | undefined }[], readers: (Takes | undefined)[] = []): ReadPlan[] => plans.map(({ says, shown, before }, i) => {
  const reader = readers[i];
  return { says, shown: shown ?? "", ...(before !== undefined && { before }), ...(reader && { reader: { accountId: reader.accountId, ...sentAsks(reader) } }) };
});

/** Before nothing is missing any more nobody knows what its artifact type does. That is what the owner waits for, and no news. */
const whatItDoes = (was: ReadPlan[], now: ReadPlan[]) =>
  was.length === now.length && was.every(({ says, shown, before }, i) => says === now[i]!.says && (shown === "" || (shown === now[i]!.shown && before === now[i]!.before))) ? undefined : "what Orchard would do with the flag";

export const isReady = (plans: RolloutPlan[]) => plans.length > 0 && plans.every(({ missing }) => missing.length === 0);

/** Whether the yes to the flags stands in their own part. Otherwise it is one with the approval of the brief. */
export const mayLetMove = ({ stage, design, rolloutPlans }: Task) =>
  stage !== "dropped" && design.publication !== undefined && design.edit === undefined && (rolloutPlans?.plans.length ?? 0) > 0;

/** The yes for a design that is approved already, such as when its flag was made only with the change. */
export function LetMoves({ task, plans, accounts }: { task: Task; plans: RolloutPlan[]; accounts: Account[] | undefined }) {
  const change = useChange();
  const publication = approved(task);
  const read = readPlans(plans);
  const readers = useLogReaders(task, plans, accounts);
  const shown = useShown(publication && { publication: publication.number, revision: publication.revision, read, readers: readers.takes }, {
    publication: `the approval of the ${textAt(task, "design").word}`, revision: "the approved revision", read: whatItDoes, readers: readers.news,
  });
  return (
    <>
      <Plans task={task} plans={plans} readers={readers} />
      <div><Act look="first" change={change} shown={shown} off={isReady(plans) ? readers.off : "Off until nothing above is missing."} onAct={(was) => void change.send<Task, LetMove>(`${paths.task(task.id)}/rollouts`, { publication: was.publication, revision: was.revision, rollouts: readPlans(was.read, was.readers) }, {
        say: "Orchard moves it from now on", shows: paths.read.task(task.id), focus: "rollout", done: readers.drop,
      })}>{plans.every(({ again }) => again !== undefined) ? "Allow it again" : "Let Orchard move it"}</Act></div>
    </>
  );
}
