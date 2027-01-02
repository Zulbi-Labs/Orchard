import { useEffect, useId, useState } from "react";
import * as paths from "../api/paths.ts";
import type { Again, Artifact, AskedOutside, Condition, InputLimit, InputValue, Kind, KindAction, KindChoice, KindField, LookAtRule, RuleHere, RuleLook, Rules, SetRule, WhoMay } from "../api/types.ts";
import { Button } from "../components/button.tsx";
import { Choice, Choices, Tick } from "../components/choice.tsx";
import { DialogFooter, DialogHeader } from "../components/dialog.tsx";
import { Question, QuestionText, QuestionTitle } from "../components/question.tsx";
import { Input } from "../components/input.tsx";
import { Segmented } from "../components/segmented.tsx";
import { plain } from "../text/inert.ts";
import { Inert } from "../text/Text.tsx";
import { AGAIN, alsoOrders, conditionSaid, counting, holds, partOf, scopeWord, standing, starts, valueSaid, whereWord, whoIn, whoWord, withWho, type Choosing, type Scope } from "../ui/kinds.ts";
import { Act, Wait, When } from "../ui/parts.tsx";
import { Permission } from "./TaskAccess.tsx";
import { same, useShown } from "../ui/shown.ts";
import { useChange, useDraft, useHost, useRead } from "../ui/use.ts";
import { requestSaid } from "../ui/asked.ts";
import { OneOf, type Option } from "./Choices.tsx";
import { LookThenYes } from "./Different.tsx";
import { OneInput, valueOf } from "./KindInputs.tsx";
import { Why } from "./NeedsPerson.tsx";

interface About { artifact: Artifact; kind: Kind; action: KindAction; projectId: string; taskId: string }

/** Who may trigger one action, and what it waits for now. One line for the usual case, that only the owner may. */
export function WhoMayLine({ here, choose, ...about }: About & { here: RuleHere | undefined; choose: () => void }) {
  const conditions = here ? standing(here) : [];
  const link = about.artifact.links.find(({ taskId }) => taskId === about.taskId);
  const elsewhere = about.artifact.rules.filter((rule) => rule.action === about.action.name && rule.taskId !== about.taskId);
  const another = elsewhere.some((rule) => rule.projectId !== about.projectId);
  // The request of this version that the rule goes on with, if there is one.
  const asked = about.artifact.actions.find(({ action, request, version }) => action === about.action.name && request && request.tries.length > 0 && version === about.artifact.version)?.request;
  if (about.action.onlyYou && (!here || here.who === "owner")) return <p className="text-sm text-muted-foreground">Always only you.</p>;
  if (!here || here.who === "owner") {
    return <p className="flex flex-wrap items-center gap-x-2 text-sm text-muted-foreground">{another ? "Only you here. Another project has a rule for this action." : elsewhere.length ? "Only you here. Another task has a rule for this action." : "Only you."} <button type="button" className="link min-h-6 touch:min-h-touch" aria-label={`Let somebody else: ${plain(about.action.title)}`} onClick={choose}>Let somebody else</button></p>;
  }
  return (
    <div className="grid justify-items-start gap-1.5 border-l-3 border-primary pl-3 text-sm">
      <p><Inert text={[here.decision, here.says, alsoOrders(about.action, here.who)].filter(Boolean).join(" ")} /></p>
      {here.kept && <p className="text-muted-foreground"><b className="font-semibold text-foreground">It asks you first.</b> <Why text={here.kept.says} kept={[here.kept]} /></p>}
      {here.rests ? <p className="text-muted-foreground">It rests: <Inert text={here.rests} /></p>
        : conditions.length > 0 && (
          <ul aria-label="What it waits for" className="flex list-none flex-wrap gap-x-3 gap-y-0.5">
            {conditions.map(({ says, holds: does, now }) => <li key={says} className={does ? "text-muted-foreground" : "font-semibold"}><Sign holds={does} /> <Inert text={says} />{now !== undefined && <span className="font-normal"> (now: <Inert text={now} />)</span>}<span className="sr-only">{does ? ", so it is" : does === undefined ? ", not known" : ", not yet"}</span></li>)}
          </ul>
        )}
      {!here.rests && !here.kept && here.who === "by_itself" && <p className="text-muted-foreground" role="status">{asked ? <Going of={asked} /> : conditions.every(({ holds: does }) => does) ? "All of it is so." : null}</p>}
      <div className="flex flex-wrap items-start gap-x-3 gap-y-1">
        {link && (here.missing === "comment" || here.missing === "change") && <Permission artifact={about.artifact} link={link} action={here.missing} />}
        <StopHere here={here} {...about} />
        {!about.action.onlyYou && <button type="button" className="link min-h-8.5 touch:min-h-touch" aria-label={`Change this: ${plain(about.action.title)}`} onClick={choose}>Change this</button>}
      </div>
      {about.artifact.links.length > 1 && <p>“Stop it here” applies to all linked tasks in this project.{another && " Other projects keep their rules."}</p>}
    </div>
  );
}

