import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { cn } from "cn";
import { together } from "../api/host.ts";
import { NEW_TASK } from "../api/kept.ts";
import * as paths from "../api/paths.ts";
import type { Artifact, ArtifactAction, ArtifactEntry, ArtifactField, ArtifactLink, ArtifactNews, ArtifactSummary, ChangeLink, ChoosePerson, ConfirmPlace, HandleNews, HoldMerge, How, KeptForPerson, Kind, Kinds, KindAction, LookAgain, Phase, SeeNews, Task, TaskArtifact, Tone, Unlink, YesAfterDraft } from "../api/types.ts";
import { Button, buttonVariants } from "../components/button.tsx";
import { cardVariants } from "../components/card.tsx";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "../components/dropdown-menu.tsx";
import { Again, Build, Chart, Deployed, MoreHorizontal, Page, PullRequest, Switch, Talk, Thing, Ticket } from "../components/icons.tsx";
import { PanelTitle, useInPlace } from "../frame/SidePanel.tsx";
import { plain } from "../text/inert.ts";
import { Inert, Where } from "../text/Text.tsx";
import { actionColor, outcomeSaid, requestSaid } from "../ui/asked.ts";
import { ofPull } from "../ui/changes.ts";
import { openableAddress, verifiedAddress } from "../ui/chips.ts";
import { Holds } from "../ui/holds.ts";
import { allowedBy, alsoOrders, differs, firstFields, howWord, impossible, orderedFields, possible, starts, valueSaid, versionSaid, whatItIs } from "../ui/kinds.ts";
import { Act, Facts, More, Place, Quote, Summary, Wait, When } from "../ui/parts.tsx";
import { go, href, openPanel, promptAt } from "../ui/route.ts";
import { same, useShown } from "../ui/shown.ts";
import { artifactPanel, readOf } from "../ui/tabs.ts";
import { useChange, useDraft, useHost, useKeepPlace, useRead, useStatus } from "../ui/use.ts";
import { isFinished, list } from "../ui/words.ts";
import { canAskAbout } from "./about.ts";
import { AskToAct, Draft, inputSaid, isOpen, keyOf, Unsure, type Question } from "./ActOn.tsx";
import { actsChanged, ActsThen, leadChanged, workerChanged } from "./ActsThen.tsx";
import { TalkAbout } from "./Ask.tsx";
import { CameOf } from "./CameOf.tsx";
import { OneOf } from "./Choices.tsx";
import { inPull } from "./Drop.tsx";
import { Note, takesNotes } from "./Note.tsx";
import { addWords } from "./ToLead.tsx";
import { ContainsIt } from "./Contains.tsx";
import { OnHold } from "./OnHold.tsx";
import { Address, LinkOutside, OpenLink, OpenOutside } from "./OpenLink.tsx";
import { ReviewMerge } from "./ReviewMerge.tsx";
import { Panel, type Asks } from "./Panel.tsx";
import { activeBot, mergeHelps, nextIsWrong, parsePrData, prNextStep, prState, prWrong, flagSummary, saidOfFlag } from "./pullRequestView.ts";
import { decoded, postingAs, type Part as ReviewPart } from "../ui/review.ts";
import { ArtifactReview, Revision, useComparison } from "./ArtifactReview.tsx";
import { ChecksList, PrBadge, ReviewersList } from "./PullState.tsx";
import { reopenPanel } from "./OnTask.tsx";
import { RestingRules } from "./RulesRest.tsx";
import { Wrong } from "./Wrong.tsx";
import { ChooseWhoMay, WhoMayLine } from "./WhoMay.tsx";
import { TaskPermissions } from "./TaskAccess.tsx";
import { Why } from "./NeedsPerson.tsx";

const ICONS: Record<string, typeof Thing> = { "pull-request": PullRequest, pull_request: PullRequest, switch: Switch, flag: Switch, ticket: Ticket, issue: Ticket, page: Page, document: Page, build: Build, check: Build, deployment: Deployed, chart: Chart, metric: Chart };

export function KindIcon({ icon, large = false }: { icon: string | undefined; large?: boolean }) {
  const One = (icon !== undefined && Object.hasOwn(ICONS, icon) ? ICONS[icon] : undefined) ?? Thing;
  return <One className={cn("shrink-0 text-muted-foreground", large ? "size-5" : "size-4")} />;
}

const TONES: Record<Tone, string> = { good: "bg-done", warn: "bg-foreground", bad: "bg-destructive" };

/** A field in a few words. The dot repeats what the artifact type thinks of it, and the word says it. */
export function FieldValue({ field }: { field: ArtifactField }) {
  const { tone, value, valueTitle, type } = field;
  return (
    <span className="inline-flex min-w-0 items-start gap-1.5">
      {tone && <span aria-hidden="true" className={cn("mt-1.5 size-2 shrink-0 rounded-full", TONES[tone])} />}
      <span className={cn("min-w-0 wrap-anywhere", tone === "bad" && "text-destructive", value === undefined && "text-muted-foreground")}><Inert text={valueSaid({ type, ...(valueTitle !== undefined && { valueTitles: { [String(value)]: valueTitle } }) }, value)} /></span>
    </span>
  );
}

/** Why what stands here can be old. */
export function Trouble({ of: { state, why, whySince, readAt } }: { of: Pick<ArtifactSummary, "state" | "why" | "whySince" | "readAt"> }) {
  if (state === "known") return null;
  return (
    <p className="note" role="status">
      {state === "gone" ? <b>It is gone. </b> : state === "new" ? <b>Orchard has not read it yet. </b> : <><b>Orchard cannot read it{whySince && <> since <When at={whySince} /></>}. </b></>}
      {why && <Inert text={why} />}{readAt && <> What stands here is from <When at={readAt} />.</>}
    </p>
  );
}

/** One thing outside, in the panel beside its task. `of` is "t12.a34". */
export function ArtifactPanel({ of }: { of: string }) {
  const [taskId, id] = readOf(of);
  const task = useRead(paths.read.task(taskId));
  const loaded = useRead(paths.read.artifact(id));
  const matches = task.value?.artifacts.filter(({ artifact }) => artifact.id === id);
  const linked = matches?.length === 1 && task.value?.id === taskId;
  const current = loaded.value;
  const matchesTask = !current || current.id === id && current.links.some((link) => link.taskId === taskId);
  const one = linked && matchesTask ? current ?? matches[0]?.artifact : undefined;
  const address = openableAddress(one?.link);
  const verified = one && verifiedAddress(one);
  return (
    <>
      <PanelTitle name={one?.title ?? "Artifact"} end={verified && <OpenOutside address={verified} />}>
        {one ? <Inert text={whatItIs(one) ?? one.kind} /> : "Artifact"}
      </PanelTitle>
      <div className="mx-auto w-full max-w-[calc(var(--col-reading)+2rem)] px-4 pt-4 pb-14">
        {address && !verified && <div className="flex flex-wrap items-center gap-2 pb-2"><Address url={address} /><OpenOutside address={address} /></div>}
        {loaded.refusal && one && <div className="grid gap-1 pb-3 text-sm text-muted-foreground">
          <p>Last seen{one.readAt && <> <When at={one.readAt} /></>}</p>
          {firstFields(one.fields).map((field) => <p key={field.name}><Inert text={field.title} />: <FieldValue field={field} /></p>)}
        </div>}
        <Wait of={task} what="the task">{(now) => !one ? <p>This artifact is not here any more on this task.</p> : <ArtifactView id={id} task={now} />}</Wait>
      </div>
    </>
  );
}

