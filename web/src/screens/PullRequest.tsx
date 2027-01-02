import { Fragment, useEffect, useRef, useState, type ReactNode } from "react";
import * as paths from "../api/paths.ts";
import type { Becomes, FinishPullRequest, LeavePullRequest, LeftBranch, Project, PullRequest, Sends, SendPullRequest, SentPullRequest, Task } from "../api/types.ts";
import { Button } from "../components/button.tsx";
import { Tick } from "../components/choice.tsx";
import { Input } from "../components/input.tsx";
import { Textarea } from "../components/textarea.tsx";
import { Decide } from "../frame/Bar.tsx";
import { seen } from "../text/inert.ts";
import { Doc, Inert, Said } from "../text/Text.tsx";
import type { OneChange } from "../ui/changes.ts";
import { openableAddress } from "../ui/chips.ts";
import { comparisonOf, ExactLink } from "../ui/comparison.tsx";
import { artifactPanel } from "../ui/tabs.ts";
import { toSettings } from "../ui/groups.ts";
import { Act, Facts, Field, More, OldWords, When } from "../ui/parts.tsx";
import { heard } from "../ui/points.ts";
import { same, useShown, type Names } from "../ui/shown.ts";
import { fromWord } from "../ui/kinds.ts";
import { focusOn, useChange, useDraft, useHost, useRead } from "../ui/use.ts";
import { actsMore, actsThen, checkWord, count, short, withoutOf } from "../ui/words.ts";
import { delivered } from "./Drop.tsx";
import { prState, type PrState } from "./pullRequestView.ts";
import { PrBadge } from "./PullState.tsx";
import { Files } from "./Files.tsx";
import { TakesOut } from "./FlagEnd.tsx";
import { Asked, Decline, Theirs } from "./Wish.tsx";
import { Wrong } from "./Wrong.tsx";
import { Why } from "./NeedsPerson.tsx";

const HEAD = "pull-request";
const Name = ({ of }: { of: string }) => <code><Inert text={of} /></code>;

export type Asks = "to_open" | "to_settle" | undefined;

interface Looking {
  /** Which replacement form is open ("1" or `<id>.<tries>`), kept in the address. */
  looking: string | undefined;
  look: (at: string | undefined) => void;
}

/** What the address says for a new one in place of this one. So it opens nothing for the next one that stops halfway. */
const anew = ({ shown }: SentPullRequest) => `${shown.id}.${shown.tries}`;

/** The way of a finished task to GitHub: filled-in form, one tap to open, and tracked status after. */
export function PullRequestPart({ task, project, quiet = false, free = true, next, asked, ...open }: Looking & {
  /** What the inbox asks about it. Only then a button to open it is the filled one. */
  asked: Asks;
  /** The page shows already what is there. */
  quiet?: boolean;
  /** Nothing else has the bar at the bottom. */
  free?: boolean;
  task: Task; project: Project | undefined; next: ReactNode;
}) {
  const result = delivered(task);
  const may = task.stage === "on_its_way" && result !== undefined && !task.plan.merged.includes(result);
  const sent = task.pullRequest;
  const box = (inside: ReactNode) => (
    <section aria-labelledby={HEAD} className="grid grid-cols-[minmax(0,1fr)] gap-3 not-has-[>:not(h2,:empty)]:absolute">
      <h2 id={HEAD} tabIndex={-1} className="sr-only">Pull request</h2>
      {inside}
    </section>
  );
  if (sent) {
    return box(
      <>
        <Sent task={task} project={project} sent={sent} result={result} may={may} next={next} quiet={quiet} free={free} asked={asked} {...open} />
        {sent.notLinked && <p className="text-sm text-muted-foreground">Linking pull request to this task…</p>}
      </>,
    );
  }
  if (!may || !project) return null;
  if (!project.upstream) {
    return <p id={HEAD} tabIndex={-1} className="text-sm text-muted-foreground">Set a GitHub repository in <a className="text-primary" href={toSettings(project.id, "connections")}>project settings</a> to open a pull request.</p>;
  }
  return box(<Proposal task={task} project={project} next={next} helps={asked === "to_open" || task.wish?.state === "asks"} />);
}

