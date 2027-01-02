import { useEffect, useEffectEvent, useRef, useState } from "react";
import * as paths from "../api/paths.ts";
import type { Account, Phase, Task } from "../api/types.ts";
import { cn } from "cn";
import { Button, buttonVariants } from "../components/button.tsx";
import { Square } from "../components/icons.tsx";
import { Decide } from "../frame/Bar.tsx";
import { useRoomForPanel } from "../frame/SidePanel.tsx";
import { Agent, useAgentSays } from "../talk/Agent.tsx";
import { Field, ROUND } from "../talk/Composer.tsx";
import { beside, hasLines } from "../talk/sent.ts";
import { useIsLate } from "../talk/Own.tsx";
import { isWaiting } from "../talk/steps.ts";
import { Tray } from "../talk/Tray.tsx";
import { againOf, atWorkIn, halfOf, keyOf, useEnded, useWays, wayOf } from "../talk/Ways.tsx";
import { Inert } from "../text/Text.tsx";
import { Act, IS_OFF, OldWords, When } from "../ui/parts.tsx";
import { isReviewer } from "../ui/phases.ts";
import { useShown } from "../ui/shown.ts";
import { go, href, openPanel, type Params } from "../ui/route.ts";
import { earlierWords, passages, useChange, useDraft, useHost, useRead, withWords, wordsAbout, type Words } from "../ui/use.ts";
import { accountName, isGoingOn, isRunning, toolWord } from "../ui/words.ts";
import { Silence } from "./Begin.tsx";
import { approved, terms, undecided, whoGets } from "./facts.ts";
import { reopenPanel } from "./OnTask.tsx";
import { reopenKey } from "./Reopen.tsx";
import { asksKey, backKey } from "./Result.tsx";
import { notesOf, notesTo, PhaseLog, ToMade } from "./Shown.tsx";
import { hasArrived, noteKey, takesNotes, useNote } from "./Note.tsx";
import { ProjectWait } from "./ProjectLimits.tsx";
import { NoRoom } from "./NoRoom.tsx";
import type { TaskView } from "./Task.tsx";

/** Who works on the task now, and what is odd about it. What it does stands in its conversation. */
export function AtWork({ phase, view: { task, accounts } }: { phase: Phase; view: Pick<TaskView, "task" | "accounts"> }) {
  const run = phase.run!;
  const account = accounts?.find((one) => one.id === run.accountId);
  const name = accountName(accounts, run.accountId);
  return (
    <section aria-labelledby={`work-${phase.id}`} className="grid grid-cols-[minmax(0,1fr)] gap-1">
      <div className="flex items-center justify-between gap-3">
        <h2 id={`work-${phase.id}`} tabIndex={-1} className="min-w-0 text-base font-normal">
          <Inert text={account ? toolWord[account.kind] : name} /> at work on <Inert text={phase.name} /> since <When at={run.startedAt} />
        </h2>
        {/* The conversation has it for every other worker. This page does not offer that of a reviewer. */}
        {isReviewer(task, phase) && <Stop phase={phase} task={task} word />}
      </div>
      <NoRoom phase={phase} task={task} />
      {run.lastSign && <Silence of={name} lastSign={run.lastSign} />}
    </section>
  );
}

