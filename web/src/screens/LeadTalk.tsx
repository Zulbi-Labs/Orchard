import { useEffect, useId, useState } from "react";
import * as paths from "../api/paths.ts";
import type { Agent, Lead, LeadMessage, Project, SetLead } from "../api/types.ts";
import { PanelTitle } from "../frame/SidePanel.tsx";
import { Composer, Known, Note, Tool, useWritten, type IsAbout } from "../talk/Composer.tsx";
import { Conversation } from "../talk/Conversation.tsx";
import { Place, Wait } from "../ui/parts.tsx";
import { ProjectName } from "../ui/project.tsx";
import { closed } from "../ui/focus.ts";
import { toSettings } from "../ui/groups.ts";
import { go, href, swapPanel } from "../ui/route.ts";
import { same } from "../ui/shown.ts";
import { focusOn, useChange, useHost, useRead, useSending, useStatus } from "../ui/use.ts";
import { isGoingOn } from "../ui/words.ts";
import { aboutSays, leadPanel, TO_LEAD, type Thing } from "./about.ts";
import { ChangeLead, Fresh, type Asked } from "./LeadQuestion.tsx";
import { NotListed } from "./AgentLine.tsx";
import { sentAsks } from "./Asks.tsx";
import { notReady } from "./facts.ts";
import { useToLead, theLead } from "./LeadRun.tsx";
import { isListed } from "./picking.ts";
import { hasLimits } from "./whatIsLeft.ts";
import { useAccounts } from "./Limit.tsx";
import { ModelPicker } from "./ModelPicker.tsx";
import { ListsWait } from "./Proposal.tsx";
import { ProjectWait } from "./ProjectLimits.tsx";
import { ToTheLead } from "./ToLead.tsx";

// Where the owner and the Lead of a project write to each other, beside any page. What the Lead writes is a word and decides nothing.

/** It had a page of its own, and that address still leads to the conversation. */
export function ToLeadPanel({ id }: { id: string }) {
  useEffect(() => go(href(["projects", id], { panel: leadPanel(id) }), { replace: true }), [id]);
  return null;
}

/** `about` is what the owner opened it from. */
export function LeadPanel({ id, about }: { id: string; about: Thing | undefined }) {
  const talk = useRead(paths.read.leadTalk(id));
  const accounts = useAccounts().value;
  return (
    <Wait of={useRead(paths.read.projects)} what="the Lead">
      {(projects) => {
        const project = projects.find((one) => one.id === id);
        if (!project) return <PanelTitle name="Not found">This project does not exist</PanelTitle>;
        const { lead } = project;
        return (
          <div className="flex grow flex-col">
            <PanelTitle name={`The Lead of ${project.name}`} end={lead && talk.value && <Fresh project={id} lead={lead} talk={talk.value} />}>The Lead of <ProjectName of={project} /></PanelTitle>
            <div className="mx-auto flex w-full max-w-[calc(var(--col-reading)+2rem)] flex-1 flex-col px-4 pt-3">
              <Wait of={talk} what="what was said">
                {(talk) => (
                  <Conversation to={theLead(project, lead)} talk={talk} accounts={accounts} project={id} foot={
                    <>
                      <ListsWait project={id} />
                      {lead ? <Reply project={project} lead={lead} talk={talk} about={about} />
                        : <First project={project} />}
                    </>
                  } />
                )}
              </Wait>
            </div>
          </div>
        );
      }}
    </Wait>
  );
}

/** Without a Lead the first words choose it. */
function First({ project }: { project: Project }) {
  const written = useWritten(`lead ${project.id}`);
  return <ToTheLead id={TO_LEAD} where={{ project }} label="Write to the Lead" without="Write your message first." written={written} next={() => focusOn(TO_LEAD)} />;
}

function Reply({ project, lead, talk, about }: { project: Project; lead: Lead; talk: LeadMessage[]; about: Thing | undefined }) {
  const written = useWritten(`lead ${project.id}`);
  const change = useChange(undefined, true);
  const account = useAccounts().value?.find((one) => one.id === lead.accountId);
  const rests = useToLead(project.paused, lead, account);
  const task = useRead(about && paths.read.task(about.taskId));
  const says = about && task.value && aboutSays(task.value, about);
  // Else a message would go without it, and nobody had said so.
  const gone = about !== undefined && says === undefined && (task.value !== undefined || task.refusal !== undefined);
  const at = leadPanel(project.id, about);
  const [opened, open] = useState<string>();
  useEffect(() => {
    // Words can stand there already, and the owner goes on behind them.
    const field = document.getElementById(TO_LEAD);
    if (field instanceof HTMLTextAreaElement && field !== document.activeElement) field.setSelectionRange(field.value.length, field.value.length);
    // The panel was opened for this, or once more from something else.
    if (document.activeElement?.matches("[data-panel]") || opened !== undefined && opened !== at) focusOn(TO_LEAD);
    open(at);
  }, [at]);
  const swap = (from: string, to?: Thing) => swapPanel(from, leadPanel(project.id, to));
  const isAbout: IsAbout | undefined = about && { of: about, says, gone, take: () => swap(at) };
  // What was opened since stays, because its message is still to come.
  const sent = (was: Thing | undefined) => { if (was || gone) swap(was ? leadPanel(project.id, was) : at); };
  return (
    <>
      {gone && <p className="note">What you opened this from is not there any more, so the Lead gets only your words.</p>}
      <ProjectWait project={project} />
      <Composer to={theLead(project, lead)} talk={talk} written={written} id={TO_LEAD} label="Write to the Lead" placeholder="Ask the Lead…" change={change} {...rests}
        about={isAbout} done={sent} back={(was) => swap(at, was)} tools={<LeadTool project={project} lead={lead} />} />
    </>
  );
}

