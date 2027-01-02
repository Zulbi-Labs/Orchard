import { useEffect, useState, type ReactNode } from "react";
import * as paths from "../api/paths.ts";
import type { ActOnArtifact, Artifact, ArtifactAction, ArtifactEntry, DeclineAction, InputValue, Kind, KindAction, KindInput, SettleAction } from "../api/types.ts";
import { Button } from "../components/button.tsx";
import { cardVariants } from "../components/card.tsx";
import { DialogFooter, DialogHeader } from "../components/dialog.tsx";
import { Question as OnButton, QuestionText, QuestionTitle } from "../components/question.tsx";
import { Textarea } from "../components/textarea.tsx";
import { plain } from "../text/inert.ts";
import { Inert } from "../text/Text.tsx";
import { openRequest, requestNeedsYou, requestSaid } from "../ui/asked.ts";
import { changesSaid, clean, fixedNow, fromWord, impossible, notSo, valueSaid, versionSaid, wrong } from "../ui/kinds.ts";
import { Act, Facts, Field, More, Quote, When } from "../ui/parts.tsx";
import { postingAs } from "../ui/review.ts";
import { same, useShown } from "../ui/shown.ts";
import { useChange, useDraft } from "../ui/use.ts";
import { actsChanged, ActsThen } from "./ActsThen.tsx";
import { CameOf } from "./CameOf.tsx";
import { KindInputs } from "./KindInputs.tsx";
import type { Answered } from "./Panel.tsx";
import { Permission } from "./TaskAccess.tsx";
import { ThisTask } from "./RulesRest.tsx";
import { Wrong } from "./Wrong.tsx";
import { Why } from "./NeedsPerson.tsx";

/** What Orchard asks before anything changes outside: one action, one input, one thing and its version. */
export interface Question {
  action: KindAction;
  /** What the fields begin with. */
  input: InputValue[];
  /** Who wants it, if it was not the owner. */
  from: "you" | "panel" | ArtifactAction;
  /** An unsure one that is tried again. */
  againOf?: string;
  /** One that did not happen, and begins anew with what the owner wrote for it. */
  after?: string;
  answered?: (how: Answered) => void;
}

export const keyOf = (artifact: Artifact, { action, from, againOf, after }: Question) => `act ${artifact.id} ${action.name} ${typeof from === "string" ? from : from.id} ${againOf ?? after ?? ""}`;

export function AskToAct({ artifact, kind, question, close, tell }: { artifact: Artifact; kind: Kind; question: Question | undefined; close: () => void; tell: (came: string) => void }) {
  return (
    // A draft goes away with its button once it is sent.
    <OnButton open={question !== undefined} instead={() => document.getElementById("artifact")} close={() => {
      question?.answered?.({ state: "declined", says: "" });
      close();
    }}>
      {question && <Asked key={keyOf(artifact, question)} artifact={artifact} kind={kind} question={question} close={close} tell={tell} />}
    </OnButton>
  );
}

/** The tap that ends a draft is also the yes to what the owner's rules do there from then on. */
const actsAfter = (action: KindAction, { afterDraft }: Artifact) => (action.onlyYou ? afterDraft?.byItself ?? [] : []);