/** Where a request stands, for whoever only looks at its rule. */
function Going({ of: { tries, nextAt, ...request } }: { of: AskedOutside }) {
  return <>It {requestSaid(request)}, <When at={request.since ?? tries.at(-1)!.at} />{tries.length > 1 && <>, as try {tries.length}</>}.{request.retryWaits !== undefined && <> <Inert text={request.retryWaits} /></>}{nextAt !== undefined && <> The next try comes <When at={nextAt} />.</>}</>;
}

const Sign = ({ holds: does }: { holds: boolean | undefined }) => <span aria-hidden="true">{does ? "✓" : does === undefined ? "?" : "○"}</span>;

/** Stopping is an exception for this one: only the owner. It always works, and takes nothing from the others. */
function StopHere({ here, artifact, kind, action, projectId, taskId }: About & { here: RuleHere }) {
  const change = useChange();
  const rules = useRead(paths.read.rules(projectId)).value?.rules;
  const now = rules && counting(rules, { action: action.name, kindId: kind.id, artifactId: artifact.id, taskId });
  const shown = useShown(rules && { says: here.says, number: now?.scope === "one" ? now.rule.number : 0, files: action.shown }, { says: "the rule", number: "the rule", files: "the action itself, or the files of its artifact type" });
  return (
    <Act change={change} shown={shown} onAct={(was) => void change.send<Rules, SetRule>(`${paths.project(projectId)}/rules`, {
      kindId: kind.id, action: action.name, artifactId: artifact.id, who: "owner", conditions: [], input: [], shown: was.files, number: was.number,
    }, { say: artifact.links.length > 1 ? `Stopped “${action.title}” for this artifact in this project.` : `Stopped here. “${action.title}” waits for you now.`, shows: paths.read.rules(projectId) })}>Stop it here</Act>
  );
}

function usePreview(artifact: Artifact, taskId: string, action: KindAction, choice: Choosing) {
  const host = useHost();
  const [attempt, retry] = useState(0);
  const [reply, received] = useState<{ key: string; value?: RuleLook; error?: string }>();
  const path = `${paths.artifact(artifact.id)}/rule`;
  const body = JSON.stringify({ taskId, action: action.name, shown: action.shown, ...choice });
  const key = JSON.stringify([path, body, artifact.links, artifact.place, attempt]);
  useEffect(() => {
    const stop = new AbortController();
    const timer = setTimeout(() => {
      void host.previewRule(path, JSON.parse(body) as Omit<LookAtRule, "requestId">, stop.signal).then(
        (value) => { if (!stop.signal.aborted) received({ key, value }); },
        (reason: unknown) => { if (!stop.signal.aborted) received({ key, error: reason instanceof Error ? reason.message : "Could not read the rule." }); },
      );
    }, 100);
    return () => { clearTimeout(timer); stop.abort(); };
  }, [host, path, body, key]);
  return { answer: reply?.key === key ? reply : undefined, again: () => retry((one) => one + 1) };
}

