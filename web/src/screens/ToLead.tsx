import { ProjectWait } from "./ProjectLimits.tsx";
import { useEffect, useEffectEvent, useLayoutEffect, useRef, type ReactNode } from "react";
import { LONGEST_MESSAGE } from "../api/generated.ts";
import * as paths from "../api/paths.ts";
import type { Agent, BeginWithLead, Begun, LeadMessage, Project, WriteToLead } from "../api/types.ts";
import { THREAD_TASK, DRAFT_GONE, DraftChip, Composer, madeFor, type Begins, Field as Words, isWhatWasSent, received, Known, Note, notesOf, ROUND, SEND, sentAt, Tool, type HandedOver, type IsAbout, type WithDraft, type Written } from "../talk/Composer.tsx";
import { beside, giveBack, hasLines, letGo, original, sentAway, startOf, tappedOf, toldOf } from "../talk/sent.ts";
import { useAgentSays } from "../talk/Agent.tsx";
import { nextAs } from "../talk/models.ts";
import { isWaiting } from "../talk/steps.ts";
import { seenWith } from "../talk/Ways.tsx";
import { comesNew } from "../ui/moved.ts";
import { Act, Wait } from "../ui/parts.tsx";
import { ProjectName } from "../ui/project.tsx";
import { href, NEW } from "../ui/route.ts";
import { both, useNothingShown, useShown } from "../ui/shown.ts";
import { focusOn, useChange, useDraft, useHost, useRead, useRenewing, useSending, useStatus } from "../ui/use.ts";
import { tooLong } from "../ui/words.ts";
import { leadPanel } from "./about.ts";
import { NotListed } from "./AgentLine.tsx";
import { askingFirst } from "./AskAgain.tsx";
import { sentAsks } from "./Asks.tsx";
import { accountsChanged, billChanged, chosenAccount, notReady, pauseFor, terms, whoGets } from "./facts.ts";
import { aimMeant, sentAim, wrongAim } from "./InitiativeForm.tsx";
import { theLead, useToLead } from "./LeadRun.tsx";
import { LeadTool } from "./LeadTalk.tsx";
import { useAccounts } from "./Limit.tsx";
import { ModelPicker } from "./ModelPicker.tsx";
import { useProjectForm, type ProjectDraft } from "./NewProject.tsx";

// Where the owner says what they want: one field to the Lead of a project. If the project has no Lead yet, or is not there yet,
// they choose the model right here, and the tap that sends makes what is missing. See docs/decisions/003-dispatch.md.

/** The field. Whoever has just chosen another project goes on there. */
export const WISH = "wish";

/** Where the owner's words go: to a project, or to one that the tap makes. Absent until they say. */
export type Where = { project: Project } | typeof NEW | undefined;

/** What the owner chose beside their words, for as long as these are not sent. */
interface Start extends ProjectDraft {
  agent?: Agent;
}
/** What is undefined goes back to what Orchard chooses. */
type Changes = { [K in keyof Start]?: Start[K] | undefined };
/**
 * A tap that nobody knows the end of. Only the very same one is safe to repeat, so its ID is kept with it, also over a reload.
 * `newest` is what the Lead's conversation had by then.
 */
interface Tapped { requestId: string; prompt?: string; body: Omit<BeginWithLead, "requestId">; newest: number }

export const useStart = (key: string) => useDraft<Start>(startOf(key));
const sentFrom = (key: string) => `${paths.beginnings} ${key}`;

/** Where such a tap went, if nobody knows its end: a project's ID, or "new". Until then these words go nowhere else. */
export function useBegunIn(key: string): string | undefined {
  const [tapped] = useDraft<Tapped>(tappedOf(key));
  const [only] = useDraft(`${startOf(key)} sent`);
  return only ? NEW : tapped && (tapped.body.projectId ?? NEW);
}

/** The account that the owner chose for a Lead that is not there yet, and up to where a thread went with it if nobody knows the end of that tap. */
export function useChosenLead(key: string): { accountId: string | undefined; newest: number | undefined } {
  const [start] = useStart(key);
  const [tapped] = useDraft<Tapped>(tappedOf(key));
  return { accountId: tapped?.body.accountId ?? start?.agent?.accountId, newest: tapped?.body.thread?.newest };
}