function Branches({ all, now }: { all: LeftBranch[]; now: boolean }) {
  if (!all.length) return null;
  return (
    <div className="note">
      <p><b>{now ? "Earlier branch may stay on GitHub" : "Earlier branch may still be on GitHub"}</b> — remove it there if unneeded:</p>
      <ul className="pl-4.5">{all.map((one) => <li key={`${one.host} ${one.repository} ${one.branch}`}><Name of={one.branch} /> at <Name of={one.repository} /></li>)}</ul>
    </div>
  );
}

const NAMES: Record<keyof Sends, string> = {
  resultId: "the accepted result", host: "the host", repository: "the repository", public: "who can read the repository", internal: "who can read the repository",
  base: "the branch it is for", branch: "the name of its branch", parent: "the commit it starts from", author: "the author", credit: "the last line of the commit",
  programs: "the files that GitHub can run", notPassed: "the checks that had not passed", onto: "the pull request that it goes onto", joined: "what came in from the base branch", standsOn: "the change that it stands on",
  becomes: "how it is opened and followed, and what happens by itself",
};
/** One action less that can happen by itself is no change to whoever agrees to it. */
const becomesChanged = (was: Sends["becomes"], now: Sends["becomes"]) =>
  !same({ ...was, byItself: [] }, { ...now, byItself: [] }) || actsMore(was?.byItself ?? [], now?.byItself ?? []) ? NAMES.becomes : undefined;
const sendsChanged = (was: Sends, now: Sends) => [...new Set((Object.keys(NAMES) as (keyof Sends)[])
  .filter((name) => (name === "becomes" ? becomesChanged(was[name], now[name]) : !same(was[name], now[name]))).map((name) => NAMES[name]))].join(", ") || undefined;

/** Only warns if rules will trigger automatically right after opening. */
function AutoRules({ of }: { of: Becomes | undefined }) {
  if (!of || of.byItself.length === 0) return null;
  return <p className="note"><b><Inert text={actsThen(of.byItself)} /></b></p>;
}

const visibilityOf = (sends: Sends) => (sends.public ? "Public" : sends.internal ? "Internal" : "Private");

/** What the owner wrote for one result. What they left alone is what Orchard proposes. */
interface Written { about: string; title?: string; text?: string; draft?: boolean; oldTitle?: string; old?: string }

/**
 * What would be sent, with what the owner changed about it. With `accepting` it is what this result would send once it is
 * accepted. Nothing is asked while `on` is false. `tested` is what they say that they tried themselves.
 */
export function useProposal(task: OneChange, project: Project | undefined, { accepting, on = true, tested = "" }: { accepting?: string; on?: boolean; tested?: string } = {}) {
  const host = useHost();
  const path = on ? paths.read.pullRequest(task.id, accepting, task.change?.id) : undefined;
  const { value: of, refusal } = useRead(path);
  const [asking, setAsking] = useState(false);
  const again = () => { if (!path || asking) return; setAsking(true); void host.again(path).finally(() => setAsking(false)); };
  // Asking GitHub takes a while, so no event does it. This is all that Orchard itself knows of it.
  const { shown: tried, state, stands, changed } = task.pullRequest ?? {};
  const rests = JSON.stringify([accepting ?? delivered(task), task.wish?.id, task.wish?.problem, tried, state, stands, changed, project?.upstream?.host, project?.upstream?.repository, project?.upstream?.branch]);
  const asked = useRef(rests);
  useEffect(() => {
    if (asked.current === rests) return;
    asked.current = rests;
    if (path) void host.again(path);
  }, [host, path, rests]);
  const key = `send ${task.change?.id ?? task.id}`;
  const [kept, keep] = useDraft<Written>(key);
  if (!of) return { of, refusal, asking, again, key };
  const { sends, wish } = of;
  const { onto } = sends;
  const written: Written = !kept || kept.about === sends.resultId ? { ...kept, about: sends.resultId }
    : { about: sends.resultId, ...(kept.draft !== undefined && { draft: kept.draft }), oldTitle: kept.title ?? kept.oldTitle ?? "", old: kept.text ?? kept.old ?? "" };
  const place = `${sends.host}/${sends.repository}`;
  // What the owner fixed for this place stands here, whatever was written before.
  const always = (name: string) => (of.create?.fixed.some((one) => one.name === name) ? `Fixed (${fromWord(of.create.from[`with.${name}`], place)}).` : undefined);
  const withTested = (text: string) => (tested ? `${text.trimEnd()}\n\n**What the owner tested**\n\n${tested}\n` : text);
  const word = (name: "title" | "text", from: Pick<PullRequest, "title" | "text"> = of) =>
    (always(name) ? undefined : written[name]) ?? (name === "text" && !always(name) ? withTested(from.text) : from[name]);
  // The text belongs to the pull request, and with `onto` that is there already.
  const [title, text] = [word("title"), onto ? "" : word("text")];
  const drafted = (from: Pick<PullRequest, "draft">) => !onto && ((always("draft") ? undefined : written.draft) ?? from.draft ?? false);
  const draft = drafted(of);
  const problem = title.trim() === of.title ? of.titleProblem : undefined;
  return {
    of, refusal, asking, again, key, written, always, title, text, draft, problem, place,
    write: (next: Partial<Written>) => keep({ ...written, ...next }),
    /** Whether an agent wrote what stands there now. */
    theirs: (name: "title" | "text") => wish !== undefined && wish.gave.includes(name) && word(name) === (name === "text" ? withTested(of.text) : of.title),
    /** Orchard's own proposal in the place of what an agent asked for. */
    takeOwn: () => wish && keep({ ...written, title: wish.ownTitle, ...(!onto && { text: withTested(wish.ownText), draft: wish.ownDraft }) }),
    off: !title.trim() ? "Write a title first." : problem ? "Change the title first." : seen(title) !== title ? "Remove invisible characters from the title first." : undefined,
    /** What the tap sends, from what was read. */
    body: (was: Read) => ({ sends: was.sends, ...(was.instead && { instead: was.instead }), ...(was.wish !== undefined && { wish: was.wish }), title: word("title", was).trim(), text: was.sends.onto ? "" : word("text", was), ...(drafted(was) && { draft: true }) }),
  };
}
type Prepared = ReturnType<typeof useProposal>;
type Ready = Extract<Prepared, { written: Written }>;
export const isReady = (one: Prepared): one is Ready => one.of !== undefined;