export function ArtifactView({ id, task }: { id: string; task: Task }) {
  const [local, setLocal] = useState<string>();
  const all = together({ artifact: useRead(paths.read.artifact(id)), kinds: useRead(paths.read.kinds) });
  return (
    <>
      <Wait of={all} what="the artifact">{({ artifact, kinds }) => <Shown key={artifact.id} artifact={artifact} kind={kinds.attached.find((one) => one.id === artifact.kindId)} task={task} open={setLocal} opening={local !== undefined} />}</Wait>
      <OpenLink url={local} close={() => setLocal(undefined)} />
    </>
  );
}

function Shown({ artifact, kind, task, open, opening }: { artifact: Artifact; kind: Kind | undefined; task: Task; open: (url: string) => void; opening: boolean }) {
  const host = useHost();
  const [question, ask] = useState<Question>();
  // Beside it the task has a bar of its own, and one filled button is enough.
  const alone = useInPlace();
  const [choosing, choose] = useState<KindAction>();
  const [came, setCame] = useState<Came>();
  const [unlinking, setUnlinking] = useState(false);
  const [activityOpen, setActivityOpen] = useState(false);
  const menu = useRef<HTMLButtonElement>(null);
  const box = useRef<HTMLDivElement>(null);
  useKeepPlace(box, () => true, () => box.current, [paths.read.artifact(artifact.id)]);
  const look = useChange("artifact");
  const { title, fields, actions } = artifact;
  const can = artifact.can.map((one) => possible(one, fields));
  const here = artifact.links.find(({ taskId }) => taskId === task.id);
  const mine = task.artifacts.find((one) => one.artifact.id === artifact.id);
  const lead = useRead(paths.read.projects).value?.find((one) => one.id === task.projectId)?.lead;
  const newest = useSeen(artifact);
  const lookAgain = () => void look.send<Artifact, LookAgain>(`${paths.artifact(artifact.id)}/look`, {}, {
    say: "Orchard looked again", shows: paths.read.artifact(artifact.id),
    done: (fresh) => {
      if (here && fresh.reading === artifact.reading && fresh.links.some(({ id }) => id === here.id)) host.retryOutdatedDiff(fresh, here.id);
    },
  });
  const holding = useChange("artifact");
  const { hold } = artifact;
  // This only takes away, so nothing on screen has to be right for it.
  const holdIt = () => void holding.send<Artifact, HoldMerge>(`${paths.artifact(artifact.id)}/hold`, {}, { say: ({ hold: now }) => !now?.own ? "The hold was taken away since." : now.underWay ? "On hold in Orchard. What goes on already can still merge it." : "On hold. Nothing merges it now.", shows: paths.read.artifact(artifact.id), focus: "on-hold" });
  const busy = question !== undefined || opening || choosing !== undefined;
  const of = (name: string) => can.find((one) => one.name === name);
  const asks: Asks = {
    look: lookAgain,
    open: (url) => { if (busy) return false; open(url); return true; },
    named: (name) => of(name)?.title,
    suggest: (name, input, proposal, answered) => {
      const action = of(name);
      if (!action) return "This type has no such action.";
      const no = impossible(action, artifact);
      if (no !== undefined) return `This cannot work: ${no}`;
      if (busy) return "Orchard is asking something already.";
      const draft = proposal === undefined ? undefined : actions.find((one) => one.id === proposal && one.state === "asks" && one.action === name);
      if (proposal !== undefined && !draft) return "This draft was answered already.";
      const next: Question = { action, input: starts(action, artifact.fields, draft ? draft.input : input), from: draft ?? "panel", answered };
      if (!draft) host.setDraft(keyOf(artifact, next), undefined);
      ask(next);
      return undefined;
    },
  };
  // A pull request and a flag say in one line where they stand. What that line, the checks and the reviewers say stands nowhere else but in Details.
  const support = kind?.agreedAt && artifact.reviewFiles === kind.shown && artifact.state !== "gone" ? kind.supports : undefined;
  const { loaded: diff } = useComparison(artifact, support, here?.id);
  const comparison = decoded<ReviewPart>(diff.value?.part);
  const denied = comparison?.source === true;
  useLayoutEffect(() => {
    if (denied) host.withholdReview(artifact);
    else if (comparison?.withheld?.length) host.withholdReview(artifact, comparison.withheld);
  }, [diff.value, host, artifact.id, artifact.reading]);
  const account = postingAs(artifact);
  const pull = artifact.kindId === "orchard/pull-request" ? parsePrData(artifact.data, artifact.dataLinks) : undefined;
  const state = pull && prState(artifact);
  const isFlag = artifact.kindId === "orchard/flag-file";
  const flag = isFlag ? flagSummary(artifact) : undefined;
  // The Host uses the encoded shares to compare approvals. The flag panel shows the rule and its default.
  const facts = isFlag ? fields.filter((one) => one.name !== "variant_shares") : fields;
  const nextLine = pull ? prNextStep(artifact, pull) : flag;
  const first = artifact.state === "known" && !state && flag === undefined ? firstFields(facts) : [];
  const rest = state ? [] : facts.filter((one) => !first.includes(one) && !(flag !== undefined && saidOfFlag(artifact, one.name)));
  const drafts = actions.filter(({ state }) => state === "asks");
  const unsure = actions.filter(isOpen);
  const wasDraft = artifact.afterDraft?.still === false ? artifact.afterDraft : undefined;
  const asksFirst = artifact.placeBefore !== undefined || Boolean(here && !here.confirmed);
  const movedOrConfirm = asksFirst || wasDraft !== undefined;
  const hasNeeds = drafts.length > 0 || unsure.length > 0 || (mine?.held.length ?? 0) > 0 || movedOrConfirm;
  const heldPrimary = !movedOrConfirm && unsure.length === 0 && drafts.length === 0;
  const notes = task.phaseDetails.find((phase) => takesNotes(phase, task) && !isFinished(phase));
  const beginTask = () => {
    addWords(host, NEW_TASK, `About ${[`“${title}”`, artifact.link].filter((one) => one !== undefined).map((one) => plain(one.replace(/\s+/g, " ").trim()).slice(0, 300)).join(", ")}:\n`);
    go(promptAt(task.projectId));
  };
  const ruled = (action: KindAction) => artifact.rules.find((one) => one.action === action.name && one.projectId === task.projectId && one.taskId === task.id);
  // What a rule still waits for stays in sight, also while it cannot work.
  const listed = can.filter((one) => impossible(one, artifact) === undefined || (ruled(one)?.who ?? "owner") !== "owner");
  const activeRules = listed.flatMap((action) => {
    const rule = ruled(action);
    return rule && rule.who !== "owner" ? [{ action, rule }] : [];
  });
  const offered = kind?.agreedAt !== undefined && artifact.state !== "gone"
    ? listed.find((one) => impossible(one, artifact) === undefined && (!state || one.name === (state === "draft" ? "make_ready" : "merge")))
    : undefined;
  // As in the bar of the task: GitHub may take a merge that is not what helps next, and then it is in the menu.
  const later = offered?.name === "merge" && !mergeHelps(artifact, pull) ? offered : undefined;
  const nextAction = later ? undefined : offered;
  const sent = ofPull(task, artifact.id);
  const reopens = state === "open" && sent.pullRequest?.artifactId === artifact.id && prWrong(artifact, pull) ? inPull(sent) : undefined;
  const lines = linesOf(artifact);
  const freshLines = lines.filter(({ news }) => news.some(({ id, actionId }) => actionId === undefined && id > newest));
  const again = kind?.agreedAt === undefined || artifact.state === "gone" ? undefined : ask;
  const doing = (some: KindAction[]) => kind && (
    <ul className="grid w-full list-none divide-y divide-border">
      {some.map((action) => {
        const no = impossible(action, artifact);
        return (
          <li key={action.name} className="grid gap-1.5 py-3 first:pt-1 last:pb-1">
            <div className="flex items-start justify-between gap-3">
              <div className="min-w-0">
                <h3 className="font-semibold"><Inert text={action.title} /></h3>
                {action.says !== action.title && <p className="text-sm text-muted-foreground"><Inert text={action.says} /></p>}
                {differs(action, artifact.place).map((one) => <p key={one} className="text-sm text-muted-foreground"><Inert text={one} /></p>)}
                {no !== undefined && <p className="text-sm text-muted-foreground">Not possible: <Inert text={no} /></p>}
              </div>
              {no === undefined && <Button variant="outline" size="sm" className="shrink-0" aria-label={`${action.title}…`} disabled={kind.agreedAt === undefined || artifact.state === "gone"} focusableWhenDisabled onClick={() => ask({ action, input: starts(action, artifact.fields), from: "you" })}>Do it…</Button>}
            </div>
            <WhoMayLine artifact={artifact} kind={kind} action={action} projectId={task.projectId} taskId={task.id} here={ruled(action)} choose={() => choose(action)} />
          </li>
        );
      })}
    </ul>
  );
  if (denied) return <p role="status">Access denied</p>;
  const name = <Inert text={title} />;
  return (
    <div className="grid grid-cols-[minmax(0,1fr)] gap-5 font-sans text-base" id="artifact" tabIndex={-1} ref={box}>
      <Place id="artifact" />
      <Holds box={box} />

      {/* The calm frame: head and one-line state first so the owner always knows what they are looking at. */}
      <section className="overflow-hidden rounded-lg border border-border bg-background" aria-label="Artifact overview">
        <header className="flex min-h-13 items-center gap-3 border-b border-border px-4 py-2.5">
          <span className="max-sm:hidden"><KindIcon icon={artifact.icon} large /></span>
          <div className="grid min-w-0 flex-1 gap-0.5">
            <h2 className="text-lg font-semibold wrap-anywhere">{name}</h2>
            <p className="flex flex-wrap items-center gap-x-2 text-xs text-muted-foreground">
              <Inert text={artifact.kind} />
              {support && kind?.service && <Inert text={kind.service} />}
              {artifact.place && !artifact.title.includes(artifact.place) && <span className="min-w-0"><Where text={artifact.place} /></span>}
              {artifact.readAt && <span>read <When at={artifact.readAt} /></span>}
            </p>
          </div>
          <span className="flex shrink-0 items-center gap-1">
            {lead && mine && canAskAbout(task, "artifact") && <TalkAbout project={task.projectId} about={{ kind: "artifact", taskId: task.id, id: artifact.id }} aria-label="Talk to the Lead about it" title="Talk to the Lead about it" className={cn(buttonVariants({ variant: "ghost", size: "icon" }), "text-foreground")}><Talk /></TalkAbout>}
            <Button variant="ghost" size="icon" aria-label="Look again" disabled={look.busy || kind?.agreedAt === undefined} focusableWhenDisabled onClick={lookAgain}><Again className={look.busy ? "animate-spin motion-reduce:animate-none" : ""} /></Button>
            <DropdownMenu>
              <DropdownMenuTrigger ref={menu} render={<Button variant="ghost" size="icon" aria-label={`More actions for ${plain(title)}`} title="More actions" />}><MoreHorizontal /></DropdownMenuTrigger>
              <DropdownMenuContent align="end" finalFocus={() => !document.getElementById("leave-artifact")}>
                {later && <DropdownMenuItem onClick={() => ask({ action: later, input: starts(later, artifact.fields), from: "you" })}><span><Inert text={later.title} />…</span></DropdownMenuItem>}
                {hold && (!hold.own || hold.own.on !== undefined) && <DropdownMenuItem disabled={holding.busy} onClick={holdIt}>Hold the merge</DropdownMenuItem>}
                <DropdownMenuItem onClick={beginTask}>Begin another task about this</DropdownMenuItem>
                {kind && <DropdownMenuItem onClick={() => go(href(["artifact-types", kind.id]))}>Artifact type settings</DropdownMenuItem>}
                {here && (
                  <>
                    <DropdownMenuSeparator />
                    <DropdownMenuItem variant="destructive" onClick={() => setUnlinking(true)}>Take off this task</DropdownMenuItem>
                  </>
                )}
              </DropdownMenuContent>
            </DropdownMenu>
          </span>
        </header>

        {unlinking && here && (
          <div id="leave-artifact" className="border-b border-border bg-muted px-4 py-3">
            <Leave link={here} artifact={artifact} task={task} cancel={() => { setUnlinking(false); menu.current?.focus(); }} />
          </div>
        )}

        {/* Where it stands, in one line. The table below has only the others. */}
        <div className="border-b border-border bg-hover px-4 py-2.5">
          {artifact.state !== "known" ? <Trouble of={artifact} /> : state || nextLine !== undefined ? (
            <p className="flex flex-wrap items-center gap-x-2.5 gap-y-1 text-sm font-medium" role="status">
              {state && <PrBadge state={state} />}{nextLine !== undefined && <span className="min-w-0 wrap-anywhere">{nextIsWrong(artifact, pull) && !activeBot(artifact.actions) ? <Wrong><Inert text={nextLine} /></Wrong> : <Inert text={nextLine} />}</span>}
            </p>
          ) : (
            <p className="flex flex-wrap gap-x-4 gap-y-1 text-sm">
              {first.length === 0 ? "Read" : first.map((field) => (
                <span key={field.name} className="inline-flex min-w-0 gap-1">
                  <span className="text-muted-foreground"><Inert text={field.title} />:</span> <span className="min-w-0 font-medium"><FieldValue field={field} /></span>
                </span>
              ))}
            </p>
          )}
        </div>

        {/* What changed since the owner last looked. */}
        {freshLines.length > 0 && (
          <section aria-label="Since you last looked" className="grid gap-2 border-b border-border bg-working-soft/50 px-4 py-3">
            <p className="text-xs font-semibold text-working">Since you last looked</p>
            <ol className="grid list-none gap-2">
              {freshLines.map((line) => <UpdateLine key={line.key} line={line} fresh badge={false} artifact={artifact} kind={kind} of={of} again={undefined} />)}
            </ol>
          </section>
        )}

        {/* Active rules that act or wait by themselves stay in sight as one quiet line in the frame. */}
        {kind && activeRules.length > 0 && (
          <div className="divide-y divide-border border-b border-border px-4">
            {activeRules.map(({ action, rule }) => (
              <div key={action.name} className="flex flex-wrap items-center justify-between gap-x-3 gap-y-1 py-2.5 text-sm">
                <p className="min-w-0 flex-1 text-muted-foreground"><Inert text={[rule.decision, rule.says, alsoOrders(action, rule.who)].filter(Boolean).join(" ")} />{rule.rests !== undefined && <b className="font-semibold text-foreground"> It rests: <Inert text={rule.rests} /></b>}{rule.kept && <> <b className="font-semibold text-foreground">It asks you first.</b> <Why text={rule.kept.says} kept={[rule.kept]} /></>}</p>
                {!action.onlyYou && <button type="button" className="link shrink-0 text-xs touch:min-h-touch" onClick={() => choose(action)}>Change</button>}
              </div>
            ))}
          </div>
        )}

        {support &&
          <ArtifactReview artifact={artifact} support={support} link={here?.id} retry={lookAgain} stateShown={Boolean(state || first.some((one) => one.name === support.state))} />}
        {!kind?.supports && pull && pull.checks.length > 0 && <ChecksList checks={pull.checks} pull={verifiedAddress(artifact)} />}
        {!kind?.supports && pull && (pull.reviews.length > 0 || pull.awaited.length > 0) && <ReviewersList data={pull} pull={verifiedAddress(artifact)} />}

        {kind?.contains && <ContainsIt of={artifact} taskId={task.id} />}

        {/* Facts in a quiet table. */}
        {rest.length > 0 && <Fields of={rest} />}

        {/* The next action as one button. */}
        {nextAction && (
          <div className="flex flex-wrap items-center justify-between gap-3 border-t border-border px-4 py-3">
            <p className="min-w-0 flex-1 text-sm text-muted-foreground">
              {nextAction.says !== nextAction.title ? <Inert text={nextAction.says} /> : "Next action"}
            </p>
            <Button variant={hasNeeds ? "outline" : "default"} onClick={() => ask({ action: nextAction, input: starts(nextAction, artifact.fields), from: "you" })}>
              <span><Inert text={nextAction.title} />…</span>
            </Button>
          </div>
        )}
        {/* Beside the task, its bar can have the same as the filled button. */}
        {reopens && (
          <div className="flex flex-wrap items-center justify-between gap-3 border-t border-border px-4 py-3">
            <p className="min-w-0 flex-1 text-sm text-muted-foreground">Opens <Inert text={reopens.name} /> again, so an agent can work on it.</p>
            <Button variant={hasNeeds || !alone ? "outline" : "default"} id={`changes-to-${artifact.id}`} onClick={() => openPanel(reopenPanel(task, reopens))}>Ask for changes</Button>
          </div>
        )}
      </section>

      {/* What waits for the owner right below the overview, with at most one filled button on the screen. */}
      {kind?.agreedAt === undefined && <KindRests kind={kind} name={artifact.kind} id={artifact.kindId} />}
      {artifact.placeBefore !== undefined && (artifact.place === undefined
        ? <p className={cardVariants()}>The source no longer says where this is. Rules wait until the place is back.</p>
        : <Moved artifact={artifact} place={artifact.place} was={artifact.placeBefore} />)}
      {here && !here.confirmed && <Confirm link={here} artifact={artifact} />}
      {here?.access && <TaskPermissions artifact={artifact} link={here} />}
      {hold && <OnHold artifact={artifact} hold={hold} />}
      {artifact.mergeOffer?.taskId === task.id && <ReviewMerge artifact={artifact} offer={artifact.mergeOffer} />}
      {wasDraft && <WasDraft artifact={artifact} after={wasDraft} primary={!asksFirst} />}
      {unsure.map((one) => <Unsure key={one.id} action={one} of={of(one.action)} kind={kind} ask={ask} />)}
      {drafts.map((one, i) => <Draft key={one.id} draft={one} artifact={artifact} kind={kind} action={of(one.action)} ask={ask} tell={(says) => setCame({ key: says + Date.now(), at: "happened", says })} primary={!movedOrConfirm && unsure.length === 0 && i === 0} />)}
      {artifact.rulesRest.map((rest) => <section key={rest.taskId} className={cardVariants({ tone: "needs" })} aria-label="Your rules ask first"><RestingRules rests={[rest]} path={paths.task(rest.taskId)} focus="artifact" names={artifact.rulesRest.length > 1 || rest.taskId !== task.id} /></section>)}
      {mine && mine.held.length > 0 && <Held at={mine} artifact={artifact} task={task} primary={heldPrimary} />}

      {kind && artifact.panel && !state && <Panel artifact={artifact} kind={kind} asks={asks} />}

      {/* Everything else folded quietly below. */}
      <div className="grid grid-cols-[minmax(0,1fr)] divide-y divide-border rounded-lg border border-border bg-background px-4">
        {/* It has the checks and the reviews once more, so it is there for who wants to read on. */}
        {kind && artifact.panel && state && (
          <div className="py-1.5">
            <More title="Conversations and files">{() => <div className="w-full"><Panel artifact={artifact} kind={kind} asks={asks} /></div>}</More>
          </div>
        )}
        {can.length > 0 && (
          <div className="py-1.5">
            <More title={<>All actions and permissions <span className="font-normal text-muted-foreground">({can.length})</span></>}>
              {() => (
                <>
                  {listed.length > 0 ? doing(listed) : <p className="text-sm text-muted-foreground">Nothing available right now.</p>}
                  {listed.length < can.length && <More title={<>Not possible now <span className="font-normal text-muted-foreground">({can.length - listed.length})</span></>}>{() => doing(can.filter((one) => !listed.includes(one)))}</More>}
                </>
              )}
            </More>
          </div>
        )}

        <div className="py-1.5">
          <Happened open={activityOpen} setOpen={setActivityOpen} artifact={artifact} kind={kind} newest={newest} of={of} again={again} lines={lines} />
        </div>

        {!support?.parts.includes("discussion") && artifact.entries.length > 0 && (
          <div className="py-1.5">
            <More title={<>{kind?.entries.length === 1 ? <Inert text={kind.entries[0]!.title} /> : "Comments"} <span className="font-normal text-muted-foreground">({artifact.entries.length}{artifact.more && " of more"})</span></>}>{() => (
              <ul className="grid w-full list-none gap-3">{artifact.entries.map((one) => <li key={one.id}><Entry entry={one} outside /></li>)}</ul>
            )}</More>
          </div>
        )}

        {here?.confirmed && kind && kind.events.length > 0 && (
          <div className="py-1.5">
            <Wants link={here} kind={kind} artifact={artifact} task={task} />
          </div>
        )}

        {notes && (
          <div className="py-1.5">
            <More title={<>Leave a note for the worker of <Inert text={notes.name} /></>}>{() => <Note phase={notes} task={task} />}</More>
          </div>
        )}

        <div className="py-1.5">
          <More title="Details">{() => (
            <div className="grid w-full grid-cols-[minmax(0,1fr)] gap-3">
              <Facts rows={[
                ["Type", kind ? <a key="k" className="text-primary" href={href(["artifact-types", kind.id])}><Inert text={artifact.kind} /></a> : <Inert key="k" text={artifact.kind} />],
                ...(artifact.version ? [["Version", support ? <Revision key="v" value={artifact.version} /> : <code key="v">{versionSaid(artifact.version)}</code>] as [string, ReactNode]] : []),
                ...(artifact.place ? [["Where", <span key="p" className="wrap-anywhere"><Inert text={artifact.place} /></span>] as [string, ReactNode]] : []),
                ...(account ? [["Acts as", <Inert key="a" text={account} />] as [string, ReactNode]] : []),
                ...(artifact.readAt ? [["Last read", <When key="r" at={artifact.readAt} />] as [string, ReactNode]] : []),
              ]} />
              {state && <Fields of={fields} basis={support?.basis} />}
              <div className="flex flex-wrap gap-x-5 gap-y-2 border-t border-border pt-2.5 text-sm">
                <Button variant="link" className="h-auto p-0" onClick={beginTask}>Begin another task about this</Button>
              </div>
              {here && <More title="Take it off this task">{() => <Leave link={here} artifact={artifact} task={task} />}</More>}
            </div>
          )}</More>
        </div>
      </div>

      {kind && <AskToAct artifact={artifact} kind={kind} question={question && { ...question, action: of(question.action.name) ?? question.action }} close={() => ask(undefined)} tell={(says) => setCame({ key: says + Date.now(), at: "happened", says })} />}
      {kind && <ChooseWhoMay about={choosing && { artifact, kind, action: of(choosing.name) ?? choosing, projectId: task.projectId, taskId: task.id }} close={() => choose(undefined)} />}
      <OutOfSight came={came} openActivity={() => setActivityOpen(true)} asks={[
        ...unsure.map(({ id }) => ({ key: id, at: `unsure-${id}` })),
        ...drafts.map(({ id }) => ({ key: id, at: `draft-${id}` })),
        ...(mine?.held ?? []).map(({ id }) => ({ key: `update ${id}`, at: `held-${mine!.linkId}` })),
      ]} />
    </div>
  );
}