/** The conversation of one step, and while it works the field that tells its agent something. Other steps of the same phase stand above it. */
export function TalkOf({ phase, task, accounts }: { phase: Phase; task: Task; accounts: Account[] | undefined }) {
  // Until an interrupted agent has really ended, there is nobody to tell anything.
  const working = isRunning(phase) && !isGoingOn(phase.run) && task.stage !== "dropped";
  const project = useRead(paths.read.projects).value?.find((one) => one.id === task.projectId);
  const others = task.phaseDetails.filter((one) => one.run && !isReviewer(task, one));
  const account = accounts?.find(({ id }) => id === phase.run?.accountId);
  const [rewords, notes] = [notesOf(phase, task), notesTo(phase)];
  // Once nobody gets them any more, they are only part of what was said.
  const trayed = phase.run !== undefined && !rewords.over && task.stage !== "dropped";
  const waiting = notes.filter(isWaiting);
  const isLate = useIsLate(rewords, notes);
  const now = nowTakes(phase, task);
  useComesBack(backKey(phase), undecided(phase) !== undefined, phase, task);
  useComesBack(reopenKey(phase), phase.status === "done" && phase.result !== undefined, phase, task);
  const [words] = useDraft<Words>(noteKey(phase));
  // Where nobody can write to it, what the owner wrote before still stands there.
  const field = phase.run !== undefined && (working || now.is !== "nobody" || Boolean(words?.text || words?.old));
  return (
    <>
      <h2 id="talk" tabIndex={-1} className="sr-only">What the worker did</h2>
      {others.length > 1 && (
        <nav aria-label="Steps with a thread" className="flex flex-wrap gap-2">
          {others.map((one) => <ToMade key={one.id} what="talk" phase={one} className={cn(buttonVariants({ variant: "outline", size: "sm" }), "text-foreground no-underline aria-[current=true]:bg-accent touch:min-h-touch")}><Inert text={one.name} /></ToMade>)}
        </nav>
      )}
      {phase.run ? <PhaseLog phase={phase} task={task} named={working && account !== undefined} trayed={trayed} /> : <p>Nobody has worked on this yet.</p>}
      {working && <ProjectWait project={project} task={task.id} />}
      {(field || trayed && (waiting.length > 0 || isLate)) && <Decide above={trayed && <Tray to={{ atWork: working, run: phase.run, rewords: { ...rewords, warning: project?.limits?.warning } }} all={notes} waiting={waiting} account={account} />}>{field && (working ? <Tell phase={phase} task={task} account={account} /> : <Later phase={phase} task={task} account={account} now={now} />)}</Decide>}
    </>
  );
}

const OTHER = "To take another agent, stop this one first.";

/** The same field as in a thread. Its agent is no choice: a conversation cannot go on in another tool. */
function Tell({ phase, task, account }: { phase: Phase; task: Task; account: Account | undefined }) {
  const { words, set, change, shown, send, again, waits } = useNote(phase, task);
  const tap = useRef<HTMLButtonElement>(null);
  const id = `tell-${phase.id}`;
  const text = words.text.trim();
  const agent = { of: phase.run ?? {} };
  const { says } = useAgentSays(account, agent);
  const ways = useWays(id, tap, account, atWorkIn(phase.id, phase.run), words.text);
  // One from before this agent began waits for it like any other note.
  const was = again && (wayOf(again) ?? "queue");
  return (
    <div className="grid min-w-0 flex-1 grid-cols-[minmax(0,1fr)] gap-1">
      <OldWords words={words} set={set} />
      <Field id={id} label="Tell the worker something" placeholder="Tell the worker something" busy={change.busy} tap={tap} written={{ text: words.text, told: undefined, set: (text = "") => set({ text }) }} ways={was ? ways.again(was) : ways}
        tools={account && <span title={OTHER} className="min-w-0 px-2"><Agent account={account} {...agent} /><span className="sr-only">. {OTHER}</span></span>}>
        <Stop phase={phase} task={task} />
        <Act {...(was ? againOf(was, ways) : halfOf(ways)!)} button={tap} who={whoGets(account && terms(account), says, keyOf(ways))} change={change} shown={shown} hush={!words.old} onAct={(was) => {
          const way = again ? "queue" : ways.take();
          if (way) void send(was, { focus: [id, "talk"], way });
        }} off={text ? waits : words.old ? "Use what you wrote again, or throw it away." : "Write your message first."} />
      </Field>
    </div>
  );
}

/**
 * What the owner wrote for a decision that is not theirs any more, such as when a check failed and Orchard sent the result back.
 * Nothing shows these words there, so they come back to the thread, as words for something that changed. A decision `stands` as
 * long as the page of the task still has the field for them.
 */
