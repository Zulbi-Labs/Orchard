import { useState, useSyncExternalStore, type ReactNode } from "react";
import { withoutSections, type Loaded } from "../api/host.ts";
import { read } from "../api/paths.ts";
import type { Artifact, ArtifactDiff, ArtifactEntry, ArtifactSupport } from "../api/types.ts";
import { Button } from "../components/button.tsx";
import { ChangedLine, Inert } from "../text/Text.tsx";
import { More, When } from "../ui/parts.tsx";
import { useHost, useRead, useSay } from "../ui/use.ts";
import { checksOf, currentVote, decoded, outcomes, partNotice, reviewGroups, reviewsOf, waiting, type Review, type Item, type Part, type Parts, type Section } from "../ui/review.ts";
import { ReviewCounts } from "../ui/ReviewCounts.tsx";
import { Address, LinkOutside } from "./OpenLink.tsx";

export function Revision({ value }: { value: string }) {
  const say = useSay();
  const [failed, fail] = useState(false);
  if (failed) return <code className="select-all wrap-anywhere"><Inert text={value} /></code>;
  return <button type="button" className="font-mono text-xs underline decoration-border underline-offset-2 hover:decoration-current" title="Copy revision" onClick={async () => {
    try {
      await navigator.clipboard.writeText(value);
      say("Revision copied");
    } catch { fail(true); }
  }}><Inert text={[...value].slice(0, 7).join("")} /></button>;
}

function RevisionOf({ version, artifact, testMerge }: { version: string | undefined; artifact: Artifact; testMerge?: boolean | undefined }) {
  if (!version) return <span className="text-xs text-muted-foreground"> · version unknown</span>;
  if (!testMerge && version === artifact.version) return null;
  return <span className="text-xs text-muted-foreground"> · {testMerge ? "test merge" : "version"} <Revision value={version} /></span>;
}

function Block({ title, children, count }: { title: string; children: ReactNode; count?: ReactNode }) {
  return (
    <section aria-label={title} className="grid grid-cols-[minmax(0,1fr)] gap-1 border-b border-border px-4 py-2.5 text-sm wrap-anywhere">
      <h3 className="flex flex-wrap items-baseline gap-x-3 font-semibold">{title}{count}</h3>
      {children}
    </section>
  );
}

function Notice({ name, part }: { name: Section; part: Part | undefined }) {
  const text = partNotice(name, part);
  return text && <p className="text-muted-foreground">{text}</p>;
}

function Comment({ entry, artifact }: { entry: ArtifactEntry; artifact: Artifact }) {
  return (
    <li className="grid gap-1 py-1.5">
      <p className="flex flex-wrap gap-x-2 text-xs text-muted-foreground">
        {entry.by && <b className="text-foreground"><Inert text={entry.by} /></b>}
        {entry.at && <When at={entry.at} />}
        {entry.replyTo && <span>Reply to <Inert text={entry.replyTo} /></span>}
        {entry.place && <Inert text={entry.place} />}
        {entry.about && <RevisionOf version={entry.about} artifact={artifact} />}
        {entry.link && <><Address url={entry.link} /><LinkOutside url={entry.link} className="link">Open</LinkOutside></>}
      </p>
      <p className="whitespace-pre-wrap"><Inert text={entry.text} /></p>
    </li>
  );
}

function Checks({ artifact, part }: { artifact: Artifact; part: Part | undefined }) {
  const counts = outcomes(artifact, "checks");
  const { visible, folded } = checksOf(part?.items ?? []);
  if (!visible.length && !folded.length && !partNotice("checks", part)) return null;
  const list = (items: Item[]) => <ul className="grid w-full list-none divide-y divide-border/60">{items.map((item, i) => (
    <li key={i} className="flex items-baseline justify-between gap-2 py-1.5">
      <span><Inert text={item.title ?? ""} />{item.required === "yes" && <span className="text-xs text-muted-foreground"> · required</span>}<RevisionOf artifact={artifact} version={item.version} testMerge={item.testMerge} /></span>
      <span className={item.result === "failed" ? "font-semibold text-destructive" : item.result === "passed" ? "text-done" : "text-muted-foreground"}><Inert text={item.result ?? "unknown"} /></span>
    </li>
  ))}</ul>;
  return <Block title="Checks" count={<ReviewCounts counts={counts} />}>
    <Notice name="checks" part={part} />
    {visible.length > 0 && list(visible)}
    {folded.length > 0 && <More title="Passed checks" summaryClassName="text-xs font-normal text-muted-foreground">{() => list(folded)}</More>}
  </Block>;
}

function voteText(item: Item) {
  if (item.title) return item.title;
  if (item.vote === "opposed") return "asks for changes";
  return item.vote === "unknown" ? "reviewed" : item.vote ?? "";
}

