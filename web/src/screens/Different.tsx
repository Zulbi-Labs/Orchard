import { useEffect, useState, type ReactNode } from "react";
import { cn } from "cn";
import * as paths from "../api/paths.ts";
import type { Kind, KindOverride, Kinds, LookAtOverride, OverrideLook, OverrideProblem, RemoveOverride, SetOverride } from "../api/types.ts";
import { Button, buttonVariants } from "../components/button.tsx";
import { DialogFooter } from "../components/dialog.tsx";
import { Textarea } from "../components/textarea.tsx";
import { Inert } from "../text/Text.tsx";
import { fromWord, usesOldSelector, valueSaid } from "../ui/kinds.ts";
import { Act, Facts, Field, When } from "../ui/parts.tsx";
import { href } from "../ui/route.ts";
import { useNothingShown, useShown } from "../ui/shown.ts";
import { useChange, useDraft, useHost } from "../ui/use.ts";
import { list } from "../ui/words.ts";
import { useEarly } from "./ActOn.tsx";

// What is different for the owner at an artifact type: one text that Orchard keeps, and the yes to exactly that text.

const Sentences = ({ of }: { of: string[] }) => <ul className="grid list-disc gap-1 pl-5">{of.map((one) => <li key={one} className="wrap-anywhere"><Inert text={one} /></li>)}</ul>;
const problem = ({ at, why }: OverrideProblem) => `${at}: ${why}.`;

/** What it changes now, and what of it does nothing. It stands beside each yes to the files of its artifact type. */
export function DifferentNow({ of: { changes, rests, unusedPlaces } }: { of: KindOverride }) {
  return (
    <section aria-label="What is different for you now" className="grid gap-2">
      {changes.length > 0 && <><p className="font-semibold">This is different for you:</p><Sentences of={changes} /></>}
      {rests.length > 0 && (
        <div className="note bad grid gap-1">
          <p><b>This does not fit the artifact type any more, so it does nothing.</b> Nothing else takes its place until you change it.</p>
          <Sentences of={rests.map(problem)} />
        </div>
      )}
      {unusedPlaces.length > 0 && <p className="note">Nothing in Orchard is from <Inert text={list(unusedPlaces)} />. If something should be, look at how you wrote it.</p>}
    </section>
  );
}

/**
 * First what a text would change, then the yes to it. Without a text, all of it goes. Whatever was seen of another text or
 * another artifact type counts for nothing.
 */
export function LookThenYes({ kind, text, off, sent, say, done, inDialog, children }: {
  kind: Kind; text: string | undefined; off?: string | undefined; sent: string; say: string; done?: () => void; inDialog?: boolean; children: ReactNode;
}) {
  const about = JSON.stringify([text ?? null, kind.shown, kind.override?.number]);
  const [seen, see] = useState<{ about: string; look: OverrideLook }>();
  const look = useChange();
  const shown = useNothingShown();
  const now = seen?.about === about ? seen.look : undefined;
  const next = now && !now.problems.length ? <Yes key={about} kind={kind} text={text} look={now} sent={sent} say={say} done={done}>{children}</Yes> : (
    <Act look={text === undefined ? "stop" : "go"} change={look} shown={shown} off={off} sending="Looking…" onAct={() => void look.send<OverrideLook, LookAtOverride>(`${paths.kind(kind.id)}/override/look`, text === undefined ? {} : { text }, {
      say: ({ problems }) => (problems.length ? "Orchard cannot take this" : "Nothing is different yet. Read what would change."), done: (answer) => see({ about, look: answer }), focus: `would ${kind.id}`,
    })}>{text === undefined ? "Take all of it away…" : "See what would change"}</Act>
  );
  return (
    <>
      {now && <Would id={`would ${kind.id}`} of={now} none={text === undefined ? `Then “${kind.title}” is as it came.` : "Nothing would be different."} />}
      {inDialog ? <DialogFooter>{next}</DialogFooter> : next}
    </>
  );
}

/**
 * The same for a form, where the look comes by itself as soon as the owner stops typing. The yes stands there only beside
 * the look at exactly this text, and it begins anew with every other one.
 */
export function LooksThenYes({ kind, text, sent, say, done, children }: { kind: Kind; text: string | undefined; sent: string; say: string; done: () => void; children: ReactNode }) {
  const host = useHost();
  const about = JSON.stringify([text ?? null, kind.shown, kind.override?.number]);
  const [seen, see] = useState<{ about: string; look?: OverrideLook; why?: string }>();
  const [tries, again] = useState(0);
  useEffect(() => {
    let over = false;
    const timer = setTimeout(() => {
      void host.change<OverrideLook, LookAtOverride>(`${paths.kind(kind.id)}/override/look`, text === undefined ? {} : { text }, undefined, `look ${about}`).then((answer) => {
        if (over) return;
        see(answer.kind === "done" ? { about, look: answer.value } : { about, why: answer.kind === "refused" ? answer.refusal.message : "Orchard did not answer. Nothing was saved." });
      });
    }, 300);
    return () => { over = true; clearTimeout(timer); };
  }, [host, kind.id, text, about, tries]);
  const now = seen?.about === about ? seen : undefined;
  if (now?.look) {
    return (
      <>
        <Would id={`would ${kind.id}`} of={now.look} none={text === undefined ? `Then “${kind.title}” is as it came.` : "Nothing would be different."} />
        {now.look.problems.length === 0 && <Yes key={about} kind={kind} text={text} look={now.look} sent={sent} say={say} done={done}>{children}</Yes>}
      </>
    );
  }
  if (now) return <div role="alert" className="note bad grid justify-items-start gap-2"><p><Inert text={now.why ?? ""} /></p><Button variant="outline" size="sm" onClick={() => { see(undefined); again(tries + 1); }}>Look again</Button></div>;
  return <p role="status" className="text-sm text-muted-foreground">Looking at what would change…</p>;
}

