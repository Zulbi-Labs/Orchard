import { useState, useEffect, useId, useRef, type ReactNode } from "react";
import { cn } from "cn";
import { together, type Loaded } from "../api/host.ts";
import * as paths from "../api/paths.ts";
import type { WorkflowCopy as Copy, SaveWorkflow, Bundles, Pack, Project, WhoAccepts, Workflow, WorkflowUse } from "../api/types.ts";
import { ArrowDown, ArrowLeft, ArrowRight } from "../components/icons.tsx";
import { PanelLink, PanelTitle, useRoomForPanel } from "../frame/SidePanel.tsx";
import { whatScrolls } from "../talk/follow.ts";
import { plain } from "../text/inert.ts";
import { Doc, Inert, Said } from "../text/Text.tsx";
import { acceptsPanel, agentOf, designsIn, flowPanel, goesAgainFor, isOfPullRequest, readFlowPanel, stepsOfFlow, type FlowPart, type FlowPhase, type FlowStep } from "../ui/flow.ts";
import { toSettings } from "../ui/groups.ts";
import { Act, Place, Facts, Missing, More, Title, Wait, WaitPage } from "../ui/parts.tsx";
import { phasesOfFlow } from "../ui/phases.ts";
import { ProjectName } from "../ui/project.tsx";
import { go, cameBack, closeThis, href, openPanel, opensElsewhere, usePlace, withPanel } from "../ui/route.ts";
import { useChange, useRead, useReads } from "../ui/use.ts";
import { count, list, NEW_AGENT, quoted, suggestionWords } from "../ui/words.ts";
import { acceptWords, isForLead, stateOf } from "./acceptDraft.ts";
import { Folder, Off, SkillText, Source, wordsOf } from "./Packs.tsx";
import { Button } from "../components/button.tsx";
import { Choices, Choice } from "../components/choice.tsx";
import { useShown } from "../ui/shown.ts";
import { Changes } from "./Accepts.tsx";
import { WorkflowCopy } from "./WorkflowCopy.tsx";
import { BUILD, copyFor, withCopies } from "./workflowDraft.ts";
import { MOST } from "./Tries.tsx";

const QUIET = "text-sm text-muted-foreground";
const HEAD = "font-sans text-lg font-semibold tracking-normal";
const LINK = "inline-flex min-h-8 items-center text-primary touch:min-h-touch";
const briefYes = (flow: Workflow) => (designsIn(flow) ? "Send the brief" : "Approve the brief");
const ALL = href(["packs"]);

interface Known {
  flow: Workflow;
  pack: Pack;
  /** Whose words it is made of. Absent if they are Orchard's own. */
  words: string | undefined;
}

function known(id: string, packs: Pack[], bundles: Bundles): Known | undefined {
  const pack = packs.find(({ workflows }) => workflows.some((flow) => flow.id === id));
  return pack && { flow: pack.workflows.find((flow) => flow.id === id)!, pack, words: wordsOf(pack, bundles) };
}

const usePacks = () => together({ copies: useRead(paths.read.workflowCopies), packs: useRead(paths.read.packs), bundles: useRead(paths.read.bundles) });

/** Without a frame a stranger's name for something stands in quotes, or it could pass for a sentence of Orchard's. */
const named = (words: string | undefined, name: string) => (words === undefined ? name : quoted(name));

/** What a stranger wrote stands in a frame that names them. */
const Framed = ({ by, children }: { by: string | undefined; children: ReactNode }) =>
  (by === undefined ? <div className="grid grid-cols-[minmax(0,1fr)] gap-4">{children}</div> : <Said by={by}><div className="grid grid-cols-[minmax(0,1fr)] gap-4">{children}</div></Said>);

