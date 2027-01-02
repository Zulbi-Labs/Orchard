import { Fragment, type ReactNode, useRef, useState } from "react";
import * as paths from "../api/paths.ts";
import type { Account, GoOn, InPause, Paused, PauseProject, Pausing, Project, Task, TaskSummary } from "../api/types.ts";
import { Button } from "../components/button.tsx";
import { cardVariants } from "../components/card.tsx";
import { Choice, Choices } from "../components/choice.tsx";
import { Inert } from "../text/Text.tsx";
import { Act, More, Place, Wait, When } from "../ui/parts.tsx";
import { agentFor } from "../ui/phases.ts";
import { ProjectName } from "../ui/project.tsx";
import { href } from "../ui/route.ts";
import { useShown } from "../ui/shown.ts";
import { focusOn, useChange, useHandsOver, useRead } from "../ui/use.ts";
import { accountName, count, waitsThere } from "../ui/words.ts";
import { isHeld } from "./facts.ts";
import { billing } from "./Paid.tsx";
import { useAccounts } from "./Limit.tsx";

// In a paused project only the owner's own taps start anything. What each tap here is about comes from the Host.

/** Where a refusal appears if its button has gone, because the project was paused or goes on meanwhile. */
const PLACE = "pause";

/** The menu that has the way to pause. */
const MORE = "more";

// Which card stands there comes from the project, and that can arrive well after the answer to the tap.
// So the card that goes hands the focus to the one that comes.
const AFTER_ASKING = ["paused", MORE] as const;
const AFTER_PACE = ["task-paused", "title"] as const;

/**
 * Pausing from the menu of a project. With nobody at work one tap is enough. Otherwise `asked` says that the owner is asked
 * what becomes of those.
 */
export function usePausing(project: Project) {
  const [asked, setAsked] = useState(false);
  const now = useRead(paths.read.pausing(project.id)).value;
  const change = useChange(PLACE);
  // It can be paused from another device too. Once it goes on, nobody asked anything here.
  if (project.paused && asked) setAsked(false);
  return {
    asked,
    pause: () => {
      if (now?.running.length === 0) return void change.send<Project, PauseProject>(paths.project(project.id) + "/pause", { newest: now.newest }, { say: `${project.name} is paused`, focus: "paused" });
      setAsked(true);
      focusOn("pausing");
    },
    cancel: () => { setAsked(false); focusOn(MORE); },
  };
}

/** On the page of a project: what the pause holds back and the way to end it. */
export function PauseArea({ project, tasks, asked, cancel }: { project: Project; tasks: TaskSummary[] | undefined } & Pick<ReturnType<typeof usePausing>, "asked" | "cancel">) {
  const { paused } = project;
  return (
    <div className="grid w-full grid-cols-[minmax(0,1fr)] gap-3 empty:hidden">
      <Place id={PLACE} />
      {paused ? <IsPaused project={project} paused={paused} tasks={tasks} /> : asked && <PauseIt project={project} cancel={cancel} />}
    </div>
  );
}

export const oneWorker = ({ phaseId, generation }: { phaseId: string; generation: number }) => `${phaseId} ${generation}`;

/** Who is at work: a phase with its task, or the Lead. */
export function Worker({ of, lead = "the Lead" }: { of: Pausing["running"][number]; lead?: string }) {
  return of.taskId === undefined ? lead
    : <><Inert text={of.name} /> of <a className="text-primary" href={href(["tasks", of.taskId], { phase: of.phaseId })}><Inert text={of.title ?? "a task"} /></a></>;
}

/** Several in one sentence: "a, b, and c". */
function InOneLine({ parts }: { parts: { key: string; is: ReactNode }[] }) {
  return parts.map(({ key, is }, at) => (
    <Fragment key={key}>{at > 0 && (at < parts.length - 1 ? ", " : parts.length === 2 ? " and " : ", and ")}{is}</Fragment>
  ));
}