/** Something that came while the owner was on this page. `at` is the heading where it stands. */
interface Came { key: string; at: string; says?: string }

/** Leads to what came in a part of the page that is out of sight, so the page never has to move by itself. A question goes before what became of an action. */
function OutOfSight({ asks, came, openActivity }: { asks: Came[]; came: Came | undefined; openActivity: () => void }) {
  const [seen, setSeen] = useState(() => new Set(asks.map(({ key }) => key)));
  const [hidden, setHidden] = useState<{ key: string; title: string }>();
  const next = [...asks, ...(came ? [came] : [])].find(({ key }) => !seen.has(key));
  const { key, at } = next ?? {};
  useEffect(() => {
    const heading = at === undefined ? null : document.getElementById(at);
    if (key === undefined || !heading) return undefined;
    const watch = new IntersectionObserver((all) => {
      if (all.at(-1)!.isIntersecting) setSeen((before) => new Set(before).add(key));
      else setHidden({ key, title: heading.textContent });
    });
    watch.observe(heading);
    return () => watch.disconnect();
  }, [key, at]);
  const now = next && hidden?.key === key ? { ...next, title: next.says ?? hidden!.title } : undefined;
  // It can go by itself, as after an answer in another window. A finger on its way must not reach what is beneath it.
  const [line, setLine] = useState(now);
  if (now && !line) setLine(now);
  const over = line !== undefined && line.key !== now?.key;
  useEffect(() => {
    if (!over) return undefined;
    const timer = setTimeout(() => setLine(undefined), 700);
    return () => clearTimeout(timer);
  }, [over]);
  if (!line) return null;
  return (
    <div role="status" className={cn(cardVariants({ tone: line.says === undefined ? "needs" : "calm" }), "sticky bottom-3 z-10 flex flex-wrap items-center justify-between gap-x-3 gap-y-2 py-2.5 shadow-pop")}>
      <p className="line-clamp-2 min-w-0 wrap-anywhere"><Inert text={line.title} /></p>
      <Button variant="outline" disabled={over} focusableWhenDisabled onClick={() => {
        if (line.at === "happened") openActivity();
        document.getElementById(line.at)?.focus();
      }}>{line.says === undefined ? "Show the question" : "Show what happened"}</Button>
    </div>
  );
}

