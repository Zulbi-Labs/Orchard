import { TaskActions } from "./TaskActions.tsx";
import { useEffect, useRef, useState } from "react";
import * as paths from "../api/paths.ts";
import type { Account, EarlierRepairResult, LeaveRepair, Phase, Project, Task } from "../api/types.ts";
import { Covered, DockPlace, type Covers } from "../frame/Bar.tsx";
import { Inert } from "../text/Text.tsx";
import { madeCommit } from "../ui/comparison.tsx";
import { staysThere } from "../ui/focus.ts";
import { Act, Place, WaitPage, When } from "../ui/parts.tsx";
import { changeIn, changeNow, changesNeeding, ofChange } from "../ui/changes.ts";
import { madeFrom, nameOf, newerIn, textAt, textWith, type TextAt } from "../ui/design.ts";
import { namedBy } from "../talk/models.ts";
import { hasRollout, phasesOf } from "../ui/phases.ts";
import { cameBack, closePanel, go, href, openPanel, withPanel, type Params } from "../ui/route.ts";
import { artifactPanel, readOf } from "../ui/tabs.ts";
import { focusOn, useAnswered, useChange, useRead, useStatus } from "../ui/use.ts";
import { isText, placeIn } from "../ui/way.ts";
import { ArtifactsPart, type Opens } from "./Artifacts.tsx";
import { Asked, hasBar, useNamed } from "./Asked.tsx";
import { canChooseAgain } from "../ui/optional.ts";
import { same, useShown } from "../ui/shown.ts";
import { AsksThere } from "./AsksThere.tsx";
import { Changes, CHANGES } from "./Changes.tsx";
import { useSwitched } from "./Approve.tsx";
import { lineId } from "./ChangeLines.tsx";
import { DesignView } from "./DesignView.tsx";
import { Dropped } from "./Drop.tsx";
import { useAccounts } from "./Limit.tsx";
import { flagHeading } from "./MovedFlag.tsx";
import { arriveAt, leadTo, Part } from "./Part.tsx";
import { PausedTask } from "./Pause.tsx";
import { Rollout, ROLLOUT } from "./Rollout.tsx";
import { useNoneOver } from "./said.ts";
import { panelOf } from "./Shown.tsx";
import { TaskBar } from "./TaskBar.tsx";
import { Head, useStanding } from "./TaskHead.tsx";
import { useTextDraft } from "./textDraft.ts";
import { Timeline } from "./Timeline.tsx";

function EarlierResult({ task, earlier }: { task: string; earlier: EarlierRepairResult }) {
  const change = useChange();
  const shown = useShown(earlier, { resultId: "the earlier result", generation: "the repair", save: "the last save" });
  return (
    <Act change={change} shown={shown} onAct={(was) => void change.send<Task, LeaveRepair>(`${paths.task(task)}/leave-repair`, was, {
      say: "Earlier result ready to review", shows: paths.read.task(task), focus: "title",
    })}>Set aside repair and review earlier result</Act>
  );
}

export interface TaskView {
  task: Task;
  project: Project | undefined;
  /** Orchard answered, but without the project. */
  projectUnread: boolean;
  accounts: Account[] | undefined;
  /** Shows the brief or the design, or an older revision of one. Without a word which, the one that waits for the owner. */
  design: (more?: { at?: TextAt; rev?: number; read?: "exact" }) => void;
  /** Goes to what the task is at now. */
  open: () => void;
  /** It stands beside another page, which stays there after a decision. */
  beside?: true;
}

export function TaskPage({ id, params }: { id: string; params: URLSearchParams }) {
  const loaded = useRead(paths.read.task(id));
  const { value: projects, refusal } = useRead(paths.read.projects);
  const accounts = useAccounts().value;
  const whole = useWhole(id);
  // An artifact had an address of its own before it was a tab. Whatever is open beside the task then stays in sight.
  const artifact = params.get("artifact");
  useEffect(() => {
    if (artifact === null) return;
    go(href(["tasks", id], { ...Object.fromEntries(params), artifact: undefined, panel: params.get("panel") ?? artifactPanel(id, artifact) }), { replace: true });
  }, [id, artifact, params]);
  return (
    <WaitPage of={whole || loaded.refusal ? loaded : {}} name="task">
      {(task) => (
        <Loaded task={task} project={projects?.find((p) => p.id === task.projectId)} projectUnread={refusal !== undefined && !projects} accounts={accounts} params={params} />
      )}
    </WaitPage>
  );
}