/** Adds the owner's words for one thing to those for another, with what they chose there. Nothing that stands there is lost. */
export function moveWords(host: ReturnType<typeof useHost>, from: string, to: string): void {
  host.catchUp(to);
  const words = host.draft<string>(from) ?? "";
  if (words.trim()) seenWith(from, to, !host.draft<string>(to)?.trim());
  addWords(host, to, words);
  const start = host.draft<Start>(startOf(from));
  const there = host.draft<Start>(startOf(to));
  if (start && !there) host.setDraft(startOf(to), start);
  else if (start?.context?.trim() && !hasLines(there?.context ?? "", start.context)) addWords(host, to, start.context);
  for (const one of [from, startOf(from)]) host.setDraft(one, undefined);
}
export function addWords(host: ReturnType<typeof useHost>, to: string, words: string): void {
  host.catchUp(to);
  const there = host.draft<string>(to) ?? "";
  if (words.trim() && !hasLines(there, words)) host.setDraft(to, beside(there, words));
}

interface Goes {
  where: Where;
  label: string;
  /** Why nothing goes out without words. */
  without: string;
  written: Written;
  /** As long as nobody needs to know more. */
  quiet?: boolean;
  /** Afterwards, if the owner is still here. `made` is the initiative that the tap made. */
  next: (project: string, made?: string) => void;
  /** What stands first in the line below the words. */
  tools?: ReactNode;
  id?: string;
  thread?: HandedOver;
  standalone?: boolean;
  draft?: WithDraft | undefined;
  initiative?: { id: string; name: string; off?: string | undefined } | undefined;
  begins?: Begins | undefined;
  /** What a message was about that did not arrive. */
  back?: (about: IsAbout["of"]) => void;
  /** They chose one that they have, in place of a new one. */
  take?: (project: string) => void;
}

/** One field to the Lead, on a page that is not its conversation. */
export function ToTheLead(goes: Goes) {
  const { where, written, id = WISH } = goes;
  const begun = useBegunIn(written.key);
  const host = useHost();
  // When the project form goes away, put its context where the owner can still edit it.
  useLayoutEffect(() => {
    if (!where || where === NEW || begun || written.told) return;
    const key = startOf(written.key);
    const { context, ...rest } = host.draft<Start>(key) ?? {};
    if (!context?.trim()) return;
    written.set(beside(written.text, context));
    host.setDraft(key, Object.keys(rest).length ? rest : undefined);
  }, [where, begun, written, host]);
  const lead = where !== undefined && where !== NEW && begun === undefined ? where.project.lead : undefined;
  return lead ? <HasLead {...goes} project={(where as { project: Project }).project} /> : <Hands to={id}><FirstWords {...goes} /></Hands>;
}

/** Once the Lead is there, its field takes the place of the one in here, and the owner can be writing in that. */
function Hands({ to, children }: { to: string; children: ReactNode }) {
  const box = useRef<HTMLElement>(null);
  useLayoutEffect(() => {
    const own = box.current;
    return () => {
      // useGoesOnTyping already hands the field over before the next key. A second focus
      // after the next frame would reopen a keyboard the owner just dismissed.
      const active = document.activeElement;
      if (active && active.id !== to && own?.contains(active)) focusOn(to, undefined, active);
    };
  }, [to]);
  return <section ref={box} aria-label="Write to the Lead" className="grid w-full grid-cols-[minmax(0,1fr)] gap-4">{children}</section>;
}

/** What else a start gives to the Lead, where one does not see it. */
const Also = ({ project, talk }: { project: Project["id"]; talk: LeadMessage[] }) => talk.some(isWaiting) &&
  <p>The Lead also gets what you wrote to it before and what has no answer yet. It stands in <a className="text-primary" href={href(["projects", project], { panel: leadPanel(project) })}>its thread</a>.</p>;

function HasLead({ project, label, without, written, quiet = false, next, back, tools, id = WISH, thread, draft, initiative, begins }: Goes & { project: Project }) {
  const host = useHost();
  const change = useChange(undefined, true);
  const accounts = useAccounts().value;
  const said = useRead(paths.read.leadTalk(project.id));
  const talk = said.value;
  const nothing = useRef<HTMLButtonElement>(null);
  const lead = project.lead!;
  const field = { id, label, placeholder: label, written };
  // Before what was said is here, nobody knows what the Lead gets with it.
  const account = talk && accounts?.find((one) => one.id === lead.accountId);
  const rests = useToLead(project.paused, lead, account);
  const at = sentAt({ talk: paths.read.leadTalk(project.id) }, written.key, begins);
  const sending = useSending(at);
  // As in `Composer`, which has nothing to stand below here.
  const letsGo = () => {
    host.forget(at);
    giveBack(host, written.key, written.told);
    written.tell(undefined);
    focusOn(id);
    if (written.told?.about) back?.(written.told.about);
  };
  if (!talk && said.refusal) return (
    <Hands to={id}>
      <Words {...field} busy={sending} tap={nothing} tools={tools} undo={letsGo}>{null}</Words>
      <Wait of={said} what="what you and the Lead wrote">{() => null}</Wait>
    </Hands>
  );
  return (
    <>
      {talk && !quiet && <Also project={project.id} talk={talk} />}
      <ProjectWait project={project} />
      <Composer {...field} to={theLead(project, lead)} talk={talk} change={change} without={without} next={(arrived) => next(project.id, madeFor(arrived))} {...(back && { back })} {...(thread && { thread })} draft={draft} initiative={initiative} begins={begins}
        {...rests} tools={<>{tools}<LeadTool project={project} lead={lead} /></>} />
      {account && (notReady(account) !== undefined || account.limit) && written.text && <Stays />}
    </>
  );
}