/** One workflow: what a task of it goes through, from the left to the right. */
export function WorkflowPage({ id }: { id: string }) {
  const scope = usePlace().query.get("scope") ?? "all";
  return (
    <WaitPage of={usePacks()} name="workflow">
      {({ packs, bundles, copies }) => {
        const one = known(id, packs, bundles);
        const copy = id === BUILD ? copyFor(copies, scope) : undefined;
        if (copy && (!one || copy.blocked || copy.target !== one.flow.fingerprint)) return <Unavailable copy={copy} copies={copies} scope={scope} />;
        return one ? <FlowDetail key={scope} {...one} copies={copies} copy={copy} scope={scope} bundles={bundles} /> : (
          <Missing title="This workflow does not exist" why="No pack has it any more. A task that began with it keeps it.">
            <p><a href={ALL}>All workflows</a></p>
          </Missing>
        );
      }}
    </WaitPage>
  );
}

function sharedScope(projects: Project[], copies: Copy[]) {
  const own = new Set(copies.map((one) => one.scope));
  const names = projects.filter(({ id }) => own.has(id)).map(({ name }) => name);
  return names.length ? `All projects except ${list(names)}` : "All projects";
}

function Scope({ projects, scope, copies }: { projects: Project[]; scope: string; copies: Copy[] }) {
  const place = usePlace();
  const choose = (id?: string) => go(href(place.path, { scope: id }));
  return (
    <fieldset><legend className={HEAD}>Use for</legend>
      <Choices className="max-w-96">
        <Choice group="scope" title={<Inert text={sharedScope(projects, copies)} />} checked={scope === "all"} onChoose={() => choose()} />
        {projects.map((one) => <Choice key={one.id} group="scope" title={<><ProjectName of={one} />{copies.some((copy) => copy.scope === one.id) && " · Own copy"}</>} checked={scope === one.id} onChoose={() => choose(one.id)} />)}
      </Choices>
    </fieldset>
  );
}

function Unavailable({ copy, scope, copies }: { copy: Copy; scope: string; copies: Copy[] }) {
  const projects = useRead(paths.read.projects);
  return <section className="grid gap-4 p-4">
    <a href={ALL}>All workflows</a><Title name={copy.flow.name}><Inert text={copy.flow.name} /></Title>
    <Wait of={projects} what="projects">{(all) => <Scope projects={all} scope={scope} copies={copies} />}</Wait>
    <p>Version {copy.revision} · <Inert text={copy.blocked ?? "The supplied workflow changed. Reload to compare it again."} /></p>
    {copy.flow.phases.map((step) => <div key={step.name}><h2 className={HEAD}><Inert text={step.name} /></h2><p><Inert text={step.purpose} /></p><p>Done when · <Inert text={step.proof} /></p></div>)}
  </section>;
}