const draftKey = ({ projectId, taskId, artifact, action }: Omit<About, "kind">) => `who ${projectId} ${taskId} ${artifact.id} ${action.name}`;

export function ChooseWhoMay({ about, close }: { about: About | undefined; close: () => void }) {
  const rules = useRead(about && paths.read.rules(about.projectId));
  return (
    <Question open={about !== undefined} close={close} instead={() => document.getElementById("artifact")} className="w-144">
      {about && <Wait of={rules} what="the rules">{({ rules: all }) => <Chooser key={draftKey(about)} {...about} rules={all} close={close} />}</Wait>}
    </Question>
  );
}

/** What a rule changed itself never sets it off again, so without hours a step stays the only one. */
const HOURS = 24;
const hours = (input: InputLimit[], now: number | undefined) => (input.some(({ from }) => from !== undefined) ? now ?? HOURS : undefined);

const SCOPES: Scope[] = ["one", "task", "project", "place", "everywhere"];

function Chooser({ artifact, kind, action, projectId, taskId, rules, close }: About & { rules: Rules["rules"]; close: () => void }) {
  const group = useId();
  const there = { action: action.name, kindId: kind.id, artifactId: artifact.id, taskId };
  const now = counting(rules, there);
  const key = draftKey({ projectId, taskId, artifact, action });
  const [kept, keep] = useDraft<Choosing>(key);
  const readyOf = (name: string | undefined): KindChoice | undefined => action.choices.find((one) => one.name === name);
  const others = (all: Condition[], when?: string) => all.filter((one) => ![...action.always, ...readyOf(when)?.conditions ?? []].some((fixed) => same(one, fixed)));
  const { place } = artifact;
  const wide = action.from.who;
  const wider = wide && whoIn(kind, action.name, wide === "place" ? place : undefined);
  const usual: Choosing = now ? { who: now.rule.who, conditions: others(now.rule.conditions, now.rule.when), input: now.rule.input, everyHours: now.rule.everyHours, when: readyOf(now.rule.when)?.name, again: now.rule.again, scope: now.scope } : wider ? { ...wider, conditions: others(wider.conditions, wider.when), scope: wide } : { who: "owner", conditions: [], input: [], scope: "one" };
  const chosen = kept ?? usual;
  const set = (next: Partial<Choosing>) => keep({ ...chosen, ...next });
  const pick = (who: WhoMay) => {
    const input = who === "by_itself" ? startInput(action, artifact, chosen.input) : chosen.input.filter((one) => one.is === undefined && one.from === undefined);
    set({ who, conditions: who === "owner" ? [] : chosen.conditions.length ? chosen.conditions : others(action.suggests), input, everyHours: hours(input, chosen.everyHours), when: undefined, again: who === "by_itself" && action.later ? chosen.again ?? AGAIN : undefined });
  };
  const ready = readyOf(chosen.when);
  const own = rules.find((rule) => rule.kindId === kind.id && rule.action === action.name && (chosen.scope === "one" ? rule.artifactId === artifact.id : chosen.scope === "task" ? rule.taskId === taskId : rule.taskId === undefined && rule.artifactId === undefined));
  const change = useChange();
  const shown = useShown({ number: own?.number ?? 0, files: action.shown, scope: chosen.scope }, { number: (_, is) => (kept === undefined || is ? "this rule" : undefined), files: "the action itself, or the files of its artifact type", scope: () => undefined });
  const beyond = chosen.scope === "place" || chosen.scope === "everywhere";
  const where = { kindId: kind.id, action: action.name, ...(chosen.scope === "one" && { artifactId: artifact.id }), ...(chosen.scope === "task" && taskId !== undefined && { taskId }) };
  const { answer, again } = usePreview(artifact, taskId, action, chosen);
  const off = whyNot(action, chosen, ready) ?? (answer?.value ? undefined : answer?.error ?? "Reading the rule…");
  const saveAgain = own?.saveAgain && !beyond;
  const differs = !same(chosen, usual) || saveAgain;
  const isException = own && chosen.scope !== "project";
  const [lets, says] = chosen.who === "owner" ? ["Only I decide", `“${action.title}” waits for you each time`] : ["Let this happen", "The rule counts from now on"];
  const send = (body: Omit<SetRule, "requestId" | "kindId" | "action" | "shown" | "number" | "artifactId" | "taskId">, was: { number: number; files: string }, say: string) =>
    void change.send<Rules, SetRule>(`${paths.project(projectId)}/rules`, { ...where, ...body, shown: was.files, number: was.number }, { say, shows: paths.read.rules(projectId), sent: key, done: () => { keep(undefined); close(); } });
  return (
    <>
      <DialogHeader>
        <QuestionTitle>Who may do “<Inert text={action.title} />”?</QuestionTitle>
        <QuestionText render={<p />}>This holds for what goes through Orchard. An agent that has a sign-in of its own could act past it.</QuestionText>
      </DialogHeader>
      <Choices>
        {(Object.keys(whoWord) as WhoMay[]).map((who) => <Choice key={who} group={group} checked={chosen.who === who} onChoose={() => pick(who)} title={whoWord[who]} />)}
      </Choices>
      {chosen.who === "by_itself" && action.choices.length > 0 && (
        <fieldset className="grid grid-cols-[minmax(0,1fr)] gap-1">
          <legend className="mb-1 font-semibold">When?</legend>
          <Choices>
            {action.choices.map(({ name, title, says }) => <Choice key={name} group={`${group} when`} checked={chosen.when === name} onChoose={() => set({ when: name, conditions: [] })} title={title}><Inert text={says} /></Choice>)}
            <Choice group={`${group} when`} checked={chosen.when === undefined} onChoose={() => set({ when: undefined, conditions: others(action.suggests) })} title="My own conditions" />
          </Choices>
        </fieldset>
      )}
      {chosen.who !== "owner" && <Conditions artifact={artifact} action={action} ready={ready} chosen={chosen.conditions} set={(conditions) => set({ conditions })} />}
      {chosen.who !== "owner" && action.input.length > 0 && <Limits artifact={artifact} action={action} chosen={chosen} set={set} />}
      {chosen.who === "by_itself" && chosen.again && <IfItFails again={chosen.again} set={(again) => set({ again })} />}
      <fieldset className="grid grid-cols-[minmax(0,1fr)] justify-items-start gap-1.5">
        <legend className="mb-1.5 font-semibold">Where does this count?</legend>
        <Segmented aria-label="Where does this count?" options={Object.fromEntries(SCOPES.filter((one) => (one !== "task" || taskId !== undefined) && (one !== "place" || place !== undefined)).map((one) => [one, scopeWord(one, place)])) as Record<Scope, string>} value={chosen.scope} onValueChange={(scope) => set({ scope })} />
        <p className="text-sm text-muted-foreground">{now ? `Now the choice ${now.scope === "project" ? "for the whole project" : now.scope === "task" ? "for this task" : "for this one"} counts.` : wide ? `Now the choice${wide === "everywhere" ? " for" : ""}${whereWord(wide, place)} counts.` : "Now nobody chose anything, so only you may."} The narrowest one always counts.{beyond && " This one counts in every project that has no choice of its own."}</p>
      </fieldset>
      <p className="rounded-md bg-muted px-3 py-2.5" role="status" aria-label="The whole rule">
        {answer?.value ? <Inert text={[answer.value.decision, answer.value.rule, chosen.who !== "owner" && action.unsure && `${action.unsure} Until that is known, this rule does nothing here.`, alsoOrders(action, chosen.who)].filter(Boolean).join(" ")} />
          : answer?.error ? <><Inert text={answer.error} /> <button type="button" className="link" onClick={again}>Read again</button></> : "Reading the rule…"}
      </p>
      {beyond && differs && <LookThenYes inDialog kind={kind} text={withWho(kind, action.name, chosen, chosen.scope === "place" ? place : undefined)} off={off} sent={key} say={says} done={() => { keep(undefined); close(); }}>{lets}</LookThenYes>}
      {!beyond && (differs || isException) && <DialogFooter>
        {isException && <Act change={change} shown={shown} onAct={(was) => send({ conditions: [], input: [] }, was, "The exception is gone. The wider choice counts again.")}>Take this exception away</Act>}
        {differs && <Act change={change} shown={shown} off={off} look="go" onAct={(was) => send({
          who: chosen.who, conditions: chosen.conditions, input: chosen.input, ...(chosen.everyHours !== undefined && { everyHours: chosen.everyHours }), ...(chosen.when !== undefined && { when: chosen.when }), ...(chosen.again && { again: chosen.again }),
        }, was, says)}>{saveAgain ? "Save it again" : lets}</Act>}
      </DialogFooter>}
    </>
  );
}