/** The address with a short name such as `RGW-14`, which opens the task at its own one. */
export function NamedTask({ name, params }: { name: string; params: URLSearchParams }) {
  const found = useRead(paths.read.taskNamed(name));
  const id = found.value?.taskId;
  useEffect(() => { if (id !== undefined) go(href(["tasks", id], Object.fromEntries(params)), { replace: true }); }, [id, params]);
  return <WaitPage of={id === undefined ? found : {}} name="task">{() => null}</WaitPage>;
}

/** Unseen behind a panel, the page itself reads nothing, and a task that nobody reads is forgotten with the next news. */
export function KeepsTask({ id }: { id: string }) {
  useRead(paths.read.task(id));
  return null;
}

/** What these say, and that a button cannot be used yet, moves the rest of a task. So it begins with them, unless they take longer than this. */
function useWhole(id: string): boolean {
  const answered = useAnswered((said) => {
    const task = said(paths.read.task(id));
    // Who worked and goes on after a tap stands there at once, with the model.
    const goOn = task && task.stage !== "dropped" ? task.phaseDetails.filter(({ status }) => status === "asks" || status === "stopped" || status === "continue") : [];
    const names = goOn.flatMap(({ run }) => (run ? namedBy(said(paths.read.accounts)?.find((one) => one.id === run.accountId), run.asks) : []));
    return [paths.read.inbox, paths.read.projects, paths.read.accounts, paths.read.task(id), ...names];
  });
  const { online } = useStatus();
  const [whole, begin] = useState(false);
  if (answered && online && !whole) begin(true);
  useEffect(() => {
    const timer = setTimeout(() => begin(true), 1_000);
    return () => clearTimeout(timer);
  }, []);
  return whole;
}