function FlowDetail({ flow: supplied, pack, bundles, words, copy, copies, scope }: Known & { bundles: Bundles; copies: Copy[]; copy: Copy | undefined; scope: string }) {
  const flow = copy?.flow ?? supplied;
  const who = useWhoAccepts(flow, scope);
  const [editing, edit] = useState(false);
  return (
    <div className="mx-auto grid w-full max-w-[calc(var(--col-table)+2*var(--gutter))] grid-cols-[minmax(0,1fr)] content-start gap-7 px-(--gutter) pt-4 pb-16 font-sans text-base sm:pt-7">
      <header className="grid grid-cols-[minmax(0,1fr)] gap-1">
        <a href={ALL} className="inline-flex min-h-8 w-fit items-center gap-1 text-sm font-medium text-muted-foreground no-underline hover:text-foreground touch:min-h-touch"><ArrowLeft className="size-4" />All workflows</a>
        <Title name={plain(flow.name)} className="font-sans text-xl font-bold tracking-tight"><Inert text={flow.name} /></Title>
        <p className={QUIET}><Source {...{ pack, bundles }} /> · Version <Inert text={flow.version} /></p>
        <Uses id={flow.id} />
      </header>
      <Framed by={words}>
        <p className="max-w-(--col-reading)"><Inert text={flow.description} /></p>
      </Framed>
      {flow.id === BUILD && <Wait of={who.projects} what="projects">{(projects) => {
        const project = projects.find((one) => one.id === scope);
        const shared = sharedScope(projects, copies);
        return <section className="grid grid-cols-[minmax(0,1fr)] gap-3">
          <Scope projects={projects} scope={scope} copies={copies} />
          <p>{copy ? <><Inert text={copy.scope === "all" ? shared : "Project copy"} /> · Version {copy.revision}</> : "Supplied version"} · Approved tasks keep their workflow.</p>
          {scope !== "all" && !project ? <p>Choose an available project.</p> : editing ?
            <WorkflowCopy {...{ flow, project, copy, shared }} close={() => edit(false)} /> :
            <div><Button onClick={() => edit(true)}>Edit a copy</Button></div>}
          {copy && copy.target && copy.target === supplied.fingerprint && !editing && (scope === "all" || project) && (
            <More key={flow.fingerprint + copy.target} title={copy.source === copy.target ? "Compare with the supplied version" : "Compare with the new supplied version"}>
              {() => <Restore copy={copy} scope={scope} compared={copy.target!} applies={project?.name ?? shared} />}
            </More>
          )}
        </section>;
      }}</Wait>}
      {!editing && <Lanes {...{ flow, pack, words, who }} />}
      <WhoAcceptsIt {...{ flow, words, who }} />
      {flow.id !== BUILD && <HowToChange pack={pack} />}
    </div>
  );
}

function Restore({ copy, scope, compared, applies }: { copy: Copy; scope: string; compared: string; applies: string }) {
  const restore = useChange();
  const shown = useShown({ scope, applies, base: copy.flow.fingerprint, compared, restore: compared }, {
    scope: "the project", applies: "which projects use it", base: "the workflow", compared: "the supplied version", restore: "the supplied version",
  });
  return <div className="grid gap-3">
    <Changes all={copy.changes} />
    <p><Inert text={applies} /> · Restoring saves another version. Choose who accepts again for new tasks.</p>
    <Place id={restore.place} />
    <Act change={restore} shown={shown} onAct={({ scope, applies: _, ...body }) => void restore.send<Copy[], SaveWorkflow>(paths.saveWorkflow(scope), body, {
      shows: paths.read.workflowCopies, say: "Supplied version restored for future tasks.",
    })}>Restore supplied version</Act>
  </div>;
}

/** Says nothing until the Host counted them. */
function Uses({ id }: { id: string }) {
  const { value } = useRead(paths.read.workflowUses);
  if (!value) return null;
  return <p>{id === BUILD && "All projects and versions · "}{usesSay(value.find(({ workflow }) => workflow === id))}</p>;
}

export function usesSay(use: WorkflowUse | undefined): string {
  if (!use) return "No open task uses it.";
  const { tasks, earlier } = use;
  const all = `${count(tasks, "open task")} ${tasks === 1 ? "uses" : "use"} it`;
  if (earlier === 0) return `${all}.`;
  return `${all}. ${earlier === tasks ? (tasks === 1 ? "It keeps" : "They keep") : `${earlier} of them ${earlier === 1 ? "keeps" : "keep"}`} an earlier text of it.`;
}

/** So many lanes stand side by side once there is room for them. More of them wrap, or no words would fit. */
const ABREAST: Record<number, [lanes: string, arrow: string]> = {
  1: ["", ""],
  2: ["@xl:grid-cols-[minmax(0,1fr)_minmax(0,2fr)]", "@xl:top-3 @xl:-left-5 @xl:translate-x-0 @xl:rotate-0"],
  3: ["@min-[40rem]:grid-cols-3", "@min-[40rem]:top-3 @min-[40rem]:-left-5 @min-[40rem]:translate-x-0 @min-[40rem]:rotate-0"],
  4: ["@4xl:grid-cols-4", "@4xl:top-3 @4xl:-left-5 @4xl:translate-x-0 @4xl:rotate-0"],
};