function PauseIt({ project, cancel }: { project: Project; cancel: () => void }) {
  const read = useRead(paths.read.pausing(project.id));
  const [stop, setStop] = useState(false);
  const change = useChange(PLACE);
  const box = useRef<HTMLElement>(null);
  useHandsOver(box, AFTER_ASKING);
  const now = read.value;
  const running = now?.running ?? [];
  const [waiting, working] = [running.filter(({ waits }) => waits), running.filter(({ waits }) => !waits)];
  const stops = stop && working.length > 0;
  const shown = useShown(now && { newest: now.newest, running: now.running }, {
    newest: "whether this project was paused",
    // One that ended takes nothing from what the owner read, and whoever may finish needs no list. But one that they read
    // would end can have begun.
    running: (was, now) => (was.some((seen) => seen.waits && now.some((worker) => oneWorker(worker) === oneWorker(seen) && !worker.waits)) ? "what the pause ends" : stops && now.some((worker) => !was.some((seen) => oneWorker(seen) === oneWorker(worker))) ? "who is at work" : undefined),
  });
  return (
    <section ref={box} className={cardVariants()} aria-labelledby="pausing">
      <h2 id="pausing" tabIndex={-1} className="font-sans text-lg font-semibold">Pause <ProjectName of={project} />?</h2>
      <p>Nothing in it starts by itself then, not even what you approved, and nothing in it asks you. Your own taps still start work, one task at a time.</p>
      <Wait of={read} what="who is at work">
        {() => <>
          {waiting.length > 0 && <p>{waiting.length === 1 ? "This one waits" : "These wait"} for room on the disk and did not begin, so the pause ends {waiting.length === 1 ? "it" : "them"}: <InOneLine parts={waiting.map((worker) => ({ key: oneWorker(worker), is: <Worker of={worker} /> }))} />.</p>}
          {working.length > 0 && (
          <fieldset>
            <legend className="font-semibold">{working.length === 1 ? "One is at work now. What about it?" : `${working.length} are at work now. What about them?`}</legend>
            <ul className="pl-4.5">{working.map((worker) => <li key={oneWorker(worker)}><Worker of={worker} lead="The Lead" /></li>)}</ul>
            <Choices className="mt-2">
              <Choice group="pause" checked={!stop} onChoose={() => setStop(false)} title={working.length === 1 ? "Let it finish" : "Let them finish"}>
                Nothing starts after that. A worker that asks something then waits quietly for your answer.
              </Choice>
              <Choice group="pause" checked={stop} onChoose={() => setStop(true)} title={working.length === 1 ? "Stop it now" : "Stop them now"}>
                What was saved is kept. Anything newer is set aside as unfinished. What was used so far still counts, on your plan or on the bill.
              </Choice>
            </Choices>
          </fieldset>
          )}
        </>}
      </Wait>
      <div className="btns">
        <Act look={stops ? "stop" : "go"} change={change} shown={shown} onAct={(was) => {
          const named = was.running.filter((one) => stops || one.waits).map(({ phaseId, generation }) => ({ phaseId, generation }));
          void change.send<Project, PauseProject>(paths.project(project.id) + "/pause", {
            newest: was.newest, ...(stops ? { stops: named } : named.length > 0 && { waits: named }),
          }, { say: `${project.name} is paused`, focus: "paused" });
        }}>
          Pause{stops && ` and stop ${working.length === 1 ? "it" : "them"}`}
        </Act>
        <Button variant="outline" onClick={cancel}>Not now</Button>
      </div>
    </section>
  );
}

function IsPaused({ project, paused, tasks }: { project: Project; paused: Paused; tasks: TaskSummary[] | undefined }) {
  const read = useRead(paths.read.pausing(project.id));
  const there = useRead(paths.read.inbox).value?.paused.find(({ projectId }) => projectId === project.id);
  const running = read.value?.running ?? [];
  const box = useRef<HTMLElement>(null);
  useHandsOver(box, MORE);
  const goOn = paused.goesOn.flatMap((id) => tasks?.find((task) => task.id === id) ?? []);
  const { questions = 0, others = 0 } = there ?? {};
  return (
    <section ref={box} className={cardVariants()} aria-labelledby="paused">
      <div className="flex flex-wrap items-baseline gap-x-2">
        <h2 id="paused" tabIndex={-1} className="font-sans text-lg font-semibold">Paused</h2>
        <p className="text-muted-foreground">by you, <When at={paused.at} /></p>
      </div>
      {/* The list from before the pause can still be here. What it leaves out is no news to the owner. */}
      <Wait of={read} what="what starts then">{(pausing) => pausing.newest === paused.number && <Ends project={project} paused={paused} {...pausing} />}</Wait>
      <div className="grid gap-1 text-sm text-muted-foreground empty:hidden">
        {running.length > 0 && <p>Still at work: <InOneLine parts={running.map((worker) => ({ key: oneWorker(worker), is: <Worker of={worker} /> }))} />.</p>}
        {goOn.length > 0 && <p>Goes on all the same: <InOneLine parts={goOn.map(({ id, title }) => ({ key: id, is: <a className="text-primary" href={href(["tasks", id])}><Inert text={title} /></a> }))} />.</p>}
        {questions + others > 0 && <p>{waitsThere({ questions, others })}.</p>}
      </div>
    </section>
  );
}