function useActGuard(artifact: Artifact, kind: Kind, action: KindAction, sent: InputValue[], draft: ArtifactAction | undefined, againOf?: string) {
  const about = sent.flatMap(({ name, value }) => entryOf(action.input.find((one) => one.name === name), value, artifact) ?? []).map(({ id, text }) => ({ id, text }));
  const shown = useShown(
    { sent, permissions: draft ? artifact.links.map(({ id, number, access }) => ({ id, number, shown: access?.shown })) : [], version: artifact.version ?? "", done: artifact.actions.filter((one) => one.action === action.name && (one.state === "did" || one.state === "asked")).map((one) => one.id), state: artifact.state, files: action.shown, says: draft ? { id: draft.id, state: artifact.actions.find((one) => one.id === draft.id)?.state ?? "gone" } : null, about, byItself: actsAfter(action, artifact) },
    {
      sent: () => undefined,
      permissions: "the tasks or their permissions",
      version: (_, is) => `there is a newer version, ${versionSaid(is)}`,
      done: "this was done or asked for meanwhile",
      state: "whether Orchard can read it",
      files: "the action itself, or the files of its artifact type",
      says: "somebody answered this draft already",
      // Another one is the owner's own choice.
      about: (was, is) => (is.some((one) => was.some(({ id, text }) => id === one.id && text !== one.text)) ? "somebody edited what this is about" : undefined),
      byItself: actsChanged,
    },
  );
  // The page knows only the newest actions. So the Host gets the reading that the owner began with, and a later
  // one only once they read what was done since.
  const read = shown.facts?.done;
  const [seen, see] = useState({ done: read, permissions: shown.facts?.permissions, reading: artifact.reading });
  if (read && (!same(read, seen.done) || !same(shown.facts?.permissions, seen.permissions))) see({ done: read, permissions: shown.facts?.permissions, reading: artifact.reading });
  const open = openRequest(artifact.actions, action.name);
  const off = impossible(action, artifact)
    ?? (open && open.id !== againOf ? open.request!.state === "no_answer" ? "Already asked. Settle the previous attempt first." : "Already in progress." : undefined)
    ?? wrong(action.input, sent, artifact.entries)
    ?? (kind.agreedAt === undefined ? "Allow this artifact type in Settings first." : undefined);
  return { shown, reading: seen.reading, off };
}

const outcomeText = (action: KindAction) => ({ state, says = "" }: ArtifactAction) =>
  (state === "did" ? says || `Done: ${action.title}` : state === "asked" ? `Requested: ${action.title}.` : state === "refused" ? `Refused: ${says}` : "Result unknown.");

function ForTask({ artifact, draft }: { artifact: Artifact; draft: ArtifactAction }) {
  const link = artifact.links.find((one) => one.taskId === draft.taskId && one.confirmed);
  const missing = artifact.rules.find((one) => one.taskId === draft.taskId && one.action === draft.action && !one.kept)?.missing;
  if (!link || (missing !== "comment" && missing !== "change") || link.access?.[missing] !== false) return null;
  return (
    <fieldset className="flex flex-wrap gap-x-3">
      <legend className="font-semibold">For this task</legend>
      <Permission artifact={artifact} link={link} action={missing} />
    </fieldset>
  );
}