/** What the owner lets happen at one place could be forbidden at the other one. */
function Moved({ artifact, place, was }: { artifact: Artifact; place: string; was: string }) {
  const change = useChange();
  const shown = useShown({ place, byItself: artifact.byItself ?? [] }, { place: "where it is", byItself: actsChanged });
  return (
    <section className={cardVariants({ tone: "needs" })} aria-label="It is somewhere else now">
      <p><b className="font-semibold">It was in <Inert text={was} />, and now it is in <Inert text={place} />.</b> Only you can act here until you confirm the new place.</p>
      <ActsThen of={artifact.byItself ?? []} />
      <Act change={change} shown={shown} look="go" onAct={({ place: seen, byItself }) => void change.send<Artifact, ConfirmPlace>(`${paths.artifact(artifact.id)}/place`, { place: seen, byItself }, { say: "What you chose for this place counts now", shows: paths.read.artifact(artifact.id), focus: "artifact" })}>This is right</Act>
    </section>
  );
}

/** So many fields are in sight at first. What needs attention stands first. */
const FACTS = 6;

/** What Orchard knows, in a quiet two-column table. A panel can add to it and never hide it. */
function Fields({ of, basis }: { of: ArtifactField[]; basis?: string | undefined }) {
  const sorted = orderedFields(of);
  const [all, setAll] = useState(sorted.length <= FACTS + 2);
  const shown = all ? sorted : sorted.slice(0, FACTS);
  return (
    <div className="grid justify-items-start gap-1 px-4 py-2">
      <dl className="grid w-full grid-cols-[minmax(0,1fr)] divide-y divide-border/60 text-sm" aria-label="How it is now">
        {shown.map((field) => (
          <div key={field.name} className="grid grid-cols-[minmax(0,1fr)] gap-x-4 gap-y-0.5 py-2 sm:grid-cols-[12rem_minmax(0,1fr)]">
            <dt className="font-normal text-muted-foreground"><Inert text={field.title} /></dt>
            <dd className="min-w-0 font-medium text-foreground">{field.name === basis && typeof field.value === "string" ? <Revision value={field.value} /> : <FieldValue field={field} />}</dd>
          </div>
        ))}
      </dl>
      {sorted.length > FACTS + 2 && (
        <Button variant="link" className="h-auto px-0 py-1 text-sm" aria-expanded={all} onClick={() => setAll(!all)}>
          {all ? "Show fewer facts" : `Show ${sorted.length - FACTS} more facts`}
        </Button>
      )}
    </div>
  );
}

