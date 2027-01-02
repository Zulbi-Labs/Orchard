import { useId, useState } from "react";
import type { ArtifactEntry, InputValue, KindInput } from "../api/types.ts";
import { Choice, Choices, Tick } from "../components/choice.tsx";
import { Input } from "../components/input.tsx";
import { Segmented } from "../components/segmented.tsx";
import { Textarea } from "../components/textarea.tsx";
import { Inert } from "../text/Text.tsx";
import { OneOf } from "./Choices.tsx";
import { Field, Quote, When } from "../ui/parts.tsx";
import { entriesFor, valueSaid } from "../ui/kinds.ts";

type Value = string | number | boolean;
export const valueOf = (input: InputValue[], name: string): Value | undefined => input.find((one) => one.name === name)?.value;
/** With this value, or without one. */
export const withValue = (input: InputValue[], name: string, value: Value | undefined): InputValue[] =>
  [...input.filter((one) => one.name !== name), ...(value === undefined ? [] : [{ name, value }])];

/** What an action of an artifact type asks for, as fields of Orchard's own. */
export function KindInputs({ of, input, set, entries }: { of: KindInput[]; input: InputValue[]; set: (next: InputValue[]) => void; entries: ArtifactEntry[] }) {
  return of.map((one) => <OneInput key={one.name} of={one} value={valueOf(input, one.name)} set={(value) => set(withValue(input, one.name, value))} entries={entries} />);
}

/** So many stand there before the owner asks for all. */
const FIRST = 4;

/** Nobody can read the ID of an entry, so the owner chooses one by its words. */
function WhichEntry({ of, value, set, entries }: { of: KindInput; value: Value | undefined; set: (value: Value | undefined) => void; entries: ArtifactEntry[] }) {
  const id = useId();
  const [all, showAll] = useState(false);
  const there = entriesFor(of, entries);
  const chosen = there.find((one) => one.id === value);
  // What a draft or a button named stands first, and the list does not jump when the owner chooses.
  const [first] = useState(chosen?.id);
  const sorted = [...there].sort((a, b) => Number(b.id === first) - Number(a.id === first));
  const shown = all ? sorted : sorted.filter((one, at) => at < FIRST || one === chosen);
  const more = sorted.length - shown.length;
  return (
    <fieldset className="grid grid-cols-[minmax(0,1fr)] justify-items-start gap-1.5">
      <legend className="mb-1.5 font-semibold"><Inert text={`${of.title}${of.optional ? " (optional)" : ""}`} /></legend>
      {value !== undefined && !chosen && <p className="note">What this was about is not there any more.</p>}
      {there.length === 0 ? <p className="text-muted-foreground">Orchard has read none that is still there.</p> : (
        <Choices>
          {of.optional && <Choice group={id} checked={value === undefined} onChoose={() => set(undefined)} title="None" />}
          {shown.map((one) => (
            <Choice key={one.id} group={id} checked={one === chosen} onChoose={() => set(one.id)} title={<><Inert text={one.by ?? "Somebody"} />{one.at && <span className="font-normal text-muted-foreground"> · <When at={one.at} /></span>}</>}>
              {one.place && <span className="block font-mono wrap-anywhere"><Inert text={one.place} /></span>}
              <span className={one === chosen ? "block wrap-anywhere" : "line-clamp-2 wrap-anywhere"}><Quote text={one.text} /></span>
            </Choice>
          ))}
        </Choices>
      )}
      {more > 0 && <button type="button" className="link min-h-6 text-sm touch:min-h-touch" onClick={() => showAll(true)}>Show {more} more</button>}
    </fieldset>
  );
}

export function OneInput({ of, value, set, entries }: { of: KindInput; value: Value | undefined; set: (value: Value | undefined) => void; entries: ArtifactEntry[] }) {
  const { title, type, values, optional, atLeast, atMost } = of;
  const id = useId();
  const label = `${title}${optional ? " (optional)" : ""}`;
  if (of.entries.length) return <WhichEntry of={of} value={value} set={set} entries={entries} />;
  if (type === "yes_no") return <Tick checked={value === true} onTick={(yes) => set(yes || !optional ? yes : undefined)}><Inert text={title} /></Tick>;
  if (type === "choice" && values.length <= 5 && values.some((one) => valueSaid(of, one).length > 20)) {
    return (
      <fieldset className="grid gap-1.5">
        <legend className="mb-1.5 font-semibold"><Inert text={label} /></legend>
        <Choices>{values.map((one) => <Choice key={one} group={id} checked={value === one} onChoose={() => set(one)} title={<Inert text={valueSaid(of, one)} />} />)}</Choices>
      </fieldset>
    );
  }
  if (type === "choice" && values.length <= 5) {
    return (
      <div className="grid justify-items-start gap-1.5">
        <span id={id} className="font-semibold"><Inert text={label} /></span>
        <Segmented aria-labelledby={id} options={Object.fromEntries(values.map((one) => [one, valueSaid(of, one)]))} value={String(value ?? "")} onValueChange={set} />
      </div>
    );
  }
  if (type === "choice") {
    return (
      <Field label={label}>{({ id }) => (
        <OneOf id={id} label={label} value={String(value ?? "")} onChange={(to) => set(to || undefined)}
          options={[...(value === undefined || optional ? [{ value: "", name: "Choose…" }] : []), ...values.map((one) => ({ value: one, name: valueSaid(of, one) }))]} />
      )}</Field>
    );
  }
  if (type === "number") {
    const ends = typeof atLeast === "number" && typeof atMost === "number";
    const number = (text: string) => set(text === "" || !Number.isFinite(Number(text)) ? undefined : Number(text));
    return (
      <Field label={label} hint={ends ? `From ${atLeast} to ${atMost}` : undefined}>{(ids) => (
        <span className="flex items-center gap-3">
          {ends && <input type="range" aria-label={`${title}, as a slider`} min={atLeast} max={atMost} value={typeof value === "number" ? value : atLeast} onChange={(e) => number(e.target.value)} className="min-h-touch min-w-0 flex-1 cursor-pointer border-0 bg-transparent p-0 accent-primary" />}
          <Input {...ids} type="number" inputMode="numeric" min={typeof atLeast === "number" ? atLeast : undefined} max={typeof atMost === "number" ? atMost : undefined} value={typeof value === "number" ? value : ""} onChange={(e) => number(e.target.value)} className={ends ? "w-22 shrink-0" : ""} />
        </span>
      )}</Field>
    );
  }
  return (
    <Field label={label}>{(ids) => type === "long_text" || String(value ?? "").includes("\n")
      ? <Textarea {...ids} rows={4} value={String(value ?? "")} onChange={(e) => set(e.target.value || undefined)} />
      : <Input {...ids} value={String(value ?? "")} onChange={(e) => set(e.target.value || undefined)} />}</Field>
  );
}
