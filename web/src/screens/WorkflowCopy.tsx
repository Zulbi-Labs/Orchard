import { useId, useState } from "react";
import { cn } from "cn";
import type { Project, Workflow, WorkflowCopy as Copy, SaveWorkflow } from "../api/types.ts";
import { Tick } from "../components/choice.tsx";
import { Button } from "../components/button.tsx";
import { cardVariants } from "../components/card.tsx";
import { ArrowDown, ArrowRight, ArrowUp, Plus } from "../components/icons.tsx";
import { Textarea } from "../components/textarea.tsx";
import { useRoomForPanel } from "../frame/SidePanel.tsx";
import { plain } from "../text/inert.ts";
import { Inert } from "../text/Text.tsx";
import { compare, condense } from "../ui/lines.ts";
import { Act, More, Place } from "../ui/parts.tsx";
import { ProjectName } from "../ui/project.tsx";
import * as paths from "../api/paths.ts";
import { useShown } from "../ui/shown.ts";
import { useChange, useDraft } from "../ui/use.ts";
import { Compared } from "./DesignView.tsx";
import { comparedWith, changesIn, copyOf, edit, type Draft, type DraftStep, type Edit, type Lane } from "./workflowDraft.ts";

export function WorkflowCopy({ flow, project, copy, shared, close }: { shared: string; flow: Workflow; project: Project | undefined; copy: Copy | undefined; close: () => void }) {
  const scope = project?.id ?? "all";
  const key = JSON.stringify(["workflow copy", scope, flow.id]);
  const [kept, keep] = useDraft<{ base: string; draft: Draft }>(key);
  const draft = kept?.draft ?? copyOf(flow, copy);
  const compared = copy?.target ?? flow.fingerprint;
  const stale = kept && (kept.base !== flow.fingerprint || draft.compared !== compared);
  const latest = stale ? comparedWith(draft, flow, copy) : draft;
  const [error, tell] = useState("");
  const save = useChange();
  const steps = draft.lanes.flatMap(({ name: lane, steps }) => steps.map(({ key, source, step: { name, purpose, proof, actions } }) => ({ ...(source && { id: key }), lane, name, purpose, proof, ...(actions && { askMe: actions.filter((a) => a.workflow === "Ask me" && a.action !== "ready").map((a) => a.action) }) })));
  const shown = useShown({ scope, applies: project?.name ?? shared, base: flow.fingerprint, compared, steps }, { scope: "the project", applies: "which projects use it", base: "the workflow", compared: "the supplied version", steps: () => undefined });
  const [selected, select] = useState<string>();
  const beside = useRoomForPanel();
  const panel = useId();
  const changes = typeof latest === "string" ? [] : changesIn(latest);
  const refusedStep = draft.lanes.flatMap((lane) => lane.steps).sort((a, b) => b.step.name.length - a.step.name.length).find(({ step }) => error.includes(step.name));
  const chosen = draft.lanes.find((lane) => lane.steps.some(({ key }) => key === selected));
  const one = chosen?.steps.find(({ key }) => key === selected);
  function reveal() {
    if (!beside) requestAnimationFrame(() => document.getElementById(panel)?.parentElement?.scrollIntoView({ block: "nearest" }));
  }
  function change(action: Edit) {
    const next = edit(draft, action, copy?.removable);
    tell("");
    keep({ base: kept?.base ?? flow.fingerprint, draft: next });
    if ("add" in action) select(next.lanes.find(({ name }) => name === action.add)?.steps.at(-1)?.key);
    if ("remove" in action) select(undefined);
    if ("add" in action || "move" in action) reveal();
  }
  const inspector = chosen && one && <Inspector removable={Boolean(copy?.removable.includes(one.key))} id={panel} lane={chosen} one={one} change={change} />;
  return (
    <section aria-label="Edit a copy" className="grid grid-cols-[minmax(0,1fr)] gap-3">
      <header>
        <h2 className="text-lg font-semibold">Edit a copy</h2>
        <p className="text-sm text-muted-foreground">{project ? <ProjectName of={project} /> : <Inert text={shared} />} · Approved tasks keep their workflow.</p>
      </header>
      <Place id={save.place} />
      {stale && <p role="alert">This workflow changed. Your edits are here. Compare them with the latest version before saving.</p>}
      <div className={cn("grid grid-cols-[minmax(0,1fr)] items-start gap-6", beside && inspector && "grid-cols-[minmax(0,3fr)_minmax(20rem,2fr)]")}>
        <ol aria-label="Phases" className={cn("grid list-none grid-cols-[minmax(0,1fr)] items-start gap-6", beside && "grid-cols-2")}>
          {draft.lanes.map(({ name, steps }, i) => (
            <li key={name} className="relative grid min-w-0 grid-cols-[minmax(0,1fr)] gap-2 rounded-lg border border-border bg-muted p-2.5">
              {i > 0 && <ArrowRight className={cn("absolute size-4 text-muted-foreground", beside ? "top-3 -left-5" : "-top-5 left-1/2 -translate-x-1/2 rotate-90")} />}
              <h3 className="flex min-h-8 items-center px-1 text-base font-semibold"><Inert text={name} /></h3>
              <ol aria-label={`Steps of ${plain(name)}`} className="grid list-none grid-cols-[minmax(0,1fr)] gap-2">
                {steps.map(({ key, source, step }) => {
                  const open = selected === key;
                  const status = !source ? "Added" : step.purpose !== source.purpose || step.proof !== source.proof ? "Edited" : undefined;
                  return (
                    <li key={key} className="grid min-w-0 scroll-mt-16 grid-cols-[minmax(0,1fr)] gap-1.5">
                      <button type="button" aria-expanded={open} aria-controls={open ? panel : undefined} onClick={() => { select(open ? undefined : key); if (!open) reveal(); }}
                        className="grid gap-0.5 rounded-md border border-border bg-background px-3 py-2.5 text-left hover:bg-hover aria-expanded:border-primary aria-expanded:bg-accent">
                        <span className="font-semibold"><Inert text={step.name} />{status && <span className="text-sm font-normal text-primary"> · {status}</span>}</span>
                        <span className="text-xs text-muted-foreground">{step.review && "Independent review · "}{step.readOnly ? "Reads only" : "May change files"}</span>
                      </button>
                      {refusedStep?.key === key && <p role="alert" className="text-destructive"><Inert text={error} /></p>}
                      {!beside && open && inspector}
                    </li>
                  );
                })}
              </ol>
              {name === "Build" && <Button variant="ghost" aria-label={`Add a read-only step to ${plain(name)}`} onClick={() => change({ add: name })}><Plus />Add a read-only step</Button>}
            </li>
          ))}
        </ol>
        {beside && inspector}
      </div>
      {typeof latest === "string" ? <div className="grid gap-2">
        <p role="alert"><Inert text={latest} /></p>
        <Button variant="outline" onClick={() => { shown.read(shown.round); keep(undefined); select(undefined); tell(""); }}>Discard edits and start again</Button>
      </div> : stale && !changes.length && <p>Your edits match the latest version.</p>}
      {typeof latest !== "string" && changes.length > 0 && (
        <More title={stale ? "Compare with the latest version" : "Compare with the original"}>{() => <div className="grid gap-3">{changes.map(({ name, was, now }) => (
          <div key={name} className="grid w-full grid-cols-[minmax(0,1fr)] gap-1">
            <h3 className="text-sm font-semibold"><Inert text={name} /></h3>
            <Compared rows={was === undefined ? now.split("\n").map((text) => ({ kind: "line", line: { kind: "added", text } })) : condense(compare(was, now), 1)} />
          </div>
        ))}
          {stale ? <Button onClick={() => { shown.read(shown.round); keep({ base: flow.fingerprint, draft: latest }); }}>Use the latest version as the base</Button> :
            <Act look="go" change={save} shown={shown} onAct={({ scope, applies: _, ...body }) => void save.send<Copy[], SaveWorkflow>(paths.saveWorkflow(scope), body, {
              shows: paths.read.workflowCopies, say: "Workflow saved. Approved tasks keep their workflow.", sent: key, refused: ({ message }) => tell(message), next: close,
            })}>Save new version</Act>}
        </div>}</More>
      )}
      <div><Button variant="ghost" onClick={close}>Close editor</Button></div>
    </section>
  );
}