interface Shown extends Known {
  who: Who;
}

function Lanes({ flow, pack, words, who }: Shown) {
  const phases = phasesOfFlow(flow);
  const design = !isOfPullRequest(flow);
  const [lanes, arrow] = ABREAST[phases.length + Number(design)] ?? ABREAST[3]!;
  const lane = { flow, pack, words, who, arrow };
  return (
    <div className="@container grid grid-cols-[minmax(0,1fr)] gap-3">
      <Lost flow={flow} />
      <ol aria-label={`Phases of ${plain(flow.name)}`} className={cn("grid list-none grid-cols-[minmax(0,1fr)] items-start gap-6", lanes)}>
        {design && (
          <Lane {...lane} first off={false} head={<h2 className="flex min-h-8 items-center px-1 text-base font-semibold touch:min-h-touch">Brief</h2>}>
            <ol aria-label="Steps of Brief" className="grid list-none grid-cols-[minmax(0,1fr)] gap-2">
              <li>
                <Tap flow={flow} part={{ is: "design" }} className={CARD}><b className="font-semibold">{briefYes(flow)}</b><span className={SMALL}>You</span></Tap>
                <Below {...lane} part={{ is: "design" }} name={briefYes(flow)} />
              </li>
            </ol>
          </Lane>
        )}
        {phases.map((phase, i) => <PhaseLane key={i} {...lane} phase={phase} first={!design && i === 0} />)}
      </ol>
    </div>
  );
}

const CARD = "grid gap-0.5 rounded-md border border-border bg-background px-3 py-2.5";
const SMALL = "text-xs text-muted-foreground";

function Lane({ first, off, arrow, head, children }: { first: boolean; off: boolean; arrow: string; head: ReactNode; children: ReactNode }) {
  return (
    <li className={cn("relative grid min-w-0 grid-cols-[minmax(0,1fr)] content-start gap-2 rounded-lg border bg-muted p-2.5", off ? "border-dashed border-input" : "border-border")}>
      {!first && <ArrowRight className={cn("absolute -top-5 left-1/2 size-4 -translate-x-1/2 rotate-90 text-muted-foreground", arrow)} />}
      {head}
      {children}
    </li>
  );
}

function PhaseLane({ flow, pack, words, who, arrow, phase, first }: Shown & { arrow: string; phase: FlowPhase; first: boolean }) {
  const part: FlowPart = { is: "phase", name: phase.word };
  return (
    <Lane first={first} off={phase.off !== undefined} arrow={arrow} head={
      <div>
        <h2 className="text-base">
          <Tap flow={flow} part={part} className="flex min-h-8 items-center justify-between gap-2 rounded-md px-1 aria-expanded:bg-accent touch:min-h-touch">
            <span className="min-w-0 font-semibold"><Inert text={named(words, phase.word)} /></span>{phase.off && <span className={cn(SMALL, "shrink-0 font-normal")}>Optional</span>}
          </Tap>
        </h2>
        <Below {...{ flow, pack, words, part }} name={plain(phase.word)} />
      </div>
    }>
      <ol aria-label={`Steps of ${plain(phase.word)}`} className="grid list-none grid-cols-[minmax(0,1fr)] gap-2">
        {phase.steps.map((one) => <StepCard key={one.step.name} {...{ flow, pack, words, who, phase, one }} />)}
      </ol>
    </Lane>
  );
}

/** Who does a step, seen from the one right before it. */
function agentWords(phase: FlowPhase, one: FlowStep, words: string | undefined): string {
  const { from, maybe } = agentOf(phase, one);
  if (maybe) return `${NEW_AGENT}, or that of ${maybe.map(({ step }) => named(words, step.name)).join(" or ")}`;
  if (!from) return NEW_AGENT;
  // After a step with an agent of its own, "same" would name the wrong one.
  return from === phase.steps[phase.steps.indexOf(one) - 1] ? "Same agent" : `Agent of ${named(words, from.step.name)}`;
}

