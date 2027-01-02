import { TaskActions } from "./TaskActions.tsx";
import { decisions } from "../ui/changes.ts";
import { useId, useMemo, useRef, useState, type ReactNode } from "react";
import { together } from "../api/host.ts";
import * as paths from "../api/paths.ts";
import type { AcceptProposal, Account, Agent, ChosenOptional, DeclineProposal, Id, InitiativeSummary, ListWaits, Project, Proposal, ProposalDraft, ProposalLine } from "../api/types.ts";
import { cn } from "cn";
import { Button } from "../components/button.tsx";
import { cardVariants } from "../components/card.tsx";
import { Ways } from "../frame/Bar.tsx";
import { Sign } from "../frame/Glyph.tsx";
import { useLines } from "../frame/lines.ts";
import { useWork } from "../frame/Sidebar.tsx";
import { PanelLink, useLeadOpen } from "../frame/SidePanel.tsx";
import { useBegunIn } from "./ToLead.tsx";
import { useWritten } from "../talk/Composer.tsx";
import { Doc, Inert, Said } from "../text/Text.tsx";
import { Act, Facts, Missing, More, Quote, Summary, Title, WaitPage, When } from "../ui/parts.tsx";
import { closest, compare, condense } from "../ui/lines.ts";
import { agentFor, type StepAhead } from "../ui/phases.ts";
import { chosenOf, isOn, missingReviewer, reviewRuns, type Switched } from "../ui/optional.ts";
import { href } from "../ui/route.ts";
import { same, useShown } from "../ui/shown.ts";
import { focusOn, useChange, useDraft, useHandsOver, useRead } from "../ui/use.ts";
import { accountName, count, every, lastToChange, list as both, stillTemplate } from "../ui/words.ts";
import { WithChips } from "./Chip.tsx";
import { AgentWords, BeforeStart, MayGo, NextAgent, NotListed } from "./AgentLine.tsx";
import { WAIT_FOR_NAME, sentAsks, type Takes, takesChanged, useAllTakes } from "./Asks.tsx";
import { useUsualIn, whyNotItself } from "./ByItself.tsx";
import { accountsChanged, BRANCHES_CHANGED, chosenAccount, pauseChanged, pauseFor, suggestedChanged, terms } from "./facts.ts";
import { Compared } from "./DesignView.tsx";
import { around, DependsView, type Suggestion } from "./Depends.tsx";
import { FromThread } from "./HandOver.tsx";
import { TO_LEAD } from "./about.ts";
import { useAccounts } from "./Limit.tsx";
import { changedSteps, StepAgents, usePlans, type PickedStep } from "./StepAgents.tsx";
import { ModelPicker } from "./ModelPicker.tsx";
import { draftsChanged, OpensDraft, useDrafts, yesTo } from "./OpensDraft.tsx";
import { PaidBy } from "./Paid.tsx";
import { Switches } from "./Optional.tsx";
import { Level } from "./Priority.tsx";
import { CommandLine } from "./ProjectSettings.tsx";
import { ownPriority } from "./quick.ts";
import { askingAbout, type Chosen, chosenIn, leftOut } from "./suggested.ts";
import { HowOften, MOST as MOST_TRIES } from "./Tries.tsx";
import { WholeWay, type Doer } from "./WholeWay.tsx";
import { CHECKS_ACCEPT, ChecksAccept, RequestChecks } from "./ChecksAccept.tsx";
import { eachShown, needOf } from "./WorkView.tsx";

/** Where one of the Lead's lists stands. Each message of the owner has its own. */
export const listAt = ({ projectId, message }: ListWaits) => href(["projects", projectId, "proposal"], { message });

/** The way to each of a Lead's lists that wait, from where one reads what the Lead writes. */
export function ListsWait({ project }: { project: Id }) {
  const waits = useRead(paths.read.inbox).value?.proposals.filter((one) => one.projectId === project) ?? [];
  const lists = useRead(waits.length ? paths.read.proposals(project) : undefined).value;
  return waits.map((one) => {
    const words = lists?.find(({ message }) => message !== undefined && message.n === one.message)?.message?.text;
    return <p key={one.message ?? 0} className="line-clamp-2"><a className="text-primary" href={listAt(one)}>Read its list of new tasks and decide</a>{words !== undefined && <>. For <Quote text={words} /></>}</p>;
  });
}

const Titles = ({ of }: { of: ProposalLine[] }) => <Inert text={both(of.map(({ title }) => `“${title}”`))} />;

/**
 * A list of tasks that a project's Lead proposes. Until the owner accepts all of it, none of them exists. Without a `message` it
 * is the one that waits the longest. The page stays with it once it is decided, and does not go on to the next one by itself.
 */
export function ProposalPage({ id, message }: { id: Id; message: number | undefined }) {
  const [first, hold] = useState<{ message: number | undefined }>();
  const [projects, lists, initiatives] = [useRead(paths.read.projects), useRead(paths.read.proposals(id)), useRead(paths.read.initiatives).value];
  return (
    <WaitPage of={together({ projects, lists })} name="project">
      {({ projects, lists }) => {
        const at = message === undefined ? first : { message };
        const list = at ? lists.find((one) => one.message?.n === at.message) : lists[0];
        if (!at && list) hold({ message: list.message?.n });
        const others = lists.filter((one) => one !== list && one.state === "open");
        const project = projects.find((one) => one.id === id);
        if (!project) return <Missing title="This project does not exist" />;
        return (
          <div className="@container mx-auto grid w-full max-w-[calc(var(--col-reading)+2*var(--gutter))] grid-cols-[minmax(0,1fr)] content-start gap-5 px-(--gutter) pt-4 pb-16 font-sans text-base sm:pt-7">
            {list ? <List list={list} project={project} initiatives={initiatives} /> : (
              <div className="grid gap-1">
                <Title name="New tasks from the Lead" className="font-sans text-xl font-bold tracking-normal">No new tasks from the Lead</Title>
                <p>{message === undefined ? "The Lead of this project has not proposed any so far." : "The list for this message is not here any more."}</p>
              </div>
            )}
            {others.length > 0 && (
              <section aria-labelledby="others" className="grid justify-items-start gap-1 border-t border-border pt-4">
                <h2 id="others" className="font-semibold">Other lists that wait</h2>
                {others.map((one) => <a key={one.number} className="inline-flex min-h-8 items-center text-primary touch:min-h-touch" href={listAt({ projectId: id, ...(one.message && { message: one.message.n }) })}><span>{count(one.tasks.length, "new task")}{one.message && <>, for <Quote text={one.message.text} /></>}</span></a>)}
              </section>
            )}
          </div>
        );
      }}
    </WaitPage>
  );
}