/** One task on one page: where it stands, what is asked of the owner, and then all that it has. Only what has a bar of its own opens beside it. */
function Loaded({ task: whole, project, projectUnread, accounts, params }: {
  task: Task; project: Project | undefined; projectUnread: boolean; accounts: Account[] | undefined; params: URLSearchParams;
}) {
  const about = useStanding(whole)?.about;
  // With several changes the page is about one of them. The one that it shows stays while that needs the owner.
  const [kept, keep] = useState<string>();
  const change = changeIn(whole, params) ?? changeNow(whole, changesNeeding(about ?? []), kept);
  if (change !== kept) keep(change);
  const task = ofChange(whole, change);
  const [brief] = useTextDraft(task, "brief");
  const [draft] = useTextDraft(task, "design");
  const { switched } = useSwitched(task);
  const newest = { brief: task.designing?.brief.number, design: textAt(task, "design").newest?.number };
  // Keep each open text at the revision the owner read, also while the other one changes.
  const [seen, read] = useState(newest);
  const rev = Number(params.get("rev")) || undefined;
  const which = rev === undefined ? undefined : textWith(task, rev).at;
  const shown = (part: TextAt) => which === part ? rev : seen[part];
  const canSwitch = newest.design !== undefined && shown("design") === newest.design && !draft && canChooseAgain(task);
  const switches = canSwitch && switched !== undefined;
  const { at, phase, named, leads, made } = placeIn(task, project, params, [...(brief && !task.design.publication ? ["brief"] as const : []), ...(draft || switches ? ["design"] as const : [])]);
  const question = useNamed(task, params.get("question"), params.has("correct"));
  useNoneOver(whole);
  const panel = params.get("panel") ?? undefined;
  const dropped = task.stage === "dropped";
  const exact = params.get("read") === "exact";

  // It is open while it needs the owner or they came for it. What they are reading never folds by itself.
  // They can come for the brief while the design needs them, and then both are open.
  const came = leads === "brief" || leads === "design" ? leads : undefined;
  const wanted = !dropped && isText(at) ? at : came;
  const both = [wanted, came].filter((one) => one !== undefined);
  const [texts, setTexts] = useState<{ wanted: TextAt[]; open: TextAt[] }>({ wanted: both, open: both });
  if (!same(texts.wanted, both)) setTexts({ wanted: both, open: [...texts.open, ...both.filter((one) => !texts.wanted.includes(one))] });
  for (const part of textsOf(task)) {
    if ((!texts.open.includes(part) || seen[part] === undefined) && seen[part] !== newest[part]) read((was) => ({ ...was, [part]: newest[part] }));
  }
  const unfold = (one: TextAt, open: boolean) => setTexts((now) => ({ ...now, open: [...now.open.filter((other) => other !== one), ...(open ? [one] : [])] }));

  /** `next` over what is open now. Whatever only belongs to another place goes. */
  const address = (next: Params = {}) => {
    const all: Params = { ...Object.fromEntries(params), beside: undefined, view: undefined, ...next };
    if (all.show !== ROLLOUT) delete all.flag;
    if (all.show !== "design" && all.show !== "brief") { delete all.rev; delete all.read; }
    return href(["tasks", task.id], all);
  };
  const lead = (one: TextAt) => { unfold(one, true); setTimeout(() => leadTo(one)); };
  const { designing } = task;
  /** The text that the timeline leads to: the one that is to be read next. */
  const newestText: TextAt = isText(at) ? at : designing && !designing.design && !designing.accepted ? "brief" : "design";
  /** The one that the address is about, also where the bar belongs to the other. */
  const reading = came ?? wanted ?? newestText;
  const view: TaskView = {
    task: whole, project, projectUnread, accounts,
    design: ({ at: part, rev, read } = {}) => {
      const show = part ?? (rev !== undefined ? textWith(task, rev).at : newerIn(task) ?? newestText);
      go(address({ show, rev, read }), params.get("show") === show ? { replace: true } : { opened: true });
      lead(show);
    },
    open: () => {
      setTexts((now) => ({ ...now, open: [] }));
      go(href(["tasks", task.id], { panel }));
      focusOn("title");
    },
  };

  const own: TaskView = { ...view, task };
  const beside = panel?.startsWith("artifact.") ? readOf(panel.slice("artifact.".length)) : undefined;
  const artifacts: Opens = {
    taskId: task.id,
    chosen: beside?.[0] === task.id ? beside[1] : undefined,
    open: (one) => openPanel(artifactPanel(task.id, one)),
    to: (one) => address({ panel: artifactPanel(task.id, one), full: undefined }),
  };

  // What had the place of the page once opens beside it.
  const moved = made && panelOf(made.what, made.phase, ...(made.what === "changes" ? [params.get("of") ?? undefined, params.get("since") ?? undefined] : []));
  useEffect(() => {
    if (moved) go(address({ panel: moved, show: undefined, phase: undefined, of: undefined, since: undefined }), { replace: true });
  }, [moved]);
  // An address leads to its part, also from a link on this page. Back has a place of its own.
  const to = params.get("change") ?? undefined;
  const flag = leads === ROLLOUT && params.get("flag");
  const place = JSON.stringify([leads, flag, named?.id, params.get("rev"), params.get("read"), to]);
  const last = useRef(place);
  useEffect(() => {
    // One that a panel had hidden comes back at the same place, and its title takes the focus by itself.
    const isNew = last.current !== place;
    last.current = place;
    if (cameBack() || moved) return;
    if (leads === "changes" && named) arriveAt(`r-${named.id}`, CHANGES);
    else if (flag) arriveAt(flagHeading(flag), ROLLOUT);
    else if (leads) arriveAt(leads);
    else if (to !== undefined && !staysThere()) arriveAt(lineId(to));
    // This also runs when the page comes back from behind a panel, and then the owner can be writing in that.
    else if (isNew && !params.has("question") && !staysThere()) focusOn("title");
  }, [place]);

  const asks = !isText(at) && hasBar(question, task);
  const waits = typeof at === "string" ? at === "ok" : phase?.status === "result";
  const bar = !dropped && !asks && waits && phase?.result && !phase.result.decision ? phase : undefined;
  // Nothing else has the bar at the bottom.
  const free = !bar && !asks && !isText(at);
  const covers = coversIn(panel, whole, bar);
  const parts = {
    design: { to: address({ show: newestText }), lead: () => lead(newestText) },
    build: { to: address({ show: "build" }), lead: () => leadTo(CHANGES) },
    rollout: { to: address({ show: "rollout" }), lead: () => leadTo(ROLLOUT) },
  };
  return (
    <div className="grid grow grid-cols-[minmax(0,1fr)] bg-background font-sans text-base">
      <div className="@container min-w-0">
        <div className="flex min-h-full flex-col [--gutter:1rem] @2xl:[--gutter:2rem]">
          <TaskBar task={task} view={own} phase={named ?? phase} edits={(reading === "brief" ? brief : draft) !== undefined} design={{ word: textAt(task, reading).word, written: textAt(task, reading).newest !== undefined, exact, turn: () => view.design({ at: reading, ...(rev !== undefined && { rev }), ...(!exact && { read: "exact" }) }) }} />
          <div className="mx-auto grid w-full max-w-232 grid-cols-[minmax(0,1fr)] gap-5 px-(--gutter) pt-4 pb-10 @2xl:pt-7">
            <Head task={whole} accounts={accounts} />
            {whole.reviewRepairs?.map(({ head, attempt, writer, request, state, owner, acceptedAt, draft, why, earlier }) => (
              <section key={head + acceptedAt} className="grid min-w-0 gap-1 wrap-anywhere" aria-label="Review repair">
                <h2 className="font-medium">{state} · Try {attempt}</h2>
                {why && <p>{why}</p>}
                <p><Inert text={writer} /> asked for “<Inert text={request} />”</p>
                <p>{owner ? "You accepted" : "Accepted"} <code>{head.slice(0, 12)}</code> <When at={acceptedAt} />. Orchard reopened it for this request.</p>
                <p>{draft ? <>Draft at <code>{draft.slice(0, 12)}</code></> : "No confirmed open draft"}</p>
                {earlier && <EarlierResult task={whole.id} earlier={earlier} />}
              </section>
            ))}
            {task.design.publication && !switches && <TaskActions limits={task.limits} choices={task.optional} />}
            <Timeline task={task} phases={phasesOf(task, project)} accounts={accounts} parts={parts} />
            {task.mergeHistory && <section aria-label="Merge history">{task.mergeHistory.map((line, index) => <p key={index}>{line}</p>)}</section>}
            <Covered value={covers}>
              <Place id="task" />
              {dropped && <Dropped task={whole} />}
              <PausedTask task={whole} project={project} accounts={accounts} />
              <AsksThere task={whole} free={free} artifacts={artifacts} />
              <Asked view={own} at={at} phase={phase} named={question} looking={params.get("send") ?? undefined} look={(send) => go(address({ send }), send ? { opened: true } : { replace: true })} />
              {!task.review && textsOf(task).map((one) => {
                const isShown = rev === undefined ? one === reading : one === which;
                const text = { revision: isShown ? rev : undefined, shown: shown(one), canSwitch: one === "design" && canSwitch, read: (n: number) => read((was) => ({ ...was, [one]: n })) };
                return (
                  <Part key={one} id={one} title={textAt(task, one).word === "design" ? "Design" : "Brief"} folds={{ open: texts.open.includes(one), set: (open) => unfold(one, open) }} says={saysOf(task, one)}>
                    <DesignView view={view} at={one} reading={text} exact={isShown && exact} bar={at === one} />
                  </Part>
                );
              })}
              <Changes view={own} artifacts={artifacts} bar={bar} merges={!dropped && at === "merged"} free={free} named={named} asked={typeof at === "string" && !isText(at) && at !== "ok" ? undefined : phase} />
              {hasRollout(task) && <Rollout task={whole} accounts={view.accounts} artifacts={artifacts} />}
              <ArtifactsPart task={whole} {...artifacts} />
            </Covered>
          </div>
          <DockPlace />
        </div>
      </div>
    </div>
  );
}