/**
 * Who answers, and how to choose another one for the project. With another model the same account pays and nothing new is permitted,
 * so the tap on it is enough. Everything else is asked first, on the same button.
 */
export const LeadTool = (of: { project: Project; lead: Lead }) => <Choosing key={of.project.id} {...of} />;

function Choosing({ project, lead }: { project: Project; lead: Lead }) {
  // A form and the panel beside it can both have one.
  const who = useId();
  const accounts = useAccounts().value;
  const account = accounts?.find((one) => one.id === lead.accountId);
  const change = useChange(who);
  const host = useHost();
  const { online } = useStatus();
  // What the owner took from the list and did not agree to yet.
  const [asked, ask] = useState<Asked>();
  const now: Agent = { accountId: lead.accountId, ...sentAsks(lead) };
  const path = `${paths.project(project.id)}/lead`;
  // Also while the question below is on its way, because nothing may be taken from the list meanwhile.
  const saving = useSending(path);
  const offered = useRead(now.asks && account && hasLimits(account) && (account.available || account.limit !== undefined) ? paths.read.models(account.id) : undefined).value;
  // The Host starts nothing by itself with what the tool does not list. So whatever is taken in its place lets questions start it again,
  // unless it needs something else of the owner first: a yes for the account, or their words after a run that stopped or was interrupted.
  const asksFirst = account?.starts === "ask" || account?.budget === "not_set";
  const wakes = lead.startsItself && !asksFirst && lead.status !== "stopped" && !isGoingOn(lead.run) && !isListed(now.asks ?? {}, offered);
  // It hangs on the button of the list, which has the focus again once that is gone.
  const later = (next: Agent | null) => void closed().then(() => ask({ next }));
  const pick = (next: Agent, effort?: true) => {
    if (saving) return undefined;
    const isHere = next.accountId === lead.accountId;
    // The list does not know every effort. So the model that is there already would come without the one that the owner chose.
    if (same(next, now) || !effort && !wakes && isHere && next.asks?.model === now.asks?.model) return ask(undefined);
    // The tool would choose how much effort, which can cost more, and the owner tapped only on a model.
    const loses = !effort && now.asks?.effort !== undefined && next.asks?.effort === undefined;
    // With an account that is not ready, or without an answer from Orchard, the question says why, and saves nothing.
    // An interrupted Lead goes on as the agent that it is, or not at all.
    if (!isHere || loses || wakes || isGoingOn(lead.run) || !online || account && notReady(account) !== undefined) return later(next);
    ask(undefined);
    return void change.send<Project, SetLead>(path, {
      accountId: next.accountId, startsItself: lead.startsItself, ...sentAsks(next), was: { ...now, startsItself: lead.startsItself },
      ...(lead.status === "working" && lead.run && { working: lead.run.generation }),
    }, { say: lead.status === "working" ? "Lead saved. The one at work goes on with what it has." : "Lead saved",
      // Else a tap back would look like what is there already.
      done: (answer) => { host.renew(paths.read.projects, (all) => all.map((one) => (one.id === answer.id ? answer : one))); },
    });
  };
  return (
    <>
      <Tool account={account}>
        {accounts ? (
          <ModelPicker id={who} quiet setting saves="for the project" disabled={saving || !online} called="Who answers" none="The Lead" accounts={accounts} chosen={now} onPick={pick} whyNot={notReady} alone={lead.startsItself}
            others={[{ title: "Nobody", says: "Every question comes straight to you.", chosen: false, onPick: () => later(null) }]}>
            {account && <Known account={account} />}
            <p><a className="text-primary" href={toSettings(project.id, "lead")}>Automatic starts: {!lead.startsItself ? "off" : asksFirst ? "on, but not allowed for this account yet" : "on"}</a></p>
          </ModelPicker>
        ) : <span>The accounts have not loaded.</span>}
        {saving && <span>Saving…</span>}
        {account && lead.status !== "working" && <NotListed brief account={account} asks={lead.asks} />}
      </Tool>
      {project.paused && <Note of="pause">The project is paused.</Note>}
      <div className="basis-full empty:hidden"><Place id={who} /></div>
      {accounts && <ChangeLead project={project} lead={lead} accounts={accounts} asked={asked} close={() => ask(undefined)} on={who} wakes={wakes} />}
    </>
  );
}