/** By itself, each input is fixed or a step. What the artifact type suggests is a start, and the owner sees it. */
function startInput(action: KindAction, { fields }: Artifact, before: InputLimit[]): InputLimit[] {
  return action.input.flatMap((one): InputLimit[] => {
    // What one leaves out is no part of a rule before the owner says so, such as a merge in spite of something.
    if (one.optional && !before.some(({ name }) => name === one.name)) return [];
    const kept = before.find(({ name, is, from }) => name === one.name && (is !== undefined || from !== undefined));
    if (kept) return [kept];
    if (one.type === "number" && one.startsWith !== undefined) return [{ name: one.name, from: one.startsWith, step: 10, ...(one.atMost !== undefined && { atMost: one.atMost }) }];
    return starts({ input: [one] }, fields).map(({ name, value }) => ({ name, is: value }));
  });
}

const within = (n: number, most: number): boolean => Number.isInteger(n) && n >= 1 && n <= most;

function whyNot(action: KindAction, { who, conditions, input, again }: Choosing, ready: KindChoice | undefined): string | undefined {
  if (who !== "by_itself") return undefined;
  if (!conditions.length && !action.always.length && !ready) return "Choose at least one condition.";
  if (again && !(within(again.tries, 10) && within(again.minutes, 1440))) return "It can try 1 to 10 times, with 1 to 1440 minutes before the second one.";
  const open = action.input.find(({ name, optional }) => !optional && !input.some((one) => one.name === name && (one.is !== undefined || one.from !== undefined)));
  if (open) return `Say what “${open.title}” is.`;
  return input.some(({ from, step }) => from !== undefined && !Number(step)) ? "A step cannot be 0." : undefined;
}

