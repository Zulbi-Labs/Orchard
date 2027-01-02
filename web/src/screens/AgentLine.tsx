import { useState, type ReactNode } from "react";
import * as paths from "../api/paths.ts";
import type { Account, Agent, Asks, Id, Phase, Project } from "../api/types.ts";
import { Tick } from "../components/choice.tsx";
import { Agent as Is, useAgentSays } from "../talk/Agent.tsx";
import { defaultOf, goesOnAs, isGone, isSameAgent, listed, modelName, modelOf, nextAs, realName, type Knows, type LastRun } from "../talk/models.ts";
import { Inert } from "../text/Text.tsx";
import { lastOfAgent } from "../ui/phases.ts";
import { href } from "../ui/route.ts";
import { useRead } from "../ui/use.ts";
import type { Answered, Next } from "./answer.ts";
import { AskAgain, Kept, RunsAs } from "./AskAgain.tsx";
import { type Choosing, type Takes, useChosen, useTakes } from "./Asks.tsx";
import { pauseFor, terms, whoGets } from "./facts.ts";
import { LeftOn } from "./Left.tsx";
import { Limit, Unspent } from "./Limit.tsx";
import { ModelPicker } from "./ModelPicker.tsx";
import { Bill, ExtraAccess, Paid, PaidBy } from "./Paid.tsx";
import { hasLimits } from "./whatIsLeft.ts";

/** Who works, how, and who pays, inside a sentence. `of` is what it is asked for. */
export function AgentWords({ account, of = {}, ...rest }: { account: Account; of?: Knows | undefined; exact?: boolean; listed?: boolean }) {
  return (
    <>
      <Is account={account} of={{ ...of, next: true }} {...rest} inSentence />
      <Paid account={account} />
    </>
  );
}

const nextAgent = (account: Account, asks: Asks | undefined, goesOn: LastRun | undefined) =>
  goesOn && isSameAgent(goesOn, account.id, asks) ? goesOnAs(asks, goesOn) : nextAs(asks);

/** What an answer or a request for changes starts, in the words beside the button. */
export function useWhoGoesOn(of: Pick<Answered, "task" | "phase" | "project"> | undefined, next: Next | undefined, account: Account | undefined) {
  const starts = of && next === "continues" ? account : undefined;
  const asks = of?.phase.run?.asks;
  const goesOn = starts && of && lastOfAgent(of.task, of.phase);
  const { says } = useAgentSays(starts, { of: starts && nextAgent(starts, asks, goesOn), inSentence: true });
  const ifNew = useIfNew(starts, asks, goesOn);
  return whoGets(starts && terms(starts), says, ifNew, next, of && pauseFor(of.project, of.task), of?.phase.startsWithout?.says);
}

/**
 * Who does the next run, in the same words as `AgentWords`. `goesOn` is the last run of the agent that would go on, see
 * `lastOfAgent`.
 */
export function NextAgent({ account, asks, goesOn }: { account: Account; asks: Asks | undefined; goesOn: LastRun | undefined }) {
  return <AgentWords account={account} of={nextAgent(account, asks, goesOn)} />;
}

/**
 * Its tool can still refuse to go on. Then a new agent begins in the same run, and that can have another model if nobody named
 * one.
 */
export function IfNew({ account, asks, goesOn }: { account: Account; asks: Asks | undefined; goesOn: LastRun | undefined }) {
  const other = useIfNew(account, asks, goesOn);
  if (!other) return null;
  return <p className="text-muted-foreground">If it cannot go on, a new agent takes over{other.model ? <> with <Inert text={other.model} /></> : <>, and <Inert text={account.name} /> chooses its model</>}.</p>;
}

function useIfNew(account: Account | undefined, asks: Asks | undefined, goesOn: LastRun | undefined) {
  const same = account && goesOn && account.kind !== "stand_in" && asks?.model === undefined && isSameAgent(goesOn, account.id, asks) ? goesOn : undefined;
  const asked = account && same !== undefined && account.plugin === undefined;
  const offered = useRead(asked ? paths.read.models(account.id) : undefined);
  if (!same || (asked && !offered.value && !offered.refusal)) return null;
  const list = offered.value?.models, usual = defaultOf(list);
  if (usual && listed(same.model, list) === usual) return null;
  return { model: usual && realName(usual, list!) };
}