export const SENDS: Names<Read> = {
  sends: sendsChanged, instead: "how far the earlier one came", changes: "the files", leaves: "the branches that stay there",
  title: "the title that is proposed", text: "the text that is proposed", draft: "whether it opens as a draft", wish: "what somebody asked for", programsUnsure: "whether GitHub takes such files from you", mergedUnsure: "whether what was merged before is still there",
};

/** Why nothing can be sent now, with a way to ask again. */
export function NotNow({ of: { refusal, asking, again }, children }: { of: Prepared; children?: ReactNode }) {
  if (!refusal) return <p className="text-sm text-muted-foreground" role="status" aria-busy="true">Checking GitHub…</p>;
  return (
    <div className="note grid grid-cols-[minmax(0,1fr)] justify-items-start gap-2">
      <p>{children}<Inert text={refusal.message} /></p>
      <Button variant="outline" aria-disabled={asking} onClick={again}>Try again</Button>
      <p className="text-sm text-muted-foreground empty:hidden" role="status">{asking && "Checking GitHub…"}</p>
    </div>
  );
}

function Proposal({ task, project, next, helps, leave }: { task: Task; project: Project; next: ReactNode; helps: boolean; leave?: () => void }) {
  const one = useProposal(task, project);
  const change = useChange();
  // Up here, so that what the owner read is still known after a refusal in between.
  const shown = useShown<Read & { takesOut: string[] }>(one.of && { ...factsOf(one.of), takesOut: task.takesOut }, { ...SENDS, takesOut: "which flag it takes out of the code" });
  const cancel = leave && <Button variant="outline" onClick={leave}>Cancel</Button>;
  // The form has the wish otherwise. Whatever GitHub says, the owner can read it and say no.
  if (!isReady(one)) return <>{task.wish?.state === "asks" && <Asked task={task} wish={task.wish} />}<NotNow of={one} />{cancel && <div>{cancel}</div>}</>;
  const { onto } = one.of.sends;
  return (
    <>
      <WhatGoes task={task} project={project} one={one} busy={change.busy} />
      <TakesOut task={task} />
      <Decide next={next}>
        {cancel}
        <Act look={helps ? "go" : "plain"} change={change} shown={shown} off={one.off} late="Still contacting GitHub…" onAct={(was) =>
          void change.send<Task, SendPullRequest>(paths.task(task.id) + "/pull-request", one.body(was), {
            say: onto ? `Adding commit to #${onto}` : one.draft ? "Opening draft" : "Opening pull request", shows: paths.read.task(task.id), sent: one.key, focus: HEAD, ...(leave && { next: leave }),
          })}>{onto ? `Add commit to #${onto}` : one.draft ? "Open draft" : "Open pull request"}</Act>
      </Decide>
    </>
  );
}