const STATE = { open: "Needs your decision", accepted: "Accepted", declined: "Declined" };

/** Who starts a line: an agent, or nobody (`null`), so that it asks the owner first. Without either no agent is known for it. */
type Starter = Agent | null | undefined;

/** A line that the owner does not want to be asked about, and why nothing of it can start by itself now. */
interface Wanted { resolved: PickedStep[]; agents: PickedStep[]; line: ProposalLine; agent: Agent | undefined; takes: Takes | undefined; phases: string[]; why: string | undefined; from: "owner" | "Lead" | "usual" }
type Begins = Wanted & { agent: Agent; takes: Takes };

const optionalOf = ({ optional = [], workflow }: ProposalLine, switched: Switched) => chosenOf(optional, switched, false, workflow.phases);

/** The phases that the yes to this line can start. One to a brief lets only agents design. */
const reached = ({ isBrief = false, workflow }: ProposalLine) => workflow.phases.filter(({ designs = false }) => designs === isBrief);

/** A line as the tap would make it: only with the phases that are on. Without a Lead that named some, all of those start. */
function withOnly(line: ProposalLine, switched: Switched): ProposalLine {
  if (!line.approves || !line.optional) return line;
  const { starts, ...rest } = line;
  const chosen = optionalOf(line, switched);
  const phases = line.workflow.phases.filter((phase) => isOn(chosen, phase));
  const may = phases.flatMap(({ name }) => (starts?.accountId === undefined || starts.phases.includes(name) ? [name] : []));
  return { ...rest, workflow: { ...line.workflow, phases }, ...(starts && may.length > 0 && { starts: { ...starts, phases: may } }) };
}

const NONE: string[] = [];

