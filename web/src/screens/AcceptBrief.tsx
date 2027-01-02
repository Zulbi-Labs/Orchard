import { TaskActions } from "./TaskActions.tsx";
import { useState, type ReactNode } from "react";
import * as paths from "../api/paths.ts";
import type { AcceptBrief as Accepting, ByItself, Task } from "../api/types.ts";
import { Button } from "../components/button.tsx";
import { Decide, Ways } from "../frame/Bar.tsx";
import { Inert } from "../text/Text.tsx";
import { nameOf, textAt } from "../ui/design.ts";
import { Act } from "../ui/parts.tsx";
import { useShown } from "../ui/shown.ts";
import { useChange, useHost } from "../ui/use.ts";
import { accountName, count, list, stillTemplate } from "../ui/words.ts";
import { StepAgents } from "./StepAgents.tsx";
import { AgentLine } from "./AgentLine.tsx";
import { Stops } from "./Approve.tsx";
import { Plan } from "./Begin.tsx";
import { HeldBack, starting, startingFacts, startingNames, unfinished, useStarting, whyNotItself, whyNotStarting } from "./ByItself.tsx";
import { designChanged, DESIGNS, isHeld, yesFor } from "./facts.ts";
import { Unread } from "./OlderChecks.tsx";
import type { TaskView } from "./Task.tsx";
import { Follows } from "./TaskHead.tsx";
import type { TextDraft } from "./textDraft.ts";
import { HowOften } from "./Tries.tsx";
import { stepsAhead, WholeWay } from "./WholeWay.tsx";

/** What the owner writes in place of the newest brief, while a design goes by an older yes. */
export interface Rewriting {
  /** Where its draft is kept. */
  key: string;
  text: string;
  /** The way out without either. */
  leave: ReactNode;
  /** The button that only saves. It starts nothing. */
  only: ReactNode;
}

export const sendsBrief = (task: Pick<Task, "id">): string => `${paths.task(task.id)}/accept-brief`;

