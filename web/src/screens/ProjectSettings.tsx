import { useEffect, useId, useRef, useState, useSyncExternalStore, type ReactNode } from "react";
import * as paths from "../api/paths.ts";
import type { ChangeProject, CheckCommand, Project, Check, SettingsShown, StopTrial, Trial, TryCheck } from "../api/types.ts";
import { cn } from "cn";
import { Button, buttonVariants } from "../components/button.tsx";
import { Suggest } from "../components/suggest.tsx";
import { Group, Groups, Setting } from "../components/setting.tsx";
import { Inert } from "../text/Text.tsx";
import { GROUPS, toSettings, type SettingsGroup } from "../ui/groups.ts";
import { Act, Facts, Field, More, Output, Summary, Title, WaitPage } from "../ui/parts.tsx";
import { ProjectName } from "../ui/project.tsx";
import { arrive } from "../ui/focus.ts";
import { cameBack, href } from "../ui/route.ts";
import { useNothingShown, useShown } from "../ui/shown.ts";
import { focusOn, useChange, useDraft, useHandsOver, useHost, useRead } from "../ui/use.ts";
import { joinCommand, list, short } from "../ui/words.ts";
import { ArchiveArea, NoProject, useArchiving } from "./Archived.tsx";
import { calledOf, CheckRow } from "./CheckRow.tsx";
import { Downloads } from "./Downloads.tsx";
import { FeedbackArea } from "./Feedback.tsx";
import { howToTryDraft, HowToTryPart } from "./HowToTry.tsx";
import { identityDraft, IdentityPart } from "./Identity.tsx";
import { acceptsWord, LeadArea, leadDrafts } from "./Lead.tsx";
import { mayOpenDraft } from "./MayOpen.tsx";
import { NeedsPersonGroup } from "./NeedsPerson.tsx";
import { preference, usePreference } from "./Preference.tsx";
import { Limits } from "./ProjectLimits.tsx";
import { ProjectAgentPart } from "./ProjectAgent.tsx";
import { opensDraft, upstreamDraft, UpstreamPart } from "./Upstream.tsx";
import { added, agree, alike, broughtTo, commandOf, EMPTY, hasEmptyWord, isUntouched, nextId, pastedChecks, runsAlike, settled, typedOf, unsent, wantedOf, wrongChecks, type Draft, type Typed } from "./projectDraft.ts";

/** `at` is one setting in the group, for a link that is about exactly that one. */
export function ProjectSettingsPage({ id, group = "general", at }: { id: string; group?: SettingsGroup; at: string | null }) {
  return (
    <WaitPage of={useRead(paths.read.projects)} name="project">
      {(all) => {
        const project = all.find((p) => p.id === id);
        return project ? <Form project={project} group={group} at={at} /> : <NoProject id={id} />;
      }}
    </WaitPage>
  );
}

const shownOf = ({ name, base, checks }: Project): SettingsShown => ({ name, base, checks });

const SAVE = "save";
const NONE: string[] = [];
/** Once there is nothing to save any more. */
const AFTER_SAVING = [SAVE, "main"] as const;

/** Whether the owner began something at one of these places and has not saved it. */
function useBegun(...drafts: string[]): boolean {
  const host = useHost();
  const begun = () => drafts.some((key) => host.draft(key) !== undefined);
  return useSyncExternalStore(host.subscribe, begun, begun);
}