function Would({ id, of: { problems, changes, atOnce }, none }: { id: string; of: OverrideLook; none: string }) {
  if (problems.length) return <div role="alert" id={id} tabIndex={-1} className="note bad grid gap-1"><p className="font-semibold">Orchard cannot take this:</p><Sentences of={problems.map(problem)} /></div>;
  return (
    <section aria-label="What would change" id={id} tabIndex={-1} className="grid gap-2 rounded-md bg-muted px-3 py-2.5">
      {changes.length ? <><p className="font-semibold">This is different for you then:</p><Sentences of={changes} /></> : <p><Inert text={none} /></p>}
      {atOnce.length > 0 && (
        <>
          <p className="font-semibold">Something would happen right after your yes, without another tap, at:</p>
          <ul className="grid list-disc gap-1 pl-5">{atOnce.map(({ taskId, title }) => <li key={taskId}><a className="link" href={href(["tasks", taskId])}><Inert text={title} /></a></li>)}</ul>
        </>
      )}
    </section>
  );
}

function Yes({ kind, text, look, sent, say, done, children }: { kind: Kind; text: string | undefined; look: OverrideLook; sent: string; say: string; done: (() => void) | undefined; children: ReactNode }) {
  const change = useChange();
  const shown = useShown({ text, look, files: kind.shown, after: kind.override?.number ?? 0 }, { text: "the text", look: "what it would change", files: "the files of its artifact type", after: "what is different for you" });
  const then = { say, shows: paths.read.kinds, sent, ...(done && { done }), focus: "title" };
  const early = useEarly(true);
  return (
    <Act look={text === undefined ? "stop" : "go"} change={change} shown={shown} off={early} onAct={({ text: its, after, files }) => void (its === undefined
      ? change.send<Kinds, RemoveOverride>(`${paths.kind(kind.id)}/override/remove`, { after, files }, then)
      : change.send<Kinds, SetOverride>(`${paths.kind(kind.id)}/override`, { text: its, after, files }, then))}>{children}</Act>
  );
}

function save(name: string, text: string) {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([text], { type: "application/json" }));
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 60_000);
}

export function Different({ kind }: { kind: Kind }) {
  const { id, override, settings, place } = kind;
  const key = `different ${id}`;
  const [draft, set] = useDraft<string>(key);
  const text = draft ?? override?.text ?? "";
  return (
    <>
      {override ? <><DifferentNow of={override} /><p className="text-sm text-muted-foreground">Since <When at={override.at} /></p></> : <p>Nothing is. You use this artifact type as it came. You can give its actions other names, hide or fill in some, add your own, and say who may trigger them{place && <>, everywhere or for one place, such as <Inert text={place.example} /></>}.</p>}
      {settings.length > 0 && <Facts rows={settings.map(({ name, title, value, from }) => [title, <span key={name}><Inert text={valueSaid(undefined, value)} /> <span className="text-sm text-muted-foreground">{fromWord(from)}</span></span>])} />}
      {usesOldSelector(text) && <p className="note">Use artifactType in place of kind at the top of the file.</p>}
      <Field label="The whole text" hint="Orchard keeps a copy. Later edits to the file have no effect. See contracts/artifact/README.md for the format.">
        {(ids) => <Textarea {...ids} className="max-h-96 font-mono text-sm" rows={6} value={text} spellCheck={false} autoCapitalize="off" onChange={(e) => set(e.target.value === (override?.text ?? "") ? undefined : e.target.value)} />}
      </Field>
      <div className="flex flex-wrap gap-2.5">
        <label className={cn(buttonVariants({ variant: "outline" }), "has-focus-visible:outline-2 has-focus-visible:outline-ring")}>
          Take it from a file…
          <input type="file" accept=".json,application/json" className="sr-only" onChange={(e) => {
            void e.target.files?.[0]?.text().then(set);
            // The same file, changed meanwhile, can be chosen again.
            e.target.value = "";
          }} />
        </label>
        {override && <Button variant="outline" onClick={() => save(`${id.replace("/", "-")}.json`, override.text)}>Save what counts now as a file</Button>}
        {draft !== undefined && override && <Button variant="ghost" onClick={() => set(undefined)}>Back to what counts now</Button>}
      </div>
      <LookThenYes kind={kind} text={text} sent={key} say="This is different for you from now on" off={!text.trim() ? "Write or choose a text first." : text === override?.text ? "This counts already." : undefined}>Use this from now on</LookThenYes>
      {override && (
        <>
          <p>Without it, everything about “<Inert text={kind.title} />” is as it came. What you chose for a project, a task or one artifact counts again as you chose it.</p>
          <LookThenYes kind={kind} text={undefined} sent={key} say={`“${kind.title}” is as it came again`}>Take all of it away</LookThenYes>
        </>
      )}
    </>
  );
}