/** So that nobody fears for their words, or waits for Orchard to send them. */
const Stays = () => <p className="text-sm text-muted-foreground">Your words stay here until you send them. Orchard never sends them by itself.</p>;

/** Whether the tap arrived whose answer was lost. Then its words are in a conversation, and nothing is left to send. */
function useArrival(key: string, next: Goes["next"]): boolean {
  const host = useHost();
  const [tapped] = useDraft<Tapped>(tappedOf(key));
  const at = sentFrom(key);
  const sending = useSending(at);
  const projects = useRead(tapped && paths.read.projects).value;
  const { projectId, project: fresh } = tapped?.body ?? {};
  const found = projects?.find((one) => one.lead && (fresh
    ? one.repo === fresh.folder && one.base === (fresh.checkout?.base ?? "main") && (!fresh.checkout || one.git === fresh.checkout.git)
    : one.id === projectId));
  const said = useRead(found && paths.read.leadTalk(found.id));
  const arrived = tapped && !sending && found && said.value?.findLast((one) => one.from === "owner" && one.n > tapped.newest && isWhatWasSent(one, { ...tapped.body, requestId: tapped.requestId }));
  const to = arrived ? found!.id : undefined;
  const made = arrived ? madeFor(arrived) : undefined;
  useEffect(() => {
    if (to !== undefined) {
      host.forget(at);
      sentAway(host, key, tappedOf(key));
      next(to, made);
    }
  }, [host, key, at, to]);
  return to !== undefined;
}

/**
 * The Lead can be gone since a tap to it whose answer was lost. The Host still knows such a tap by its ID, so the page offers the
 * very same one again. Of one without an ID the conversation says whether it arrived, and if not, the words are the owner's again.
 */
function useLeftOver(project: Project | undefined, { key, told, tell }: Written, begins: Begins | undefined, next: Goes["next"]) {
  const host = useHost();
  const id = project?.id;
  const to = paths.read.leadTalk(id ?? "");
  const at = sentAt({ talk: to }, key, begins);
  const said = useRead(told && project && to).value;
  const change = useChange(undefined, true);
  const busy = useSending(at) || change.busy;
  const known = !useRenewing() && !busy && said !== undefined;
  const done = () => sentAway(host, key, toldOf(key));
  const free = () => {
    giveBack(host, key, told);
    tell(undefined);
  };
  useEffect(() => {
    if (!told || !known) return;
    const arrived = said.findLast((one) => one.from === "owner" && one.n > told.newest && isWhatWasSent(one, told));
    if (arrived) { done(); next(id!, madeFor(arrived)); }
    else if (told.requestId === undefined) free();
  }, [host, key, told, known, said]);
  if (!told) return undefined;
  const { requestId, receipt: _receipt, prompt: _, ...sent } = told;
  return {
    change: { ...change, busy },
    undo: () => { host.forget(at); free(); },
    again: requestId === undefined ? undefined : () => {
      host.recall(at, sent, requestId);
      void change.send<LeadMessage[], WriteToLead>(to, sent, {
        say: "Your words are with the project", at, again: true, refused: free, done,
        next: (now) => next(id!, madeFor(now.findLast((one) => one.from === "owner" && one.n > sent.newest && received(one, told)))),
      });
    },
  };
}