/** The yes to the newest brief: agents may read the repository, ask and design. It lets nobody build. With an `edit`, the same tap saves that as the newest one. */
export function AcceptBrief({ view, off, write, edit }: { view: TaskView; off: string | false; write?: (() => void) | undefined; edit?: Rewriting }) {
  const host = useHost();
  const { task, project, projectUnread, accounts } = view;
  const [later, setLater] = useState(false);
  const change = useChange("task", edit !== undefined);
  const { newest } = textAt(task, "brief");
  const brief = newest!;
  const steps = task.phaseDetails.filter(({ designs }) => designs);
  const undoes = task.designing?.undoes ?? [];
  const generation = new Map(steps.map(({ id, run }) => [id, run?.generation ?? 0]));
  // Another brief also does those again that are done.
  const phases = [...unfinished(task).filter(({ id }) => generation.has(id)), ...steps.filter(({ id }) => undoes.includes(id)).map(({ id, name }) => ({ id, name, generation: generation.get(id)! }))]
    .sort((a, b) => steps.findIndex(({ id }) => id === a.id) - steps.findIndex(({ id }) => id === b.id));
  const itself = useStarting(view, phases);
  const { latest, untouched } = task.design;
  const now = {
    limits: task.limits,
    revision: brief.number, text: brief.text, newest: latest.number, accepted: yesFor(task, DESIGNS), plan: task.plan.version,
    ...startingFacts(task, project, accounts, itself.usual, itself.agent.takes, phases, itself.chosen.all),
    closes: task.requests.filter(({ state }) => state === "open").map(({ id, version, ask }) => ({ id, version, ask })),
    running: steps.filter(({ status }) => status === "working").map((one) => ({ id: one.id, name: one.name, accountId: one.run!.accountId, generation: one.run!.generation })),
    undoes: steps.filter(({ id }) => undoes.includes(id)).map(({ id, name }) => ({ id, name })),
  };
  const { chosen, agent: { draft, picked, keeps, receipt, takes } } = itself;
  const [refused, setRefused] = useState(false);
  const { closes, running, accepted } = now;
  const starts = phases.length > 0;
  const begins = starts && !later;
  const shown = useShown((project || projectUnread) && (itself.sure || !begins) ? now : undefined, {
    limits: "the actions this task allows",
    revision: "the revision", text: "the text", newest: (_, now) => (now === brief.number ? "the newest revision" : "the design, which has a newer version"), accepted: designChanged, plan: "what this task waits for",
    ...startingNames(chosen, picked), ...(!begins && { agent: () => undefined, takes: () => undefined }),
    closes: "the open questions that this closes", running: "the work that this stops", undoes: "what is designed again",
  });
  const agent = accounts?.find((one) => one.id === chosen.accountId);
  const send = (was: typeof now, startsItself?: ByItself) => {
    setRefused(false);
    const number = edit ? was.newest + 1 : was.revision;
    void change.send<Task, Accepting>(sendsBrief(task), {
      ...(was.limits?.shown && { limits: was.limits.shown }),
      revision: was.revision, ...(edit && { text: edit.text }), newest: was.newest, accepted: was.accepted?.number ?? 0, plan: was.plan, closes: was.closes.map(({ id, version }) => ({ id, version })),
      stops: was.running.map(({ id, generation }) => ({ phaseId: id, generation })), undoes: was.undoes.map(({ id }) => id), ...(startsItself && { startsItself }),
    }, {
      say: (now) => `${edit ? "Saved and sent" : "Sent"} brief r${number}. ${startsItself ? (now.startsItself?.says ?? "It has started.") + receipt(agent?.name ?? "") : "Nothing has started."}`,
      shows: paths.read.task(task.id), sent: [draft, `steps ${task.id}`, ...(edit ? [edit.key] : [])], refused: () => setRefused(startsItself !== undefined),
      // Whatever the owner typed meanwhile goes on from the revision that this saved.
      done: () => {
        const more = edit && host.draft<TextDraft>(edit.key);
        if (more?.after === was.revision) host.setDraft(edit!.key, { ...more, after: number });
      },
      next: () => { if (!edit || !host.draft(edit.key)) view.open(); },
    });
  };
  const isUntouched = latest.number === brief.number ? untouched : undefined;
  // One that has no yes yet is sent. After that the same tap begins the design anew, so its name says that.
  const ways = edit ? { now: "Save and start the design again", later: "Save only" }
    : accepted ? { now: "Start the design again", later: "Send, start the design later" } : { now: "Send", later: "Send, start later" };
  const button = edit && later ? edit.only : (
    <Act look="go" change={change} shown={shown} about={isUntouched && "untouched"} off={off || begins && whyNotStarting(project, chosen, accounts)} onAct={(was) => {
      if (!begins) return send(was);
      const itself = starting(was, chosen, keeps);
      if (itself) send(was, { ...itself, ...(keeps && { keep: true }) });
    }}>{ways[begins ? "now" : "later"]}</Act>
  );
  return (
    <section aria-label={edit ? "Start the design again" : `Send brief r${brief.number}`} id="send" tabIndex={-1} className="grid max-w-184 grid-cols-[minmax(0,1fr)] gap-3">
      {closes.length > 0 && !(edit && later) && (
        <>
          <p>This closes {count(closes.length, "open question")}{accepted && ` about r${accepted.revision}`}, without an answer:</p>
          <ul className="pl-4.5">{closes.map(({ id, ask }) => <li key={id}><Inert text={ask} /></li>)}</ul>
        </>
      )}
      {running.length > 0 && !(edit && later) && (
        <>
          <p><b>This stops work that is running now:</b></p>
          <ul className="pl-4.5">{running.map((one) => <li key={one.id}><Inert text={one.name} /> on <Inert text={accountName(accounts, one.accountId)} />. {begins && chosen.phaseIds.includes(one.id) ? "It then goes on by itself, with the agent below." : "It waits until you continue it."}</li>)}</ul>
        </>
      )}
      {now.undoes.length > 0 && !(edit && later) && <p>This is another brief, so <Inert text={list(now.undoes.map(({ name }) => name))} /> {now.undoes.length === 1 ? "is" : "are"} done again.{task.designing?.versions.length ? ` ${nameOf(task, task.designing.versions.at(-1)!.revision)} of the design stays to read.` : ""}</p>}
      <Plan task={task} />
      {projectUnread && <Unread />}
      <WholeWay workflow={task.workflowVersion ? `${task.workflow} · ${task.workflowVersion}` : task.workflow} steps={stepsAhead(task)} agent={agent && begins ? { account: agent, asks: takes?.asks, mixed: chosen.agents.length > 0 } : undefined} runs={begins ? chosen.phaseIds.length + chosen.tries : undefined}>
        {begins && <HowOften tries={chosen.tries} set={itself.setTries} runs={chosen.phaseIds.length + chosen.tries} change={[]} />}
      </WholeWay>
      <TaskActions limits={task.limits} />
      {begins && <AgentLine short alone showBill={false} does="Designs it" accounts={accounts} of={itself.agent} whyNot={whyNotItself} steps={<StepAgents inline of={itself.steps} accounts={accounts} usual={itself.agent.agent} whyNot={whyNotItself} />} />}
      {begins && <HeldBack task={task} held={isHeld(task, project)} chosen={chosen} />}
      <p className="text-muted-foreground">{edit && later ? "Saving alone starts nothing. An agent at work goes on with the brief that you sent. Whatever comes after that asks you first." : "It only designs. You approve the design before anything is built."}</p>
      {isUntouched && <p id="untouched" className="note"><Inert text={stillTemplate(isUntouched)} /></p>}
      <Decide about={<span>{edit ? "Your edit" : "Brief"} {edit && "of "}r{brief.number}</span>} next={begins && <Follows view={view} begins={steps[0]?.name} />} above={!(edit && later) && <Stops running={running} />}>
        {edit?.leave}
        {write && <Button variant="outline" onClick={write}>Edit the brief</Button>}
        {starts ? <Ways of={ways} value={later ? "later" : "now"} onValue={(way) => setLater(way === "later")}>{button}</Ways> : button}
      </Decide>
      {refused && <p className="note"><b>Nothing was {edit ? "saved or sent" : "sent"}.</b> Choose another agent, or take the other way beside the button.</p>}
    </section>
  );
}