function Form({ project, group, at }: { project: Project; group: SettingsGroup; at: string | null }) {
  const key = `settings ${project.id}`;
  const saved = shownOf(project);
  const [draft, set] = useDraft<Draft>(key);
  const now = draft ? settled({
    ...draft, name: saved.name, was: { ...draft.was, name: saved.name },
    ...(draft.sent && { sent: { ...draft.sent, settings: { ...draft.sent.settings, name: saved.name } } }),
  }, saved) : typedOf(saved);
  const name = usePreference(project, "name", {
    path: "name", read: (one) => one.name, body: (name, was) => ({ name, was }), describe: String,
    apply: (one, name) => ({ ...one, name }),
    clean: (text) => text.trim(),
    invalid: (text) => !text.trim() ? "Give the project a name." : [...text.trim()].length > 100 ? "Use at most 100 characters." : undefined,
  });
  const spare = draft && isUntouched(now, saved);
  useEffect(() => { if (spare) set(undefined); }, [spare, set]);
  const edit = (next: Partial<Draft>) => set({ ...now, ...next });
  const change = useChange();
  const shown = useNothingShown();
  const trials = useRead(paths.read.trials(project.id)).value;
  const host = useHost();
  // Without them the name can be typed all the same.
  const branches = useRead(paths.read.repository(project.repo)).value?.branches ?? NONE;
  const wanted = wantedOf(now);
  // What was written stays as it is. Only the owner can say whether it still fits.
  const outdated = !agree(now.was, saved);
  const newChecks = !alike(wanted.checks, saved.checks);
  const off = outdated ? "First decide what counts, above."
    : !wanted.name ? "Give the project a name."
    : !wanted.base ? "Enter the branch new work starts from."
    : wrongChecks(wanted.checks);
  const running = trials?.find((t) => t.state === "running");
  const nothing = !outdated && agree(wanted, saved);
  const elsewhere = running && !now.checks.some((c) => runsAlike(commandOf(c), running.check) && now.base.trim() === running.base) ? running : undefined;
  const written: Record<SettingsGroup, boolean> = {
    general: useBegun(identityDraft(project.id), preference(project.id, "icon"), preference(project.id, "color")) || name.written,
    lead: useBegun(...leadDrafts(project.id)),
    work: useBegun(preference(project.id, "tasks"), preference(project.id, "tokens"), preference(project.id, "agent"), howToTryDraft(project.id), pasteDraft(project.id)) || !nothing,
    person: false,
    connections: useBegun(upstreamDraft(project.id), opensDraft(project.id), mayOpenDraft(project.id)),
  };
  // Back puts the page where it was.
  useEffect(() => {
    if (at !== null && !cameBack()) focusOn(at);
    // What had the focus can have stood only in the other group.
    else if (document.activeElement === document.body) {
      if (cameBack()) arrive(document.getElementById("group"));
      else focusOn("group");
    }
  }, [at, group]);
  return (
    <div className="grow bg-background px-(--gutter) pt-4 pb-16 font-sans text-base sm:pt-7">
      <div className="@container mx-auto grid w-full max-w-(--col-reading) grid-cols-[minmax(0,1fr)] content-start gap-9">
        <Title name={`Settings of ${project.name}`} className="sr-only">Settings of <ProjectName of={project} /></Title>
        {group === "work" && outdated && <Newer saved={saved} keep={() => { set(broughtTo(now, saved)); focusOn(AFTER_SAVING); }} drop={() => { set(undefined); focusOn("main"); }} />}
        <Groups label="Groups of settings" all={(Object.keys(GROUPS) as SettingsGroup[]).map((one) => ({ name: GROUPS[one], to: toSettings(project.id, one), on: one === group, written: written[one] }))} />
        {group === "general" && (
          <Group id="general" name="General" named>
            <Typed name={<>Name{name.progress}</>} label="Name" value={name.value} onChange={(text) => name.edit(text, 450)} onBlur={name.flush} status={name.status} />
            <IdentityPart project={project} />
            <Setting id="folder" name="Folder" says={<><Inert text={project.repo} />{!isInside(project) && <>, which belongs to the repository <Inert text={project.git} /></>}</>} />
            <ArchiveSetting project={project} />
          </Group>
        )}
        {group === "lead" && (
          <Group id="of-lead" name="Lead" named>
            <LeadArea project={project} />
            <WhoAccepts project={project} />
          </Group>
        )}
        {group === "work" && <>
          <Limits project={project} />
          <Group id="work" name="Work" named>
            <ProjectAgentPart project={project} />
            <Typed name="Work starts from" label="Branch new work starts from" says="What has not begun by then starts from the new branch." value={now.base} onChange={(base) => edit({ base })} all={branches} />
            <HowToTryPart project={project} />
            <FeedbackArea project={project.id} />
          </Group>
          <Group id="checks" name="Checks" says={now.checks.length > 0 && "Orchard runs these on this computer, on every saved commit, one after the other."}>
            {project.unseenChecks && <p className="py-3">Nobody has seen yet whether <Inert text={project.unseenChecks.length > 3 ? `${project.unseenChecks.length} checks` : list(project.unseenChecks)} /> can pass here. They run in a closed room without the internet, so try {project.unseenChecks.length === 1 ? "it" : "them"} before a worker’s result needs {project.unseenChecks.length === 1 ? "it" : "them"}.</p>}
            {elsewhere && (
              <div className="grid justify-items-start gap-1.5 py-3">
                <p>This is being tried on <code><Inert text={elsewhere.base} /></code>, {rights(elsewhere.check)}: <code><Inert text={joinCommand(elsewhere.check.command)} /></code></p>
                <StopTry key={elsewhere.id} project={project.id} trial={elsewhere} focus="checks" />
              </div>
            )}
            {now.checks.length === 0 ? <p className="py-3">{saved.checks.length > 0 ? "None, once you save this." : "None here, so nothing tests a new task’s result before you accept it."} The checks of your repository count at its pull request{!project.upstream && <>, once you say under <a className="text-primary" href={toSettings(project.id, "connections")}>Connections</a> where it is on GitHub</>}. Agents read in <code>AGENTS.md</code> how to verify their work.</p> : (
              <ul className="grid list-none grid-cols-[minmax(0,1fr)] divide-y divide-border">
                {now.checks.map((check, i) => (
                  <li key={check.id}>
                    <CheckRow n={i + 1} check={check}
                      written={!saved.checks.some((one) => alike([one], [commandOf(check)]))}
                      edit={(next) => edit({ checks: now.checks.map((c) => (c.id === check.id ? { ...c, ...next } : c)) })}
                      remove={() => { edit({ checks: now.checks.filter((c) => c.id !== check.id) }); focusOn("checks"); }}>
                      <Tried id={`tried-${check.id}`} project={project.id} base={now.base.trim()} command={commandOf(check)} called={calledOf(check, i + 1)} trials={trials} />
                    </CheckRow>
                  </li>
                ))}
              </ul>
            )}
            <div className="grid grid-cols-[minmax(0,1fr)] gap-1 py-3">
              <Button variant="outline" size="sm" className="mb-1 justify-self-start touch:min-h-touch" onClick={() => {
                const id = nextId(now.checks);
                edit({ checks: [...now.checks, { ...EMPTY, id }] });
                focusOn(`check-${id}`);
              }}>Add a check</Button>
              <Paste project={project.id} add={(rows) => {
                const more = added(now.checks, rows);
                if (more[0]) {
                  edit({ checks: [...now.checks, ...more] });
                  focusOn(`check-${more[0].id}`);
                }
                return more.length;
              }} />
              <Downloads project={project} />
              {project.olderChecks && (
                <details>
                  <Summary>{project.olderChecks.length === 1 ? "One task keeps" : `${project.olderChecks.length} tasks keep`} older checks</Summary>
                  <p className="pl-5.5">A task has the checks from its first approval. To take the project’s present ones for a task, open it.</p>
                  <ul className="pt-1 pb-1 pl-10">
                    {project.olderChecks.map((o) => <li key={o.taskId}><a className="text-primary" href={href(["tasks", o.taskId], { show: "checks" })}><Inert text={o.title} /></a></li>)}
                  </ul>
                </details>
              )}
            </div>
          </Group>
        </>}
        {group === "person" && <NeedsPersonGroup at={{ project: project.id }} named />}
        {group === "connections" && (
          <Group id="connections" name="Connections" named>
            <UpstreamPart project={project} />
            <OwnTools />
          </Group>
        )}
      </div>
      {group === "work" && !nothing && (
        <SaveBar>
            {newChecks && <p className="flex-[1_1_16rem] text-sm text-muted-foreground">The new checks count for every task whose brief you approve for the first time from now on.</p>}
            {!outdated && <Button variant="ghost" onClick={() => { set(undefined); focusOn("main"); }}>Discard changes</Button>}
            <Act look="go" change={change} shown={shown} off={off} onAct={() => {
              edit({ sent: { settings: wanted, checks: now.checks } });
              void change.send<Project, ChangeProject>(paths.project(project.id) + "/settings", { ...wanted, was: now.was }, {
                say: "Settings saved", sent: key, focus: AFTER_SAVING,
                refused: () => {
                  const since = host.draft<Draft>(key);
                  if (since) host.setDraft(key, unsent(since));
                },
                done: (answer) => {
                  const since = host.draft<Draft>(key);
                  if (since) host.setDraft(key, settled(since, shownOf(answer)));
                  void host.again(paths.read.projects);
                },
              });
            }}>Save the settings</Act>
        </SaveBar>
      )}
    </div>
  );
}

