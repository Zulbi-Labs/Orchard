import type { ReactNode } from "react";
import * as paths from "../api/paths.ts";
import type { Account, Answer, HelpOption, HelpRequest, Phase, Project, Task } from "../api/types.ts";
import { namedBy } from "../talk/models.ts";
import { plain } from "../text/inert.ts";
import { Inert } from "../text/Text.tsx";
import { lastOfAgent } from "../ui/phases.ts";
import { useAnswered, useChange } from "../ui/use.ts";
import { IfNew, NextAgent, useWhoGoesOn } from "./AgentLine.tsx";
import { answering, follows, useAnswering, wentOn } from "./answer.ts";
import { goesOnWithOlder } from "./facts.ts";
import { newerIn } from "../ui/design.ts";
import { useLittle } from "./Left.tsx";
import { useAccounts } from "./Limit.tsx";
import { ExtraAccess } from "./Paid.tsx";
import { ProjectWait } from "./ProjectLimits.tsx";
import { plainStart } from "./quick.ts";
import { hasLimits } from "./whatIsLeft.ts";

/** What the row does once the owner answered, see `Decides` in Home. */
interface Row { hold: () => void; says: (said: string) => void; over: () => void; focus: string }

/** An answer in a row of Home. It lets the worker go on just as on the page of the question, and is not offered if that says more about the start. */
export function useAnswerInRow(asks: { request: HelpRequest; phase: Phase; task: Task } | undefined, project: Project | undefined, row: Row) {
  const accounts = useAccounts().value;
  const of = asks && { asked: [asks.request], answers: [asks.request.id], phase: asks.phase, task: asks.task, project, accounts };
  const { next, account } = of ? follows(of) : {};
  const limited = account !== undefined && hasLimits(account);
  const { known, asking, few } = useLittle(next === "continues" && limited ? account : undefined);
  // Some tools never say what is left, and that is nothing unusual.
  const enough = !limited || ((known || !asking) && few.length === 0);
  const may = next === "continues" && account !== undefined && plainStart(asks!.phase, project, account) && enough;
  const named = useAnswered(() => (may ? namedBy(account, asks!.phase.run?.asks) : []));
  const starts = may && named ? account : undefined;
  const offered = starts || next === "older" ? of : undefined;
  const who = useWhoGoesOn(offered, next, starts);
  const shown = useAnswering(offered);
  const change = useChange();
  const send = (was: NonNullable<typeof shown.facts>, option: HelpOption) => {
    if (!offered || !next) return;
    const { phase, task } = offered;
    const { id } = was.questions[0]!;
    const went = (now: Task) => (starts ? ` ${wentOn(now, phase)}` : "");
    row.hold();
    void change.send<Task, Answer>(`${paths.request(id)}/answer`, answering(was, next, [{ id, responseId: option.responseId }]), {
      say: (now) => `Answered: ${plain(option.label)}.${went(now)}`, shows: paths.read.task(task.id), focus: row.focus, done: (now) => row.says(`“${option.label}”${starts ? `.${went(now)}` : ""}`),
    }).then(row.over);
  };
  return { offered, who, shown, change, send, line: starts && offered && <><ProjectWait project={project} task={offered.task.id} /><GoesOn task={offered.task} phase={offered.phase} account={starts} /></> };
}

/** The tap starts the worker, so who that is and who pays stands beside it. */
const GoesOn = ({ task, phase, account }: { task: Task; phase: Phase; account: Account }): ReactNode => (
  <>
    <p>Then <Inert text={phase.name} /> goes on with <NextAgent account={account} asks={phase.run?.asks} goesOn={lastOfAgent(task, phase)} />{account.runsAs !== undefined && ", as whoever is signed in there"}.</p>
    <ExtraAccess account={account} />
    <IfNew account={account} asks={phase.run?.asks} goesOn={lastOfAgent(task, phase)} />
    {newerIn(task) && !(phase.designs && task.design.edit) && <p>{goesOnWithOlder(task, true)}</p>}
  </>
);