function Asked({ artifact, kind, question, close, tell }: { artifact: Artifact; kind: Kind; question: Question; close: () => void; tell: (came: string) => void }) {
  const { action, from, againOf, answered } = question;
  const account = postingAs(artifact);
  const draft = typeof from === "string" ? undefined : from;
  const key = keyOf(artifact, question);
  const [kept, keep] = useDraft<InputValue[]>(key);
  // What a panel suggests now is what stands here, whatever was written for an earlier one.
  const input = kept ?? question.input;
  const sent = clean(action.input, input);
  const change = useChange();
  const { shown, reading, off } = useActGuard(artifact, kind, action, sent, draft, againOf);
  const fixed = fixedNow(action, artifact.version);
  const afterwards = changesSaid(action.changes, [...named(sent, action.input, artifact), ...fixed.map(({ name, value, valueTitle }) => ({ name, value: valueTitle ?? value }))], [...action.input, ...fixed.map(asInput)]);
  const early = useEarly(answered !== undefined);
  const became = outcomeText(action);
  const warnings = [
    ...notSo(action, artifact),
    ...(action.unsure ? [action.unsure] : []),
    ...(action.unprotected ? [action.unprotected] : []),
  ];
  return (
    <>
      <DialogHeader>
        <QuestionTitle><Inert text={action.title} /></QuestionTitle>
        <QuestionText render={<p />}>
          {from === "panel" ? "Suggested by the panel." : draft ? <>{whoProposed(draft)} drafted this.</> : action.says !== action.title ? <Inert text={action.says} /> : <Inert text={artifact.title} />}
        </QuestionText>
      </DialogHeader>
      {draft?.why && <p className="border-l-3 border-input pl-3 text-sm"><WhyDraft draft={draft} artifact={artifact} /></p>}
      {draft && <SameAs draft={draft} />}
      {againOf !== undefined && <p className="note bad">The previous attempt may have succeeded. Running again could repeat it.</p>}
      <KindInputs of={action.input} input={input} set={keep} entries={artifact.entries} />
      {warnings.length > 0 && (
        <ul className="note grid list-none gap-1 text-sm">
          {warnings.map((one) => <li key={one}><b><Inert text={one} /></b></li>)}
        </ul>
      )}
      <ActsThen of={actsAfter(action, artifact)} />
      {(action.seenByOthers || !action.canBeUndone) && <p className="text-sm">{action.seenByOthers && "Others see it. "}{!action.canBeUndone && <b className="font-semibold">It cannot be undone.</b>}</p>}
      <Facts rows={[
        ...(afterwards !== undefined ? [["Effect", <Inert key="a" text={afterwards} />] as [string, ReactNode]] : []),
        ...(account ? [["As", <Inert key="b" text={account} />] as [string, ReactNode]] : []),
        ...fixed.map(({ name, title, value, valueTitle }): [string, ReactNode] => [title, <span key={name} className="whitespace-pre-wrap wrap-anywhere"><Inert text={valueTitle ?? valueSaid(undefined, value)} /> <span className="text-sm text-muted-foreground">({fromWord(action.from[`with.${name}`], artifact.place)})</span></span>]),
      ]} />
      <More title="Details">{() => (
        <ul className="grid list-none gap-1 text-sm text-muted-foreground">
          <li>Target: <Inert text={artifact.title} />{artifact.version && <> <code>{versionSaid(artifact.version)}</code></>}</li>
          {action.later && <li>{action.later.part !== undefined ? <>Tracked via “<Inert text={action.later.part} />”.</> : "Orchard checks back for the outcome."}</li>}
          {action.standsInFor && <li>Replaces “<Inert text={action.standsInFor} />”.</li>}
          {action.risk && <li><Inert text={action.risk} /></li>}
          <li><Inert text={action.protects} /></li>
        </ul>
      )}</More>
      {draft && <ForTask artifact={artifact} draft={draft} />}
      <DialogFooter>
        {draft && <Dismiss draft={draft} done={() => { answered?.({ state: "declined", says: "" }); close(); }} />}
        <Act change={change} shown={shown} off={off ?? early} look="go" sending="Sending…" late="Still working…" onAct={(was) =>
          void change.send<ArtifactAction, ActOnArtifact>(`${paths.artifact(artifact.id)}/act`, {
            action: action.name, input: was.sent, version: was.version, reading, shown: was.files, ...(draft && { proposal: draft.id }), ...(againOf !== undefined && { againOf }), ...(question.after !== undefined && { retryOf: question.after }), ...(action.onlyYou && { byItself: was.byItself }),
          }, {
            say: became, sent: key,
            done: (ended) => {
              const { state, says = "" } = ended;
              tell(became(ended));
              answered?.(state === "asked" ? { state, says: says || "Requested." } : { state: state === "did" || state === "refused" ? state : "unsure", says });
              close();
            },
          })}><Inert text={action.title} />{draft && <span aria-hidden="true"> · Once</span>}</Act>
      </DialogFooter>
    </>
  );
}

/** For a yes that comes without the owner choosing when, or right where they tapped. A tap that was meant for what stood there before must not be the yes. */
export function useEarly(itself: boolean): string | undefined {
  const [early, setEarly] = useState(itself);
  useEffect(() => {
    if (!early) return undefined;
    const timer = setTimeout(() => setEarly(false), 700);
    return () => clearTimeout(timer);
  }, [early]);
  return early ? "Read it first." : undefined;
}

const whoProposed = ({ by }: ArtifactAction) => (by === "lead" ? "The Lead" : by === "kind" ? "The artifact type" : by === "agent" ? "The worker" : by === "rule" ? "Your rule" : "Someone");

function Dismiss({ draft, done }: { draft: ArtifactAction; done?: () => void }) {
  const change = useChange();
  const shown = useShown({ id: draft.id }, { id: "the draft" });
  return (
    <Act change={change} shown={shown} onAct={({ id }) => void change.send<ArtifactAction, DeclineAction>(`${paths.action(id)}/decline`, {}, { say: "Draft dismissed.", ...(done && { done }), focus: "artifact" })}>Dismiss</Act>
  );
}

