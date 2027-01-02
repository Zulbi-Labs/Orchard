import type { Pack, WorkflowCopy, Workflow, WorkflowPhase } from "../api/types.ts";
import { phasesOfFlow } from "../ui/phases.ts";

export interface DraftStep {
  key: string;
  source?: WorkflowPhase;
  step: WorkflowPhase;
}

export interface Lane {
  name: string;
  order: string[];
  steps: DraftStep[];
}

export interface Draft {
  source: string;
  compared: string;
  lanes: Lane[];
  next: number;
}

export function copyOf(flow: Workflow, copy?: WorkflowCopy): Draft {
  let i = 0;
  const lanes = phasesOfFlow(flow).map(({ word, steps }) => ({
    name: word,
    order: steps.map(({ step }) => step.name),
    steps: steps.map(({ step }) => {
      const index = i++;
      return { key: copy?.stepIds[index] ?? `pack/${flow.fingerprint}/${index}`, source: step, step };
    }),
  }));
  return { source: copy?.source ?? flow.fingerprint, compared: copy?.target ?? flow.fingerprint, lanes, next: 1 };
}

export type Edit =
  | { add: string }
  | { key: string; field: "purpose" | "proof"; text: string }
  | { key: string; action: string; ask: boolean }
  | { key: string; move: -1 | 1 }
  | { key: string; remove: true };

export function edit(draft: Draft, action: Edit, removable: string[] = []): Draft {
  let { next } = draft;
  const lanes = draft.lanes.map((lane) => {
    const steps = lane.steps.slice();
    if ("add" in action) {
      if (lane.name !== action.add) return lane;
      let name: string;
      do {
        name = next === 1 ? "Read through" : `Read through ${next}`;
        next++;
      } while (draft.lanes.some((other) => other.steps.some(({ step }) => step.name === name)));
      const step = {
        name, partOf: lane.name, readOnly: true, skills: [], purpose: "", proof: "",
        ...(steps[0]!.step.designs && { designs: true }),
      };
      steps.push({ key: `added/${next - 1}`, step });
    } else {
      const at = steps.findIndex(({ key }) => key === action.key);
      const one = steps[at];
      if (!one) return lane;
      if ("action" in action) {
        const actions = one.step.actions?.map((row) => row.action === action.action ? { ...row, workflow: action.ask ? "Ask me" : "No limit" } : row);
        if (actions) steps[at] = { ...one, step: { ...one.step, actions } };
      } else if ("field" in action) {
        steps[at] = { ...one, step: { ...one.step, [action.field]: action.text } };
      } else if ("move" in action) {
        const to = at + action.move;
        if (!steps[to]) return lane;
        steps[at] = steps[to];
        steps[to] = one;
      } else {
        if (one.source && !removable.includes(one.key)) return lane;
        steps.splice(at, 1);
      }
    }
    return { ...lane, steps };
  });
  return { ...draft, lanes, next };
}

export function changesIn({ lanes }: Draft) {
  const changes: { name: string; was?: string; now: string }[] = [];
  for (const lane of lanes) {
    const order = lane.steps.map(({ step }) => step.name);
    if (order.length !== lane.order.length || order.some((name, i) => lane.order[i] !== name)) {
      changes.push({ name: lane.name, was: lane.order.join("\n"), now: order.join("\n") });
    }
    for (const { source, step } of lane.steps) {
      for (const row of step.actions ?? []) {
        const was = source?.actions?.find((a) => a.action === row.action)?.workflow;
        if (was && row.workflow !== was) changes.push({ name: step.name + " · " + row.title, was, now: row.workflow });
      }
      for (const field of ["purpose", "proof"] as const) {
        if (source?.[field] === step[field]) continue;
        const name = `${step.name} · ${field === "purpose" ? "Instruction" : "Done when"}`;
        changes.push({ name, ...(source && { was: source[field] }), now: step[field] });
      }
    }
  }
  return changes;
}

export const BUILD = "engineering/build-a-change";

function role(step: WorkflowPhase) {
  return JSON.stringify({ ...step, purpose: "", proof: "" });
}

export function comparedWith(draft: Draft, flow: Workflow, copy?: WorkflowCopy): Draft | string {
  const latest = copyOf(flow, copy);
  const names = new Set(flow.phases.map((step) => step.name));
  for (const { step, source } of draft.lanes.flatMap((lane) => lane.steps)) {
    if (!source && names.has(step.name)) {
      return `${step.name} is a different step in the latest version. Start again to use it.`;
    }
  }
  if (draft.source !== latest.source || draft.compared !== latest.compared) {
    return "The supplied workflow changed. Start again to use the new version.";
  }
  const lanes: Lane[] = [];
  for (const lane of draft.lanes) {
    const now = latest.lanes.find(({ name }) => name === lane.name);
    if (!now) return `${lane.name} changed. Start again to use the latest version.`;
    const steps: DraftStep[] = [];
    for (const one of lane.steps) {
      if (!one.source) {
        steps.push(one);
        continue;
      }
      const source = now.steps.find(({ key }) => key === one.key)?.step;
      if (!source || role(source) !== role(one.source)) {
        return `${one.step.name} changed or was removed. Start again to use the latest version.`;
      }
      steps.push({ key: one.key, source, step: { ...source, purpose: one.step.purpose, proof: one.step.proof, ...(one.step.actions && { actions: one.step.actions }) } });
    }
    for (const { key, step } of now.steps) {
      if (!steps.some((one) => one.key === key) && !copy?.removable.includes(key)) {
        return `${step.name} is required. Start again to use the latest version.`;
      }
    }
    lanes.push({ ...now, steps });
  }
  return { ...draft, lanes };
}

export function copyFor(copies: WorkflowCopy[], project?: string) {
  return copies.find((c) => c.scope === project) ?? copies.find((c) => c.scope === "all");
}

export function withCopies(packs: Pack[], copies: WorkflowCopy[], project?: string): Pack[] {
  const copy = copyFor(copies, project);
  if (!copy) return packs;
  return packs.map((pack) => ({ ...pack, workflows: pack.workflows.flatMap((flow) => {
    if (flow.id !== BUILD) return [flow];
    return !copy.blocked && copy.target === flow.fingerprint ? [copy.flow] : [];
  }) }));
}