/** The program of this artifact type does not run, so nothing here gets newer. */
function KindRests({ kind, name, id }: { kind: Kind | undefined; name: string; id: string }) {
  return (
    <p className="note"><b>{kind ? <>The files of “<Inert text={name} />” wait for your yes.</> : <>The artifact type “<Inert text={name} />” is not there any more.</>}</b> Nothing here gets newer until then. {kind && <a href={href(["artifact-types", id])}>Look at its files</a>}</p>
  );
}

/** Somebody else ended the draft, or there is another version since. The yes is to that one alone, so a later one asks again. */
function WasDraft({ artifact, after: { again, byItself: acts, beforeUpdate }, primary }: { artifact: Artifact; after: NonNullable<Artifact["afterDraft"]>; primary: boolean }) {
  const change = useChange();
  const shown = useShown({ version: artifact.version ?? "", reading: artifact.reading, again, byItself: acts }, { reading: "what stands there", version: "what stands there", again: "it was a draft again", byItself: actsChanged });
  return (
    <section className={cardVariants({ tone: "needs" })} aria-label="It was a draft">
      <p><b className="font-semibold">{beforeUpdate ? "An update ended your earlier approval. Please look again." : "It was a draft, or can have been one, so your rules rest here."}</b> {beforeUpdate ? "Your yes counts for what is here now" : "Look at what is there now"}{artifact.version && <>, <code>{versionSaid(artifact.version)}</code></>}.{!beforeUpdate && " Your yes counts for exactly that."}</p>
      <ActsThen of={acts} />
      <Act change={change} shown={shown} look={primary ? "go" : "plain"} onAct={(was) => void change.send<Artifact, YesAfterDraft>(`${paths.artifact(artifact.id)}/after-draft`, was, { say: "Your rules count here now", shows: paths.read.artifact(artifact.id), focus: "artifact" })}>Let my rules act</Act>
    </section>
  );
}

