import { useEffect, type ReactNode } from "react";
import * as paths from "../api/paths.ts";
import type { DropTask, SeenInitiative, Task, TakeUpTask } from "../api/types.ts";
import { cardVariants } from "../components/card.tsx";
import { Textarea } from "../components/textarea.tsx";
import { Doc, Inert, Said } from "../text/Text.tsx";
import { Act, Field, OldWords, Quote, When } from "../ui/parts.tsx";
import { href } from "../ui/route.ts";
import { useShown } from "../ui/shown.ts";
import { useChange, useRead, useWords } from "../ui/use.ts";
import { lastOf } from "../ui/way.ts";
import { isFinished, isRunning, list } from "../ui/words.ts";
import { approved, designChanged, undecided } from "./facts.ts";

/** The accepted result of the whole task, if every phase has one or was left out. */
export const delivered = (task: Task) => (task.phaseDetails.every(isFinished) ? task.acceptedResult ?? lastOf(task)?.result?.id : undefined);

/** The phase whose accepted result is in the open pull request. More work there begins with opening it again. */
export function inPull(task: Task) {
  const sent = task.pullRequest;
  if (sent?.state !== "opened" || sent.stands !== "open" || task.stage === "dropped") return undefined;
  const result = delivered(task);
  if (result && !sent.holdsAccepted) return undefined;
  return task.phaseDetails.find((phase) => phase.status === "done" && phase.result?.id === (result ?? sent.resultId));
}

/** The titles of other tasks, once they are here. */
function useTitles(ids: string[]): { id: string; title: string }[] | undefined {
  const tasks = useRead(ids.length ? paths.read.allTasks : undefined).value;
  if (!ids.length) return [];
  return tasks && ids.map((id) => ({ id, title: tasks.find((task) => task.id === id)?.title ?? "a task that is not here any more" }));
}

function Links({ tasks }: { tasks: { id: string; title: string }[] }): ReactNode {
  return <ul className="pl-4.5">{tasks.map(({ id, title }) => <li key={id}><a className="text-primary" href={href(["tasks", id])}><Inert text={title} /></a></li>)}</ul>;
}

/** Gives a task up. All of its work is kept, and the owner can take it up again. */
export function Drop({ task }: { task: Task }) {
  const waiters = useTitles(task.waitedForBy);
  const design = approved(task);
  const [words, set] = useWords(`drop ${task.id}`, `${design?.number}`);
  const change = useChange();
  const stops = task.phaseDetails.filter((p) => p.status === "working").map((p) => ({ phaseId: p.id, name: p.name, generation: p.run!.generation }));
  const results = task.phaseDetails.filter(undecided).map(({ id, name }) => ({ id, name }));
  const questions = task.requests.filter((r) => r.state === "open").map(({ id, ask }) => ({ id, ask }));
  const checks = task.phaseDetails.flatMap((p) => p.checks.filter((c) => c.state === "running").map((c) => c.name));
  const shown = useShown(waiters && { design, resultId: delivered(task), stops, results, questions, waiters }, {
    design: designChanged, resultId: "what you accepted", stops: "the work that this stops", results: "the results that wait for you",
    questions: "the open questions", waiters: "the tasks that wait for this one",
  });
  return (
    <>
      <p>Nothing of it can start any more, and it leaves the sidebar. Its brief and its work are kept, and you can take it up again at any time.</p>
      {stops.length > 0 && <p className="note"><b>This stops <Inert text={list(stops.map((p) => p.name))} />,</b> which is at work now.</p>}
      {results.length + questions.length > 0 && (
        <div className="note">
          <p>This stays undecided:</p>
          <ul className="pl-4.5">
            {results.map(({ id, name }) => <li key={id}>The result of <Inert text={name} /></li>)}
            {questions.map(({ id, ask }) => <li key={id}>The question <Quote text={ask} /></li>)}
          </ul>
        </div>
      )}
      {checks.length > 0 && <p className="note">Orchard finishes the check it is running now, <Inert text={list(checks)} />. You can stop it under Checks, also later.</p>}
      {waiters && waiters.length > 0 && <div className="note"><p>{waiters.length === 1 ? "This task builds on it and may" : "These tasks build on it and may"} wait in vain:</p><Links tasks={waiters} /></div>}
      <OldWords words={words} set={set} />
      <Field label="Why, if you want to note it">
        {(ids) => <Textarea {...ids} rows={2} value={words.text} onChange={(e) => set({ text: e.target.value })} />}
      </Field>
      <Act look="stop" change={change} shown={shown} onAct={(was) => {
        const note = words.text.trim();
        void change.send<Task, DropTask>(paths.task(task.id) + "/drop", {
          publication: was.design?.number ?? 0, stops: was.stops.map(({ phaseId, generation }) => ({ phaseId, generation })),
          waitedForBy: was.waiters.map(({ id }) => id), ...(was.resultId !== undefined && { resultId: was.resultId }), ...(note && { note }),
        }, { say: "Dropped. Its work is kept.", shows: paths.read.task(task.id), sent: `drop ${task.id}`, focus: "dropped" });
      }}>Drop this task</Act>
    </>
  );
}