/** Orchard makes every step of its own review of a pull request one, which its pack does not say. */
const isReview = (flow: Workflow, { step }: FlowStep) => step.review || isOfPullRequest(flow);

const isLastDesigning = (flow: Workflow, { step }: FlowStep) => step.name === flow.phases.findLast(({ designs }) => designs)?.name;

function StepCard({ flow, pack, words, who, phase, one }: Shown & { phase: FlowPhase; one: FlowStep }) {
  const { step, off } = one;
  const part: FlowPart = { is: "step", name: step.name };
  const about = [off && "Optional", agentWords(phase, one, words), isReview(flow, one) && "Independent review", step.readOnly ? "Reads only" : "May change files"].filter(Boolean).join(" · ");
  return (
    <li className="min-w-0">
      <Tap flow={flow} part={part} className={cn(CARD, off && "border-dashed border-input")}>
        <span className="font-semibold"><Inert text={named(words, step.name)} /></span>
        <span className={SMALL}><Inert text={about} /></span>
      </Tap>
      <Below {...{ flow, pack, words, part }} name={plain(step.name)} />
      <p className={cn(SMALL, "flex items-center gap-1.5 pt-2 pl-3")}><ArrowDown className="size-3.5 shrink-0" />{step.designs ? isLastDesigning(flow, one) ? "Then you approve the design" : "Then the next step begins" : <>Then it waits for {whoseYes(who, step.name)}</>}</p>
    </li>
  );
}

/**
 * Opens its part beside the page. Where there is no room for that, the page unfolds it right below. What was tapped stays
 * under the finger, although another part above it may close, or the lanes may find less room.
 */
function Tap({ flow, part, className, children }: { flow: Workflow; part: FlowPart; className: string; children: ReactNode }) {
  const room = useRoomForPanel();
  const { hash, query } = usePlace();
  const at = flowPanel(flow.id, part);
  const open = query.get("panel") === at;
  const [card, arrives] = [useRef<HTMLAnchorElement>(null), useRef(open && !room && !cameBack())];
  // Whoever comes to a part that is open already, as from its tab, would otherwise see only the top of the page.
  useEffect(() => { if (arrives.current) card.current!.scrollIntoView(); }, []);
  return (
    <a ref={card} href={withPanel(hash, open && !room ? undefined : at)} {...(room ? { "aria-current": open || undefined } : { "aria-expanded": open })}
      className={cn("scroll-mt-16 text-foreground no-underline hover:bg-hover aria-expanded:border-primary aria-[current=true]:border-primary aria-[current=true]:bg-accent", className)}
      onClick={(event) => {
        if (opensElsewhere(event)) return;
        event.preventDefault();
        if (open && !room) return closeThis(at, true);
        const own = event.currentTarget;
        const { top } = own.getBoundingClientRect();
        openPanel(at);
        requestAnimationFrame(() => whatScrolls(own).scrollBy(0, own.getBoundingClientRect().top - top));
      }}>{children}</a>
  );
}

function Below({ part, name, ...one }: Known & { part: FlowPart; name: string }) {
  const { query } = usePlace();
  const { value: copies } = useRead(paths.read.workflowCopies);
  if (useRoomForPanel() || query.get("panel") !== flowPanel(one.flow.id, part)) return null;
  return (
    <section aria-label={name} className="mt-1.5 grid grid-cols-[minmax(0,1fr)] gap-4 rounded-md border border-border bg-background p-3">
      <PartBody {...one} part={part} kept={one.flow.id === BUILD && copies ? copyFor(copies, query.get("scope") ?? "all") : undefined} />
    </section>
  );
}

/** Where there is no room for a panel, nobody else says that an address names something that is not there. */
function Lost({ flow }: { flow: Workflow }) {
  const { query } = usePlace();
  const at = readFlowPanel(query.get("panel")?.replace(/^flow\./, "") ?? "");
  const lost = !useRoomForPanel() && at?.id === flow.id && nameOf(flow, at.part) === undefined;
  return lost ? <p className="note">{GONE}</p> : null;
}