function Reviews({ artifact, parts, supported, entries }: { artifact: Artifact; parts: Parts; supported: string[]; entries: ArtifactEntry[] }) {
  const names = new Map<string, string>();
  const approval = new Map<string, boolean>();
  const github = artifact.kindId === "orchard/pull-request";
  if (github) {
    const data = decoded<{ accounts?: unknown }>(artifact.data);
    if (Array.isArray(data?.accounts)) {
      for (const one of data.accounts) {
        if (typeof one?.id !== "string" || typeof one?.name !== "string" || !one.name) continue;
        names.set(one.id, one.name);
        if (typeof one.waiting === "boolean") approval.set(one.id, one.waiting);
      }
    }
  }
  const rows = reviewsOf(parts, entries, names, approval);
  const notices = (["reviewers", "votes"] as const).filter((name) => supported.includes(name) && partNotice(name, parts[name]));
  if (!rows.length && !notices.length) return null;
  const counts = outcomes(artifact, "review");
  const { visible, folded } = counts.length ? reviewGroups(rows, artifact.version, github) : { visible: rows, folded: [] };
  const list = (group: Review[]) => <ul className="grid w-full list-none divide-y divide-border/60">{group.map(({ name, type, pending, votes, requests, waiting: owed }, index) => {
    const comment = owed && artifact.version && votes.findLast((item) => item.vote === "commented" && item.version === artifact.version && !item.title);
    const needs = waiting(pending, owed && !comment);
    return (
      <li key={index} className="grid gap-1 py-1.5">
        <div className="flex items-baseline justify-between gap-3">
          <span className="font-medium">{type && <span className="text-xs font-normal text-muted-foreground">{type === "team" ? "Team" : type === "app" ? "App" : "Person"} </span>}<Inert text={name} /></span>
          <div className="grid gap-1 text-right">
            {needs && <span>{needs}</span>}
            {votes.map((vote, i) => <span key={i} className={vote.vote === "opposed" && currentVote(vote, artifact.version, github) ? "font-semibold text-destructive" : undefined}>
              <Inert text={vote === comment ? "Commented · approval needed" : voteText(vote)} />{vote.counts === "no" && " · doesn’t count"}{vote.counts === "unknown" && " · eligibility unknown"}
              <RevisionOf version={vote.version} artifact={artifact} />
            </span>)}
          </div>
        </div>
        {requests.map((entry) => <p key={entry.id} className="text-xs text-muted-foreground">
          Requested{entry.by && <> by <Inert text={entry.by} /></>}{entry.at && <> · <When at={entry.at} /></>}
          <RevisionOf version={entry.about} artifact={artifact} />
        </p>)}
      </li>
    );
  })}</ul>;
  return <Block title="Reviews" count={<ReviewCounts counts={counts} />}>
    {notices.map((name) => <Notice key={name} name={name} part={parts[name]} />)}
    {rows.length > 0 && <section aria-label="Reviewers" className="grid gap-1">
      {visible.length > 0 && list(visible)}
      {folded.length > 0 && <More title="Approvals" summaryClassName="text-xs font-normal text-muted-foreground">{() => list(folded)}</More>}
    </section>}
  </Block>;
}

export function useComparison(artifact: Artifact, support: ArtifactSupport | undefined, link: string | undefined) {
  const host = useHost();
  const basis = support?.basis === undefined ? artifact.version : artifact.fields.find(({ name }) => name === support.basis)?.value;
  const missing = !artifact.version || typeof basis !== "string" || !basis.trim();
  const path = () => support?.parts.includes("diff") && link && artifact.state === "known" && !missing
    ? host.comparisonPath(artifact, link) : undefined;
  const loaded = useRead(useSyncExternalStore(host.subscribe, path, path));
  return { loaded, missing };
}

function Diff({ artifact, link, retry, loaded }: { artifact: Artifact; link: string; retry: () => void; loaded: Loaded<ArtifactDiff> }) {
  const host = useHost();
  const path = read.artifactDiff(artifact.id, link, artifact.reading);
  const part = decoded<Part>(loaded.value?.part);
  if (!loaded.value && !loaded.refusal) return <p className="px-4 py-2 text-sm">Reading diff…</p>;
  const items = part?.items ?? [];
  if (!items.length && part?.status === "complete") return null;
  const git = artifact.kindId === "orchard/pull-request" && artifact.link?.match(/^https:\/\/github\.com\/[\w.-]+\/[\w.-]+\/pull\/[1-9]\d*$/);
  const { added, removed } = part ?? {};
  const counts = items.length > 0 && <span className="flex gap-2 text-xs font-normal text-muted-foreground">
    {artifact.kindId === "orchard/pull-request" && <span>{items.length} {items.length === 1 ? "file" : "files"}</span>}
    {added !== undefined && removed !== undefined && <>
      <span className="text-done">+{added}</span><span className="text-destructive">−{removed}</span>
    </>}
    {part?.status === "partial" && (git || added !== undefined) && <span>shown</span>}
  </span>;
  return <Block title="Diff" count={counts}>
    {part?.status === "partial" && git
      ? <p className="text-muted-foreground">Part of the diff. The rest is <LinkOutside className="link" url={git[0] + "/files"}>on GitHub</LinkOutside>.</p>
      : <Notice name="diff" part={part} />}
    {items.map((item, i) => (
      <More key={i} open={i < 3} of={artifact.version ?? ""} title={<span className="font-mono text-xs wrap-anywhere"><Inert text={item.path ?? `Change ${i + 1}`} /></span>}>
        {() => <pre className="w-full overflow-hidden rounded-md border border-border bg-muted font-mono text-xs leading-5 whitespace-pre-wrap">
          {item.patch?.split("\n").map((line, n) => (
            <span key={n} className={`block px-2 ${line.startsWith("+") ? "bg-done-soft" : line.startsWith("-") ? "bg-destructive-soft" : ""}`}>
              <ChangedLine text={line} parts={undefined} />
            </span>
          ))}
        </pre>}
      </More>
    ))}
    {loaded.refusal?.error === "outdated" ? <Button className="justify-self-start" variant="outline" onClick={retry}>Look again</Button>
      : (!part || part.status === "unknown" || part.status === "denied") && <Button className="justify-self-start" variant="outline" onClick={() => void host.again(path)}>Try again</Button>}
  </Block>;
}

