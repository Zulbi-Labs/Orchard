import { useState, type ReactNode } from "react";
import * as paths from "../api/paths.ts";
import type { Kind, Project, SetUpstream, UpstreamAt } from "../api/types.ts";
import { Choice, Choices } from "../components/choice.tsx";
import { Fold } from "../components/setting.tsx";
import { Inert } from "../text/Text.tsx";
import { Act, Field, Quote, When } from "../ui/parts.tsx";
import { MayOpen, mayOpenDraft } from "./MayOpen.tsx";
import { useNothingShown, useShown, type Shown } from "../ui/shown.ts";
import { useChange, useDraft, useHost, useRead, type Change } from "../ui/use.ts";

interface Draft { address: string; branch: string }

/** What people paste is the address of the page, and what they type is mostly `owner/name`. */
export function repositoryOf(typed: string): Pick<UpstreamAt, "host" | "repository"> | undefined {
  const parts = typed.trim().replace(/^https:\/\//, "").replace(/\/$/, "").replace(/\.git$/, "").split("/");
  const [host, owner, name] = parts.length === 2 ? ["github.com", ...parts] : parts;
  return parts.length <= 3 && host && owner && name ? { host, repository: `${owner}/${name}` } : undefined;
}

function useSet(project: Project, change: Change, saved?: () => void) {
  const host = useHost();
  return (body: Omit<SetUpstream, "requestId">, say: string, sent?: string, gone: string[] = []) =>
    void change.send<Project, SetUpstream>(paths.project(project.id) + "/upstream", body, {
      say, focus: "upstream", ...(sent && { sent }),
      done: (answer) => {
        host.renew(paths.read.projects, (all) => all.map((p) => (p.id === answer.id ? answer : p)));
        for (const draft of gone) host.setDraft(draft, undefined);
        saved?.();
      },
    });
}

/** Where the project's work goes outside of this computer. Reading it sends nothing. A pull request is the owner’s tap at a task. */
export function UpstreamPart({ project }: { project: Project }) {
  // What the owner saved here is nothing that changed while they were reading.
  const [saves, count] = useState(0);
  const { upstream: at } = project;
  const begun = [useDraft(upstreamDraft(project.id))[0], useDraft(opensDraft(project.id))[0], useDraft(mayOpenDraft(project.id))[0]].some((draft) => draft !== undefined);
  return (
    <Fold id="upstream" name="On GitHub" called="where it is on GitHub" written={begun}
      says={!at ? "Not connected. Orchard looks only at your folder." : <><Inert text={`${at.host}/${at.repository}`} />, branch <Inert text={at.branch} />{at.problemSince && ". It cannot be read now."}</>}>
      {() => (at ? <Connected key={saves} project={project} at={at} saved={() => count(saves + 1)} /> : <Connect project={project} />)}
    </Fold>
  );
}

export const upstreamDraft = (project: string) => `upstream ${project}`;
export const opensDraft = (project: string) => `opens ${project}`;

function Connected({ project, at, saved }: { project: Project; at: NonNullable<Project["upstream"]>; saved: () => void }) {
  const change = useChange();
  const set = useSet(project, change, saved);
  const { host, repository, branch, opens } = at;
  const shown = useShown<UpstreamAt>({ host, repository, branch, ...(opens !== undefined && { opens }) }, { host: "the host", repository: "the repository", branch: "the branch", opens: "who opens the pull requests" });
  const can = useRead(paths.read.kinds).value?.attached.filter((one) => one.creates && one.agreedAt !== undefined);
  return (
    <>
      <p>
        Orchard reads the branch <code><Inert text={branch} /></code> of <code><Inert text={`${host}/${repository}`} /></code>.
        {" "}New work starts from it when it is newer than <code><Inert text={project.base} /></code> in your folder.
      </p>
      {at.problem && !at.problemSince ? <p><Inert text={at.problem} /></p>
        : at.problem ? <p>It cannot be read since <When at={at.problemSince!} />: <Quote text={at.problem} /> Orchard keeps trying. Until then it goes by what it read last.</p>
        : <p className="text-muted-foreground">{at.readAt ? <>Last read <When at={at.readAt} />.</> : "It is being read."}</p>}
      {can && (can.length > 0 || opens !== undefined) && <WhoOpens project={project} can={can} shown={shown} change={change} set={set} />}
      {can && can.length > 0 && <MayOpen project={project} />}
      <p className="text-muted-foreground">If you stop reading this branch, you’ll need to allow automatic pull requests again after reconnecting.</p>
      <Act change={change} shown={shown} onAct={(was) => set({ was }, "Orchard does not read it any more", undefined, [opensDraft(project.id), mayOpenDraft(project.id)])}>Stop reading it</Act>
    </>
  );
}

const GH = "gh";

function WhoOpens({ project, can, shown, change, set }: { project: Project; can: Kind[]; shown: Shown<UpstreamAt>; change: Change; set: ReturnType<typeof useSet> }) {
  const key = opensDraft(project.id);
  const [chosen, choose] = useDraft<string>(key);
  // The Host takes the only one that can, if the owner chose nobody.
  const now = shown.facts?.opens ?? (can.length === 1 ? can[0]!.id : GH);
  const next = chosen ?? now;
  const one = (id: string, title: ReactNode, says: ReactNode) => (
    <Choice key={id} group={key} title={title} checked={next === id} onChoose={() => choose(id === now ? undefined : id)}>{says}</Choice>
  );
  return (
    <div className="grid w-full grid-cols-[minmax(0,1fr)] justify-items-start gap-3">
      <fieldset className="w-full">
        <legend className="mb-1 font-semibold">Who opens a pull request that you send</legend>
        <Choices>
          {can.map(({ id, title }) => one(id, <Inert text={title} />, <>The artifact type <code><Inert text={id} /></code> opens it.</>))}
          {now !== GH && !can.some(({ id }) => id === now) && one(now, <Inert text={now} />, "This artifact type cannot run now. Until it can, gh opens them.")}
          {one(GH, <>GitHub’s program <code>gh</code></>, "Choose this if an artifact type finds no sign-in, as can happen with a company’s GitHub.")}
        </Choices>
      </fieldset>
      {next !== now && <Act change={change} shown={shown} look="go" late="Still reading it…" onAct={(was) => set({ upstream: { ...was, opens: next }, was }, "That counts from the next pull request on", key)}>Save who opens them</Act>}
    </div>
  );
}

function Connect({ project }: { project: Project }) {
  const key = upstreamDraft(project.id);
  const [draft, write] = useDraft<Draft>(key);
  const now = draft ?? { address: "", branch: project.base };
  const change = useChange();
  const set = useSet(project, change);
  const shown = useNothingShown();
  const repository = repositoryOf(now.address);
  const branch = now.branch.trim();
  const off = !now.address.trim() ? "Enter the repository."
    : !repository ? "Write it as owner/name, or paste its address."
    : !branch ? "Enter the branch that your work is merged into."
    : undefined;
  return (
    <>
      <p className="text-muted-foreground">
        Orchard looks only at your folder now. If you merge on GitHub, it notices that after your next <code>git pull</code>.
        Name the repository, and it notices by itself. It reads this one branch with the sign-in of GitHub’s
        program <code>gh</code>, and leaves your folder as it is. It sends work there only when you open a pull request at a task.
      </p>
      <div className="grid gap-3 sm:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
        <Field label="Repository on GitHub">
          {(ids) => <input {...ids} value={now.address} placeholder="owner/name" spellCheck={false} autoComplete="off" onChange={(e) => write({ ...now, address: e.target.value })} />}
        </Field>
        <Field label="Branch you merge into">
          {(ids) => <input {...ids} value={now.branch} spellCheck={false} autoComplete="off" onChange={(e) => write({ ...now, branch: e.target.value })} />}
        </Field>
      </div>
      <Act change={change} shown={shown} off={off} late="Still reading it…" onAct={() =>
        set({ upstream: { ...repository!, branch } }, "Orchard reads it from now on", key)}>Read this branch</Act>
    </>
  );
}