const GONE = "This workflow has no such part any more.";

/** What a part is called. Absent if the workflow does not have it. */
function nameOf(flow: Workflow, part: FlowPart): string | undefined {
  if (part.is === "design") return isOfPullRequest(flow) ? undefined : briefYes(flow);
  if (part.is === "phase") return phasesOfFlow(flow).find(({ word }) => word === part.name)?.word;
  return flow.phases.find(({ name }) => name === part.name)?.name;
}

/** One part of a workflow beside its page. */
export function FlowPanel({ of }: { of: string }) {
  const at = readFlowPanel(of);
  const scope = usePlace().query.get("scope") ?? "all";
  return (
    <Wait of={usePacks()} what="the workflow">
      {({ packs, bundles, copies }) => {
        const one = at && known(at.id, withCopies(packs, copies, scope), bundles);
        const kept = at?.id === BUILD ? copyFor(copies, scope) : undefined;
        const name = one && nameOf(one.flow, at.part);
        if (!one || name === undefined) return <><PanelTitle name="Workflow">Workflow</PanelTitle><p className="p-4 text-muted-foreground">{GONE}</p></>;
        return <>
          <PanelTitle name={plain(name)}><Inert text={name} /></PanelTitle>
          <div className="grid grid-cols-[minmax(0,1fr)] gap-5 px-4 py-4"><PartBody {...one} part={at.part} kept={kept} /></div>
        </>;
      }}
    </Wait>
  );
}

function PartBody({ flow, pack, words, part, kept }: Known & { part: FlowPart; kept: Copy | undefined }) {
  if (part.is === "design") return <BriefBody flow={flow} words={words} />;
  if (part.is === "phase") {
    const phase = phasesOfFlow(flow).find(({ word }) => word === part.name);
    return phase && <PhaseBody phase={phase} words={words} />;
  }
  const found = stepsOfFlow(flow).find(({ one }) => one.step.name === part.name);
  return found && <StepBody {...found} {...{ flow, pack, words, kept }} />;
}

function Has({ name, children }: { name: string; children: ReactNode }) {
  const id = useId();
  return <section aria-labelledby={id} className="grid grid-cols-[minmax(0,1fr)] gap-1"><h3 id={id} className="text-sm font-semibold text-muted-foreground">{name}</h3>{children}</section>;
}

function BriefBody({ flow, words }: { flow: Workflow; words: string | undefined }) {
  return <>
    {designsIn(flow)
      ? <p>No step begins before you send the brief, or accept the Lead’s list that it is on. Both show the whole workflow, the account and the model first. Nothing is built before you approve the design.</p>
      : <p>No step begins before you approve the brief. That is also where you choose the account and the model, and how often Orchard may try again by itself.</p>}
    <Framed by={words}><Has name="A new brief starts from this text"><Doc text={flow.briefTemplate ?? flow.designTemplate} top={4} /></Has></Framed>
  </>;
}

function PhaseBody({ phase, words }: { phase: FlowPhase; words: string | undefined }) {
  const { word, off, steps } = phase;
  const agents = steps.filter(({ begins }) => begins).length;
  return <>
    {off && <Off of={off} />}
    <p>{steps.length === 1 ? "It has one step, and a new agent does it." : `Its ${steps.length} steps follow each other. ${agents === 1 ? "One agent does all of them." : agents === steps.length ? "Each has an agent of its own." : `${agents} agents share them.`}`} {steps.some(({ step }) => step.designs) ? "Nothing is built before you approve the design." : "The result of each step needs a yes before the next one begins."}</p>
    <ol aria-label={`What ${plain(word)} does`} className="grid list-decimal gap-1 pl-5">
      {steps.map((one) => <li key={one.step.name}><Inert text={named(words, one.step.name)} /> <span className={QUIET}><Inert text={[one.off && "Optional", agentWords(phase, one, words)].filter(Boolean).join(" · ")} /></span></li>)}
    </ol>
  </>;
}