/** What the owner has to know about an agent before their tap starts it. Nothing of it is folded. */
export function BeforeStart({ account, alone = false, short = false, step, maySpend, showBill = true }: {
  showBill?: boolean;
  step?: string | undefined;
  maySpend?: boolean | undefined;
  account: Account;
  /** It starts while nobody looks on, so it needs a budget. */
  alone?: boolean;
  /** Only what is out of the ordinary. */
  short?: boolean;
}) {
  return (
    <>
      <ExtraAccess account={account} />
      <RunsAs account={account} />
      <Limit account={account} />
      <Kept account={account} />
      {alone && showBill && <Bill account={account} />}
      {alone && !maySpend && <Unspent account={account} step={step} />}
      {!short && hasLimits(account) && <LeftOn key={account.id} account={account} />}
    </>
  );
}

/** Which agent starts: `usual` until the owner takes another one. */
export interface AgentChoice extends Choosing {
  /** Whether it is known who that is, or that nobody is. */
  sure: boolean;
  accountId: Id | undefined;
  /** What a tap starts and sends. */
  takes: Takes | undefined;
  /** The last run of the agent that would go on here, see `lastOfAgent`. */
  goesOn: LastRun | undefined;
  /** That one goes on, and nobody knows which model it keeps. */
  keepsUnknown: boolean;
  /** The project has no agent, and the owner sees that the one they took becomes it. */
  keeps: boolean;
  /** Absent if the project has one, and until the owner took another agent. */
  keep?: { yes: boolean; set: (yes: boolean) => void };
  /** What to say after the tap about that, or nothing. */
  receipt: (account: string) => string;
}

/**
 * An agent that goes on keeps the model that it had, also if that is not the default any more. So without another choice the
 * page names that one, and the tap asks for it.
 */
export function useAgent(about: string, { usual, sure }: { usual: Agent | undefined; sure: boolean }, project: Project | undefined, accounts: Account[] | undefined, goesOn?: LastRun): AgentChoice {
  const choosing = useChosen(about, usual);
  // Who was offered an agent takes another one for this task only, unless they say more.
  const [yes = usual === undefined, set] = useState<boolean>();
  const { picked } = choosing;
  const real = accounts?.some(({ id, kind }) => id === goesOn?.accountId && kind !== "stand_in");
  const kept = real && goesOn && choosing.agent && choosing.agent.asks?.model === undefined && isSameAgent(goesOn, choosing.agent.accountId, undefined) ? goesOn : undefined;
  const agent = kept?.model === undefined ? choosing.agent : { ...choosing.agent!, asks: { ...choosing.agent!.asks, model: kept.model } };
  const named = useTakes(kept ? undefined : agent, accounts);
  const offers = project !== undefined && !project.agent && picked && agent?.accountId !== usual?.accountId;
  const keeps = offers && yes;
  return {
    ...choosing, agent, sure, accountId: agent?.accountId, goesOn, keepsUnknown: kept !== undefined && kept.model === undefined,
    takes: kept ? { ...agent!, ...(kept.model !== undefined && { listed: true }) } : named,
    keeps, receipt: (account) => (keeps ? ` New tasks in ${project.name} use ${account} from now on.` : ""), ...(offers && { keep: { yes, set } }),
  };
}

/** Orchard puts no other model in its place, so whoever goes on has to know. */
export function NotListed({ account, asks, goesOn, alone = false, brief = false }: { account: Account; asks: Asks | undefined; goesOn?: LastRun | undefined; /** Nobody taps for it, and then nothing starts. */ alone?: boolean; brief?: boolean }) {
  const model = modelOf(nextAgent(account, asks, goesOn));
  const offered = useRead(model !== undefined && hasLimits(account) && (account.available || account.limit !== undefined) ? paths.read.models(account.id) : undefined).value;
  if (!isGone(model, offered)) return null;
  const says = <><Inert text={account.name} /> does not list <Inert text={modelName(model!)} /> now.</>;
  if (brief) return <span>{says}</span>;
  const advice = alone ? "So nothing starts by itself with it."
    : goesOn && isSameAgent(goesOn, account.id, asks) ? "Choose a model from the list first."
    : "It is asked for it all the same, and can refuse it.";
  return <p className="note">{says} {advice}</p>;
}

/** What a start that nobody looks at does without its model. */
export const MayGo = ({ name }: { name: string }) =>
  <p className="text-sm text-muted-foreground">If <Inert text={name} /> does not list this model any more by then, nothing starts and you read why.</p>;

