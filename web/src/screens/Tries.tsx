import { useId, useState } from "react";
import type { Account, Phase, Task, Try } from "../api/types.ts";
import { Segmented } from "../components/segmented.tsx";
import { Doc, Inert, Said } from "../text/Text.tsx";
import { More, Output, When } from "../ui/parts.tsx";
import { agentFor } from "../ui/phases.ts";
import { count, currentTry, isRunning, triesSay } from "../ui/words.ts";
import { AskMeFirst, StartsItself } from "./ByItself.tsx";
import { Stuck } from "./Limit.tsx";
import { CheckSign, ToMade } from "./Shown.tsx";
import type { TaskView } from "./Task.tsx";

/** What stands there before the owner chooses. The Host takes no more. */
export const MOST = 3;

const OFTEN = { 0: "Never", 1: "Once", 2: "Twice", 3: "3 times" };

/** Beside a start: how often Orchard may send the work back by itself, and how many runs that can be. */
export function HowOften({ tries, set, reviews = [], ...what }: {
  tries: number; set: (tries: number) => void; reviews?: { reviewers: number; runs: number }[];
} & Omit<Parameters<typeof triesSay>[0], "tries">) {
  const [open, setOpen] = useState(false);
  const id = useId();
  const reviewers = reviews.reduce((n, group) => n + group.reviewers, 0);
  const runs = reviews.reduce((n, group) => n + group.runs, 0);
  return (
    <>
      {reviewers > 0 && <p>{count(reviewers, "reviewer")}, up to {count(runs, "run")}</p>}
      <p className="text-muted-foreground">
        <Inert text={triesSay({ tries, ...what })} /> · <button type="button" aria-label="Change how often it tries again" className="link touch:min-h-touch touch:-my-3" aria-expanded={open} aria-controls={open ? id : undefined} onClick={() => setOpen(!open)}>Change</button>
      </p>
      {open && (
        <fieldset id={id}>
          <legend className="mb-1.5 font-semibold">How often may it try again by itself?</legend>
          <Segmented aria-label="How often may it try again by itself?" options={OFTEN} value={String(tries) as `${keyof typeof OFTEN}`} onValueChange={(next) => set(Number(next))} />
        </fieldset>
      )}
    </>
  );
}

/** Without a color, because Orchard sent it back by itself and nobody has to do anything about it. */
const Named = ({ of: { n, of, because } }: { of: Try }) => <>Try {n} of {of}: <Inert text={because} /></>;

/** The checks that failed on a result that Orchard does not send back any more. What they printed stands with it. */
export const failsOf = (phase: Phase) => (phase.status === "result" && phase.tries?.next?.is === "owner" ? phase.checks.filter(({ state }) => state === "fail") : []);

/** What Orchard sent back by itself in this phase, and what comes next. Every try stays to be read. `said`: why the owner has it stands above already. */
export function Tried({ phase, view, said = false }: { phase: Phase; view: TaskView; said?: boolean }) {
  const { task } = view;
  const all = phase.tries?.all ?? [];
  const working = isRunning(phase) && task.stage !== "dropped";
  const now = working ? currentTry(phase) : undefined;
  const after = working && task.startsItself?.holds && task.startsItself.tries > 0;
  if (!phase.tries && !after) return null;
  return (
    <section aria-label="Tries" className="grid grid-cols-[minmax(0,1fr)] gap-3">
      {now && <p className="font-semibold"><Named of={now} /></p>}
      {task.stage !== "dropped" && <Next phase={phase} task={task} accounts={view.accounts} said={said} />}
      {all.length > 0 && (
        <ol aria-label="Each try" className="grid list-none grid-cols-[minmax(0,1fr)] gap-4">
          {all.map((one) => <li key={one.generation}><More title={one === now ? "What failed before this try" : <Named of={one} />}>{() => <One of={one} phase={phase} view={view} ended={one !== now} />}</More></li>)}
        </ol>
      )}
      {after && <More title="What comes by itself after this">{() => <StartsItself task={task} accounts={view.accounts} retry={phase.id} />}</More>}
    </section>
  );
}

function Next({ phase, task, accounts, said }: { phase: Phase; task: Task; accounts: Account[] | undefined; said: boolean }) {
  const next = phase.tries?.next;
  if (!next) return null;
  const yes = task.startsItself?.holds ? task.startsItself : undefined;
  if (next.is === "owner") {
    const fails = failsOf(phase);
    if (said && fails.length === 0) return null;
    return (
      <div className="note grid grid-cols-[minmax(0,1fr)] gap-2">
        {!said && <p><b className={fails.length > 0 ? "text-destructive" : ""}><Inert text={next.says} /></b> It is yours to decide.</p>}
        {fails.length > 0 && <Failures of={fails} />}
      </div>
    );
  }
  if (next.is === "interrupted") return <p className="note"><Inert text={next.says} /></p>;
  const stuck = next.is === "again" ? yes?.stuck : undefined;
  return (
    <>
      <p><Inert text={next.says} /></p>
      {stuck && <Stuck projectId={task.projectId} taskId={task.id} kept={task.kept} what="It could not go back yet:" says={stuck} account={accounts?.find((one) => one.id === (yes && agentFor(yes, phase.id).accountId))} />}
      {yes && <AskMeFirst task={task} number={yes.number} focus="title" />}
    </>
  );
}

function One({ of, phase, view, ended }: { of: Try; phase: Phase; view: TaskView; ended: boolean }) {
  const { failed, summary, from, to } = of;
  return (
    <>
      <p className="text-sm text-muted-foreground">Orchard sent the work back, <When at={of.at} /></p>
      {failed.length > 0 ? <Failures of={failed} /> : <p>The agent before it ended without a result or a question.</p>}
      {summary !== undefined ? <Said plain by="What the worker says it made"><Doc text={summary} top={5} /></Said> : ended && <p>This try ended without a result.</p>}
      {to !== undefined && to !== from ? <p><ToMade what="changes" phase={phase} of={to} since={from} beside={view.beside} className="font-semibold text-primary">See what this try changed</ToMade></p>
        : ended && <p>It saved no change to a file.</p>}
    </>
  );
}

/** What each check printed that failed. */
const Failures = ({ of }: { of: { name: string; output?: string | undefined }[] }) => (
  <ul className="grid w-full list-none grid-cols-[minmax(0,1fr)] gap-2">
    {of.map(({ name, output }) => (
      <li key={name}>
        <p className="flex items-center gap-2"><CheckSign state="fail" /><span><b><Inert text={name} /></b> <span className="text-destructive">failed</span></span></p>
        {output && <div className="py-2 pl-6"><Output text={output} state="fail" /></div>}
      </li>
    ))}
  </ul>
);