function List({ list, project, initiatives }: { list: Proposal; project: Project; initiatives: InitiativeSummary[] | undefined }) {
  const accounts = useAccounts().value;
  const open = list.state === "open";
  // What was chosen or read for one list says nothing about the next one.
  const at = (key: string) => `${list.number} ${key}`;
  const draft = chosenIn(list.number);
  const [mine, setMine] = useDraft<Chosen>(draft);
  const { agents: chosen = {}, left = NONE, switched = {} } = mine ?? {};
  const switchedAt = (key: string) => switched[key] ?? {};
  const lines = open ? list.tasks.map((line) => withOnly(line, switchedAt(line.key))) : list.tasks;
  // One that waits for a task cannot do without it, so it goes too and comes back with it.
  const without = useMemo(() => leftOut(open ? list.tasks : [], left), [open, list.tasks, left]);
  const kept = lines.filter(({ key }) => !without.has(key));
  // What the tap approves was on screen, so its brief is open at first. A draft is for later.
  const [folds, setFolds] = useState<Record<string, boolean>>({});
  const [full, setFull] = useState<Record<string, boolean>>({});
  const [late, setLate] = useState<number>();
  const later = late === list.number;
  const { usual, sure, worked } = useUsualIn(project.id, { own: project.agent, project, projectUnread: false, accounts }, whyNotItself);
  // What the owner chose, or else the Lead's suggestion, or else the same agent as on a task's page.
  const starter = (line: ProposalLine): Starter => (!line.starts ? null : Object.hasOwn(chosen, line.key) ? chosen[line.key] : suggested(line, usual) ?? usual);
  const starters = lines.map(starter);
  const takes = useAllTakes(starters, accounts);
  const plans = usePlans(lines.map((line, i) => ({
    steps: line.workflow.phases.filter((p) => line.starts?.phases.includes(p.name)).map((p) => ({ ...p, id: p.name })),
    suggestions: open ? line.starts?.suggestedModels : undefined, usual: starters[i] ?? undefined,
    ...(!Object.hasOwn(chosen, line.key) && !line.starts?.accountId && project.agent && { projectId: project.id }),
    draft: mine?.steps?.[line.key], set: (next) => setMine({ ...mine, steps: { ...mine?.steps, [line.key]: next } }),
  })));
  const all = lines.flatMap((line, i): Wanted[] => {
    const starter = starters[i];
    if (!open || !line.starts || starter === null) return [];
    const { agents, all: resolved } = plans[i]!;
    const assigned = line.starts.phases.length === agents.length && agents.every((step) => step.plan && !step.plan.blocked)
      ? agents[0]?.takes : undefined;
    const agent = starter ?? assigned;
    const account = accounts?.find((a) => a.id === agent?.accountId);
    const why = !accounts ? undefined : agent === undefined ? "Choose an agent first." : account ? whyNotItself(account) : "Its account is not here any more.";
    const inherited = resolved.find((one) => !one.exception)?.takes;
    const waiting = resolved.find(({ takes }) => takes.needsFullName);
    const blocked = agents.some(({ takes, missing, plan }) => plan?.blocked || missing || !accounts?.some((a) => a.id === takes.accountId && !whyNotItself(a)));
    return [{ line, resolved, agents, agent, takes: inherited ?? takes[i] ?? assigned, phases: line.starts.phases, why: waiting ? waiting.plan?.blocked ?? WAIT_FOR_NAME : blocked ? "Choose an available agent for each step." : inherited || !assigned ? why : undefined, from: Object.hasOwn(chosen, line.key) ? "owner" : line.starts.accountId === undefined ? "usual" : "Lead" }];
  });
  const wants = all.filter(({ line }) => !without.has(line.key));
  const known = accounts !== undefined && (sure || later || !wants.some((one) => one.from === "usual"));
  const begins = later ? [] : wants.filter((one): one is Begins => one.agent !== undefined && one.takes !== undefined && one.why === undefined);
  const cut = (line: ProposalLine) => line.approves && !full[at(line.key)] && line.design.split("\n").length > MOST;
  const n = list.tasks.length;
  const reworded = useMemo(() => rewordedIn(list), [list.drafts, list.tasks]);
  const change = useChange();
  const shows = (line: ProposalLine) => folds[at(line.key)] ?? (open && line.approves && !without.has(line.key));
  const fold = (line: ProposalLine, yes: boolean) => setFolds((was) => ({ ...was, [at(line.key)]: yes }));
  const whoDoes = (line: ProposalLine, starter: Starter, takes: Takes | undefined, mixed: boolean): Doer | undefined => {
    const account = accounts?.find(({ id }) => id === (open ? later ? undefined : starter?.accountId : line.starts?.accountId));
    // Of a decided list only the account is kept. Each task says which model its agents have.
    return account && { account, mixed, asks: open ? takes?.asks : undefined, ...(!open && { any: true }) };
  };
  const toggle = (line: ProposalLine) => {
    const next = left.includes(line.key) ? left.filter((one) => one !== line.key) : [...left, line.key];
    setMine({ ...mine, left: next });
    // It stays out because of another one, so its button goes away and the reason has the focus.
    if (leftOut(list.tasks, next).get(line.key)?.because !== undefined) focusOn(whyOf(list, line));
  };
  return (
    <>
      <div className="grid gap-1">
        <p><Sign state={open ? "approve_design" : list.state === "accepted" ? "done" : "dropped"}>{STATE[list.state]}</Sign></p>
        <Title name="New tasks from the Lead" className="font-sans text-xl font-bold tracking-normal">{count(n, "new task")} from the Lead</Title>
        {list.message && <p className="line-clamp-3 text-muted-foreground">For your message <Quote text={list.message.text} /></p>}
        {list.decision && <p className="text-muted-foreground">Decided by you, <When at={list.decision.at} /></p>}
      </div>
      {!open && <Decided list={list} />}
      <Said lead={open ? "asks" : "says"} by={`The Lead, with ${accountName(accounts, list.accountId)}`}>
        <p><Inert text={list.why} /></p>
        <p className="text-sm text-muted-foreground"><When at={list.at} /></p>
      </Said>
      {open && <Picture list={list} project={project} without={without} look={(line) => { fold(line, true); focusOn(briefOf(list, line)); }} />}
      <ol className="grid list-none grid-cols-[minmax(0,1fr)] gap-4">
        {lines.map((line, i) => (
          <Task key={line.key} line={line} list={list} project={project} initiative={initiatives?.find((one) => one.id === line.initiativeId)} shows={shows(line)} fold={(yes) => fold(line, yes)}
            agent={whoDoes(line, starters[i], takes[i], Boolean(open ? plans[i]!.agents.length : line.starts?.agents?.length))} left={without.get(line.key)} toggle={() => toggle(line)} off={change.busy} draft={<FromDrafts line={line} list={list} reworded={reworded} />}
            starts={<>
              <TaskActions limits={line.limits} choices={open && line.approves ? optionalOf(list.tasks[i]!, switchedAt(line.key)) : line.optional} />
              {open && line.approves && line.optional && <Switches word="brief" of={line.optional} steps={list.tasks[i]!.workflow.phases} switched={switchedAt(line.key)} approved={false} disabled={change.busy} set={(next) => setMine({ ...mine, switched: { ...switched, [line.key]: next } })} />}
              {list.state === "accepted" && line.starts?.accountId !== undefined && !line.starts.agents && <p>You let <Inert text={both(line.starts.phases)} /> start by {line.starts.phases.length === 1 ? "itself" : "themselves"} with <Inert text={accountName(accounts, line.starts.accountId)} />.</p>}
              {list.state === "accepted" && line.starts?.agents && line.starts.phases.map((step) => {
                const choice = agentFor({ accountId: line.starts!.accountId! }, step, line.starts!.agents);
                const id = choice.accountId;
                const account = accounts?.find((a) => a.id === id);
                return <p key={step}><Inert text={step} /> · {choice.asks && account ? <NextAgent account={account} asks={choice.asks} goesOn={undefined} /> : <Inert text={accountName(accounts, id)} />}</p>;
              })}
              {open && <Starting line={line} accounts={accounts} usual={usual} from={project.agent ? "Project default" : worked ? "As last time" : "Orchard suggests this"} starter={starter(line)} mixed={Boolean(plans[i]?.agents.length)} sure={sure} later={later} why={wants.find((one) => one.line === line)?.why} disabled={change.busy} choose={(next) => setMine({ ...mine, agents: { ...chosen, [line.key]: next } })} />}
              {open && !later && starters[i] !== null && <StepAgents of={plans[i]!} accounts={accounts} usual={starters[i] ?? undefined} whyNot={whyNotItself} />}
            </>}>
            <Design line={line} cut={cut(line)} open={open} showAll={() => setFull({ ...full, [at(line.key)]: true })} />
          </Task>
        ))}
      </ol>
      {open && <Decide list={list} draft={draft} chosen={({ key }) => optionalOf(list.tasks.find((line) => line.key === key)!, switchedAt(key))} project={project} accounts={accounts} usual={usual} known={known} kept={kept} all={all} wants={wants} begins={begins} later={later} setLater={(yes) => setLate(yes ? list.number : undefined)} unread={kept.find(cut)} change={change} />}
    </>
  );
}

/** Its steps with what the yes says of each. One to a brief leaves what is optional to the design. */
function stepsOf({ approves, isBrief = false, optional, workflow }: ProposalLine, { state }: Proposal): StepAhead[] {
  return workflow.phases.map((phase) => ({ ...phase, off: !phase.optional ? undefined : !approves || isBrief ? "optional" : state === "accepted" && !isOn(optional ?? [], phase) ? "left out" : undefined }));
}

/** Whom the Lead suggests for a line. It names only the account, so that one is asked for what the project asks it for. */
const suggested = ({ starts }: ProposalLine, usual: Agent | undefined): Agent | undefined =>
  (starts?.accountId === undefined ? undefined : usual?.accountId === starts.accountId ? usual : { accountId: starts.accountId });

/** How many of the tasks, at the start of a sentence. */
const share = (n: number, many: number) => (n < many ? `${n} of ${many}` : n === 1 ? "It" : n === 2 ? "Both" : `All ${n}`);

function Decided({ list }: { list: Proposal }) {
  const left = list.tasks.filter(({ taskId }) => taskId === undefined).length;
  return list.state === "accepted" ? <p>{left ? <>{count(list.tasks.length - left, "task")} of this list {list.tasks.length - left === 1 ? "exists" : "exist"} now, and you left out {left}.</> : "Each of these is a task now."} Open {list.tasks.length - left === 1 ? "it" : "one"} to see where it stands.</p>
    : <p>Nothing of this was created. <PanelLink className="text-primary" panel={`lead.${list.projectId}`}>Tell the Lead what should be different</PanelLink>, and it can send a new list.</p>;
}

/** The place of a task's brief, for whoever comes from its card in the picture. */
const briefOf = ({ number }: Proposal, { key }: ProposalLine) => `brief ${number} ${key}`;