function Targets({ part }: { part: Part | undefined }) {
  if (!part?.items?.length && !partNotice("targets", part)) return null;
  return <Block title="Targets">
    <Notice name="targets" part={part} />
    {part?.items && <ul className="grid list-none divide-y divide-border">{part.items.map((item, i) => (
      <li className="py-1.5" key={i}>
        <div className="flex items-baseline justify-between gap-2">
          <span className="font-medium"><Inert text={item.id ?? ""} /></span>
          <span className={item.application === "failed" ? "text-destructive" : "text-muted-foreground"}><Inert text={item.application ?? "Application unknown"} /></span>
        </div>
        {item.summary && <p><Inert text={item.summary} /></p>}
        <p className="text-xs text-muted-foreground"><Inert text={item.effects?.join(", ") ?? "Effect unknown"} />{item.version && <> · <Revision value={item.version} /></>}</p>
      </li>
    ))}</ul>}
  </Block>;
}

export function ArtifactReview({ artifact: saved, support, link, retry, stateShown }: { artifact: Artifact; support: ArtifactSupport; link: string | undefined; retry: () => void; stateShown: boolean }) {
  const { loaded: diff, missing } = useComparison(saved, support, link);
  const artifact = withoutSections(saved, decoded<Part>(diff.value?.part)?.withheld);
  const state = artifact.fields.find((field) => field.name === support.state);
  const parts = decoded<{ parts: Parts }>(artifact.details)?.parts ?? {};
  const shows = (name: Section) => support.parts.includes(name);
  const referenced = new Set(parts.discussion?.items?.map(({ entry }) => entry));
  const ids = artifact.reviewEntries ? new Set(artifact.reviewEntries) : referenced;
  const current = artifact.entries.filter(({ id }) => ids.has(id));
  const comments = parts.discussion?.status === "denied" ? [] : current.filter((entry) => !entry.reviewRequested);
  const discussion = comments.filter(({ id }) => referenced.has(id));
  const other = comments.filter(({ id }) => !referenced.has(id));
  const earlier = parts.discussion?.status === "denied" ? [] : artifact.entries.filter(({ id }) => !ids.has(id));
  const list = (entries: ArtifactEntry[]) => <ul className="grid list-none divide-y divide-border">{entries.map((entry) => <Comment key={entry.id} entry={entry} artifact={artifact} />)}</ul>;
  return (
    <div className="grid grid-cols-[minmax(0,1fr)]">
      <div className="grid gap-1 border-b border-border px-4 py-2.5 text-sm wrap-anywhere">
        {support.state && !stateShown && <p>State · <Inert text={state?.valueTitle ?? String(state?.value ?? "Unknown")} /></p>}
        {artifact.version && <p><span className="text-muted-foreground">{artifact.state === "known" ? "Current revision" : "Last reading"}</span> <Revision value={artifact.version} /></p>}
        {artifact.state === "unknown" && <p>Could not be read · <button type="button" className="link" onClick={retry}>Try again</button></p>}
      </div>
      <Reviews artifact={artifact} entries={current} parts={parts} supported={support.parts} />
      {shows("checks") && <Checks artifact={artifact} part={parts.checks} />}
      {shows("diff") && link && artifact.state === "known" && (missing
        ? <Block title="Diff"><Notice name="diff" part={undefined} /><Button className="justify-self-start" variant="outline" onClick={retry}>Try again</Button></Block>
        : <Diff artifact={artifact} link={link} retry={retry} loaded={diff} />)}
      {shows("discussion") && (discussion.length > 0 || partNotice("discussion", parts.discussion)) && <Block title="Comments">
        <Notice name="discussion" part={parts.discussion} />
        {discussion.length > 0 && list(discussion)}
      </Block>}
      {shows("discussion") && other.length > 0 && <Block title="Other entries">{list(other)}</Block>}
      {shows("discussion") && earlier.length > 0 && <div className="px-4 py-2 text-sm">
        <More title="Earlier">{() => list(earlier)}</More>
      </div>}
      {shows("targets") && <Targets part={parts.targets} />}
    </div>
  );
}