/** What the owner approved says when. What goes on because of its news needed no approval. */
type Then = Omit<Pausing["goesOn"][number], "generation"> & { at?: string };

/** An account in a sentence. A tap that lets something start there says that it uses the owner's Claude plan. */
function On({ accounts, id }: { accounts: Account[] | undefined; id: string }) {
  const account = accounts?.find((one) => one.id === id);
  const label = account && account.billed !== "nobody" && billing(account);
  return <><Inert text={accountName(accounts, id)} />{label && ` (${label})`}{account?.extraAccess && <> (<Inert text={account.extraAccess} />)</>}</>;
}

/** This many stand there at once. The rest is one tap away, and the button counts them all. */
const AT_ONCE = 5;

function Starts({ list }: { list: Then[] }) {
  const accounts = useAccounts().value;
  return (
    <ul className="pl-4.5">
      {list.map((next) => (
        <li key={next.phaseId}>
          <Inert text={next.name} /> of <a className="text-primary" href={href(["tasks", next.taskId])}><Inert text={next.title} /></a>, on <On accounts={accounts} id={next.accountId} />{next.at !== undefined && <>, approved <When at={next.at} /></>}
          {next.detail !== undefined && <>. <Inert text={next.detail} /></>}
        </li>
      ))}
    </ul>
  );
}

/** What starts right after the tap stands above it, because each of these uses a plan or costs money. */
function Ends({ project, paused, starts, goesOn, sendings = [], actions = [], stoppedRepairs = [] }: { project: Project; paused: Paused } & Pausing) {
  const change = useChange(PLACE);
  // The lists name the accounts, so no tap before those are here.
  const accounts = useAccounts().value;
  const shown = useShown(accounts && { pause: paused.number, starts, goesOn, sendings, actions, stoppedRepairs }, {
    pause: "the pause", ...newStarts, sendings: "what Orchard will try to send", actions: "what can go ahead without you",
    stoppedRepairs: "which repairs need you",
  });
  const agents = atOnce({ starts, goesOn });
  const any = starts.length + goesOn.length + sendings.length + actions.length > 0;
  return (
    <>
      {stoppedRepairs.length > 0 && <>
        <h3 className="font-semibold">Needs you</h3>
        <ul className="pl-4.5">
          {stoppedRepairs.map(({ taskId, title, why }) => (
            <li key={JSON.stringify([taskId, why])}>
              <a className="text-primary" href={href(["tasks", taskId])}><Inert text={title} /></a>{" — "}<Inert text={why} />
            </li>
          ))}
        </ul>
      </>}
      {any && <h3 className="font-semibold">May go on after Resume</h3>}
      <ThatStarts starts={starts} goesOn={goesOn} />
      {sendings.length > 0 && <ul className="pl-4.5">
        {sendings.map(({ shown, taskId, title, repository, branch, onto }) => (
          <li key={shown.id}>
            Orchard may try again to {onto === undefined ? "open a pull request" : `update pull request #${onto}`} for <a className="text-primary" href={href(["tasks", taskId])}><Inert text={title} /></a> from <Inert text={branch} /> in <Inert text={repository} />.
          </li>
        ))}
      </ul>}
      {actions.length > 0 && <ul className="pl-4.5">
        {actions.map(({ id, about, taskId, title, says }) => (
          <li key={JSON.stringify([taskId, id, about])}>
            <a className="text-primary" href={href(["tasks", taskId])}><Inert text={title} /></a>{" — "}<Inert text={says} />
          </li>
        ))}
      </ul>}
      <Act look="go" change={change} shown={shown} onAct={(was) =>
        void change.send<Project, GoOn>(paths.project(project.id) + "/go-on", {
          pause: was.pause, starts: was.starts.map(({ phaseId, approval }) => ({ phaseId, approval })),
        }, { say: `${project.name} resumed`, focus: MORE })}>
        Resume{agents > 0 && ` and start ${count(agents, "agent")}`}
      </Act>
      {agents === 0 && sendings.length === 0 && actions.length === 0 && <p className="text-sm text-muted-foreground">{any ? "No agents start right then. Approved work can start when it’s ready." : "Nothing starts then."}</p>}
    </>
  );
}