/** Where a task says why it is left out. */
const whyOf = ({ number }: Proposal, { key }: ProposalLine) => `why ${number} ${key}`;

const ID = "new ";

/** Where the suggested tasks stand among those that exist. A narrow page has no room for it, and there each task says in words what it waits for. */
function Picture({ list, project, without, look }: { list: Proposal; project: Project; without: Map<string, unknown>; look: (line: ProposalLine) => void }) {
  const id = useId();
  const work = useWork();
  const lines = useLines(work);
  const { tasks, states, inbox, initiatives } = work;
  const latest = useRef(look);
  latest.current = look;
  const suggested = useMemo(() => list.tasks.map((line): Suggestion => ({
    id: ID + line.key, title: line.title, initiativeId: line.initiativeId, left: without.has(line.key), look: () => latest.current(line),
    waits: line.waits.flatMap(({ on, onNew, until, reached }) => { const from = on ?? (onNew === undefined ? undefined : ID + onNew); return from === undefined ? [] : [{ from, until, reached }]; }),
  })), [list.tasks, without]);
  const all = useMemo(() => lines && eachShown({ tasks, states, inbox }, needOf(lines), ({ projectId }) => projectId === project.id), [tasks, states, inbox, lines, project.id]);
  const shown = useMemo(() => all && around(suggested, all), [all, suggested]);
  const groups = initiatives.value ?? (initiatives.refusal && []);
  if (!all || !shown || !tasks || !groups) return null;
  const others = all.filter((one) => one.group !== "done" && !shown.includes(one)).length;
  return (
    <section aria-labelledby={id} className="hidden grid-cols-[minmax(0,1fr)] gap-2 @lg:grid">
      <h2 id={id} className="text-lg font-semibold">Where they fit in</h2>
      <DependsView shown={shown} tasks={tasks} initiatives={groups} projects={[project]} many={false} one={false} suggested={suggested} />
      {others > 0 && <p className="text-sm text-muted-foreground">{count(others, "more open task")} {others === 1 ? "has" : "have"} nothing to do with these. <a className="text-primary" href={href(["projects", project.id])}>Look at the whole project</a></p>}
    </section>
  );
}

function Task({ line, list, project, initiative, shows, fold, agent, left, toggle, off, draft, starts, children }: {
  line: ProposalLine; list: Proposal; project: Project; initiative: InitiativeSummary | undefined; shows: boolean; fold: (yes: boolean) => void;
  /** Absent where nobody is chosen, or the owner is asked first. */
  agent: Doer | undefined;
  /** Why the owner's tap leaves it out, or undefined if it does not. */
  left: { because?: string } | undefined;
  toggle: () => void; off: boolean; draft: ReactNode; starts: ReactNode; children: ReactNode;
}) {
  const id = useId();
  const { key, title, outcome, workflow, flag, waits, taskId, initiativeId, cameFrom } = line;
  const priority = ownPriority(line, project);
  const undecided = list.state === "open";
  const open = waits.filter(({ reached }) => !reached);
  const after = list.tasks.filter((other) => other.waits.some(({ onNew, reached }) => onNew === key && !reached));
  const { text, set, told, key: draftKey } = useWritten(`lead ${list.projectId}`);
  const begun = useBegunIn(draftKey);
  // Once it is open, nothing else takes the owner to its field.
  const asking = useLeadOpen(list.projectId);
  const gone = left !== undefined || (list.state === "accepted" && taskId === undefined);
  const because = list.tasks.find((one) => one.key === left?.because)?.title;
  return (
    <li>
      <section className={cn(cardVariants(), gone && "bg-muted")} aria-labelledby={id}>
        <div className="grid gap-1">
          <div className="flex flex-wrap items-center gap-x-3"><h2 id={id} className={cn("text-lg font-semibold", gone && "text-muted-foreground")}>{taskId === undefined ? <Inert text={title} /> : <a className="text-primary" href={href(["tasks", taskId])}><Inert text={title} /></a>}</h2>{priority && <Level level={priority} />}</div>
          <p><Inert text={outcome} /></p>
        </div>
        {gone ? <p id={whyOf(list, line)} tabIndex={-1}>{because === undefined ? "Left out. No task is made of it." : <>Left out too, because it waits for “<Inert text={because} />”.</>}</p> : (
          <>
            {workflow.packFrom === undefined ? <p>The source of <Inert text={workflow.name} /> was not recorded.</p> : workflow.packFrom !== "orchard" && <p>Its workflow <Inert text={workflow.name} /> comes from the pack <Inert text={workflow.pack} />, which is not Orchard’s own.</p>}
            {workflow.version && <p><Inert text={workflow.version} /></p>}
            {workflow.stale && <p role="alert"><Inert text={workflow.stale} /></p>}
            <WholeWay workflow={workflow.name} steps={stepsOf(line, list)} agent={agent} />
            {open.length > 0 && <Waits of={open} />}
            {undecided && after.length > 0 && <p><Titles of={after} /> {after.length === 1 ? "waits" : "wait"} for this one.</p>}
            {draft}
            {starts}
          </>
        )}
        {undecided && (
          <div className="flex flex-wrap items-center justify-end gap-2">
            {!gone && !told && !begun && <PanelLink className={ASK} panel={`lead.${list.projectId}`} open={false} onClick={() => { set(askingAbout(text, title)); if (asking) focusOn(TO_LEAD); }}>Ask the Lead to change it</PanelLink>}
            {/* What went with another one comes back with that one. */}
            {because === undefined && <Button variant="outline" size="sm" className="touch:min-h-touch" focusableWhenDisabled disabled={off} onClick={toggle}>{gone ? "Take it back" : "Leave it out"}</Button>}
          </div>
        )}
        <details open={shows} onToggle={(e) => { if (e.target === e.currentTarget && e.currentTarget.open !== shows) fold(e.currentTarget.open); }}>
          <Summary id={briefOf(list, line)}>All about it</Summary>
          {shows && (
            <div className="grid grid-cols-[minmax(0,1fr)] gap-3 pt-1">
              {children}
              <Facts rows={[
                ["Workflow", <Inert text={workflow.name} />],
                ["Waits for", waits.length === 0 ? "No other task" : <Waits of={waits} flags={list.flags} />],
              ]} />
              <More title="Details">{() => (
                <Facts rows={[
                  ["Pack", <Inert text={workflow.pack} />],
                  ...(initiativeId === undefined ? [] : [["Goes into", <a className="text-primary" href={href(["initiatives", initiativeId])}>{initiative ? <Inert text={initiative.name} /> : "An initiative"}</a>] as [string, ReactNode]]),
                  ...(flag === undefined ? [] : [["Ships behind", <>the flag <code><Inert text={flag} /></code></>] as [string, ReactNode]]),
                  ...(cameFrom ? [["From the thread", <FromThread from={cameFrom} />] as [string, ReactNode]] : []),
                ]} />
              )}</More>
            </div>
          )}
        </details>
      </section>
    </li>
  );
}