function useComesBack(key: string, stands: boolean, phase: Phase, task: Task) {
  const host = useHost();
  const [kept, keep] = useDraft<Words>(key);
  const [text, old] = [kept?.text.trim() ?? "", kept?.old?.trim() ?? ""];
  const comes = !stands && (text !== "" || old !== "");
  const back = useEffectEvent(() => {
    const told = host.draft<Parameters<typeof hasArrived>[0]>(`${key} sent`);
    const arrived = told?.text === text && hasArrived(told, phase);
    const there = wordsAbout(`${approved(task)?.number}`, host.draft<Words>(noteKey(phase)));
    const all = [...passages(there), ...(text && !arrived ? [text] : []), ...passages(kept!)];
    host.setDraft(noteKey(phase), withWords(there, earlierWords(all)));
    keep(undefined);
    host.setDraft(`${key} sent`, undefined);
  });
  useEffect(() => { if (comes) back(); }, [comes]);
}

type Now =
  /** It was interrupted, and its agent is about to go on. */
  | { is: "changes_over" }
  /** The next worker gets a note. `next` leads to where the owner starts that one, unless Orchard does. */
  | { is: "rests"; next?: string | undefined }
  | { is: "result"; resultId: string }
  /** Something else comes first, and the owner does that elsewhere. */
  | { is: "first"; name: string; at: string }
  | { is: "done"; resultId: string }
  | { is: "nobody"; why: string };

/** What the owner's words to this step can do while no agent works on it. */
function nowTakes(phase: Phase, task: Task): Now {
  const at = (more: Params = {}) => href(["tasks", task.id], { phase: phase.id, ...more });
  if (task.stage === "dropped") return { is: "nobody", why: "This task is dropped, so nobody gets this." };
  if (isGoingOn(phase.run)) return { is: "changes_over" };
  const open = task.requests.filter((one) => one.phaseId === phase.id && one.state === "open");
  const asked = open.find((one) => one.with === "owner") ?? open[0];
  if (phase.status === "asks" && asked) return { is: "first", name: asked.with === "owner" ? "Answer its question" : "See its question", at: at({ question: asked.id }) };
  const { result } = phase;
  if (undecided(phase)) return result!.offer?.with === "lead" ? { is: "first", name: "See the result", at: at() } : { is: "result", resultId: result!.id };
  if (phase.status === "done" && result) return { is: "done", resultId: result.id };
  // Something is in the way, and the page of the task says what.
  if (["blocked", "ready"].includes(phase.status) && takesNotes(phase, task)) return { is: "rests" };
  const itself = phase.goesOn?.holds && !phase.goesOn.stuck || phase.afterLimit?.next === "goes_on" && !phase.afterLimit.stuck;
  if (takesNotes(phase, task)) return { is: "rests", next: itself ? undefined : at() };
  return { is: "nobody", why: "Nobody can get this now. It stays here." };
}