/** An agent linked it, or Orchard did for one that the owner opened or that an action made. Until the owner says yes, no rule counts for it. */
function Confirm({ link, artifact }: { link: ArtifactLink; artifact: Artifact }) {
  const from = link.madeBy;
  const change = useChange();
  const byItself = link.byItself ?? [];
  const lead = link.lead ?? [];
  const worker = link.worker ?? [];
  const shown = useShown(
    { number: link.number, role: link.role, wants: link.wants, phaseId: link.phaseId, byItself, lead, worker, endsYes: !!link.confirmEndsYes },
    { number: "how it is linked", role: "its role", wants: "what the task hears", phaseId: "the phase",
      byItself: actsChanged, lead: leadChanged, worker: workerChanged, endsYes: "what happens to your approval" },
  );
  const actions = [...byItself, ...lead.map((one) => ({ ...one, who: "lead" as const })), ...worker.map((one) => ({ ...one, who: "worker" as const }))];
  return (
    <section className={cardVariants()} aria-label="A link that you did not make">
      <p>{from ? <><b className="font-semibold"><Quote text={from.action} /> made this</b> at <a href={href(["tasks", link.taskId], { panel: artifactPanel(link.taskId, from.artifactId) })}><Inert text={from.artifact} /></a>, so Orchard linked it.</> : <><b className="font-semibold">{link.by === "owner" ? "Orchard" : link.by === "lead" ? "The Lead" : "A worker"} linked this</b> as <Quote text={link.role} />.</>} Your rules do not count for it before you say that it belongs here.</p>
      {link.confirmEndsYes && <p>Confirming changes the rules you approved. They need your approval again.</p>}
      <ActsThen of={actions} />
      <Act change={change} shown={shown} look="go" onAct={({ phaseId, ...read }) => void change.send<Artifact, ChangeLink>(paths.link(link.id), { ...read, ...(phaseId !== undefined && { phaseId }) }, { say: "It belongs to this task", shows: paths.read.artifact(artifact.id) })}>It belongs here</Act>
    </section>
  );
}

/** Tells the Host once what stood on this page, and keeps for this visit what was new when it opened. */
function useSeen({ id, unseen, news }: Artifact): number {
  const host = useHost();
  const { online } = useStatus();
  const newest = news[0]?.id;
  // What came of an action through Orchard is never unseen.
  const [before] = useState(() => (unseen === 0 ? newest ?? 0 : news.filter(({ actionId }) => actionId === undefined)[unseen]?.id ?? 0));
  const said = useRef(0);
  useEffect(() => {
    if (!unseen || !online || newest === undefined || newest <= said.current) return undefined;
    const tell = () => {
      if (document.hidden) return;
      said.current = newest;
      void host.change<Artifact, SeeNews>(`${paths.artifact(id)}/seen`, { newest }, paths.read.artifact(id)).then(({ kind }) => { if (kind === "ignored" || kind === "unknown") said.current = 0; });
    };
    // Whoever only passes by has read nothing.
    const timer = setTimeout(tell, 1200);
    document.addEventListener("visibilitychange", tell);
    return () => { clearTimeout(timer); document.removeEventListener("visibilitychange", tell); };
  }, [host, id, unseen, online, newest]);
  return before;
}

export function Entry({ entry: { by, byId, text, place, at, sort, link, edited, ours, olderVersion, replyTo }, outside }: { entry: ArtifactEntry; outside?: boolean }) {
  const address = openableAddress(link);
  return (
    <div className="grid gap-1 border-l-3 border-input pl-3">
      <p className="flex flex-wrap gap-x-2 text-sm text-muted-foreground">
        <b className="font-semibold text-foreground">{by ? <Inert text={by} /> : "Somebody"}</b>{by && byId && by !== byId && <span>(<Inert text={byId} />)</span>}<Inert text={sort} />{place && <code className="wrap-anywhere"><Inert text={place} /></code>}{at && <When at={at} />}{edited && <span>edited</span>}{ours && <span>{replyTo ? "answered through Orchard" : "through Orchard"}</span>}{olderVersion && <span>about <code>{versionSaid(olderVersion)}</code>, an older version</span>}
      </p>
      <p className="whitespace-pre-wrap wrap-anywhere"><Inert text={text} /></p>
      {address !== undefined && outside && <><Address url={address} /><LinkOutside url={address} className="link min-h-6 justify-self-start text-sm touch:min-h-touch">Open outside<span className="sr-only">: <Inert text={by ?? sort} /></span></LinkOutside></>}
    </div>
  );
}

const ofVersion = ({ is, version }: ArtifactNews) => is !== undefined && is === version;

const changed = (news: ArtifactNews) => {
  const { was, is } = news;
  if (was === undefined || is === undefined) return undefined;
  const said = (one: string | number | boolean) => (ofVersion(news) ? versionSaid(String(one)) : valueSaid(undefined, one));
  return `${said(was)} → ${said(is)}`;
};

type Line = { key: string; at: string; news: ArtifactNews[]; action?: ArtifactAction };
const AT_FIRST = 4;
/** An action that ends goes up to where it ended, and is an update there. */
const stands = ({ key, at }: Line) => `${key} ${at}`;

/** One change is one line: an action with what came of it, or else what one reading found. What somebody wrote stands alone. */
function linesOf({ news, actions }: Artifact): Line[] {
  const lines = new Map<string, Line>(actions.filter(({ state }) => state !== "asks").map((action) => [action.id, { key: action.id, at: action.endedAt ?? action.decidedAt ?? action.at, action, news: [] }]));
  for (const one of news) {
    const key = one.actionId ?? (one.entry ? `n${one.id}` : `r${one.reading}`);
    const line = lines.get(key);
    if (line) line.news.push(one);
    else lines.set(key, { key, at: one.at, news: [one] });
  }
  return [...lines.values()].sort((a, b) => b.at.localeCompare(a.at));
}

