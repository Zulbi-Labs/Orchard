import { ProjectWait } from "./ProjectLimits.tsx";
import { Commit, ExactLink } from "../ui/comparison.tsx";
import { artifactAt, besideTask, openableAddress } from "../ui/chips.ts";
import { useContext, useEffect, useState, type ReactNode } from "react";
import * as paths from "../api/paths.ts";
import type { Loaded } from "../api/host.ts";
import type { Account, Incoming, Project, Review, StartReview, Task, TheirFile, Whose } from "../api/types.ts";
import { Button } from "../components/button.tsx";
import { cardVariants } from "../components/card.tsx";
import { Tick } from "../components/choice.tsx";
import { Again, Outside, PullRequest as PullRequestIcon } from "../components/icons.tsx";
import { Input } from "../components/input.tsx";
import { Doc, Inert, OneName, Said } from "../text/Text.tsx";
import { Fields } from "../ui/form.tsx";
import { toSettings } from "../ui/groups.ts";
import { Act, Facts, Field, Missing, More, Sending, Title, Unsure, Wait, WaitPage, When } from "../ui/parts.tsx";
import { ProjectName } from "../ui/project.tsx";
import { go, href } from "../ui/route.ts";
import { same, useConfirmed, useNothingShown, useShown, type Shown } from "../ui/shown.ts";
import { VoiceContext, focusOn, useCreation, useDraft, useHost, useLook, useRead, useSettled, useStatus, type Change } from "../ui/use.ts";
import { count, list, short } from "../ui/words.ts";
import { AskAgain, askingFirst, Kept, RunsAs } from "./AskAgain.tsx";
import { NotListed } from "./AgentLine.tsx";
import { type Choosing, sentAsks, type Takes, takesChanged, useChosen, useTakes } from "./Asks.tsx";
import { accountsChanged, chosenAccount, notReady, pauseChanged, pauseFor, terms, type InThePause, type Terms } from "./facts.ts";
import { Limit, useAccounts } from "./Limit.tsx";
import { ModelPicker } from "./ModelPicker.tsx";
import { Bill, ExtraAccess, PaidBy } from "./Paid.tsx";
import { projectPullLink, prState } from "./pullRequestView.ts";

const FOUND = "found";
const Name = ({ of }: { of: string }) => <code><OneName text={of} /></code>;

/** `link` stands in the address, so that Back and a bookmark lead to the same pull request. */
export function ReviewPage({ projectId, link }: { projectId: string; link: string | undefined }) {
  return (
    <WaitPage of={useRead(paths.read.projects)} name="project">
      {(projects) => {
        const project = projects.find((p) => p.id === projectId);
        return project ? <Page project={project} link={link} /> : <Missing title="This project does not exist" />;
      }}
    </WaitPage>
  );
}

function Page({ project, link }: { project: Project; link: string | undefined }) {
  return (
    <div className="grid max-w-3xl grid-cols-[minmax(0,1fr)] content-start gap-5 px-4 pt-5 pb-16 font-sans text-base sm:px-6">
      <Title name="Review a pull request" className="font-sans text-xl font-bold tracking-normal">Review a pull request</Title>
      {project.upstream ? (
        <Asked project={project} link={link} />
      ) : (
        <p className="text-muted-foreground">Set a GitHub repository in <a className="text-primary" href={toSettings(project.id, "connections")}>project settings</a> first.</p>
      )}
    </div>
  );
}

/** What the owner wrote into the field, until they look at it. */
const fieldOf = (project: Project) => `review ${project.id}`;

/** The pull request of the address. Orchard asks GitHub for it once, and then again only when the owner wants that. */
function Asked({ project, link }: { project: Project; link: string | undefined }) {
  const host = useHost();
  const path = link === undefined ? undefined : paths.read.incoming(project.id, link);
  const looked = useRead(path);
  const look = useLook(path);
  const again = () => { if (path) void host.again(path); };
  return (
    <>
      <Which project={project} link={link} />
      {link !== undefined && <Look key={link} project={project} link={link} looked={looked} look={look} again={again} />}
    </>
  );
}