const WHEN = {
  check: "If a check fails, or its agent ends without a result, Orchard sends it back by itself.",
  check_unless_later: "If its agent ends without a result, Orchard sends it back by itself. A failed check does that too, unless you switch on a later step that changes files.",
  end: "Orchard sends it back by itself only if its agent ends without a result.",
};
const HOW_OFTEN = `You choose how often, up to ${MOST} times for all steps together.`;

function StepBody({ flow, pack, words, phase, one, kept }: Known & { phase: FlowPhase; one: FlowStep; kept: Copy | undefined }) {
  const { step, off } = one;
  const { from, maybe } = agentOf(phase, one);
  const again = goesAgainFor(flow, step.name);
  return <>
    {off && <Off of={off} />}
    {phase.off && <p className={QUIET}>Its phase <Inert text={named(words, phase.word)} /> is off until you switch it on for a task.{off && " This step needs both."}</p>}
    <Framed by={words}>
      <Has name="What it asks of the agent"><p><Inert text={step.purpose} /></p></Has>
      {step.actions && <Has name="Actions">{step.actions.map((row) => <p key={row.action}>{row.title} · {row.workflow}</p>)}</Has>}
      <Has name="Done when"><p><Inert text={step.proof} /></p></Has>
      {step.designs && !step.review && <Has name="A new design starts from this text"><Doc text={flow.designTemplate} top={4} /></Has>}
      {step.skills.length > 0 && (
        <Has name="Skills it gets">
          {step.skills.map((name) => {
            const old = kept?.changes.find(({ place }) => place[0] === "skills" && place[1] === name && place[2] === "text")?.was;
            if (old) return <More key={name} title={<Inert text={name} />}>{() => <Doc text={old} top={4} />}</More>;
            return pack.skills.some((skill) => skill.name === name)
              ? <More key={name} title={<Inert text={name} />}>{() => <SkillText pack={pack.name} name={name} />}</More> : <p key={name}><Inert text={name} /></p>;
          })}
        </Has>
      )}
    </Framed>
    <Facts rows={[
      ["Agent", from ? <>The agent of <Inert text={named(words, from.step.name)} /> goes on.</>
        : maybe ? <>A new agent begins here. If you switch on <Inert text={maybe.map(({ step }) => named(words, step.name)).join(" or ")} />, that agent goes on.</> : "A new agent begins here."],
      ["Files", step.readOnly ? "It only reads and changes none." : "It may change them, on a branch of its own."],
      ...(isReview(flow, one) ? [["Review", "It reviews what others made, and ends with a word: clear, or what it found."] satisfies [string, string]] : []),
      ["Model", "You choose it for each task. A workflow cannot name one yet."],
      ["Tries", again === "never" ? "Orchard does not send it back by itself." : `${WHEN[again]} ${HOW_OFTEN}`],
      ["Its result", isOfPullRequest(flow) ? "It always comes to you." : step.designs ? isLastDesigning(flow, one) ? "You approve the design, and the Lead never does." : "It is done once its agent hands it in. You decide about the design, and the Lead never does." : "It waits for you, unless you let the Lead of a project accept it."],
      ...(step.accept ? [["Suggestion", `The workflow suggests: ${suggestionWords(step.accept)} That counts only if you choose it.`] satisfies [string, string]] : []),
    ]} />
  </>;
}

function Section({ name, children }: { name: string; children: ReactNode }) {
  const id = useId();
  return <section aria-labelledby={id} className="grid max-w-(--col-reading) grid-cols-[minmax(0,1fr)] gap-2.5"><h2 id={id} className={HEAD}>{name}</h2>{children}</section>;
}