function UpdateLine({ line: { at, news, action }, fresh, badge = true, artifact, kind, of, again }: {
  line: Line; fresh: boolean; badge?: boolean; artifact: Artifact; kind: Kind | undefined; of: (name: string) => KindAction | undefined; again: ((question: Question) => void) | undefined;
}) {
  const versions = news.filter(ofVersion);
  // How a request ended stands in its own line already.
  const others = news.filter((one) => !ofVersion(one) && !(action && one.request));
  const said = others.length || action ? others : versions;
  return (
    <li className="grid grid-cols-[.5rem_minmax(0,1fr)_auto] items-baseline gap-x-3 gap-y-1 text-sm">
      <span aria-hidden="true" className={cn("size-2 rounded-full", action ? actionColor(action) : fresh ? "bg-working" : "bg-border")} />
      <div className="grid min-w-0 gap-1">
        {action && <Did action={action} of={of(action.action)} artifact={artifact} kind={kind} again={again} />}
        {said.map((one, i) => (
          <p key={one.id} className={action ? "text-muted-foreground" : undefined}>
            <span className={action ? undefined : "font-semibold"}><Inert text={one.says} /></span>
            {fresh && badge && i === 0 && <> <span className="ml-1 rounded-full bg-working-soft px-1.75 text-xs font-semibold text-working">New</span></>}
            {one.request?.outcome !== undefined && <span className="text-muted-foreground"> · <Inert text={outcomeSaid(one.request.outcome, kind)} /></span>}
            {!ofVersion(one) && changed(one) && <span className="text-muted-foreground"> · <Inert text={changed(one)!} /></span>}
          </p>
        ))}
        {news.map(({ id, entry }) => entry && <p key={id} className="line-clamp-2 text-muted-foreground">{entry.by && <><Inert text={entry.by} />: </>}<Quote text={entry.text} /></p>)}
        {versions.some(changed) && <More title={<span className="text-sm font-normal">Its version</span>}>{() => versions.map((one) => <p key={one.id} className="text-sm"><Inert text={one.says} />: <code><Inert text={changed(one)!} /></code></p>)}</More>}
      </div>
      <span className="text-xs text-muted-foreground"><When at={at} /></span>
    </li>
  );
}

/** What happened outside and what Orchard did there, with whose yes it was. Folded by default. */
function Happened({ open, setOpen, artifact, kind, newest, of, again, lines }: {
  open: boolean; setOpen: (next: boolean) => void; artifact: Artifact; kind: Kind | undefined; newest: number; of: (name: string) => KindAction | undefined; again: ((question: Question) => void) | undefined; lines: Line[];
}) {
  // A line that was shown stays while the page is open. The browser holds the page still by a line in sight, and lets go if that one goes.
  const [folded, setFolded] = useState(() => new Set(lines.slice(AT_FIRST).map(stands)));
  const earlier = lines.filter((line) => folded.has(stands(line)));
  const last = lines.find(({ action }) => action)?.action;
  return (
    <details open={open} onToggle={(e) => { if (e.target === e.currentTarget) setOpen(e.currentTarget.open); }}>
      <Summary>
        <span id="happened" tabIndex={-1}>What happened</span>{" "}
        <span className="font-normal text-muted-foreground">({lines.length})</span>
      </Summary>
      <div className="grid grid-cols-[minmax(0,1fr)] justify-items-start gap-3 pt-1 pb-3 pl-5.5">
        {artifact.beganAgainAt && <p className="text-sm text-muted-foreground">Its type changed <When at={artifact.beganAgainAt} />, so Orchard compares anew since then. What happened right before is missing.</p>}
        {lines.length === 0 ? <p className="text-sm text-muted-foreground">Nothing since it was linked.</p> : (
          <ol className="grid w-full list-none gap-3">
            {lines.filter((line) => !earlier.includes(line)).map((line) => {
              const fresh = line.news.some(({ id, actionId }) => actionId === undefined && id > newest);
              return <UpdateLine key={line.key} line={line} fresh={fresh} artifact={artifact} kind={kind} of={of} again={line.action === last ? again : undefined} />;
            })}
          </ol>
        )}
        {earlier.length > 0 && <Button variant="outline" size="sm" onClick={() => setFolded(new Set(earlier.slice(20).map(stands)))}>Show {Math.min(20, earlier.length)} earlier</Button>}
      </div>
    </details>
  );
}

const ENDED: Record<Exclude<ArtifactAction["state"], "asks">, string> = {
  running: "is working", asked: "was asked for", did: "", refused: "was refused", unsure: "may have happened", did_not: "did not happen", declined: "was dismissed", outdated: "was not sent in time",
};

function Did({ action, of, artifact, kind, again }: { action: ArtifactAction; of: KindAction | undefined; artifact: Artifact; kind: Kind | undefined; again: ((question: Question) => void) | undefined }) {
  const { state, title, says, why } = action;
  const failed = state === "refused" || state === "did_not";
  const request = state === "asked" || failed ? action.request : undefined;
  const mayTry = request ? request.state === "failed" && !isOpen(action) : failed || state === "outdated";
  const by = state === "did" || state === "asked" || state === "unsure" || state === "running" ? allowedBy(action) : "";
  const input = inputSaid(action.input, of, artifact);
  return (
    <>
      <p><b className="font-semibold"><Inert text={title} /></b> {request ? <Inert text={requestSaid(request)} /> : ENDED[state as keyof typeof ENDED]} {by && <span className="text-muted-foreground">{by}</span>}{state === "running" && <span className="text-working"> …</span>}</p>
      {says && <p className={request && "text-sm text-muted-foreground"}><Inert text={says} /></p>}
      {request && <CameOf request={request} kind={kind} version={action.version} />}
      {(state === "outdated" || (state === "refused" && !request)) && why && <p className="text-muted-foreground"><Inert text={why} /></p>}
      {action.rule && <p className="text-sm text-muted-foreground">Your rule: <Inert text={action.rule} /></p>}
      {input && state !== "did" && <p className="line-clamp-2 text-sm text-muted-foreground"><Inert text={input} /></p>}
      {/* Often only the version was another one. What the owner wrote for it is not lost. */}
      {of && again && !action.mergeStopped && !action.rule && impossible(of, artifact) === undefined && mayTry && <button type="button" className="link min-h-6 justify-self-start text-sm touch:min-h-touch" onClick={() => again({ action: of, input: action.input, from: "you", after: action.id })}>Try it again…</button>}
    </>
  );
}