/**
 * What became of the drafts that the owner gave the Lead. Word for word it needs no second look. If the Lead worded one anew, what it
 * changed stands open above the decision, so nothing of it is changed in silence. One that came with an earlier message can also have
 * nothing to do with this list, so its difference is one tap away.
 */
function FromDrafts({ line, list: { drafts }, reworded }: { line: ProposalLine; list: Proposal; reworded: ReturnType<typeof rewordedIn> }) {
  const taken = drafts.find((one) => one.number === line.draft);
  if (taken) return <p>Its brief is <TheDraft draft={taken} />, word for word.</p>;
  return reworded.map(({ draft, at }) => (
    at === line.key && !draft.earlier ? <Reworded key={draft.number} line={line} draft={draft} />
      : (
        <div key={draft.number} className="grid grid-cols-[minmax(0,1fr)] gap-1.5">
          {at === line.key && <p>You gave the Lead <TheDraft draft={draft} /> with another message. No brief here is that one word for word.</p>}
          <More title={`Compare with “${draft.title}”`}>{() => <Reworded line={line} draft={draft} />}</More>
        </div>
      )
  ));
}

/** The drafts that no design of the list is, each with the task whose design is closest to it. */
const rewordedIn = ({ drafts, tasks }: Proposal) => drafts.filter(({ number }) => !tasks.some((one) => one.draft === number))
  .map((draft) => ({ draft, at: tasks[draft.design === undefined ? 0 : closest(draft.design, tasks.map(({ design }) => design))]?.key }));

const TheDraft = ({ draft: { number, tool } }: { draft: ProposalDraft }) => <><a className="text-primary" href={href(["drafts", String(number)])}>the draft</a> of <Inert text={tool} /></>;

function Reworded({ line, draft }: { line: ProposalLine; draft: ProposalDraft }) {
  const [all, showAll] = useState(false);
  const before = draft.design;
  const rows = useMemo(() => (before !== undefined ? condense(compare(before, line.design)) : []), [before, line.design]);
  if (before === undefined) return <p>The Lead wrote its brief, because <TheDraft draft={draft} /> has none.</p>;
  return (
    <div role="group" aria-label="What differs from the draft" className="grid grid-cols-[minmax(0,1fr)] gap-1.5">
      <p>Its brief differs from <TheDraft draft={draft} />:</p>
      <Compared rows={all ? rows : rows.slice(0, MOST)} />
      {!all && rows.length > MOST && <Button variant="outline" className="justify-self-start" onClick={() => showAll(true)}>Show {count(rows.length - MOST, "more line")}</Button>}
    </div>
  );
}

const ASK = "inline-flex min-h-8 items-center px-2 text-sm text-muted-foreground touch:min-h-touch";

/** What a task waits for. With `flags` also why, and the flag that a wait is about, as it is called now. The Host names it only for such a wait. */
function Waits({ of, flags }: { of: ProposalLine["waits"]; flags?: Proposal["flags"] }) {
  return (
    <ul className="grid list-none gap-1.5">
      {of.map((wait, i) => {
        const flag = flags?.find(({ taskId }) => taskId === wait.on)?.flag;
        return (
          <li key={i}>
            <Inert text={wait.says} />{flags && wait.why && <> <span className="text-muted-foreground">Why: <Quote text={wait.why} /></span></>}
            {wait.on !== undefined && <> <a className="text-primary" href={href(["tasks", wait.on])}>Open task</a>{flag !== undefined && <>. Its flag is <code><Inert text={flag} /></code>.</>}</>}
          </li>
        );
      })}
    </ul>
  );
}

/** So many lines of a design are drawn at once, as on a task's page. */
const MOST = 2000;

/** Accepting the list says yes to some of the briefs. A draft is for later. */
function Design({ line: { design, approves, untouched }, cut, open, showAll }: { line: ProposalLine; cut: boolean; open: boolean; showAll: () => void }) {
  const own = open && approves;
  const box = useRef<HTMLDivElement>(null);
  const text = <div className="rounded-lg border border-border px-4 py-3.5 sm:px-5"><WithChips><Doc text={cut ? design.split("\n", MOST).join("\n") : design} top={4} /></WithChips></div>;
  const name = approves ? "Its brief" : "The draft of its brief";
  return (
    <div ref={box} tabIndex={-1} role="group" aria-label={name} className="grid grid-cols-[minmax(0,1fr)] gap-1.5">
      <h3 className="font-semibold">{name}</h3>
      {own && untouched && <p><Inert text={stillTemplate(untouched)} /></p>}
      {text}
      {cut && (
        <div className="note">
          <p>{count(design.split("\n").length - MOST, "more line")} not shown yet.</p>
          <Button variant="outline" className="mt-2" onClick={() => { box.current?.focus({ preventScroll: true }); showAll(); }}>Show all of it</Button>
        </div>
      )}
    </div>
  );
}