/** To tick, each with how it stands now. Only closed fields are here, because nobody else's words may decide. */
function Conditions({ artifact, action, ready, chosen, set }: { artifact: Artifact; action: KindAction; ready: KindChoice | undefined; chosen: Condition[]; set: (next: Condition[]) => void }) {
  const [adding, add] = useState(false);
  const always = (one: Condition) => action.always.some((other) => same(one, other));
  const fixed = (one: Condition) => always(one) || Boolean(ready?.conditions.some((other) => same(one, other)));
  const all = [...action.always, ...(ready?.conditions ?? []).filter((one) => !always(one)), ...action.suggests.filter((one) => !fixed(one)), ...chosen.filter((one) => !fixed(one) && !action.suggests.some((other) => same(one, other)))];
  const of = (name: string) => artifact.kindFields.find((one) => one.name === name);
  return (
    <fieldset className="grid grid-cols-[minmax(0,1fr)] gap-1">
      <legend className="mb-1 font-semibold">Only if all of this is so</legend>
      {all.length === 0 && <p className="text-muted-foreground">Nothing yet. Without a condition it may happen at any time.</p>}
      {all.map((one) => {
        const does = holds(artifact.fields, one);
        const value = artifact.fields.find(({ name }) => name === one.field)?.value;
        return (
          <div key={JSON.stringify(one)} className="flex items-center justify-between gap-3">
            <Tick checked={fixed(one) || chosen.some((other) => same(one, other))} disabled={fixed(one)} onTick={(yes) => set(yes ? [...chosen, one] : chosen.filter((other) => !same(one, other)))}><Inert text={conditionSaid(artifact.kindFields, one)} />{fixed(one) && <span className="block text-sm font-normal">{always(one) ? "Always checked" : <>Part of “<Inert text={ready!.title} />”</>}</span>}</Tick>
            {partOf(one.field) === undefined && <span className="shrink-0 text-right text-sm text-muted-foreground"><Sign holds={does} /> Now: <Inert text={valueSaid(of(one.field), value)} /></span>}
          </div>
        );
      })}
      {adding ? <NewCondition fields={artifact.kindFields.filter(({ closed, type }) => closed && type !== "time")} done={(one) => { add(false); if (one && !fixed(one) && !chosen.some((other) => same(one, other))) set([...chosen, one]); }} />
        : <Button variant="outline" size="sm" className="justify-self-start" onClick={() => add(true)}>Another condition…</Button>}
    </fieldset>
  );
}