/** Which agent starts, the way to choose another one, and what the owner has to know before the tap. */
export function AgentLine({ unused = false, maySpend, steps, waitsFor, does, accounts, of, whyNot, phase, alone = false, short = false, showBill = true }: {
  showBill?: boolean;
  /** What the agent will do, see `whatItDoes`. Without it nobody knows what the choice is for. */
  does: string;
  steps?: ReactNode;
  waitsFor?: string | undefined;
  unused?: boolean;
  maySpend?: boolean | undefined;
  accounts: Account[] | undefined;
  of: AgentChoice;
  whyNot: (account: Account) => string | undefined;
  /** Where the owner chose before. */
  phase?: Phase | undefined;
  /** See `ModelPicker` and `BeforeStart`. */
  alone?: boolean;
  /** Omit ordinary limits and model advice. */
  short?: boolean;
}) {
  const { agent, accountId, pick, keep, takes, goesOn, keepsUnknown } = of;
  const account = accounts?.find((a) => a.id === accountId);
  if (!accounts) return <p className="text-muted-foreground">The accounts have not loaded.</p>;
  if (accounts.length === 0) return <p className="text-muted-foreground">No agent tool was found. Look at <a href={href(["accounts"])}>Agents and plans</a>.</p>;
  if (!account && !of.sure) return <p className="text-muted-foreground">The agent has not loaded.</p>;
  const before = phase?.chosenBefore ?? [];
  const was = goesOn && goesOn.asks?.model === undefined ? accounts.find(({ id, kind }) => id === goesOn.accountId && kind !== "stand_in") : undefined;
  const same = was && goesOn?.model !== undefined && {
    title: "Same model", says: `The same agent goes on${goesOn!.model === undefined ? "" : ` with ${modelName(goesOn!.model)}`}`,
    chosen: accountId === was.id && (keepsUnknown || (goesOn!.model !== undefined && agent?.asks?.model === goesOn!.model)),
    onPick: () => pick({ accountId: was.id, ...(accountId === was.id && agent?.asks?.effort !== undefined && { asks: { effort: agent.asks.effort } }) }),
  };
  return (
    <>
      <div className={steps ? "grid grid-cols-[minmax(0,1fr)] items-center gap-x-3 gap-y-1.5 sm:grid-cols-[fit-content(35%)_minmax(0,1fr)]" : "flex flex-wrap items-center gap-x-3 gap-y-1.5"}>
        <span className={steps ? "font-semibold" : "font-semibold max-sm:order-1"}>{does}<span className="max-sm:hidden">:</span></span>
        <div className={steps ? "flex min-w-0 flex-wrap items-center gap-x-3 gap-y-1.5" : "contents"}>
          <ModelPicker accounts={accounts} none={keepsUnknown && phase ? `Choose a model for ${phase.name}` : "Choose a model"} chosen={keepsUnknown ? undefined : alone && !unused && takes?.asks ? { accountId: takes.accountId, asks: takes.asks } : agent} onPick={pick} whyNot={whyNot} alone={alone} keeps={keepsUnknown} {...(same && { others: [same] })} {...(before.length > 0 && { before: { title: "Chosen before", agents: before } })} />
          {account && <PaidBy account={account} short={short} className="text-sm text-muted-foreground max-sm:order-2" />}
        </div>
        {steps}
      </div>
      {account && !unused && <NotListed account={account} asks={takes?.asks ?? agent?.asks} goesOn={goesOn} alone={alone} />}
      {account && takes && !keepsUnknown && <IfNew account={account} asks={takes.asks} goesOn={goesOn} />}
      {account && takes && goesOn && !isSameAgent(goesOn, account.id, takes.asks) && <p className="note">With this choice a new agent takes over from the saved work.</p>}
      {keep && <Tick checked={keep.yes} onTick={keep.set}><span className="text-sm text-muted-foreground">Use for all new tasks in this project</span></Tick>}
      {account && !unused && alone && !short && takes?.asks?.model !== undefined && <MayGo name={account.name} />}
      {account && !unused && <BeforeStart account={account} maySpend={maySpend} alone={alone} short={short} showBill={showBill} step={waitsFor} />}
      {/* Nobody knows yet whether it is ready, so asking can help. One that is signed out needs more than that. */}
      {account && <AskAgain key={account.id} account={account} useful={Boolean(account.asking || account.commandWarning) && !account.needsRestart} />}
    </>
  );
}