function WhoAccepts({ project }: { project: Project }) {
  const accepts = useRead(paths.read.accepts(project.id)).value;
  return (
    <Setting id="accepts" name="Who accepts results" says={accepts && acceptsWord(accepts, project.lead)}
      end={<a className={cn(buttonVariants({ variant: "outline", size: "sm" }), "text-foreground no-underline touch:min-h-touch")} href={href(["projects", project.id, "accepts"])} aria-label="Change who accepts results">Change</a>} />
  );
}

function ArchiveSetting({ project }: { project: Project }) {
  const archiving = useArchiving(project);
  return (
    <Setting id="archive-it" name="Archive" says="Hides it and stops its work. You can bring it back, or delete it for good after that."
      end={<Button variant="outline" size="sm" className="touch:min-h-touch" onClick={archiving.archive}>Archive</Button>}>
      <ArchiveArea project={project} back="archive-it" {...archiving} />
    </Setting>
  );
}

/** There only while something is not saved. */
function SaveBar({ children }: { children: ReactNode }) {
  const box = useRef<HTMLDivElement>(null);
  useHandsOver(box, "main");
  return (
    <div ref={box} id={SAVE} role="group" aria-label="Save" tabIndex={-1} className="sticky bottom-0 z-2 mt-9 border-t border-border bg-background py-3">
      <div className="mx-auto flex w-full max-w-(--col-reading) flex-wrap items-center justify-end gap-x-4 gap-y-2">{children}</div>
    </div>
  );
}