/** The same field while no agent works on the step. What the owner wrote stays in it until they send it or take it along. */
function Later({ phase, task, account, now }: { phase: Phase; task: Task; account: Account | undefined; now: Now }) {
  const { words, set, change, shown, send, again, waits, reaches } = useNote(phase, task);
  const host = useHost();
  const room = useRoomForPanel();
  const tap = useRef<HTMLButtonElement>(null);
  const id = `tell-${phase.id}`;
  const text = words.text.trim();
  const ended = useEnded(id, tap, words.text, now.is === "changes_over");
  // The first try can still have arrived, and then these words are there already.
  const unsure = waits ?? (again && (now.is !== "rests" || again.interrupt) ? "It is not known whether you sent this already. Change it to use it here." : undefined);
  const off = unsure ?? (text ? undefined : words.old ? "Use what you wrote again, or throw it away." : "Write your message first.");
  /** They go to where the owner decides, and nothing is sent. */
  const takeAlong = (key: string, about: string, stands = "") => {
    const there = wordsAbout(about, host.draft<Words>(key));
    const before = there.text || stands;
    host.setDraft(key, withWords(there, { text: hasLines(before, text) ? before : beside(before, text) }));
    set({ text: "" });
  };
  const plain = (name: string, why: string | undefined, onTap: () => void) => (
    <>
      <Button ref={tap} variant={why ? "outline" : "default"} className={IS_OFF} aria-disabled={why !== undefined} aria-describedby={why && `${id}-why`} title={why} onClick={() => { if (why === undefined) onTap(); }}>{name}</Button>
      {/* As with every other button. An empty field says it itself. */}
      {why && <span id={`${id}-why`} className={text ? "hint order-first basis-full" : "sr-only"}>{why}</span>}
    </>
  );
  const link = (to: string, name: string) => <a className={cn(buttonVariants({ variant: "outline" }), "no-underline")} href={to}>{name}</a>;
  // There is nothing to write here, but what stands here stays.
  const [had] = useState(text !== "" || words.old !== undefined);
  if (now.is === "first" && !had && !text && words.old === undefined) return link(now.at, now.name);
  return (
    <div className="grid min-w-0 flex-1 grid-cols-[minmax(0,1fr)] gap-1">
      <OldWords words={words} set={set} />
      <Field id={id} label="Tell the worker something" placeholder="Tell the worker something" busy={change.busy} tap={tap} written={{ text: words.text, told: undefined, set: (text = "") => set({ text }) }}
        ways={ended} tools={account && <span className="min-w-0 px-2"><Agent account={account} of={phase.run ?? {}} /></span>}>
        {now.is === "changes_over" ? <><Stop phase={phase} task={task} />{plain("Send", "You interrupted it. You can send this once it goes on.", () => undefined)}</>
          : now.is === "rests" ? (
            <>
              {now.next && link(now.next, "Continue…")}
              <Act look="go" button={tap} change={change} shown={shown} hush={!words.old && unsure === undefined} off={reaches ? off : "Approve the brief first."} onAct={(was) => void send(was, { focus: [id, "talk"] })}>Leave a note</Act>
            </>
          ) : now.is === "result" ? plain("Ask for changes…", off, () => {
            // What the Lead would ask for stands in that field already.
            takeAlong(backKey(phase), now.resultId, phase.result?.offer?.repair);
            host.setDraft(asksKey(phase), now.resultId);
            // Without room for both, this thread would cover it.
            go(href(["tasks", task.id], { phase: phase.id }), { opened: true, closes: !room });
          })
          : now.is === "first" ? link(now.at, now.name)
          : now.is === "done" ? plain("Reopen…", off, () => { takeAlong(reopenKey(phase), now.resultId); openPanel(reopenPanel(task, phase)); })
          : plain("Send", now.why, () => undefined)}
      </Field>
    </div>
  );
}

/** One tap, as in the other conversations. The menu of the task says more and asks once more. On the page it is a quiet `word`. */
export function Stop({ phase, task, word = false }: { phase: Phase; task: Task; word?: boolean }) {
  const change = useChange(`phase ${phase.id}`);
  const { generation, accountId } = phase.run!;
  const shown = useShown({ run: { generation, accountId } }, { run: "which worker this is" });
  return (
    <Act {...(word ? { size: "sm" } : { className: ROUND, hush: "all" })} title={phase.save ? "Stop. Everything up to its last save is kept" : "Stop. It has not saved anything yet"} change={change} shown={shown} onAct={(was) =>
      void change.send(`${paths.phase(phase.id)}/stop`, { generation: was.run.generation }, { say: `${phase.name} was stopped`, shows: paths.read.task(task.id), focus: ["talk", "title"] })}>
      <Square className="fill-current" /><span className={word ? "" : "sr-only"}>Stop</span>
    </Act>
  );
}