function Inspector({ id, lane, one, change, removable }: { removable: boolean; id: string; lane: Lane; one: DraftStep; change: (action: Edit) => void }) {
  const { step, key, source } = one;
  return (
    <section id={id} aria-labelledby={id + "-name"} className={cardVariants()}>
      <h3 id={id + "-name"} className="font-semibold"><Inert text={step.name} /></h3>
      {step.actions && <fieldset className="grid gap-1">
        <legend className="font-semibold">Ask me</legend>
        {step.actions.map((row) => <Tick key={row.action} checked={row.workflow === "Ask me"} disabled={row.action === "ready"} onTick={(ask) => change({ key, action: row.action, ask })}>{row.title}</Tick>)}
      </fieldset>}
      {(["purpose", "proof"] as const).map((field) => (
        <label key={field} className="grid gap-1 text-sm font-medium">
          {field === "purpose" ? "Instruction" : "Done when"}
          <Textarea className="font-normal" value={step[field]} onChange={(event) => change({ key, field, text: event.target.value })} />
        </label>
      ))}
      <div className="flex flex-wrap gap-2">
        <Button variant="outline" size="sm" disabled={lane.steps[0] === one} onClick={() => change({ key, move: -1 })}><ArrowUp />Move up</Button>
        <Button variant="outline" size="sm" disabled={lane.steps.at(-1) === one} onClick={() => change({ key, move: 1 })}><ArrowDown />Move down</Button>
        {(!source || removable) && <Button variant="ghost" size="sm" onClick={() => change({ key, remove: true })}>Remove</Button>}
      </div>
    </section>
  );
}