/** What starts by itself in one task, and the same line about who does it as at any start. The phases change only with a new list. */
function Starting({ mixed, line, accounts, usual, from, starter, sure, later, why, disabled, choose }: {
  mixed: boolean; line: ProposalLine; accounts: Account[] | undefined; usual: Agent | undefined; /** Where the usual one comes from. */ from: string; starter: Starter; sure: boolean; later: boolean; why: string | undefined; disabled: boolean; choose: (next: Agent | null) => void;
}) {
  const { starts } = line;
  const box = useRef<HTMLDivElement>(null);
  useHandsOver(box, "title");
  if (!starts) return <p className="text-muted-foreground">Nothing of it starts. Its brief stays a draft, and you {line.isBrief ? "send" : "approve"} it later.</p>;
  if (later) return <p className="text-muted-foreground">It asks you before each start.</p>;
  const account = accounts?.find((a) => a.id === starter?.accountId);
  const lead = suggested(line, usual);
  const some = starts.phases.length < reached(line).length;
  return (
    <div ref={box} className="grid grid-cols-[minmax(0,1fr)] gap-2">
      {!accounts ? <p className="text-muted-foreground">The accounts have not loaded.</p> : starter === undefined && !sure ? <p className="text-muted-foreground">The agent has not loaded.</p> : (
        <>
          <div className="flex flex-wrap items-center gap-x-2 gap-y-1.5 text-muted-foreground">
            {starter !== null && <span>{mixed ? "Task agent" : some ? <>Only <Inert text={both(starts.phases)} /> {starts.phases.length === 1 ? "starts by itself" : "start by themselves"}, with</> : "Starts with"}</span>}
            <ModelPicker alone called={`Who starts “${line.title}”`} accounts={accounts} chosen={starter ?? undefined} onPick={choose} whyNot={whyNotItself} disabled={disabled}
              others={[{ title: "Ask me first", chosen: starter === null, onPick: () => choose(null) }]} {...(lead && { before: { title: "The Lead suggests", agents: [lead] } })} />
            {account && starter && <PaidBy account={account} className="text-sm" />}
            {starter && <span className="text-sm">{same(starter, lead) ? "The Lead suggests this" : same(starter, usual) ? from : "Your choice"}</span>}
          </div>
          {account && starter && <NotListed account={account} asks={starter.asks} alone />}
          {starter !== null && why !== undefined && <p className="text-muted-foreground">{account && !mixed && <><Inert text={account.name} />: </>}<Inert text={why} />{!mixed && " Nothing of it starts."}</p>}
        </>
      )}
    </div>
  );
}

/** Which of the phases that start by themselves may change files, as their workflow says. */
function writers(mine: { line: ProposalLine; phases: string[] }[]): string {
  const all = mine.flatMap(({ line, phases }) => {
    const may = line.workflow.phases.filter(({ name, readOnly }) => !readOnly && phases.includes(name)).map(({ name }) => name);
    return may.length ? [`${both(may)} of “${line.title}”`] : [];
  });
  return all.length ? both(all) : mine.every(({ line }) => line.isBrief) ? "Nothing. They read the repository and write only a design." : "Nothing. These phases only read.";
}

/** When each phase of a line starts that does so by itself. A wait that is not over yet can also be for a later phase only. */
function WhenItStarts({ line, phases, account }: { line: ProposalLine; phases: string[]; account: Account }) {
  const { title, waits, isBrief } = line;
  const free = waits.every(({ reached }) => reached);
  const held = phases.filter((name) => line.limits?.rows.some((row) => row.step === name && row.action === "start" && row.source));
  const freeSteps = phases.filter((name) => !held.includes(name));
  const now = freeSteps.filter((name) => name === reached(line)[0]?.name);
  const later = freeSteps.filter((name) => !now.includes(name));
  return (
    <li>
      “<Inert text={title} />”:{" "}
      {held.length > 0 && <><Inert text={both(held)} /> · Ask me. </>}
      {now.length > 0 && <><Inert text={both(now)} /> {account.limit
        // Orchard starts nothing by itself at a limit. It tries again, also while the owner is away.
        ? <>starts once {!free && "no wait holds it back and "}<Inert text={account.name} /> is past its limit.</>
        : free ? "starts right after your tap." : "starts as soon as no wait holds it back. That can be right after your tap."} </>}
      {later.length > 0 && <><Inert text={both(later)} /> {later.length === 1 ? "starts" : "each start"} once the {isBrief ? "step before is done" : "phase before is accepted"}{!free && " and no wait holds it back"}.</>}
      {isBrief && " Building starts only after you approve the design."}
    </li>
  );
}

const WAYS = { now: "Accept and start when ready", later: "Accept, start later" };

/** What is different in the same list. Most of it stands under closed details, so its name says where to look. */
function inTheList(was: Proposal["tasks"], now: Proposal["tasks"]): string {
  const parts = now.flatMap((line, i) => {
    const before = was[i];
    const what = [!same(before?.limits, line.limits) && "the actions this task allows", !same(before?.workflow, line.workflow) && "the workflow", !same(before?.optional, line.optional) && "what can be left out", !same(before?.waits, line.waits) && "the waits", !same(before?.flag, line.flag) && "the flag", before?.initiativeId !== line.initiativeId && "the initiative"].filter((one) => one !== false);
    return what.length ? [`${both(what)} of “${line.title}”`] : [];
  });
  return both(parts) || "something about a task of this list";
}

/** Whether the tap has to say what of this line is on. */
const chooses = ({ approves, optional }: ProposalLine) => approves && optional !== undefined;