export type Read = Pick<PullRequest, "sends" | "changes" | "leaves" | "title" | "text"> & { draft: boolean; instead: PullRequest["instead"]; wish: string | undefined; programsUnsure: boolean; mergedUnsure: boolean };
export const factsOf = ({ sends, instead, wish, changes, leaves, title, text, draft, programsUnsure, mergedUnsure }: PullRequest): Read => ({ sends, instead, wish: wish?.id, changes, leaves, title, text, draft: draft === true, programsUnsure: programsUnsure === true, mergedUnsure: mergedUnsure === true });

/** Where one reads it, if that is at the host that Orchard sent it to. */
export const addressOf = (sent: SentPullRequest | undefined) => sent?.number && sent.address === `https://${sent.host}/${sent.repository}/pull/${sent.number}` ? openableAddress(sent.address) : undefined;

function linksOf(task: Task, sent: SentPullRequest) {
  const address = addressOf(sent);
  const name = <>#{sent.number} at <Inert text={sent.repository} /></>;
  const linked = task.artifacts.filter(({ artifact }) => artifact.id === sent.artifactId);
  const link = linked.length === 1 ? <ExactLink panel={artifactPanel(task.id, sent.artifactId!)}>{name}</ExactLink> : name;
  const github = address && <a className="text-primary touch:min-h-touch touch:content-center" href={address} target="_blank" rel="noopener noreferrer">GitHub</a>;
  return { link, github };
}

/** What stands at GitHub and that a later commit does not change. It was written for what was sent before. */
function Stays({ number, says, address }: { number: number; says: { title: string; text: string }; address: string | undefined }) {
  const there = `#${number} on GitHub`;
  return (
    <section className="grid grid-cols-[minmax(0,1fr)] gap-2 border-t border-border pt-3" aria-labelledby="stays-there">
      <h3 id="stays-there" className="text-sm font-semibold">Current text of #{number}</h3>
      <p className="text-sm text-muted-foreground">
        Title and description stay unchanged — edit at {address ? <a className="text-primary" href={address} target="_blank" rel="noopener noreferrer">{there}</a> : there}.
      </p>
      <Said by="Title now"><p><Inert text={says.title} /></p></Said>
      {says.text.trim() && <Said by="Text now"><Doc text={says.text} top={5} /></Said>}
    </section>
  );
}