/** Paste a link for automatic lookup, or pick an already tracked pull request for this repository. */
function Which({ project, link }: { project: Project; link: string | undefined }) {
  const upstream = project.upstream!;
  const [written, write] = useDraft<string>(fieldOf(project));
  const text = written ?? link ?? "";
  const settled = useSettled(text);
  const artifacts = useRead(paths.read.artifacts).value;
  const pickable = (artifacts ?? []).filter((one) =>
    one.kindId === "orchard/pull-request" && one.link !== undefined
    && projectPullLink(one.link, upstream.host, upstream.repository) !== undefined
    && one.link !== link && !["merged", "closed"].includes(prState(one) ?? ""));

  const at = (wanted: string) => href(["projects", project.id, "review"], { link: wanted });
  const open = (wanted: string) => {
    write(undefined);
    go(at(wanted));
    focusOn(FOUND);
  };

  // Nobody tapped, so the focus stays in the field, where the owner may still be typing.
  const matched = written === undefined || settled !== written ? undefined : projectPullLink(settled, upstream.host, upstream.repository);
  useEffect(() => {
    if (matched === undefined) return;
    write(undefined);
    if (matched !== link) go(at(matched), { replace: link !== undefined });
  }, [matched]);

  return (
    <div className="grid grid-cols-[minmax(0,1fr)] gap-3">
      <Field label="Pull request link">
        {(ids) => (
          <Input {...ids} type="url" value={text} autoComplete="off" placeholder={`https://${upstream.host}/${upstream.repository}/pull/1`}
            onChange={(e) => write(e.target.value === (link ?? "") ? undefined : e.target.value)}
            onKeyDown={(e) => {
              if (e.key !== "Enter" || e.repeat) return;
              const wanted = text.trim();
              if (wanted && wanted !== link) open(wanted);
            }} />
        )}
      </Field>
      {pickable.length > 0 && (
        <div className="grid gap-1.5">
          <p className="text-sm text-muted-foreground">Or pick one</p>
          <ul className="grid list-none divide-y divide-border rounded-lg border border-border">
            {pickable.slice(0, 5).map((one) => (
              <li key={one.id}>
                <button type="button" className="flex w-full cursor-pointer items-center gap-2.5 px-3 py-2 text-left hover:bg-hover touch:min-h-touch" onClick={() => open(one.link!)}>
                  <PullRequestIcon className="size-4 shrink-0 text-muted-foreground" />
                  <span className="min-w-0 flex-1 truncate font-medium"><Inert text={one.title} /></span>
                  <span className="shrink-0 text-sm text-muted-foreground">#{one.link!.split("/").at(-1)}</span>
                </button>
              </li>
            ))}
          </ul>
        </div>
      )}
    </div>
  );
}

/** What the owner reads of it. Each look has an ID of its own, which says nothing to them. */
type Read = Omit<Incoming, "look" | "readAt">;
const readOf = ({ look: _, readAt: __, ...read }: Incoming): Read => read;

const NAMES: Partial<Record<keyof Read, string>> = {
  title: "its title", text: "its text", textCut: "its text", onto: "the branch it is for", base: "the commit where it left its branch", whose: "whose copy it comes from",
  copy: "whose copy it comes from", author: "who wrote it", files: "the files", more: "the files", steering: "the files", checks: "the checks", keptOut: "the checks", earlier: "what was reviewed before",
};
export function readChanged(was: Read, now: Read): string {
  const commit = was.version === now.version ? [] : [`the commit, from ${short(was.version)} to ${short(now.version)}`];
  const rest = (Object.keys(NAMES) as (keyof Read)[]).filter((name) => !same(was[name], now[name])).map((name) => NAMES[name]!);
  const all = [...new Set([...commit, ...rest])];
  // The design is made of the rest, so alone it changes only with an update of Orchard.
  return all.length ? list(all) : "what the reviewer is told";
}

interface Tapped { warning: string | undefined; look: string; read: Read; pause: InThePause | undefined; accounts: Terms[]; takes: Takes | undefined }

/** A start as it was sent, and what the owner read on its button. */
interface Sent { start: Omit<StartReview, "requestId">; name: string }