/** Words of others go to no agent before the owner read them. */
function Held({ at: { linkId, held, asksAgain }, artifact, task, primary = true }: { at: TaskArtifact; artifact: Artifact; task: Task; primary?: boolean }) {
  const change = useChange();
  const ids = held.map(({ id }) => id);
  const shown = useShown({ ids }, { ids: "what somebody wrote there" });
  const over = task.phaseDetails.every(isFinished);
  const people = [...new Map(held.flatMap(({ entry }) => (entry?.byId ? [[entry.byId, entry.by ?? entry.byId] as const] : [])))];
  const handle = (send: boolean) => ({ ids: news }: { ids: number[] }) => void change.send<Artifact, HandleNews>(`${paths.link(linkId)}/news`, { news, send }, { say: send ? "The next agent gets it" : "Nobody gets it", shows: paths.read.artifact(artifact.id), focus: "artifact" });
  return (
    <section className={cardVariants({ tone: "needs" })} aria-labelledby={`held-${linkId}`}>
      <div className="grid gap-0.5">
        <h3 id={`held-${linkId}`} tabIndex={-1} className="text-lg font-semibold">{over ? (held.length === 1 ? <Inert text={held[0]!.says} /> : "Updates for you") : "Should an agent read this?"}</h3>
        <p className="text-sm text-muted-foreground">{over ? "Every phase is finished, so this comes to you." : asksAgain ? "Ten times in a row this went on by itself, so Orchard asks you again." : "Somebody else wrote it. An agent reads it as information, and only if you send it."}</p>
      </div>
      <ul className="grid list-none gap-3">{held.map((one) => <li key={one.id}>{one.entry ? <Entry entry={one.entry} /> : <p><Inert text={one.says} /></p>}</li>)}</ul>
      <div className="flex flex-wrap items-start justify-end gap-2">
        <Act change={change} shown={shown} look={over && primary ? "go" : "plain"} onAct={handle(false)}>Dismiss</Act>
        {!over && <Act change={change} shown={shown} look={primary ? "go" : "plain"} onAct={handle(true)}>Send it to the agent</Act>}
      </div>
      {!over && people.length > 0 && <More title="Send it without asking next time">{() => people.map(([id, name]) => <Trust key={id} kindId={artifact.kindId} person={id} name={name} />)}</More>}
    </section>
  );
}

export function Trust({ kindId, person, name, chosen = false }: { kindId: string; person: string | undefined; name: string; chosen?: boolean }) {
  const change = useChange();
  const shown = useShown({ person }, { person: "who it is" });
  // Anybody can choose the name of somebody else, but not their account.
  const who = person !== undefined && person !== name && <span className="font-normal text-muted-foreground"> (<Inert text={person} />)</span>;
  return (
    <Act change={change} shown={shown} onAct={() => void change.send<Kinds, ChoosePerson>(`${paths.kind(kindId)}/people`, { ...(person !== undefined && { person, name }), choose: !chosen }, { say: chosen ? `What ${name} writes waits for you again` : `What ${name} writes goes to agents from now on`, shows: paths.read.kinds })}>
      {chosen ? "Ask me again about" : "Always send what comes from"} <Inert text={name} />{who}
    </Act>
  );
}

const HOWS: How[] = ["wake", "batch", "observe"];

/** What the task hears of it. Folded quietly inside the artifact page. */
function Wants({ link, kind, artifact, task }: { link: ArtifactLink; kind: Kind; artifact: Artifact; task: Task }) {
  const now = Object.fromEntries(kind.events.map(({ name, suggests }) => [name, link.wants.find((one) => one.event === name)?.how ?? suggests])) as Record<string, How>;
  const key = `wants ${link.id}`;
  const [kept, keep] = useDraft<Record<string, How>>(key);
  const chosen = kept ?? now;
  const change = useChange();
  const shown = useShown({ number: link.number, role: link.role, phaseId: link.phaseId }, { number: "what the task hears", role: "its role", phaseId: "the phase" });
  const phase = task.phaseDetails.find(({ id }) => id === link.phaseId);
  const wakes = kind.events.filter(({ name }) => now[name] === "wake").map(({ says }) => says);
  return (
    <More title="What the task hears">{() => (
      <>
        <p className="text-sm text-muted-foreground">{waitsNow(task, artifact.id) ?? (wakes.length ? <>An agent that waits goes on with <Inert text={list([...wakes.slice(0, 3).map((one) => `“${one}”`), ...(wakes.length > 3 ? [`${wakes.length - 3} more`] : [])])} />.</> : "Nothing of it wakes an agent.")} {phase && <>It goes only to <Inert text={phase.name} />.</>}</p>
        <ul className="grid w-full list-none divide-y divide-border text-sm">
          {kind.events.map(({ name, says }) => (
            <li key={name} className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1 py-1.5">
              <span><Inert text={says} /></span>
              <OneOf label={plain(says)} align="end" className="w-auto" value={chosen[name]!} onChange={(how) => keep({ ...chosen, [name]: how })}
                options={HOWS.map((how) => ({ value: how, name: howWord[how] }))} />
            </li>
          ))}
        </ul>
        {!same(chosen, now) && <Act change={change} shown={shown} look="go" onAct={({ number, role, phaseId }) => void change.send<Artifact, ChangeLink>(paths.link(link.id), {
          number, role, wants: kind.events.map(({ name }) => ({ event: name, how: chosen[name]! })), ...(phaseId !== undefined && { phaseId }),
        }, { say: "The task hears it like this from now on", shows: paths.read.artifact(artifact.id), sent: key })}>Save</Act>}
      </>
    )}</More>
  );
}

function waitsNow(task: Task, id: string): ReactNode {
  const phase = task.phaseDetails.find((one) => one.waitsFor && !one.waitsFor.ended && one.waitsFor.on.some(({ artifactId }) => artifactId === id));
  if (!phase?.waitsFor) return undefined;
  return <><b className="font-semibold text-foreground"><Inert text={phase.name} /> waits for this</b>, until <When at={phase.waitsFor.until} /> at the latest.</>;
}

/** What a phase waits for, in the overview of its task. */
export function PhaseWaits({ phase, kept }: { phase: Phase; kept: KeptForPerson[] }) {
  const { waitsFor } = phase;
  if (!waitsFor) return null;
  const { on, until, endsAt, ended, needsTap } = waitsFor;
  return (
    <div className="note" role="status">
      <p>{ended ? <Inert text={ended} /> : <><b><Inert text={phase.name} /> waits for {list(on.map(({ title }) => `“${title}”`))}.</b> {endsAt ? <>An update came, and the wait ends <When at={endsAt} />.</> : <>It ends <When at={until} /> in any case.</>}</>}</p>
      {needsTap && <p><Why text={needsTap} kept={kept} /></p>}
    </div>
  );
}

function Leave({ link, artifact, task, cancel }: { link: ArtifactLink; artifact: Artifact; task: Task; cancel?: () => void }) {
  const change = useChange();
  const shown = useShown({ number: link.number, endsYes: !!link.unlinkEndsYes }, { number: "how it is linked", endsYes: "what happens to your approval" });
  return (
    <div className="grid gap-2.5 text-sm">
      <p>Take <Inert text={artifact.title} /> off this task? Nothing changes outside. The task stops tracking updates from it.</p>
      {artifact.mergeOffer?.taskId === task.id && artifact.mergeOffer.waiting && <p>Taking it off this task ends the merge confirmation. A request already sent can still go through. Its outcome stays on the task.</p>}
      {link.unlinkEndsYes && <p>This changes the rules you approved. They need your approval again.</p>}
      <div className="flex flex-wrap items-end gap-2">
        <Act change={change} shown={shown} look="stop" onAct={(read) => void change.send<Artifact, Unlink>(`${paths.link(link.id)}/unlink`, read, {
          say: `“${artifact.title}” is off this task`, next: (now) => {
            const other = now.afterDraft?.still === false && now.links.find((one) => one.confirmed);
            location.hash = (other ? href(["tasks", other.taskId], { panel: artifactPanel(other.taskId, now.id) }) : href(["tasks", task.id])).slice(1);
          }, focus: "artifacts",
        })}>Take it off</Act>
        {cancel && <Button variant="outline" onClick={cancel}>Cancel</Button>}
      </div>
    </div>
  );
}