/**
 * The reason of a rule is Orchard's own sentence, and that of anybody else is a quote. Rules of two projects can ask the same here,
 * and a no to one of them is none to the other, so with several tasks it says for which one.
 */
function WhyDraft({ draft: { by, why, taskId }, artifact: { links, kept } }: { draft: ArtifactAction; artifact: Pick<Artifact, "links" | "kept"> }) {
  if (why === undefined) return null;
  if (by !== "rule") return <Quote text={why} />;
  return <>{links.length > 1 && taskId !== undefined && <><ThisTask quoted id={taskId} />: </>}<Why text={why} kept={kept} /></>;
}

/** So that a sentence can name what nobody can change. */
const asInput = ({ name, title }: KindAction["fixed"][number]): KindInput => ({ name, title, type: "text", values: [], valueTitles: {}, optional: false, entries: [] });

/** The entry that this input names. */
const entryOf = (of: KindInput | undefined, value: InputValue["value"], { entries }: Pick<Artifact, "entries">): ArtifactEntry | undefined =>
  (of?.entries.length ? entries.find(({ id }) => id === value) : undefined);

/** Nobody can read the ID of an entry, so a sentence has the first of its words. */
const named = (input: InputValue[], of: KindInput[], artifact: Pick<Artifact, "entries">): InputValue[] => input.flatMap(({ name, value }) => {
  const field = of.find((one) => one.name === name);
  const about = entryOf(field, value, artifact);
  // Without the words of one that is gone there is no sentence.
  if (!about) return field?.entries.length ? [] : [{ name, value }];
  const words = plain(about.text).split("\n").find((line) => line.trim() && line !== about.place) ?? "";
  return [{ name, value: `“${words.length > 60 ? `${words.slice(0, 59)}…` : words}”` }];
});

/** An input in one line, for a list. */
export const inputSaid = (input: InputValue[], of: KindAction | undefined, artifact: Pick<Artifact, "entries">): string =>
  input.map(({ name, value }) => {
    const field = of?.input.find((one) => one.name === name);
    const entry = entryOf(field, value, artifact);
    // Nobody can read an ID, so what it stands for is here.
    return entry ? `${entry.by ?? "Someone"}: “${entry.text}”` : `${field?.title ?? of?.fixed.find((one) => one.name === name)?.title ?? name}: ${valueSaid(field, value)}`;
  }).join(" · ");

const SameAs = ({ draft }: { draft: ArtifactAction }) => (draft.sameAs === undefined ? null : <p className="note"><b>{whoProposed(draft)} wrote words that trigger “<Inert text={draft.sameAs} />”.</b></p>);

/** Whether this draft is only words that can be edited here and sent in one tap. What needs a warning, or does more than the card can show, gets the whole question. */
function inlineTextField(action: KindAction | undefined, draft: ArtifactAction, artifact: Artifact): { textField: KindInput; entryField?: KindInput } | undefined {
  if (!action || !action.canBeUndone || action.onlyYou || action.later || action.unsure || action.unprotected || action.standsInFor || action.fixed.length > 0 || notSo(action, artifact).length > 0) return undefined;
  if ( action.input.length === 0 || action.input.length > 2) return undefined;
  const textFields = action.input.filter((one) => one.type.endsWith("text") && !one.entries.length);
  const entryFields = action.input.filter((one) => one.entries.length > 0);
  if (textFields.length !== 1 || textFields.length + entryFields.length !== action.input.length) return undefined;
  const entryField = entryFields[0];
  if (entryField && !draft.input.some((one) => one.name === entryField.name && one.value !== "")) return undefined;
  return { textField: textFields[0]!, ...(entryField && { entryField }) };
}

