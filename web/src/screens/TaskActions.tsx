import type { ActionComparison, ActionRow, ChosenOptional } from "../api/types.ts";
import { Inert } from "../text/Text.tsx";
import { Summary } from "../ui/parts.tsx";

function Pair({ rows, choices }: { rows: ActionRow[]; choices: ChosenOptional[] }) {
  return (
    <div className="grid min-w-0 gap-3 sm:grid-cols-2">
      {(["workflow", "task"] as const).map((side) => (
        <div key={side} className="min-w-0">
          <h4 className="font-semibold">{side === "workflow" ? "Workflow" : "This task"}</h4>
          {choices.map(({ name, on, part }) => (
            <p key={part + name} className="wrap-anywhere">
              <Inert text={name} /> · {side === "workflow" ? "Optional" : on ? "Added" : "Left out"}
            </p>
          ))}
          {rows.map((row) => (
            <p key={JSON.stringify([row.step, row.action])} className="wrap-anywhere">
              {row.step !== "This task" && <><Inert text={row.step} /> · </>}
              {row.title} · {row[side]}{side === "task" && row.source && <> · {row.source}</>}
            </p>
          ))}
        </div>
      ))}
    </div>
  );
}

export function TaskActions({ limits, choices = [] }: { limits: ActionComparison | undefined; choices?: ChosenOptional[] | undefined }) {
  if (!limits) return null;
  const different = limits.rows.filter((row) => row.task === "Ask me" && row.source && row.source !== "Workflow");
  const added = choices.filter(({ on }) => on);
  return (
    <section className="grid gap-2" aria-label="Actions for this task">
      {limits.changed && <p role="alert">{limits.changed} Review what changed.</p>}
      {(different.length > 0 || added.length > 0) && <Pair rows={different} choices={added} />}
      <details>
        <Summary>All steps and actions</Summary>
        <Pair rows={limits.rows} choices={choices} />
      </details>
    </section>
  );
}