interface Who {
  projects: Loaded<Project[]>;
  all: Loaded<WhoAccepts>[];
  /** The steps whose result a Lead accepts in some project. Absent until that is known of all of them. */
  byLead: Set<string> | undefined;
}

function useWhoAccepts(flow: Workflow, scope: string): Who {
  const own = isOfPullRequest(flow);
  const projects = useRead(paths.read.projects);
  const all = useReads(own ? [] : (projects.value ?? []).map(({ id }) => paths.read.accepts(id)));
  const each = projects.value?.map(({ lead, id }, i) => {
    if (flow.id === BUILD && scope !== "all" && scope !== id) return [];
    const accepts = all[i]?.value;
    const setting = accepts?.settings.find(({ workflow, fingerprint }) => workflow === flow.id && (workflow !== BUILD || fingerprint === flow.fingerprint));
    return accepts && (setting && !accepts.onlyByTap && stateOf(setting, lead) === "counts" ? setting.phases.filter(isForLead).map(({ phase }) => phase) : []);
  });
  const byLead = own ? [] : each?.every((one) => one !== undefined) ? each.flat() : undefined;
  return { projects, all, byLead: byLead && new Set(byLead) };
}

const whoseYes = ({ byLead }: Who, step: string) => (!byLead ? "a yes" : byLead.has(step) ? "you or a Lead" : "you");

function WhoAcceptsIt({ flow, words, who: { projects, all } }: Omit<Shown, "pack">) {
  return (
    <Section name="Who accepts results">
      {isOfPullRequest(flow) ? <p>You accept every result, because whoever wrote the pull request can steer what an agent says about it.</p> : (
        <Wait of={projects} what="projects">
          {(projects) => projects.length === 0 ? <p className={QUIET}>No projects yet.</p> : (
            <ul className="list-none divide-y divide-border overflow-hidden rounded-lg border border-border bg-background">
              {projects.map((project, i) => (
                <li key={project.id} className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1 px-4 py-3">
                  <div className="grid min-w-0 flex-1 basis-60 gap-0.5">
                    <p className="font-semibold"><ProjectName of={project} /></p>
                    <Wait of={all[i] ?? {}} what="who accepts">{(accepts) => <p className={QUIET}><InProject {...{ project, accepts, flow, words }} /></p>}</Wait>
                  </div>
                  {project.lead
                    ? <PanelLink panel={acceptsPanel(project.id, flow.id)} aria-label={`Change who accepts results in ${plain(project.name)}`} className={LINK}>Change</PanelLink>
                    : <a href={toSettings(project.id, "lead")} aria-label={`Choose a Lead for ${plain(project.name)}`} className={LINK}>Choose a Lead</a>}
                </li>
              ))}
            </ul>
          )}
        </Wait>
      )}
    </Section>
  );
}

function InProject({ project, accepts, flow, words }: Omit<Known, "pack"> & { project: Project; accepts: WhoAccepts }) {
  const setting = accepts.settings.find(({ workflow }) => workflow === flow.id);
  const state = stateOf(setting, project.lead);
  if (!project.lead) return "You accept every result, because it has no Lead.";
  if (state === "changed") return "The workflow has changed since you chose, so you accept every result of new tasks. Look at it and choose again.";
  if (state !== "counts") return acceptWords([]);
  return <><Inert text={acceptWords(setting!.phases, (name) => named(words, name))} />{accepts.onlyByTap && " But its Lead does not start by itself now, so every result comes to you."}</>;
}

function HowToChange({ pack }: { pack: Pack }) {
  return (
    <Section name="Change this workflow">
      <p>{pack.from === "orchard" ? "It comes with Orchard, and you cannot change its steps, models or what an agent may do here yet."
        : <>You cannot change its steps here yet. They are files in <Folder path={pack.folder} />, and Orchard reads them again each time.</>}</p>
      <p className={QUIET}>A task keeps the text that it began with. If the text changes, new tasks get the new one, and what you let a Lead accept needs your yes again.</p>
    </Section>
  );
}