/** Only for what asks for something, because only that can fail later. */
function IfItFails({ again, set }: { again: Again; set: (again: Again) => void }) {
  return (
    <fieldset className="flex flex-wrap items-end gap-3">
      <legend className="mb-1 font-semibold">If it fails</legend>
      <Small title="Tries in all" value={again.tries} set={(tries) => set({ ...again, tries: tries ?? 0 })} />
      <Small title="Minutes before the second one" value={again.minutes} set={(minutes) => set({ ...again, minutes: minutes ?? 0 })} />
    </fieldset>
  );
}

const HOW: Option<Half["how"]>[] = [{ value: "is", name: "is" }, { value: "atLeast", name: "is at least" }, { value: "atMost", name: "is at most" }];
type Half = { field: string; how: "is" | "atLeast" | "atMost"; value: string };

function NewCondition({ fields, done }: { fields: KindField[]; done: (one: Condition | undefined) => void }) {
  const [half, setHalf] = useDraft<Half>("new condition");
  const id = useId();
  const { field, how, value } = half ?? { field: fields[0]?.name ?? "", how: "is", value: "" };
  const of = fields.find((one) => one.name === field) ?? fields[0];
  if (!of) return <p>This artifact type has no field that can decide.</p>;
  const set = (next: Partial<Half>) => setHalf({ field: of.name, how, value, ...next });
  const number = of.type === "number";
  const meant = number ? Number(value) : of.type === "yes_no" ? value === "yes" : value;
  const ready = value !== "" && (!number || Number.isFinite(meant));
  const end = (one: Condition | undefined) => { setHalf(undefined); done(one); };
  return (
    <div role="group" aria-label="Another condition" className="flex flex-wrap items-center gap-2 rounded-md border border-border p-2.5">
      <div className="min-w-32 flex-1"><OneOf id={`${id}f`} label="Field" options={fields.map((one) => ({ value: one.name, name: one.title }))} value={of.name} onChange={(field) => set({ field, how: "is", value: "" })} /></div>
      {number && <div className="w-32"><OneOf id={`${id}h`} label="Compared how" options={HOW} value={how} onChange={(how) => set({ how })} /></div>}
      {number ? <Input aria-label="Value" type="number" className="w-24" value={value} onChange={(e) => set({ value: e.target.value })} />
        : <div className="min-w-32 flex-1"><OneOf id={`${id}v`} label="Value" options={[...(value ? [] : [{ value: "", name: "is…" }]), ...(of.type === "yes_no" ? ["yes", "no"] : of.values).map((one) => ({ value: one, name: of.type === "yes_no" ? valueSaid(undefined, one === "yes") : valueSaid(of, one) }))]} value={value} onChange={(value) => set({ value })} /></div>}
      <Button variant="ghost" onClick={() => end(undefined)}>Cancel</Button>
      <Button variant="outline" disabled={!ready} onClick={() => end({ field: of.name, [number ? how : "is"]: meant })}>Add</Button>
    </div>
  );
}