/** The texts that the task has. A design comes from the brief that the owner sent on, also before anybody wrote one. */
const textsOf = ({ designing }: Task): TextAt[] => (!designing ? ["design"] : designing.accepted || designing.design ? ["brief", "design"] : ["brief"]);

/** How a text stands, in the line that opens it. */
function saysOf(task: Task, at: TextAt) {
  const { newest, yes } = textAt(task, at);
  const done = at === "brief" ? "sent" : "approved";
  if (!newest) return "Nobody wrote it yet";
  const built = task.design.publication;
  if (at === "brief" && built && yes && yes.revision !== newest.number) return `You never sent ${nameOf(task, newest.number)}. ${nameOf(task, built.revision)} was made from ${madeFrom(task, built.revision)}`;
  const [last, has] = [newest.number, yes?.revision].map((n) => n !== undefined && nameOf(task, n));
  return !yes ? `${last}, not ${done} yet` : yes.revision !== newest.number ? `${last} waits for your yes, ${has} counts` : <>{has}, {done} by you <When at={yes.at} /></>;
}

/**
 * Beside the page can stand something else than what the owner decides about: other changes or checks than those of the result that
 * waits, or older changes while anything else waits. Nobody says yes while they read those.
 */
function coversIn(panel: string | undefined, task: Task, bar: Phase | undefined): Covers | undefined {
  const [what, taskId, phaseId, ...rest] = panel?.split(".") ?? [];
  if (what !== "changes" && what !== "checks" || taskId !== task.id) return undefined;
  const phase = task.phaseDetails.find(({ id }) => id === phaseId);
  const newest = phase?.save?.commit ?? phase?.result?.commit;
  const shown = rest.join(".") || newest;
  if (!bar) return shown?.split("..").at(-1) === newest ? undefined : { back: `Close these older ${what}`, leave: closePanel };
  const { commit } = bar.result!;
  if (shown === commit && (what === "changes" || phaseId === bar.id)) return undefined;
  const by = what === "changes" ? madeCommit(task, bar, commit) : bar;
  if (!by) return { back: "Close these changes", leave: closePanel };
  return { back: `See the ${what} of this result`, leave: () => go(withPanel(location.hash, panelOf(what, by, commit)), { replace: true }) };
}
