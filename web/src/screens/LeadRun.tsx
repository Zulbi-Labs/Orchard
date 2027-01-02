import { LONGEST_MESSAGE } from "../api/generated.ts";
import * as paths from "../api/paths.ts";
import type { Account, Lead, Paused, Project } from "../api/types.ts";
import { useAgentSays } from "../talk/Agent.tsx";
import { CLEANS_UP, type Answers, type Payer } from "../talk/Composer.tsx";
import { nextAs } from "../talk/models.ts";
import { accountsChanged, terms } from "./facts.ts";

// The Lead of a project, as whom the owner writes to.

type Terms = ReturnType<typeof terms>;
export const leadChanged = (was: Terms, now: Terms) =>
  (was.id === now.id ? accountsChanged([was], [now]) : `the Lead’s account, from ${was.name} to ${now.name}`);

/** Without one, only what an earlier Lead wrote is left. */
export const theLead = ({ id: project, limits }: Project, lead: Lead | undefined): Answers => ({
  is: "Lead", talk: paths.read.leadTalk(project), answers: paths.read.leadTalk(project), log: lead && paths.read.leadLog(project),
  atWork: lead?.status === "working", run: lead?.run, stop: { path: `${paths.project(project)}/lead/stop` }, rewords: { warning: limits?.warning, path: `${paths.leadTalk(project)}/change`, interrupts: `${paths.leadTalk(project)}/interrupt`, shows: paths.read.leadTalk(project), longest: LONGEST_MESSAGE },
});

/** What sending to the Lead rests on, wherever that is. */
export const useToLead = (paused: Paused | undefined, lead: Lead, account: Account | undefined): { paused: Paused | undefined; off: string | undefined; payer: Payer } => ({
  paused, off: lead.isEnding ? CLEANS_UP : undefined,
  payer: {
    account,
    facts: { accounts: account ? [terms(account)] : [] },
    // What a start costs is nothing to a message that starts none. Another account is another reader.
    changed: ({ accounts: [was] }, { accounts: [now] }, starts) => (!was || !now || !starts && was.id === now.id ? undefined : leadChanged(was, now)),
    of: ({ accounts: [was] }) => was,
    // As the line below the words says it.
    says: useAgentSays(account, { of: nextAs(lead.asks), listed: true }).says,
  },
});