const isInside = ({ repo, git }: Project) => git === repo || git.startsWith(`${repo}/`);

/** A setting that is one line of words. */
function Typed({ name, label, says, status, value, onChange, onBlur, all }: { name: ReactNode; label: string; says?: string; status?: ReactNode; value: string; onChange: (next: string) => void; onBlur?: () => void; /** The branches to choose from, where it is one. */ all?: string[] }) {
  const id = useId();
  const looks = "min-h-9! w-full! py-1.5! sm:w-72! touch:min-h-touch!";
  return <Setting field id={id} name={name} says={says} end={all
    ? <Suggest aria-label={label} called="Branches" className={looks} all={all} value={value} onChange={onChange} />
    : <input aria-label={label} className={looks} onBlur={onBlur} value={value} spellCheck={false} autoComplete="off" onChange={(e) => onChange(e.target.value)} />}>{status}</Setting>;
}

/** A choice comes once the Host can let them in (issue 4). Until then this says what its runner does, as in crates/runner/README.md. */
const OwnTools = () => (
  <Setting id="own" name="Your own tools" says="Agents get Orchard’s tools and skills, not the skills and MCP servers you use in the terminal.">
    <More title="Details">{() => (
      <Facts rows={[
        ["Claude Code", "Only settings that an organization manages. It does not load your own CLAUDE.md."],
        ["Codex", "Your own AGENTS.md."],
        ["Antigravity", "Your own rules and skills. It cannot leave out plugins, hooks, settings that allow actions, or MCP servers, not even disabled ones, so Orchard does not start it while you have any there."],
      ]} />
    )}</More>
  </Setting>
);

const pasteDraft = (project: string) => `pasted checks ${project}`;

/** Fills in the fields of several checks at once. The owner reads them there and saves them like any other. */
function Paste({ project, add }: { project: string; add: (rows: Pick<Typed, "name" | "line">[]) => number }) {
  const [text, set] = useDraft<string>(pasteDraft(project));
  const [said, say] = useState("");
  const [begun] = useState(text !== undefined);
  return (
    <details open={begun}>
      <Summary>Paste several checks</Summary>
      <div className="grid grid-cols-[minmax(0,1fr)] justify-items-start gap-2.5 pb-1 pl-5.5 *:w-full">
        <Field label="Table with a name and a command in each row" hint="Copied from a page or as Markdown. This only fills in the fields above. Nothing is saved yet, and no check may use this computer’s own network until you allow it there.">
          {(ids) => <textarea {...ids} rows={5} value={text ?? ""} spellCheck={false} onChange={(e) => { set(e.target.value || undefined); say(""); }} />}
        </Field>
        <Button variant="outline" className="w-auto!" onClick={() => {
          const found = pastedChecks(text ?? "");
          if ("problem" in found) return say(found.problem);
          const count = add(found.rows);
          set(undefined);
          say(count === 0 ? "All of these are there already." : `${count} added. Read them above, then save.`);
        }}>Fill them in</Button>
        <p role="status" className="empty:hidden">{said}</p>
      </div>
    </details>
  );
}