/** What goes where, as whom, and who can read it there. */
const Goes = ({ of: { of: { sends }, title } }: { of: Ready }) => (
  <>{sends.onto ? <>A commit onto #{sends.onto}</> : <>“<Inert text={title} />”</>} goes to <Name of={sends.repository} /> as <Inert text={sends.author} />. {sends.public ? "Everybody can read it." : sends.internal ? "Everybody in the company that owns it can read it." : "It is private."}</>
);

/** What is usual needs no words: a private repository, the base that the project has for it, no program that comes along, and Orchard's own way to open it. See decision 014. */
const isUsual = ({ sends, programsUnsure }: PullRequest, upstream: Project["upstream"]): boolean =>
  !sends.public && !sends.internal && sends.programs.length === 0 && !programsUnsure
  && (!sends.becomes?.opens || sends.becomes.kindId === "orchard/pull-request")
  && upstream !== undefined && sends.host === upstream.host && sends.repository === upstream.repository && sends.base === upstream.branch;

/**
 * Everything that would leave the computer. With `folded` it stands beside a decision about the work itself: one line says
 * where it goes and as whom, and opens to the form. What is in the way and what to know before it never folds.
 */
export function WhatGoes({ task, project, one, busy, folded = false }: { task: Task; project: Project | undefined; one: Ready; busy: boolean; folded?: boolean }) {
  const { of, written, always, theirs, title, text, draft, problem, place, write } = one;
  const { sends, changes, leaves, instead, wish } = of;
  const { onto, becomes } = sends;
  const without = withoutOf(task.phaseDetails);
  const untold = !onto && !text.includes("**Not done:**");
  const [locked, lockedText, lockedDraft] = [always("title"), always("text"), always("draft")];
  const compared = task.phaseDetails.filter((phase) => phase.result?.id === sends.resultId);
  const fileCount = changes.files.length + changes.more.length;
  const customOpen = of.create && (of.create.from.title ?? of.create.from.says);
  const oldTitle = written.oldTitle && <OldWords words={{ about: written.about, text: written.title ?? "", old: written.oldTitle }} set={({ text: next }) => write({ ...(next !== undefined && { title: next.replaceAll("\n", " ") }), oldTitle: "" })} />;
  const titleProblem = problem && <p className="note bad"><Inert text={problem} /></p>;
  const oldText = !onto && written.old && <OldWords words={{ about: written.about, text: written.text ?? "", old: written.old }} set={({ text: next, old }) => write({ ...(next !== undefined && { text: next }), old: old ?? "" })} />;
  const stays = onto && of.stays && <Stays number={onto} says={of.stays} address={addressOf(task.pullRequest)} />;
  const unseen = <Unseen title={title} text={text} clear={() => write({ title: seen(title), text: seen(text) })} />;
  const titleField = (
    <Field label={onto ? "Commit title" : "Title"} hint={[theirs("title") && "Written by the agent.", locked].filter(Boolean).join(" ") || undefined}>
      {(ids) => <Input {...ids} value={title} readOnly={busy || locked !== undefined} autoComplete="off" onChange={(e) => write({ title: e.target.value })} />}
    </Field>
  );
  const textField = !onto && (
    <>
      <Field label="Text" hint={[theirs("text") && "Written by the agent — read before opening.", lockedText].filter(Boolean).join(" ") || undefined}>
        {(ids) => <Textarea {...ids} rows={8} value={text} readOnly={busy || lockedText !== undefined} onChange={(e) => write({ text: e.target.value })} />}
      </Field>
      {of.textDoes && text === of.text && <p className="note"><Inert text={of.textDoes} /></p>}
    </>
  );
  const rest = (
    <div className="flex flex-wrap items-end gap-x-5 gap-y-3">
      <div className="min-w-40 flex-1 sm:max-w-60">
        <Field label="Base">
          {(ids) => <Input {...ids} value={sends.base} readOnly />}
        </Field>
      </div>
      {!onto && (
        <div className="grid gap-1 pb-1">
          <Tick checked={draft} disabled={busy || lockedDraft !== undefined} onTick={(is) => write({ draft: is })}>Draft</Tick>
          {lockedDraft && <p className="text-xs text-muted-foreground">{lockedDraft}</p>}
        </div>
      )}
    </div>
  );
  const opening = customOpen && of.create && <p className="text-sm"><b><Inert text={of.create.title} />:</b> <Inert text={of.create.says} /> <span className="text-muted-foreground">({fromWord(customOpen, place)})</span></p>;
  const outside = !isUsual(of, project?.upstream) && <p className="text-sm text-muted-foreground">Goes out as you on GitHub, where it can start programs with the repository’s secrets. {of.create?.risk ? <Inert text={of.create.risk} /> : "Mails about it cannot be taken back."}</p>;
  const facts = (
    <div className="grid w-full grid-cols-[minmax(0,1fr)] gap-3">
      <Facts rows={[
        [onto ? "Branch" : "New branch", <><Name of={sends.branch} /> → <Name of={sends.base} /></>],
        [onto || sends.standsOn ? "On top of" : "Starts from", <code>{short(sends.parent)}</code>],
        ...(sends.joined ? [["Merged base", <><Name of={sends.base} /> at <code>{short(sends.joined)}</code></>] as [string, ReactNode]] : []),
        ["Credit", <Inert text={sends.credit} />],
        ["Opened by", becomes?.opens ? <Inert text={becomes.title} /> : "GitHub’s program gh"],
      ]} />
      <Files changes={changes} at={compared.length === 1 ? { phase: compared[0]!, proposal: sends.resultId } : undefined} closed />
    </div>
  );
  return (
    <>
      {!folded && (
        <>
          <p className="text-sm text-muted-foreground">
            {onto ? <>Onto <b className="font-semibold text-foreground">#{onto}</b> in </> : null}
            <Name of={sends.repository} />
            {sends.host !== "github.com" && <> on <Inert text={sends.host} /></>}
            {" · "}{visibilityOf(sends)}{" · "}<Inert text={sends.author} />
          </p>
          {sends.public && <p className="note"><b>Everybody can read this,</b> with your name and address.</p>}
          {sends.internal && !sends.public && <p className="note"><b>Everybody in the company that owns it can read this.</b></p>}
        </>
      )}
      {instead && task.pullRequest?.state === "half" && <p className="note">Replaces the incomplete pull request.</p>}
      <Branches all={leaves} now />
      {wish && <Theirs task={task} wish={wish} own={one.takeOwn} busy={busy} folded={folded} />}
      {oldTitle}
      {!folded && titleField}
      {titleProblem}
      {stays}
      {oldText}
      {!folded && textField}
      {unseen}
      {!folded && rest}

      {(sends.programs.length > 0 || of.programsUnsure) && (
        <div className="note">
          {sends.programs.length > 0 && (
            <>
              <p><b>GitHub can run {sends.programs.length === 1 ? "this workflow file" : "these workflow files"} immediately:</b></p>
              <ul className="pl-4.5">{sends.programs.map((name) => <li key={name}><Name of={name} /></li>)}</ul>
            </>
          )}
          {of.programsUnsure && <p>GitHub may refuse workflow file changes for this sign-in.</p>}
        </div>
      )}
      {/* The sign above the title says it once it is accepted. */}
      {without && (folded || untold) && <p className="note"><b>Accepted<Inert text={without} />.</b>{untold && " Not noted in the text."}</p>}
      {sends.notPassed.length > 0 && <p className="note"><b>{count(sends.notPassed.length, "check")} had not passed at acceptance:</b> {sends.notPassed.map((c, i, all) => <Fragment key={c.name}>{i > 0 && (i === all.length - 1 ? " and " : ", ")}<Inert text={c.name} /> ({c.state === "fail" ? <Wrong>{checkWord.fail.toLowerCase()}</Wrong> : checkWord[c.state].toLowerCase()})</Fragment>)}.</p>}
      {of.mergedUnsure && <p className="note"><b>Base branch <Name of={sends.base} /> changed lines merged earlier.</b></p>}
      <Conflicts of={of} />
      {/* No rule acts at a draft. */}
      <AutoRules of={!onto && draft ? undefined : becomes} />
      {of.create?.unsure && <p className="note"><b><Inert text={of.create.unsure} /></b></p>}
      {folded ? <More title={<span className="font-normal"><Goes of={one} /></span>}>{() => <>{titleField}{textField}{rest}{opening}{outside}{facts}</>}</More>
        : <>{opening}{outside}<More title={`Details · ${count(fileCount, "file")}`}>{() => facts}</More></>}
    </>
  );
}

const MOST = 5;

/** Shown only when conflicts exist or could not be checked. */
function Conflicts({ of: { sends, conflicts, baseReadAt } }: { of: PullRequest }) {
  if (conflicts?.length === 0) return null;
  const one = conflicts?.length === 1;
  return (
    <div className="note">
      {conflicts ? (
        <>
          <p><b>Conflicts with <Name of={sends.base} /></b> in {one ? "1 file" : `${conflicts.length} files`}:</p>
          <ul className="pl-4.5">{conflicts.slice(0, MOST).map((name) => <li key={name}><Name of={name} /></li>)}</ul>
          {conflicts.length > MOST && <p>And {count(conflicts.length - MOST, "more file")}.</p>}
        </>
      ) : <p><b>Could not check for conflicts with <Name of={sends.base} />.</b></p>}
      <p className="text-xs text-muted-foreground">Checked <When at={baseReadAt} />.</p>
    </div>
  );
}

/** An agent wrote the first text. A field shows neither signs without a width nor what GitHub leaves out. */
export function Unseen({ title, text, clear }: { title: string; text: string; clear: () => void }) {
  const lines = [title, ...text.split("\n")].filter((line) => seen(line) !== line);
  return (
    <>
      {lines.length > 0 && (
        <div className="note bad">
          <p><b>Invisible characters found.</b> {seen(title) !== title ? "Remove them from the title before opening." : "They would be included in the text."}</p>
          <ul className="pl-4.5">{lines.slice(0, MOST).map((line, i) => <li key={i}><Inert text={line} /></li>)}</ul>
          {lines.length > MOST && <p>And {count(lines.length - MOST, "more line")}.</p>}
          <Button variant="outline" size="sm" className="mt-2" onClick={clear}>Remove them</Button>
        </div>
      )}
      {text.includes("<!--") && <p className="note bad"><b>Hidden HTML comment (<code>{"<!--"}</code>).</b> GitHub hides it in the rendered view, but anyone with access can read it.</p>}
    </>
  );
}

/** What stands there now is the artifact's. Without one, a draft is what was sent, and somebody can have made it ready since. */
export function standsOf(task: Task, sent: SentPullRequest): PrState | undefined {
  const linked = task.artifacts.find(({ artifact }) => artifact.id === sent.artifactId)?.artifact;
  return sent.stands === "merged" || sent.stands === "closed" ? sent.stands : (linked && prState(linked)) ?? (sent.draft ? "draft" : sent.stands);
}

export const heldResult = (task: Task, sent: SentPullRequest) => sent.holdsAccepted ? delivered(task) ?? sent.resultId : sent.resultId;

function Sent({ task, project, sent, result, may, next: coming, quiet, free, asked, looking, look }: Looking & { next: ReactNode; quiet: boolean; free: boolean; asked: Asks; task: OneChange; project: Project | undefined; sent: SentPullRequest; result: string | undefined; may: boolean }) {
  const problem = sent.problem && <p className={sent.state === "half" ? "note bad" : "note"}><Why text={sent.problem} kept={task.kept} /></p>;
  // Nobody accepted what a draft by itself has, so there is no other result that could take its place.
  const early = sent.beforeYes;
  const own = early || sent.holdsAccepted;
  // An open one has what was accepted then. A closed one can be followed by another one for the same result.
  const next = may && sent.state === "opened" && (!own || sent.stands === "closed");
  if ((next || (sent.state === "half" && may)) && looking === anew(sent) && project) return <>{problem}<Proposal task={task} project={project} next={coming} helps leave={() => { look(undefined); focusOn(HEAD); }} /></>;
  const resultId = heldResult(task, sent);
  const merged = task.plan.merged.includes(resultId);
  const against = heard(task.plan.words, { resultId, flag: task.plan.flag }, "merged").some((word) => word.reached);
  const into = project && project.base !== sent.base ? "the project’s base branch" : <Name of={sent.base} />;
  const { link, github } = linksOf(task, sent);
  const state = standsOf(task, sent);

  return (
    <>
      {sent.state === "sending" && <p role="status" className="text-muted-foreground">Opening on <Name of={sent.repository} />…</p>}
      {sent.state === "half" && <p><b>Did not finish.</b>{sent.onto && <> Commit for {link}.</>}{sent.letBe && " Dismissed."}{sent.onto && github && <> {github}</>}</p>}
      {sent.state === "opened" && !quiet && (
        <div className="flex flex-wrap items-center gap-2">
          {state && <PrBadge state={state} />}
          {link}
          {github}
          <span className="text-sm text-muted-foreground">· <When at={sent.sentAt} /></span>
        </div>
      )}
      {problem}
      {merged ? <p className="text-sm font-medium text-done">{own ? "Merged into " : "Earlier work merged into "}{into}.</p>
        : sent.state === "opened" && (
          <p className="text-sm text-muted-foreground empty:hidden">
            {against ? <>Marked as not merged in {into}.</>
              : sent.stands === "merged" ? asked !== "to_settle" && <>GitHub says so, but Orchard has not found this work in <Name of={sent.base} /> yet.</>
              : sent.stands === "closed" ? "Closed without merging."
              : may && own && sent.changed ? "Updated on GitHub — merge with a merge commit so Orchard detects it." : null}
          </p>
        )}
      {(!merged || !own) && sent.state !== "sending" && !early && <Since task={task} sent={sent} result={result} />}
      {sent.wish && sent.state !== "opened" && (
        <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
          <Decline task={task} wish={sent.wish} />
          <p className="text-sm text-muted-foreground">Stops it before it is open. Its branch can stay on GitHub.</p>
        </div>
      )}
      <Branches all={sent.left} now={false} />
      {next && project && (
        <Decide next={coming}>
          <Button variant={asked === "to_open" ? "default" : "outline"} onClick={() => { look(anew(sent)); focusOn(HEAD); }}>{sent.stands === "open" ? "Add latest commit" : "Open another pull request"}</Button>
        </Decide>
      )}
      {sent.state === "half" && (may || early && free) && <Finish task={task} sent={sent} own={own && !task.change?.out} anew={early ? undefined : () => { look(anew(sent)); focusOn(HEAD); }} />}
      {sent.state !== "opened" && <WhatWasSent sent={sent} task={task} />}
    </>
  );
}

/** Who let it go out, and what that was. */
export function WhatWasSent({ task, sent }: { task: Task; sent: SentPullRequest }) {
  const steps = task.phaseDetails.filter((phase) => phase.result?.id === sent.resultId && phase.result.commit === sent.work);
  const hash = <code title={sent.commit}>{short(sent.commit)}</code>;
  return (
    <More title="What was sent">{() => (
      <Facts rows={[
        [sent.onto ? "Last commit" : "Title", <Inert text={sent.title} />],
        ["Branch", <><Name of={sent.branch} /> → <Name of={sent.base} /></>],
        ["Commit", steps.length === 1 ? <ExactLink panel={comparisonOf(steps[0]!, sent.work, undefined, { sent: sent.commit })}>{hash}</ExactLink> : hash],
        [sent.allowedBy ? "Opened" : "Opened by you", <><When at={sent.sentAt} />{sent.draft && " (draft)"}</>],
        ...(sent.allowedBy ? [["Rule", <Inert text={sent.allowedBy} />] as [string, ReactNode]] : []),
      ]} />
    )}</More>
  );
}

/** What reopening leaves at GitHub, for the owner to read before that tap. */
export function StaysSent({ task, sent }: { task: Task; sent: SentPullRequest }) {
  const { link, github } = linksOf(task, sent);
  if (task.plan.merged.includes(heldResult(task, sent)) || sent.stands === "merged") {
    return <p className="note"><b>{link} stays merged in <Name of={sent.base} />.</b> New work will need another pull request. {github}</p>;
  }
  if (sent.state === "sending") {
    return <p className="note"><b>Orchard is opening this on <Name of={sent.repository} /> now.</b> Reopening does not stop it.</p>;
  }
  if (sent.state === "half") {
    return <p className="note"><b>Incomplete pull request stays on GitHub.</b> Reopening ends Finish for this attempt.</p>;
  }
  if (sent.stands === "closed") return <p className="note"><b>{link} stays closed.</b> New work can go into another pull request. {github}</p>;
  return (
    <p className="note">
      <b>{link} stays open on {github || "GitHub"}.</b>{" "}
      {sent.changed ? "Because it was changed on GitHub, close it there before opening another." : "New work can be added onto it."}
    </p>
  );
}

/** What happened to the task since, if it matters for what was sent. */
function Since({ task, sent, result }: { task: Task; sent: SentPullRequest; result: string | undefined }) {
  const half = sent.state === "half";
  if (task.stage === "dropped") {
    return <p className="text-sm text-muted-foreground">{half ? "Nothing further will be sent." : <>Task dropped.{sent.stands === "open" && " Close it on GitHub if it should not be merged."}</>}</p>;
  }
  if (result === undefined) return <p className="text-sm text-muted-foreground">Work continues. {half ? "What is accepted next can be sent then." : "This pull request holds the earlier result."}</p>;
  if (!sent.holdsAccepted) return <p className="text-sm text-muted-foreground">Newer result accepted.{half ? " This attempt will not continue."
    : sent.stands === "open" && sent.changed ? " Close this pull request on GitHub before opening a new one." : ""}</p>;
  return null;
}

function Finish({ task, sent, own, anew }: { task: Task; sent: SentPullRequest; own: boolean; anew: (() => void) | undefined }) {
  const change = useChange();
  const { shown: which, problem, becomes } = sent;
  const shown = useShown({ which, problem, becomes }, { which: "the pull request", problem: "how far it came", becomes: becomesChanged });
  return (
    <>
      {own && <AutoRules of={becomes} />}
      <Decide>
        {!sent.letBe && <Act change={change} shown={shown} second={own} onAct={(was) =>
          void change.send<Task, LeavePullRequest>(paths.task(task.id) + "/pull-request/leave", { shown: was.which, problem: was.problem ?? "" }, {
            say: "Dismissed", shows: paths.read.task(task.id), focus: HEAD,
          })}>Dismiss</Act>}
        {anew && <Button variant={own ? "outline" : "default"} onClick={anew}>Try anew</Button>}
        {own && <Act look="go" change={change} shown={shown} late="Still checking GitHub…" onAct={(was) =>
          void change.send<Task, FinishPullRequest>(paths.task(task.id) + "/pull-request/finish", { shown: was.which, byItself: was.becomes?.byItself ?? [] }, {
            say: "Finishing pull request", shows: paths.read.task(task.id), focus: HEAD,
          })}>Finish</Act>}
      </Decide>
    </>
  );
}