/** What one tap does, and the tap. What it rests on besides is one tap away, and is named if it changes. */
function Decide({ list, draft, chosen, project, accounts, usual, known, kept: tasks, all, wants, begins, later, setLater, unread, change }: {
  list: Proposal; draft: string; chosen: (line: ProposalLine) => ChosenOptional[]; project: Project; accounts: Account[] | undefined; usual: Agent | undefined; known: boolean;
  /** What the owner does not leave out. */
  kept: ProposalLine[];
  /** The same as `wants` with what is left out, so that taking one back is no news. */
  all: Wanted[]; wants: Wanted[]; begins: Begins[]; later: boolean; setLater: (yes: boolean) => void; unread: ProposalLine | undefined; change: ReturnType<typeof useChange>;
}) {
  const { number, checks, base, flags } = list;
  const left = list.tasks.filter(({ key }) => !tasks.some((one) => one.key === key));
  const stays = (some: ProposalLine[]) => some.filter(({ key }) => !left.some((one) => one.key === key));
  const box = useRef<HTMLElement>(null);
  useHandsOver(box, "title");
  const declining = useChange();
  const [tries, setTries] = useState(MOST_TRIES);
  const [accepts, setAccepts] = useState(CHECKS_ACCEPT);
  const steps = begins.flatMap(({ line, phases }) => {
    const choices = decisions(line.workflow, line.workflow.phases.map(({ name }) => name), phases, checks);
    return choices.map((step) => ({ ...step, key: line.key, step: step.name, name: begins.length === 1 ? step.name : `${step.name} of “${line.title}”` }));
  });
  const checksAccept = steps.flatMap(({ key, step, byChecks }) => byChecks ? [{ key, step }] : []);
  const can = checksAccept.length > 0;
  // An earlier phase that changes files can leave a failing test on purpose.
  const changers = begins.flatMap(({ line, phases }) => { const name = lastToChange(line.workflow.phases)?.name; return name !== undefined && phases.includes(name) ? [name] : []; });
  const reviews = begins.map(({ line, phases }) => reviewRuns(line.optional, phases, tries));
  const used = [...Map.groupBy(begins, ({ agent }) => agent.accountId)];
  const byAccount = begins.flatMap(({ line, phases, takes, agents }) => {
    const grouped = Map.groupBy(phases, (step) => agentFor(takes, step, agents).accountId);
    return [...grouped].map(([id, phases]) => ({ id, line, phases }));
  });
  const suggestions = [...new Set(wants.flatMap(({ from, agent }) => (from === "Lead" && agent ? [agent.accountId] : [])))];
  // Also one that cannot start anything now, because it can by the time of the tap.
  const watched = later ? [] : [...new Set(wants.flatMap(({ resolved }) => resolved.map(({ takes }) => takes.accountId)))];
  const [approved, briefs, unapproved] = [tasks.filter((line) => line.approves && !line.isBrief), tasks.filter((line) => line.approves && line.isBrief), tasks.filter((line) => !line.approves)];
  const builds = (some: ProposalLine[]) => some.some((line) => line.approves && !line.isBrief && line.workflow.phases.some((phase) => !phase.readOnly));
  // Of the whole list, so that leaving out a task is no news about this.
  const drafts = useDrafts(project.upstream && builds(list.tasks) ? paths.read.mayDraftList(project.id) : undefined);
  const requestChecks = !!(drafts.on && drafts.can && !drafts.kept) && changers.length > 0 && (can && accepts || tries > 0);
  const shown = useShown(known && accounts && !drafts.loads ? {
    list: { number, tasks: list.tasks, checks }, leaves: left.map(({ key }) => key), from: { base, startsFrom: project.startsFrom }, flags, accounts: accounts.map((a) => ({ ...terms(a), kind: a.kind })),
    steps: Object.fromEntries(all.map(({ line, resolved }) => [line.key, resolved])),
    usual, takes: Object.fromEntries(all.map(({ line, takes }) => [line.key, takes])), agent: project.agent, pause: pauseFor(project), drafts: drafts.facts,
  } : undefined, {
    drafts: draftsChanged,
    // In the same list a title or a point that it waits for can change, or where the pack of a workflow comes from.
    list: (was, now) => (was.number !== now.number ? "the list, because the Lead sent a new one" : !same(was.checks, now.checks) ? "the checks that test the work" : same(stays(was.tasks), stays(now.tasks)) ? undefined : inTheList(stays(was.tasks), stays(now.tasks))),
    // The owner's own choice.
    leaves: () => undefined,
    from: (was, now) => (was.base === now.base ? BRANCHES_CHANGED : `the base branch of the project, from ${was.base} to ${now.base}`),
    flags: "the flag of a task that this list waits for",
    accounts: (was, now) => both(watched.flatMap((id) => accountsChanged(was, now, id) ?? [])) || undefined,
    usual: (was, now) => (later ? undefined : wants.some((one) => one.from === "usual") ? "the agent that it starts with"
      : suggestions.map((accountId) => suggestedChanged(accountId)(was, now)).find(Boolean)),
    steps: (was, now) => later ? undefined : wants.map(({ line }) => changedSteps(was[line.key] ?? [], now[line.key] ?? [])).find(Boolean),
    takes: (was, now) => (later ? undefined : both(wants.flatMap(({ line: { key, title } }) => { const news = takesChanged(was[key], now[key]); return news === undefined ? [] : [`${news}, of “${title}”`]; })) || undefined),
    // Only the Host compares it. Where it changes who starts, `usual` says so.
    agent: () => undefined,
    pause: (was, now) => (used.length ? pauseChanged(was, now) : undefined),
  });
  const missing = approved.map((line) => missingReviewer(line.optional, chosen(line))).find(Boolean);
  const untouched = [...briefs, ...approved].filter((line) => line.untouched);
  // What cannot start says so at its line, and the rest can. The button waits only where nothing is left to start, or for a tool's first answer.
  const stuck = later || !accounts ? undefined : wants.flatMap(({ line, agent, agents, resolved, why }) => {
    const held = why !== undefined && (resolved.some(({ takes }) => takes.needsFullName) || agents.length || !begins.length || accounts.some((a) => a.id === agent?.accountId && a.asking)) ? why : undefined;
    return held === undefined ? [] : [`“${line.title}” cannot start by itself. ${held} Or choose “Ask me first” for it.`];
  })[0];
  const accept = (
    <Act look="go" change={change} shown={shown} about={untouched.length > 0 ? "untouched" : undefined} off={tasks.find(({ workflow }) => workflow.stale)?.workflow.stale ?? (declining.busy ? "Off while the list is being declined." : !tasks.length ? "Every task is left out. Take one back, or decline the list." : unread ? `First show the whole brief of “${unread.title}”.` : missing ?? stuck)} onAct={(was) =>
      void change.send<Proposal[], AcceptProposal>(`${paths.project(list.projectId)}/proposals/accept`, {
        ...(was.list.tasks.some((line) => line.limits?.shown) && { limits: was.list.tasks.flatMap((line) => line.limits?.shown ?? []) }),
        proposal: was.list.number, ...(was.leaves.length > 0 && { leaves: was.leaves }), ...was.from, flags: was.flags,
        starts: begins.flatMap(({ line }) => {
          const takes = was.takes[line.key], on = was.accounts.find((a) => a.id === takes?.accountId);
          const steps = was.steps[line.key]!;
          const agents = steps.filter((s) => s.exception).map(({ phaseId, takes }) => ({
            phaseId, ...chosenAccount(was.accounts.find((a) => a.id === takes.accountId)!), ...sentAsks(takes),
          }));
          return on ? [{ choices: steps.map((s) => s.input), ...(agents.length > 0 && { agents }), key: line.key, kind: on.kind, ...chosenAccount(on), ...sentAsks(steps.find((step) => !step.exception)?.takes) }] : [];
        }),
        ...(begins.some((one) => one.from === "usual") && { usual: was.agent ? { agent: was.agent } : {} }),
        ...(begins.length > 0 && { ...was.pause, tries, ...(can && accepts && { checksAccept }), ...(requestChecks && { requestChecks: true }) }), ...(builds(tasks) && yesTo(was.drafts)),
        ...(tasks.some(chooses) && { optional: tasks.filter(chooses).map((line) => ({ key: line.key, chosen: chosen(line) })) }),
      }, { say: `${count(was.list.tasks.length - was.leaves.length, "task")} created`, shows: paths.read.proposals(list.projectId), sent: draft, focus: "title" })}>{wants.length ? later ? WAYS.later : WAYS.now : left.length ? `Accept ${count(tasks.length, "task")}` : tasks.length === 1 ? "Accept" : `Accept ${every(tasks.length)}`}</Act>
  );
  return (
    <section ref={box} className={cardVariants({ tone: "needs" })} aria-labelledby="decide">
      <h2 id="decide" className="text-lg font-semibold">Your decision</h2>
      {known && tasks.length > 0 && used.length === 0 && <p>Nothing starts. Each task asks you first.</p>}
      {used.map(([id, mine]) => {
        const account = accounts?.find((a) => a.id === id);
        if (!account) return null;
        // The same account can be asked for one model in one task and for another one in the next.
        const using = mine.flatMap(({ resolved }) => resolved.filter((one) => one.takes.accountId === id));
        const single = mine.filter(({ agents }) => !agents.length);
        const ways = [...Map.groupBy(single, ({ takes }) => JSON.stringify(takes.asks)).values()];
        return (
          <div key={id} role="group" aria-label={`Starts with ${account.name}`} className="grid grid-cols-[minmax(0,1fr)] gap-2">
            {ways.map((some) => (
              <p key={some[0]!.line.key}>{ways.length > 1 ? <Titles of={some.map(({ line }) => line)} /> : left.length > 0 && tasks.length === 1 ? <Titles of={tasks} /> : share(single.length, tasks.length)} {some.length === 1 ? "starts by itself" : "start by themselves"}{project.paused && " once the project goes on,"} with <AgentWords exact listed={some[0]!.takes.listed === true && some[0]!.takes.by !== some[0]!.takes.asks?.model} account={account} of={{ next: true, ...(some[0]!.takes.asks && { asks: some[0]!.takes.asks }) }} /></p>
            ))}
            {mine.filter(({ agents }) => agents.length).flatMap(({ line, resolved }) => {
              const groups = Map.groupBy(resolved, ({ takes }) => JSON.stringify([takes.accountId, takes.asks]));
              return [...groups.values()].map((steps) => {
                const { takes } = steps[0]!;
                const on = accounts?.find((a) => a.id === takes.accountId);
                return on && <p key={JSON.stringify([line.key, steps[0]!.phaseId])}>{tasks.length > 1 && <><Inert text={line.title} /> · </>}<Inert text={both(steps.map((one) => one.phaseId))} /> · <NextAgent account={on} asks={takes.asks} goesOn={undefined} /></p>;
              });
            })}
            {using.some(({ takes }) => takes.asks?.model !== undefined) && <MayGo name={account.name} />}
            {using.length > 0 && <BeforeStart alone maySpend={using[0]?.plan?.maySpend} account={account} step={mine.some((one) => one.agents.length) ? both(using.map((one) => one.phaseId)) : undefined} />}
          </div>
        );
      })}
      {begins.length > 0 && <HowOften tries={tries} set={setTries} reviews={reviews} runs={reviews.reduce((sum, group) => sum + group.total, 0)} change={[...new Set(changers)]} each={begins.length > 1 ? "task" : undefined} />}
      <ChecksAccept steps={steps} on={accepts} set={setAccepts} busy={change.busy} />
      {briefs.length > 0 && <p>Agents only design <Titles of={briefs} />. You approve each design before anything is built.</p>}
      <p>
        {approved.length > 0 && <>You approve the {approved.length === 1 ? "brief" : "briefs"} of <Titles of={approved} />.</>}
        {unapproved.length > 0 && <> <Titles of={unapproved} /> {unapproved.length === 1 ? "stays a draft" : "stay drafts"} for later.</>}
        {approved.length > 0 && checks.length === 0 && " This project has no checks."}
        {left.length > 0 && <> <Titles of={left} /> {left.length === 1 ? "is" : "are"} left out, and no task is made of {left.length === 1 ? "it" : "them"}.</>}
      </p>
      {untouched.length > 0 && (
        <div id="untouched" className="grid gap-1">
          {untouched.map(({ key, title, untouched }) => <p key={key}>“<Inert text={title} />”: <Inert text={stillTemplate(untouched!)} /></p>)}
        </div>
      )}
      {requestChecks && <RequestChecks />}
      {builds(tasks) && <OpensDraft of={drafts} busy={change.busy} />}
      <More title="Details">{() => (
        <>
          <Facts rows={[
            ["Starts from", <>the branch <code><Inert text={base} /></code></>],
            ...(approved.length > 0 && checks.length > 0 ? [["Checks", <ul className="grid list-none gap-1">{checks.map((check) => <li key={check.name}><CommandLine check={check} /></li>)}</ul>] as [string, ReactNode]] : []),
          ]} />
          {[...Map.groupBy(byAccount, ({ id }) => id)].map(([id, mine]) => {
            const account = accounts?.find((a) => a.id === id);
            return account && (
              <Facts key={id} rows={[
                ["Agent", <Inert text={account.name} />],
                ["Starts", <ul className="grid list-none gap-1">{mine.map(({ line, phases }) => <WhenItStarts key={line.key} line={line} phases={phases} account={account} />)}</ul>],
                // A tool either names a person, whom Orchard can tell from another one, or the Host says above that it cannot.
                ...(account.runsAs !== undefined || account.signedIn === undefined ? [] : [["Runs as", <>The person who is signed in to <Inert text={account.name} /> now. If that is somebody else later, it asks you before each start.</>] as [string, ReactNode]]),
                ["Changes files", <Inert text={writers(mine)} />],
              ]} />
            );
          })}
        </>
      )}</More>
      <div className="flex flex-wrap items-start justify-end gap-2">
        <PanelLink className={ASK} panel={`lead.${list.projectId}`}>Ask the Lead for changes</PanelLink>
        <Decline list={list} draft={draft} change={declining} off={change.busy && "Off while the list is being accepted."} />
        {wants.length ? <Ways of={WAYS} value={later ? "later" : "now"} onValue={(way) => setLater(way === "later")}>{accept}</Ways> : accept}
      </div>
    </section>
  );
}

function Decline({ list, draft, change, off }: { list: Proposal; draft: string; change: ReturnType<typeof useChange>; off: string | false }) {
  const shown = useShown({ number: list.number }, { number: "the list, because the Lead sent a new one" });
  return (
    <Act change={change} shown={shown} off={off} onAct={(was) =>
      void change.send<Proposal[], DeclineProposal>(`${paths.project(list.projectId)}/proposals/decline`, { proposal: was.number }, {
        say: "Declined. Nothing was created", shows: paths.read.proposals(list.projectId), sent: draft, focus: "title",
      })}>Decline</Act>
  );
}