/** Somebody saved other settings since the owner began to write. */
function Newer({ saved, keep, drop }: { saved: SettingsShown; keep: () => void; drop: () => void }) {
  return (
    <div role="group" aria-label="Changed since you began" className="grid grid-cols-[minmax(0,1fr)] gap-2.5 border-y border-border py-3">
      <p role="status"><b>These settings changed since you began to write.</b> Saved now are:</p>
      <ul className="grid list-none gap-1 border-l-3 border-input pl-3.5">
        <li>Branch: <Inert text={saved.base} /></li>
        {saved.checks.map((c) => <li key={c.name}><CommandLine check={c} /></li>)}
        {saved.checks.length === 0 && <li>No checks</li>}
      </ul>
      <p>If you go on, what you changed stays, and everything else becomes what is saved now.</p>
      <div className="btns">
        <Button variant="outline" onClick={keep}>Go on with what I wrote</Button>
        <Button variant="outline" onClick={drop}>Take the saved ones</Button>
      </div>
    </div>
  );
}

/** A check with its command, as one would type it. */
export function CommandLine({ check }: { check: CheckCommand }) {
  return <><Inert text={check.name} />: <code><Inert text={joinCommand(check.command)} /></code>{check.loopback && ", with this computer’s own network"}</>;
}

const rights = ({ loopback }: CheckCommand) => (loopback ? "with this computer’s own network" : "without a network");
/** How a try ended. Never the words or the colors of a check, because it counts for nothing. */
const triedWord: Record<Check["state"], string> = {
  waiting: "it waits", running: "it runs", pass: "it went well", fail: "it failed", cancelled: "it was stopped", skipped: "it was skipped", unknown: "there is no result",
};

/** Tries exactly the command that is typed here, on the branch that is typed above, and shows how that one ended. */
function Tried({ id, project, base, command, called, trials }: { id: string; project: string; base: string; command: CheckCommand; called: ReactNode; trials: Trial[] | undefined }) {
  const change = useChange();
  const last = trials?.find((t) => runsAlike(t.check, command) && t.base === base);
  const busy = trials?.some((t) => t.state === "running");
  // What is typed goes along as it is. Only what ran last has to be the same as on screen.
  const shown = useShown(trials && { newest: trials[0]?.id }, { newest: () => undefined });
  const off = !command.name || !command.command.length ? "Give it a name and a command first."
    : hasEmptyWord(command) ? "No argument can be empty."
    : !base ? "Enter the branch first."
    : busy && "One command at a time.";
  return (
    <div className="grid grid-cols-[minmax(0,1fr)] justify-items-start gap-2">
      <div role="status" id={id} tabIndex={-1} className="empty:hidden">
        {last && (
          <p>
            {last.state === "running" ? "Being tried" : "Tried"} on <code><Inert text={last.base} />{last.commit && ` ${short(last.commit)}`}</code>, {rights(last.check)}
            {last.state === "running" ? ". It ends after 30 minutes at the latest." : <>: <b>{triedWord[last.state]}</b></>}
          </p>
        )}
      </div>
      {last?.output && <Output key={last.id} text={last.output} state={last.state} />}
      {last?.state === "running"
        ? <StopTry key={last.id} project={project} trial={last} focus={id} />
        : (
          <Act change={change} shown={shown} off={off} onAct={({ newest }) =>
            void change.send<Trial[], TryCheck>(paths.project(project) + "/trials", { check: command, base, ...(newest !== undefined && { newest }) }, {
              say: `Trying ${command.name}`, shows: paths.read.trials(project), focus: id,
            })}><span>Try {called}</span></Act>
        )}
    </div>
  );
}

function StopTry({ project, trial, focus }: { project: string; trial: Trial; focus: string }) {
  const change = useChange();
  const shown = useShown({ trialId: trial.id }, { trialId: "what is being tried" });
  return (
    <Act change={change} shown={shown} onAct={({ trialId }) =>
      void change.send<Trial[], StopTrial>(paths.project(project) + "/trials/stop", { trialId }, { say: "Stopping it", shows: paths.read.trials(project), focus })}>
      <span>Stop <Inert text={trial.check.name} /></span>
    </Act>
  );
}