/** The completed initiative that work on this task would open again. Nothing can be decided before that is known. */
export function useOpens(task: Task): { known: boolean; opens: (SeenInitiative & { name: string }) | undefined } {
  const group = useRead(task.initiativeId === undefined ? undefined : paths.read.initiative(task.initiativeId)).value;
  const over = group && ["completing", "completed"].includes(group.state);
  return { known: task.initiativeId === undefined || group !== undefined, opens: over ? { id: group.id, version: group.version, name: group.name } : undefined };
}
export const OPENS = "the initiative that this opens again";
export const opening = (opens: SeenInitiative | undefined) => opens && { opens: { id: opens.id, version: opens.version } };

/** What stands above a dropped task, instead of everything one could decide about it. */
export function Dropped({ task }: { task: Task }) {
  const { dropped } = task.plan;
  const all = useRead(task.waitedForBy.length ? paths.read.allTasks : undefined).value;
  // What was merged before stays merged, so only a task that still lists it waits in vain.
  const waiters = useTitles(task.waitedForBy.filter((id) => all?.find((one) => one.id === id)?.waits.some(({ on }) => on === task.id)));
  // The answer to the drop got lost, but not the drop.
  const [words, , forget] = useWords(`drop ${task.id}`, `${task.design.publication?.number}`);
  const arrived = dropped !== undefined && words.text !== "" && words.text.trim() === dropped.note;
  useEffect(() => { if (arrived) forget(); });
  const change = useChange();
  const { known, opens } = useOpens(task);
  const shown = useShown(known ? { design: approved(task), resultId: delivered(task), opens } : undefined, {
    design: designChanged, resultId: "what you accepted", opens: OPENS,
  });
  return (
    <section className={cardVariants()} aria-labelledby="dropped">
      <h2 id="dropped" tabIndex={-1} className="text-lg font-semibold">This task is dropped</h2>
      {dropped && <p>You dropped it, <When at={dropped.at} />.</p>}
      {dropped?.note && <Said by="The note"><Doc text={dropped.note} top={4} /></Said>}
      <p>Nothing of it can start. Its brief and its work are kept.</p>
      {task.phaseDetails.some(isRunning) && <p role="status">Its worker is still being stopped.</p>}
      {waiters && waiters.length > 0 && <div><p>{waiters.length === 1 ? "This task waits" : "These tasks wait"} for it in vain:</p><Links tasks={waiters} /></div>}
      {opens && <p>Its initiative <Inert text={opens.name} /> is complete. Taking this up opens it again.</p>}
      <Act change={change} shown={shown} onAct={(was) =>
        void change.send<Task, TakeUpTask>(paths.task(task.id) + "/take-up", {
          publication: was.design?.number ?? 0, ...(was.resultId !== undefined && { resultId: was.resultId }), ...opening(was.opens),
        }, { say: "Taken up again. Nothing has started.", shows: paths.read.task(task.id), focus: "title" })}>Take it up again</Act>
    </section>
  );
}