type Waits = Pick<Pausing, "starts" | "goesOn">;

/** How many agents start right with the tap. One can stand in both lists, approved and with its news. */
export const atOnce = ({ starts, goesOn }: Waits) => new Set([...starts, ...goesOn].filter(({ detail }) => detail === undefined).map(({ phaseId }) => phaseId)).size;

/** For `useShown`: what stands in the lists of `ThatStarts`. */
export const newStarts = {
  // One that cannot start any more, or not yet, takes nothing from what the owner read. The other way round it does.
  starts: (was: Waits["starts"], now: Waits["starts"]) => (now.some((next) => !was.some((seen) => seen.phaseId === next.phaseId && seen.approval === next.approval && (seen.detail === undefined || next.detail !== undefined)))
    ? "what starts then" : undefined),
  goesOn: (was: Waits["goesOn"], now: Waits["goesOn"]) => (now.some((next) => !was.some((seen) => seen.phaseId === next.phaseId && seen.generation === next.generation && seen.accountId === next.accountId && (seen.detail === undefined || next.detail !== undefined))) ? "what goes on then" : undefined),
};

/** What a tap lets start, above its button. */
export function ThatStarts({ starts, goesOn }: Waits) {
  const now = starts.filter(({ detail }) => detail === undefined);
  const later = starts.filter(({ detail }) => detail !== undefined);
  const more = now.slice(AT_ONCE);
  const [limited, waited] = [goesOn.filter(({ afterLimit }) => afterLimit), goesOn.filter(({ afterLimit }) => !afterLimit)];
  return (
    <>
      {now.length > 0 && (
        <div>
          <p><b>{now.length === 1 ? "One agent starts" : `${now.length} agents start`} as soon as you tap,</b> because you approved that before:</p>
          <Starts list={now.slice(0, AT_ONCE)} />
          {more.length > 0 && <More title={`and ${count(more.length, "more agent")}`}>{() => <Starts list={more} />}</More>}
        </div>
      )}
      {waited.length > 0 && <div><p>What {waited.length === 1 ? "this agent" : "these agents"} waited for has happened, so {waited.length === 1 ? "it goes" : "they go"} on then:</p><Starts list={waited} /></div>}
      {limited.length > 0 && <div><p>{limited.length === 1 ? "This one" : "These"} reached a limit, and you chose how the work goes on then:</p><Starts list={limited} /></div>}
      {later.length > 0 && <div><p>{now.length > 0 ? "Also approved, but not ready to start:" : "Approved, but not ready to start:"}</p><Starts list={later} /></div>}
    </>
  );
}

/** On the page of a task in a paused project: whether the pause counts for it, and the tap that changes that. */
export function PausedTask({ task, project, accounts }: { task: Task; project: Project | undefined; accounts: Account[] | undefined }) {
  if (!project?.paused || task.stage === "dropped") return null;
  const held = isHeld(task, project);
  // Once it goes on, or is held again, this asks something else. A start further down can do that too.
  return <Pace key={held ? "held" : "goes on"} task={task} project={project} paused={project.paused} held={held} accounts={accounts} />;
}