/** What the action gets. By itself that is fixed or a step from now. Others may stay within a limit. */
function Limits({ artifact, action, chosen, set }: { artifact: Artifact; action: KindAction; chosen: Choosing; set: (next: Partial<Choosing>) => void }) {
  const itself = chosen.who === "by_itself";
  const put = (name: string, next: Omit<InputLimit, "name"> | undefined) => {
    const input = [...chosen.input.filter((one) => one.name !== name), ...(next ? [{ name, ...next }] : [])];
    set({ input, everyHours: hours(input, chosen.everyHours) });
  };
  const parts = action.input.filter((one) => itself || one.type === "number");
  if (!parts.length) return null;
  return (
    <fieldset className="grid grid-cols-[minmax(0,1fr)] gap-3">
      <legend className="mb-1 font-semibold">{itself ? "What it does then" : "Within which limits"}</legend>
      {parts.map((one) => {
        const now = chosen.input.find(({ name }) => name === one.name);
        const from = one.type === "number" ? artifact.kindFields.find(({ name }) => name === one.startsWith) ?? artifact.kindFields.find(({ type }) => type === "number") : undefined;
        if (!itself) return <Most key={one.name} title={one.title} value={now?.atMost} set={(most) => put(one.name, most === undefined ? undefined : { atMost: most })} />;
        const steps = now?.from !== undefined;
        const values: InputValue[] = now?.is === undefined ? [] : [{ name: one.name, value: now.is }];
        return (
          <div key={one.name} className="grid justify-items-start gap-2">
            {from && <Segmented aria-label={`${one.title}: how`} options={{ step: "A step further", fixed: "Always the same" }} value={steps ? "step" : "fixed"}
              onValueChange={(how) => { put(one.name, how === "step" ? { from: from.name, step: 10, ...(one.atMost !== undefined && { atMost: one.atMost }) } : undefined); }} />}
            {steps ? (
              <div className="flex flex-wrap items-end gap-3">
                <Small title="Further by" value={now.step} set={(step) => put(one.name, { ...now, step: step ?? 0 })} />
                <Most title={one.title} value={now.atMost} set={(most) => { const { atMost: _, name: _n, ...rest } = now; put(one.name, { ...rest, ...(most !== undefined && { atMost: most }) }); }} />
                <Small title="Hours between two" value={chosen.everyHours} set={(every) => set({ everyHours: every })} />
              </div>
            ) : <div className="w-full"><OneInput of={one} value={valueOf(values, one.name)} set={(value) => put(one.name, value === undefined ? undefined : { is: value })} entries={artifact.entries} /></div>}
          </div>
        );
      })}
    </fieldset>
  );
}

const Small = ({ title, value, set }: { title: string; value: InputLimit["atMost"]; set: (value: number | undefined) => void }) => (
  <label className="grid gap-1 text-sm"><span><Inert text={title} /></span><Input type="number" className="w-28" value={typeof value === "number" ? value : ""} onChange={(e) => set(e.target.value === "" ? undefined : Number(e.target.value))} /></label>
);
const Most = ({ title, value, set }: { title: string; value: InputLimit["atMost"]; set: (value: number | undefined) => void }) => <Small title={`${title}, at most`} value={value} set={set} />;