function FirstWords({ where, label, without, written, quiet = false, next, tools, id = WISH, thread, standalone, draft, initiative, begins, take }: Goes) {
  const { key } = written;
  const at = sentFrom(key);
  const host = useHost();
  const accounts = useAccounts().value;
  const [start = {}, keep] = useStart(key);
  const set = (more: Changes) => {
    const now = Object.fromEntries(Object.entries({ ...host.draft<Start>(startOf(key)), ...more }).filter(([, value]) => value !== undefined));
    keep(Object.keys(now).length ? now : undefined);
  };
  const [tapped, tell] = useDraft<Tapped>(tappedOf(key));
  const arrived = useArrival(key, next);
  const sends = useChange(undefined, true);
  const tap = useRef<HTMLButtonElement>(null);
  const project = where === NEW ? undefined : where?.project;
  const fresh = where === NEW;
  // One that lost its Lead can have a conversation.
  const said = useRead(project && paths.read.leadTalk(project.id)).value;
  const leftOver = useLeftOver(project, written, begins, next);
  // It can also be on its way from before the owner left and came back.
  const sending = useSending(at) || sends.busy;
  const sendingChange = leftOver?.change ?? { ...sends, busy: sending };
  const held = tapped !== undefined || leftOver !== undefined || sendingChange.busy;
  const choose = take && ((project: string) => {
    if (start.agent && !host.draft(startOf(key))) set({ agent: start.agent });
    take(project);
  });
  const form = useProjectForm(startOf(key), fresh, start, set, tapped?.body.project, held, choose);
  const change = { ...sendingChange, busy: sendingChange.busy || form.busy };
  const locked = held || form.busy;
  // A lost tap can still arrive while the page reconnects. Keep its words locked until Send has the same news.
  const { online } = useStatus();
  const pending = tapped ?? written.told;
  const changing = useRef<{ button: HTMLButtonElement; pending: typeof pending } | undefined>(undefined);
  const undo = (button: HTMLButtonElement) => {
    comesNew();
    host.forget(at);
    leftOver?.undo();
    letGo(host, key);
    if (fresh) form.reveal();
    if (button === document.activeElement) focusOn(id);
  };
  const resume = useEffectEvent(undo);
  useEffect(() => {
    const asked = changing.current;
    if (!asked) return;
    if (asked.pending !== pending || arrived || change.busy) changing.current = undefined;
    else if (online) {
      changing.current = undefined;
      resume(asked.button);
    }
  }, [online, pending, arrived, change.busy]);
  const words = tapped ? original(tapped).text ?? "" : written.text;
  const context = fresh && !standalone ? start.context?.trim() : undefined;
  const prompt = words.trim() || (thread ? THREAD_TASK : "");
  const text = context ? beside(prompt, context) : prompt;
  const idle = !text && !draft;
  const { folder } = form;

  const agent = tapped ? { accountId: tapped.body.accountId, ...(tapped.body.asks && { asks: tapped.body.asks }) } : start.agent;
  const account = accounts?.find((one) => one.id === agent?.accountId);
  // As the line below the words says it.
  const { says: model } = useAgentSays(account, { of: nextAs(agent?.asks), listed: true });
  const named = begins || !fresh ? undefined : aimMeant(start.aim);
  const aim = begins?.aim ?? (named && sentAim(named));
  const pause = pauseFor(project);
  const lead = useShown(accounts && {
    warning: project?.limits?.warning, accounts: accounts.map(terms), agent, pause: pause && { pause: pause.pause }, projectId: project?.id,
    newest: said?.at(-1)?.n ?? 0, thread: thread && (tapped?.body.thread ?? { threadId: thread.id, newest: thread.newest }),
    context, initiative: initiative && { id: initiative.id, name: initiative.name }, aim,
  }, {
    accounts: (was, now) => (idle ? billChanged(was.find(({ id }) => id === agent?.accountId), now.find(({ id }) => id === agent?.accountId)) : accountsChanged(was, now, agent?.accountId ?? "")),
    // These the owner chooses themselves, right here. A tap here starts only this Lead.
    agent: () => undefined, pause: () => undefined, newest: () => undefined, aim: () => undefined,
    warning: "the project’s token limit", projectId: () => undefined, context: () => undefined,
    thread: (was, now) => (idle || was?.newest === now?.newest ? undefined : "the thread, which has a new message"),
    initiative: (was, now) => (idle || was?.id !== now?.id || was?.name === now?.name ? undefined : "the name of the initiative"),
  });
  const shown = both(lead, form.shown);
  const off = tooLong("The message", text, LONGEST_MESSAGE) ?? (idle ? without
    : tapped ? undefined
    : leftOver ? (leftOver.again ? undefined : "Off until it is known whether your last tap arrived.")
    : draft?.gone ? DRAFT_GONE
    : where === undefined ? "Choose a project first."
    : fresh && form.off ? form.off
    : !accounts ? "Off until the accounts have loaded."
    : !accounts.length ? "No agent tool was found."
    : !account ? "Choose a model for the Lead first."
    : notReady(account) ?? initiative?.off ?? begins?.off ?? (named && wrongAim(named)));

  const send = (sent: Tapped) => {
    tell(sent);
    host.recall(at, sent.body, sent.requestId);
    void change.send<Begun, BeginWithLead>(paths.beginnings, sent.body, {
      copies: !!sent.body.project?.checkout,
      say: fresh ? "The project is there, and its Lead has started with your words" : begins ? "The initiative is there. The Lead has started with your words" : "The Lead has started and gets your words", at,
      // Whatever became of the page, nothing of this is left to send.
      done: () => sentAway(host, key, tappedOf(key)),
      refused: () => { giveBack(host, key, original(sent)); tell(undefined); if (fresh) form.reveal(); },
      again: tapped !== undefined,
      next: ({ projectId, initiativeId }) => next(projectId, initiativeId),
    });
  };
  const begin = (was: NonNullable<typeof shown.facts>) => {
    const by = was.accounts.find((one) => one.id === was.agent?.accountId);
    if (by) send({ requestId: host.newId(), newest: was.newest, ...(text !== words.trim() && { prompt: words.trim() }), body: {
      ...(was.projectId !== undefined ? { projectId: was.projectId } : { project: was.target! }),
      ...(text && { text }), ...(was.thread && { thread: was.thread }), ...(draft && { draft: draft.number }),
      ...(was.initiative && { initiative: was.initiative.id }), ...(was.aim && { newInitiative: was.aim }),
      ...(was.warning && { warning: was.warning }), ...chosenAccount(by), ...sentAsks(was.agent), ...was.pause,
    } });
  };
  const more = !quiet || !idle;
  const threadOnly = thread && !words.trim();
  const says = fresh ? threadOnly ? "Create and send thread" : "Create and send"
    : threadOnly && project ? "Send thread"
    : !idle && account?.limit ? "Try anyway" : undefined;
  const nothing = useNothingShown();
  const button = {
    look: "go" as const, change, hush: idle, button: tap, who: whoGets(account && terms(account), model, project?.id, fresh && folder, thread?.newest, initiative?.name, pause?.pause), ...(says ? { size: "sm" as const } : { className: ROUND }), ...askingFirst(account),
    about: [notesOf(id, account, project?.paused), thread?.says, draft && `${id}-draft`, fresh && "new-project-what"].filter(Boolean).join(" "),
  };
  const composer = (
    <>
      <Words id={id} label={label} placeholder={label} begins={begins} written={{ text: words, set: written.set, told: pending }} busy={change.busy} tap={tap} draft={draft !== undefined} waits={!!thread}
        above={draft && <DraftChip id={`${id}-draft`} draft={draft} sent={locked} />} undo={({ currentTarget }) => {
          if (online) undo(currentTarget);
          else changing.current = { button: currentTarget, pending };
        }}
        tools={<>{tools}{where !== undefined && accounts && accounts.length > 0 && (
          <Tool account={account}>
            <ModelPicker quiet setting called="Model for the Lead" none="Lead model" accounts={accounts} chosen={agent} onPick={(agent) => set({ agent })} whyNot={notReady} disabled={locked} />
          </Tool>
        )}{project?.paused && <Note of="pause">The project is paused.</Note>}</>}>
        {tapped || leftOver ? <Act key="send" {...button} shown={nothing} off={off} onAct={() => (tapped ? send(tapped) : leftOver?.again?.())}>{says ?? SEND}</Act>
          : idle ? <Act key="send" {...button} second={form.busy} shown={lead} off={without} onAct={() => undefined}>{says ?? SEND}</Act>
          : <Act key="send" {...button} second={form.busy} shown={shown} off={off} onAct={begin}>{says ?? SEND}</Act>}
      </Words>
      <ProjectWait project={project} />
      {more && project && <p><ProjectName of={project} /> has no Lead yet. The Lead sees worker questions before you do.</p>}
      {more && accounts?.length === 0 && <p>No agent tool was found. Look at <a className="text-primary" href={href(["accounts"])}>Agents and plans</a>. Your words stay here.</p>}
      {more && account && (
        <div className="grid grid-cols-[minmax(0,1fr)] justify-items-start gap-2 text-sm">
          <NotListed account={account} asks={agent?.asks} />
          <Known account={account} below />
          {text && (notReady(account) !== undefined || account.limit) && <Stays />}
        </div>
      )}
    </>
  );
  if (!fresh) return composer;
  const only = !aim && !context && (idle || !standalone && !form.shown.changed.length);
  return (
    <>
      {form.fields(!!begins, standalone ? composer : undefined, only)}
      {idle && named && <p>{wrongAim(named) ?? "Write to the Lead to include this initiative."}</p>}
      {!standalone && composer}
    </>
  );
}