function Pace({ task, project, paused, held, accounts }: { task: Task; project: Project; paused: Paused; held: boolean; accounts: Account[] | undefined }) {
  const change = useChange();
  const box = useRef<HTMLElement>(null);
  useHandsOver(box, AFTER_PACE);
  const goes = task.phaseDetails.flatMap(({ name, goesOn }) => (goesOn?.holds ? [{ name, accountId: goesOn.accountId, stuck: goesOn.stuck !== undefined }] : []));
  const starts = task.startsItself?.holds && task.startsItself.phaseIds.length > 0 ? task.startsItself : undefined;
  const back = task.phaseDetails.filter(({ tries }) => tries?.next?.is === "again").map(({ id, name }) => ({ name, accountId: task.startsItself && agentFor(task.startsItself, id).accountId }));
  const heard = useRead(held ? paths.read.pausing(project.id) : undefined).value?.goesOn.filter(({ taskId }) => taskId === task.id);
  // Before the Host says whether such a phase goes on by itself, nobody can say that nothing starts.
  const waited = task.phaseDetails.some(({ waitsFor }) => waitsFor?.ended !== undefined);
  const waits = task.phases.flatMap(({ id, noRoom }) => {
    const run = task.phaseDetails.find((phase) => phase.id === id)?.run;
    return !held && noRoom !== undefined && run ? [{ phaseId: id, generation: run.generation }] : [];
  });
  const shown = useShown((!held || accounts) && { pause: paused.number, pace: task.pace, goes: held && goes, back: held && back, heard, waits }, {
    waits: "what waits for room on the disk",
    heard: (was, now) => (was && now && now.some(({ phaseId }) => !was.some((one) => one.phaseId === phaseId)) ? "what goes on then" : undefined),
    pause: "the pause", pace: "what you said about this task while its project is paused", goes: "what goes on after your answer", back: "what goes back by itself",
  });
  return (
    <section ref={box} className={cardVariants()} aria-labelledby="task-paused">
      <h2 id="task-paused" tabIndex={-1} className="text-lg font-semibold">{held ? <><ProjectName of={project} /> is paused</> : "This task goes on"}</h2>
      {held
        ? <p>Paused by you, <When at={paused.at} />. Nothing of this task starts by itself. You can resume this one while the others stay paused.
            {goes.map(({ name, accountId, stuck }) => <Fragment key={name}> <Inert text={name} /> then goes on with <On accounts={accounts} id={accountId} />{stuck && ", once it can"}.</Fragment>)}
            {starts && <> What you approved to start by itself then starts with <On accounts={accounts} id={agentFor(starts, starts.phaseIds[0]).accountId} /> once it is ready.</>}
            {heard?.map(({ phaseId, name, accountId, afterLimit, detail }) => <Fragment key={phaseId}> {afterLimit ? <><Inert text={name} /> reached a limit, and</> : <>What <Inert text={name} /> waited for has happened, so</>} it then goes on with <On accounts={accounts} id={accountId} />{detail !== undefined && ", once it can"}.</Fragment>)}
            {back.map(({ name, accountId }) => <Fragment key={name}> <Inert text={name} /> then goes back by itself for another try{accountId !== undefined && <> with <On accounts={accounts} id={accountId} /></>}.</Fragment>)}
            {!goes.length && !starts && !back.length && !waited && heard?.length === 0 && " That tap starts nothing."}</p>
        : <p><ProjectName of={project} /> is paused, but not for this task. You resumed it, or you started something in it.</p>}
      <Act change={change} shown={shown} onAct={({ pause, pace, waits }) =>
        void change.send<Task, InPause>(paths.task(task.id) + (held ? "/go-on" : "/hold"), { pause, pace, ...(waits.length > 0 && { waits }) }, {
          say: held ? "This task resumed" : "This task is held again", shows: paths.read.task(task.id), focus: "task-paused",
        })}>{held ? "Resume this task" : "Hold it again"}</Act>
      {!held && <p className="text-muted-foreground">Holding it stops nothing that runs. Nothing else of it starts by itself then.{waits.length > 0 && " What waits for room on the disk did not begin, so it ends."}</p>}
    </section>
  );
}

/** Under "Needs you": what waits in paused projects, in one quiet line for each. */
export function PausedThere({ projects, only }: { projects: Project[] | undefined; only: string | undefined }) {
  const all = useRead(paths.read.inbox).value?.paused.filter(({ projectId }) => only === undefined || projectId === only) ?? [];
  return all.length > 0 && (
    <ul aria-label="Paused projects" className="list-none text-muted-foreground">
      {all.map((there) => {
        const project = projects?.find(({ id }) => id === there.projectId);
        return (
          <li key={there.projectId}>
            <a className="py-1 text-primary touch:py-3" href={href(["projects", there.projectId])}>{project ? <ProjectName of={project} /> : "A project"}</a> is paused. {waitsThere(there)} there.
          </li>
        );
      })}
    </ul>
  );
}