// The Host accepts a link to a tab or comment, and ignores case in the repository and leading zeroes in the number.
function reviewAt(path: string, link: string) {
  const pull = /^https:\/\/([^/]+\/[^/]+\/[^/]+)\/pull\/0*(\d+)(?:[/?#]|$)/.exec(link.trim());
  return `${path} ${pull ? `${pull[1]!.toLowerCase()}/pull/${pull[2]}` : link}`;
}

function PullName({ of, near }: { of: Pick<Review, "id" | "link">; near?: string }) {
  const all = useRead(paths.read.artifacts).value;
  const known = all && artifactAt(of.link, all);
  const panel = known?.kindId === "orchard/pull-request" ? besideTask(known, near) : undefined;
  const name = <>Pull request #<Inert text={of.id.name} /></>;
  return panel ? <ExactLink panel={panel}>{name}</ExactLink> : name;
}

function Look({ project, link, looked: { value, refusal }, look, again }: { project: Project; link: string; looked: Loaded<Incoming>; look: ReturnType<typeof useLook>; again: () => void }) {
  const { online } = useStatus();
  const accounts = useAccounts().value;
  const path = paths.project(project.id) + "/reviews";
  const at = reviewAt(path, link);
  const eligible = value && accounts?.find((a) => notReady(a) === undefined && a.budget !== "spent");
  // The first one that fits stands there. It never becomes another one by itself, because the button names it.
  const [first, setFirst] = useState<string>();
  if (first === undefined && eligible) setFirst(eligible.id);
  const choosing = useChosen(at, first === undefined ? undefined : { accountId: first });
  const { change, sent, label, unsure, send, forget } = useCreation<Task, StartReview>(path, choosing.draft, at);
  const skipChecks = useState(sent?.checks.length === 0);
  const progress = askingFirst(accounts?.find((account) => account.id === sent?.accountId));
  const review = ({ start, name }: Sent) => send(start, {
    say: `${name} is reviewing #${start.id.name}`, next: (task) => go(href(["tasks", task.id])),
    refused: again,
  }, name);
  const selected = choosing.agent?.accountId;
  const takes = useTakes(choosing.agent, accounts);
  // Up here, so that what the owner read is still known after a refusal in between.
  const shown = useShown<Tapped>(value && accounts && { warning: project.limits?.warning, look: value.look, read: readOf(value), pause: pauseFor(project), accounts: accounts.map(terms), takes }, {
    warning: "the project’s token limit", look: () => undefined, read: readChanged, pause: pauseChanged, accounts: (was, now) => accountsChanged(was, now, selected ?? ""), takes: takesChanged,
  });
  return (
    <section aria-labelledby={FOUND} className={cardVariants()}>
      <div className="flex items-start justify-between gap-2">
        <div className="grid min-w-0 gap-0.5">
          <h2 id={FOUND} tabIndex={-1} className="scroll-mt-16 text-lg font-semibold">{value ? <PullName of={value} /> : "Pull request"}</h2>
          {value && (
            <p className="flex flex-wrap items-center gap-x-2 text-sm text-muted-foreground">
              <span><Author author={value.author} /></span>
              <span>· <From whose={value.whose} copy={value.copy} /></span>
              <span>→ <Name of={value.onto} /></span>
              <span>· read <When at={value.readAt} /></span>
            </p>
          )}
        </div>
        <span className="flex shrink-0 items-center gap-1">
          <Button variant="ghost" size="icon" aria-label="Refresh" disabled={look === "asking" || !online} focusableWhenDisabled onClick={again}>
            <Again className={look === "asking" ? "animate-spin motion-reduce:animate-none" : ""} />
          </Button>
          {value && openableAddress(value.link)?.startsWith(`https://${value.host}/`) && (
            <a href={value.link} target="_blank" rel="noopener noreferrer" aria-label={`Open #${value.id.name} on GitHub`} className="inline-flex size-8 items-center justify-center rounded-md text-muted-foreground hover:bg-hover hover:text-foreground touch:size-touch">
              <Outside className="size-4" />
            </a>
          )}
        </span>
      </div>
      {(value || refusal) && look === "asking" && <p className="text-sm text-muted-foreground" role="status" aria-busy="true">Refreshing from GitHub…</p>}
      {(value || refusal) && look === "unanswered" && <p className="note" role="status">Could not reach GitHub.{value ? <> Showing data from <When at={value.readAt} />.</> : ""}</p>}
      {value ? sent ? <About of={value} /> : <Found project={project} link={link} of={value} accounts={accounts} shown={shown} choosing={choosing} skipChecks={skipChecks} asking={look === "asking"} change={change} send={review} />
        : refusal ? <p className="note" role="alert"><Inert text={refusal.message} /></p>
        : <p className="text-muted-foreground" role="status" aria-busy="true">Reading pull request from GitHub…</p>}
      {sent && (unsure
        ? <Lost at={at} sent={{ start: sent, name: label ?? sent.accountId }} change={change} send={review} forget={forget} />
        : <Sending text={progress.sending ?? "Starting review…"} late={progress.late} />)}
    </section>
  );
}

function Lost({ at, sent, change, send, forget }: { at: string; sent: Sent; change: Change; send: (one: Sent) => void; forget: () => void }) {
  const { start, name } = sent;
  const { troubles } = useContext(VoiceContext);
  const shown = useNothingShown();
  return (
    <>
      <Unsure at={at} what="review" where="the project" onForget={() => { troubles.drop(at); forget(); }} />
      <Act look="go" change={change} shown={shown} onAct={() => send(sent)}><span>Review #<OneName text={start.id.name} /> with <Inert text={name} /></span></Act>
      <p className="text-sm text-muted-foreground">Commit <code>{short(start.version)}</code>.</p>
      <Facts rows={[
        ["Model", <Inert text={start.asks?.model ?? "The tool chooses"} />],
        ...(start.asks?.effort ? [["Effort", <Inert text={start.asks.effort} />] as [string, ReactNode]] : []),
        ["Checks", <Inert text={start.checks.length ? list(start.checks) : "None"} />],
      ]} />
      <More title="Original review brief">{() => <Doc text={start.design} top={4} />}</More>
    </>
  );
}

function Found({ project, link, of, accounts, shown, choosing, skipChecks, asking: again, change, send }: {
  project: Project; link: string; of: Incoming; accounts: Account[] | undefined; shown: Shown<Tapped>; choosing: Choosing;
  skipChecks: [boolean, (skip: boolean) => void]; asking: boolean; change: Change; send: (one: Sent) => void;
}) {
  const others = of.whose === "others_copy";
  const written = useDraft<string>(fieldOf(project))[0]?.trim();
  // Somebody else's code runs only if the owner says so for what is on screen now.
  const [allowed, allow] = useConfirmed(shown);
  const [without, setWithout] = skipChecks;
  const runs = of.checks.length > 0 && (others ? allowed : !without);
  const account = accounts?.find((a) => a.id === choosing.agent?.accountId);
  const whyNot = notReady;
  const off =
    project.limits?.full ? project.limits.full : written && written !== link ? "Press Enter above to load the new link, or clear the field."
    : again ? "Waiting for GitHub…"
    : !account ? "Choose a reviewer first."
    : whyNot(account) ? whyNot(account)
    : account.budget === "spent" ? "This account’s budget is used up."
    : undefined;
  return (
    <>
      <About of={of} />
      <Fields change={change}>
        {of.checks.length > 0 && <TheirChecks of={of} runs={runs} set={(yes) => (others ? allow(yes) : setWithout(!yes))} off={shown.changed.length > 0} />}
        <fieldset className="grid gap-1.5">
          <legend className="text-sm font-semibold">Reviewer</legend>
          <Wait of={accounts ? { value: accounts } : {}} what="accounts">
            {(all) => (all.length === 0 ? <p className="text-muted-foreground">No agent configured. Open <a className="text-primary" href={href(["accounts"])}>Agents and plans</a>.</p> : (
              <div className="flex flex-wrap items-center gap-x-3 gap-y-1.5">
                <ModelPicker called="Reviewer" none="Choose a reviewer" accounts={all} chosen={choosing.agent} onPick={choosing.pick} whyNot={(a) => whyNot(a) ?? (a.budget === "spent" ? "Budget used up" : undefined)} />
                {account && <PaidBy account={account} className="text-sm text-muted-foreground" />}
              </div>
            ))}
          </Wait>
        </fieldset>
      </Fields>
      {account && <NotListed account={account} asks={choosing.agent?.asks} />}
      {account && <AskAgain key={account.id} account={account} useful={Boolean(account.asking) && !account.needsRestart} />}
      {account && (
        <>
          <Limit account={account} />
          <Kept account={account} />
        </>
      )}
      {account && <ExtraAccess account={account} />}
      <ProjectWait project={project} task="" />
      {project.paused && <p className="note"><b><ProjectName of={project} /> is paused.</b> This review will start; other work stays paused.</p>}
      <Act look={account?.limit ? "plain" : "go"} change={change} shown={shown} off={off} {...askingFirst(account)} onAct={(was) => {
        const on = was.accounts.find((a) => a.id === was.takes?.accountId);
        if (!on) return;
        const { read } = was;
        const start = {
          look: was.look, id: read.id, version: read.version, design: read.design, checks: runs ? read.checks : [],
          ...(was.warning && { warning: was.warning }), ...chosenAccount(on), ...sentAsks(was.takes), ...was.pause,
        };
        send({ start, name: on.name });
      }}>
        <span>{account?.limit ? "Try review of" : "Review"} #<OneName text={of.id.name} />{account && <> with <Inert text={account.name} /></>}</span>
      </Act>
      <More title="Details">{() => (
        <div className="grid w-full grid-cols-[minmax(0,1fr)] gap-3">
          <Facts rows={[
            ["Commit", <><code>{short(of.version)}</code> against <code>{short(of.base)}</code></>],
            ["Link", <Link host={of.host} link={of.link} />],
            ...(of.keptOut.length > 0 ? [["Excluded checks", <><Inert text={list(of.keptOut)} /> (require network)</>] as [string, ReactNode]] : []),
          ]} />
          {account && <Bill account={account} />}
          {account && <RunsAs account={account} />}
          <More title="Review brief">{() => <Doc text={of.design} top={4} />}</More>
        </div>
      )}</More>
    </>
  );
}

/** Where its branch is, in words that say whose it is. */
function From({ whose, copy }: { whose: Whose; copy: string | undefined }) {
  if (whose === "place") return <>branch in this repository</>;
  if (whose === "own_copy") return <>{copy === undefined ? "same owner’s fork" : <Name of={copy} />}</>;
  return <><b className="font-semibold text-foreground">fork</b>{copy !== undefined ? <> (<Name of={copy} />)</> : " (deleted)"}</>;
}

const Author = ({ author }: { author?: string | undefined }) => (author === undefined ? <>deleted account</> : <Inert text={author} />);

/** The Host made it from the number. Anything else would be somebody's words. */
export const Link = ({ host, link }: { host: string; link: string }) => (openableAddress(link)?.startsWith(`https://${host}/`)
  ? <a className="break-all text-primary" href={link} target="_blank" rel="noopener noreferrer">{link}</a> : <Inert text={link} />);

function About({ of }: { of: Incoming }) {
  const { earlier } = of;
  return (
    <>
      {earlier && (
        <p className="note">
          {earlier.version === of.version ? "This commit already has a review: " : <>Earlier commit <code>{short(earlier.version)}</code> was reviewed: </>}
          <a className="text-primary" href={href(["tasks", earlier.taskId])}><Inert text={earlier.title} /></a>.
        </p>
      )}
      <Said by="Title"><p className="font-medium"><Inert text={of.title} /></p></Said>
      {of.text.trim() && (
        <More title="Description">{() => <Said by="Author’s description"><Doc text={of.text} top={3} />{of.textCut && <p className="text-sm text-muted-foreground">Continues on GitHub.</p>}</Said>}</More>
      )}
      <TheirFiles of={of} />
    </>
  );
}

const WAS: Record<TheirFile["was"], string> = { added: "new", changed: "changed", removed: "removed" };
const HOLDS: Record<TheirFile["holds"], string | undefined> = { ordinary: undefined, program: "executable", link: "symlink", submodule: "submodule" };
const MOST = 8;

function TheirFiles({ of: { files, more, steering } }: { of: Incoming }) {
  const all = files.length + more;
  const rest = files.slice(MOST);
  const lines = (some: TheirFile[]) => some.map((file) => (
    <li key={file.path} className="flex flex-wrap items-baseline gap-x-2">
      <Name of={file.path} />
      <span className="text-sm text-muted-foreground">{[WAS[file.was], HOLDS[file.holds]].filter(Boolean).join(", ")}</span>
      {file.steers && <b className="text-sm">instructs agents</b>}
    </li>
  ));
  return (
    <section aria-labelledby="their-files" className="grid grid-cols-[minmax(0,1fr)] gap-1.5">
      <h3 id="their-files" className="text-sm font-semibold">{all === 0 ? "No files changed" : `${count(all, "file")} changed`}</h3>
      {steering > 0 && (
        <p className="note">
          <b>{steering === 1 ? "1 file instructs" : `${steering} files instruct`} agents.</b> The reviewer keeps the base copy and sees this only as a diff.
        </p>
      )}
      {files.length > 0 && <ul className="grid list-none gap-0.5">{lines(files.slice(0, MOST))}</ul>}
      {rest.length > 0 && <More title={count(rest.length, "more file")}>{() => <ul className="grid list-none gap-0.5">{lines(rest)}</ul>}</More>}
      {more > 0 && <p className="text-sm text-muted-foreground">{count(more, "more file")} on GitHub.</p>}
    </section>
  );
}

function TheirChecks({ of: { checks, whose, author }, runs, set, off }: { of: Incoming; runs: boolean; set: (yes: boolean) => void; off: boolean }) {
  const label = whose === "others_copy"
    ? <>Run checks on {author ? <><Inert text={author} />’s</> : "this"} code</>
    : "Run project checks on this pull request";
  return (
    <div className="grid grid-cols-[minmax(0,1fr)] gap-1">
      <Tick checked={runs} disabled={off} onTick={set}>{label}</Tick>
      <p className="pl-6.5 text-sm text-muted-foreground"><Inert text={list(checks)} />{whose === "others_copy" && " · runs in sandbox"}</p>
    </div>
  );
}

/** On the task of a review: what it is about. All of it was fixed by the tap. */
export function Reviews({ of, task }: { of: Review; task: Task }) {
  const { projectId } = task;
  const matches = task.phaseDetails.filter((phase) => phase.result?.commit === of.version || phase.save?.commit === of.version);
  return (
    <section className={cardVariants()} aria-labelledby="reviews">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="grid gap-0.5">
          <h3 id="reviews" className="text-lg font-semibold"><PullName of={of} near={task.id} /></h3>
          <p className="flex flex-wrap items-center gap-x-2 text-sm text-muted-foreground">
            <span><Author author={of.author} /></span>
            <span>· <From whose={of.whose} copy={of.copy} /></span>
            {of.follows && <span>· <a className="text-primary" href={href(["tasks", of.follows])}>Earlier review</a></span>}
          </p>
        </div>
        <div className="flex items-center gap-2">
          <a className="inline-flex min-h-6 items-center text-sm font-medium text-primary touch:min-h-touch" href={href(["projects", projectId, "review"], { link: of.link })}>Review latest</a>
          {openableAddress(of.link)?.startsWith(`https://${of.host}/`) && (
            <a href={of.link} target="_blank" rel="noopener noreferrer" aria-label={`Open #${of.id.name} on GitHub`} className="inline-flex size-8 items-center justify-center rounded-md text-muted-foreground hover:bg-hover hover:text-foreground touch:size-touch">
              <Outside className="size-4" />
            </a>
          )}
        </div>
      </div>
      <More title="Details">{() => (
        <Facts rows={[
          ["Pull request", <Link host={of.host} link={of.link} />],
          ["Commit", <>{matches.length === 1 ? <Commit task={task} phase={matches[0]!} commit={of.version} /> : <code>{short(of.version)}</code>}, read <When at={of.readAt} /></>],
          ["Checks", of.checks.length ? <Inert text={list(of.checks)} /> : "None"],
        ]} />
      )}</More>
    </section>
  );
}