/** What somebody prepared and may not do themselves. It waits for the owner, so it is amber. A reply can be edited and sent right here. */
export function Draft({ draft, artifact, kind, action, ask, tell, primary = true }: {
  draft: ArtifactAction; artifact: Artifact; kind: Kind | undefined; action: KindAction | undefined; ask: (question: Question) => void; tell: (came: string) => void; primary?: boolean;
}) {
  const inline = kind && inlineTextField(action, draft, artifact);
  if (inline && action && kind) {
    return <InlineDraft draft={draft} artifact={artifact} kind={kind} action={action} textField={inline.textField} entryField={inline.entryField} tell={tell} primary={primary} />;
  }
  const [text, ...rest] = [...draft.input].sort((a, b) => Number(typeof b.value === "string") * String(b.value).length - Number(typeof a.value === "string") * String(a.value).length);
  const long = text && typeof text.value === "string" && action?.input.find((one) => one.name === text.name && !one.entries.length)?.type.endsWith("text") ? text : undefined;
  const said = inputSaid(long ? rest : draft.input, action, artifact);
  return (
    <section className={cardVariants({ tone: "needs" })} aria-labelledby={`draft-${draft.id}`}>
      <div className="grid gap-0.5">
        <h3 id={`draft-${draft.id}`} tabIndex={-1} className="text-lg font-semibold">{whoProposed(draft)} wants to: <Inert text={draft.title} /></h3>
        <p className="text-sm text-muted-foreground">{draft.why && <><WhyDraft draft={draft} artifact={artifact} /> · </>}<When at={draft.at} /></p>
      </div>
      {long && <blockquote className="rounded-md bg-muted px-3 py-2.5 whitespace-pre-wrap wrap-anywhere"><Inert text={String(long.value)} /></blockquote>}
      {said && <p className="line-clamp-2 text-sm text-muted-foreground"><Inert text={said} /></p>}
      <SameAs draft={draft} />
      <div className="flex flex-wrap items-start justify-end gap-2">
        <Dismiss draft={draft} />
        {action && <Button variant={primary ? "default" : "outline"} onClick={() => ask({ action, input: draft.input, from: draft })}>Change or send…</Button>}
      </div>
    </section>
  );
}

/** Inline editable reply card: edit the proposed words and tap Send reply once. */
function InlineDraft({ draft, artifact, kind, action, textField, entryField, tell, primary }: {
  draft: ArtifactAction; artifact: Artifact; kind: Kind; action: KindAction; textField: KindInput; entryField?: KindInput | undefined; tell: (came: string) => void; primary: boolean;
}) {
  const account = postingAs(artifact);
  const key = keyOf(artifact, { action, input: draft.input, from: draft });
  const [kept, keep] = useDraft<InputValue[]>(key);
  const input = kept ?? draft.input;
  const sent = clean(action.input, input);
  const change = useChange();
  const { shown, reading, off } = useActGuard(artifact, kind, action, sent, draft);
  const textValue = String(input.find((one) => one.name === textField.name)?.value ?? "");
  const entryVal = entryField ? input.find((one) => one.name === entryField.name)?.value : undefined;
  const about = entryField && entryVal !== undefined ? entryOf(entryField, entryVal, artifact) : undefined;
  const setText = (next: string) => {
    const rest = input.filter((one) => one.name !== textField.name);
    keep([...rest, { name: textField.name, value: next }]);
  };
  const became = outcomeText(action);
  const isReply = entryField !== undefined;
  return (
    <section className={cardVariants({ tone: "needs" })} aria-labelledby={`draft-${draft.id}`}>
      <div className="grid gap-0.5">
        <h3 id={`draft-${draft.id}`} tabIndex={-1} className="text-lg font-semibold">
          {isReply ? <>{whoProposed(draft)} drafted a reply</> : <>{whoProposed(draft)} wants to: <Inert text={draft.title} /></>}
        </h3>
        <p className="text-sm text-muted-foreground">
          {draft.why && <><WhyDraft draft={draft} artifact={artifact} /> · </>}<When at={draft.at} />
          {account && <> · goes out as <Inert text={account} /></>}{action.seenByOthers && " · others see it"}
        </p>
      </div>
      {about && (
        <div className="grid gap-0.5 border-l-3 border-input pl-3 text-sm">
          <p className="text-muted-foreground">
            <b className="font-semibold text-foreground">{about.by ? <Inert text={about.by} /> : "Someone"}</b>
            {about.place && <> on <code><Inert text={about.place} /></code></>}
          </p>
          <p className="whitespace-pre-wrap wrap-anywhere"><Inert text={about.text} /></p>
        </div>
      )}
      {entryField && !about && <p className="note bad">The comment this replies to is no longer there.</p>}
      <SameAs draft={draft} />
      <Field label={isReply ? "Reply" : textField.title}>
        {(ids) => <Textarea {...ids} rows={3} value={textValue} readOnly={change.busy} onChange={(e) => setText(e.target.value)} />}
      </Field>
      <ForTask artifact={artifact} draft={draft} />
      <div className="flex flex-wrap items-start justify-end gap-2">
        <span>Once</span>
        <Dismiss draft={draft} />
        <Act change={change} shown={shown} off={off} look={primary ? "go" : "plain"} sending="Sending…" late="Still working…" onAct={(was) =>
          void change.send<ArtifactAction, ActOnArtifact>(`${paths.artifact(artifact.id)}/act`, {
            action: action.name, input: was.sent, version: was.version, reading, shown: was.files, proposal: draft.id,
          }, {
            say: became, sent: key, focus: "artifact",
            done: (ended) => { tell(became(ended)); },
          })}>{isReply ? "Send reply" : <Inert text={action.title} />}</Act>
      </div>
    </section>
  );
}

