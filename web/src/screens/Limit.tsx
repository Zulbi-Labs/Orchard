import { useEffect } from "react";
import type { Loaded } from "../api/host.ts";
import * as paths from "../api/paths.ts";
import type { Account, KeptForPerson } from "../api/types.ts";
import { Inert } from "../text/Text.tsx";
import { When } from "../ui/parts.tsx";
import { href } from "../ui/route.ts";
import { useHost, useRead } from "../ui/use.ts";
import { fullFor, ProjectWait } from "./ProjectLimits.tsx";
import { Why } from "./NeedsPerson.tsx";

/** The longest that a browser can wait. Beyond that it would not wait at all. */
const LONGEST = 2 ** 31 - 1;

/** The accounts. A usage limit ends by the clock and no event says so, so this asks again right after it. */
export function useAccounts(): Loaded<Account[]> {
  const host = useHost();
  const accounts = useRead(paths.read.accounts);
  const ends = accounts.value?.flatMap(({ limit, waitingAtLimit = [] }) => limit ? [limit, ...waitingAtLimit] : waitingAtLimit) ?? [];
  const now = Date.now();
  const next = ends.reduce<number | undefined>((first, { until }) => {
    if (until === undefined) return first;
    const at = Date.parse(until);
    return at > now && (first === undefined || at < first) ? at : first;
  }, undefined);
  useEffect(() => {
    if (next === undefined) return undefined;
    const timer = setTimeout(() => void host.again(paths.read.accounts), Math.min(next - Date.now() + 1000, LONGEST));
    return () => clearTimeout(timer);
  }, [host, next]);
  return accounts;
}

/** That an account is at its usage limit, and until when. Nobody knows for sure, so it never says so. */
export function Limit({ account, work }: { account: Account; work?: boolean }) {
  return <>
    {account.limit && (
      <p className="note">
        <b><Inert text={account.name} /> is at its usage limit,</b> probably until <When at={account.limit.until} />.
        {account.limit.guessed && " The tool named no time, so this is a guess."}{" "}<a href={href(["accounts"])}>Agents and plans</a>
      </p>
    )}
    {work && account.waitingAtLimit?.length ? <div>
      <b>Waiting</b>
      <ul>{account.waitingAtLimit.map((one) => <li key={one.phaseId}>
        <a className="link" href={href(["tasks", one.taskId], { phase: one.phaseId })}><Inert text={one.title} /> — <Inert text={one.step} /></a>
        {one.model && <> · <Inert text={one.model} /></>}
        {one.why && <> · <Inert text={one.why} /></>}
        {one.until && <> · until <When at={one.until} /></>}
      </li>)}</ul>
    </div> : null}
  </>;
}

/** What the owner still has to decide about the money before anything starts. Their yes is kept until then. */
export function Unspent({ account: { name, budget }, step }: { account: Account; step?: string | undefined }) {
  const waits = step ? <><Inert text={step} /> waits until you</> : "Nothing starts before you";
  if (budget === "not_set") return <p className="note">{waits} <a href={href(["accounts"])}>decide what <Inert text={name} /> may spend</a>.</p>;
  if (budget === "spent") return <p className="note"><Inert text={name} /> has used up what you allowed. {waits} <a href={href(["accounts"])}>allow it more</a>.</p>;
  return null;
}

/** Why nothing started by itself yet, in the Host's words. If the money is still to decide, the way there stands with it. */
export function Stuck({ projectId, taskId, what, says, account, kept }: { projectId: string; taskId: string; what: string; says: string; account: Account | undefined; kept: KeptForPerson[] }) {
  const project = useRead(paths.read.projects).value?.find((one) => one.id === projectId);
  if (says === (fullFor(project, taskId) ?? project?.limits?.warning)) return <ProjectWait project={project} task={taskId} />;
  // What a setting keeps for a person waits for the tap, and nothing is tried again.
  if (kept.some((one) => says.includes(one.says))) return <p className="note"><b>It waits for your tap.</b> <Why text={says} kept={kept} /></p>;
  const asks = account?.budget === "not_set" ? "Decide what it may spend" : account?.budget === "spent" ? "Allow it more" : undefined;
  return <p className="note"><b>{what}</b> <Inert text={says} /> Orchard tries again.{account && <> <a href={href(["accounts"])}>{asks ?? "Agents and plans"}</a></>}</p>;
}