/** Whether only the owner can go on with it. */
export const isOpen = ({ state, request, triedAgain, mergeStopped }: ArtifactAction): boolean =>
  !!mergeStopped || (state === "unsure" ? !triedAgain : request !== undefined && requestNeedsYou(request));

/** Only the owner can find out what became of it, or whether it is worth another try. */
export function Unsure({ action, of, kind, ask }: { action: ArtifactAction; of: KindAction | undefined; kind: Kind | undefined; ask: (question: Question) => void }) {
  const change = useChange();
  const shown = useShown({ id: action.id }, { id: "the action" });
  const settle = (yes: boolean) => ({ id }: { id: string }) => {
    void change.send<ArtifactAction, SettleAction>(`${paths.action(id)}/settle`, { happened: yes }, { say: yes ? "Noted: happened" : "Noted: did not happen" });
  };
  if (action.mergeStopped) {
    return (
      <section className={cardVariants({ tone: "needs" })} aria-labelledby={`unsure-${action.id}`}>
        <h3 id={`unsure-${action.id}`} tabIndex={-1} className="text-lg font-semibold">Merge not sent</h3>
        <p>The program stopped three times. Orchard will wait for you.</p>
        {action.says && <Quote text={action.says} />}
        {of && <button type="button" className="link min-h-8.5 text-sm touch:min-h-touch" onClick={() => ask({ action: of, input: action.input, from: "you", after: action.id })}>Try again…</button>}
      </section>
    );
  }
  const request = action.state === "unsure" ? undefined : action.request;
  const failed = request?.state === "failed";
  const again = failed ? { after: action.id } : { againOf: action.id };
  return (
    <section className={cardVariants({ tone: "needs" })} aria-labelledby={`unsure-${action.id}`}>
      <h3 id={`unsure-${action.id}`} tabIndex={-1} className="text-lg font-semibold">{failed ? <Wrong><Inert text={action.title} /> failed</Wrong> : <>Did “<Inert text={action.title} />” happen?</>}</h3>
      {!request && <p className="text-sm font-medium">{action.againOf ? "Retry" : "First try"} · <When at={action.decidedAt ?? action.at} /></p>}
      {request ? <><p className="text-sm"><Inert text={`It ${requestSaid(request)}.`} /></p><CameOf request={request} kind={kind} version={action.version} /></> : <p className="text-sm">Ended without an answer.{action.says && <> <Quote text={action.says} /></>}</p>}
      <div className="flex flex-wrap items-start gap-2.5">
        <Act change={change} shown={shown} onAct={settle(true)}>It happened</Act>
        <Act change={change} shown={shown} onAct={settle(false)}>{failed ? "Dismiss" : "It did not"}</Act>
        {of && <button type="button" className="link min-h-8.5 text-sm touch:min-h-touch" onClick={() => ask({ action: of, input: action.input, from: "you", ...again })}>{request ? "Retry…" : "Try again…"}</button>}
      </div>
    </section>
  );
}
