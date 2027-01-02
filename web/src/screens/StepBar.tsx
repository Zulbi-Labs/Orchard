import { cn } from "cn";
import type { ArtifactSummary } from "../api/types.ts";
import { Check } from "../components/icons.tsx";
import { Inert } from "../text/Text.tsx";
import { fieldSaid } from "../ui/kinds.ts";

/** How far something outside is. Its artifact type names the steps and what each one shows, and the page knows nothing about them. */
export function StepBar({ of: { steps, fields, title } }: { of: Pick<ArtifactSummary, "steps" | "fields" | "title"> }) {
  if (steps.length === 0) return null;
  const next = steps.findIndex(({ reached }) => !reached);
  return (
    <ol aria-label={`Steps of ${title}`} className="flex w-full list-none gap-1 text-xs">
      {steps.map((step, i) => {
        const field = fields.find(({ name }) => name === step.shows);
        return (
          <li key={i} aria-current={i === next ? "step" : undefined} className="min-w-0 flex-1">
            <span aria-hidden="true" className={cn("mb-1 block h-1.25 rounded-full forced-colors:border", step.reached ? "bg-done" : i === next ? "bg-input" : "bg-border")} />
            <span className={cn("block wrap-anywhere", i === next ? "font-semibold text-foreground" : "text-muted-foreground")}>{step.reached && <Check className="mr-1 inline size-3 align-[-.1em] text-done" />}<Inert text={step.title} /></span>
            {field?.value !== undefined && <span className="block wrap-anywhere text-muted-foreground"><Inert text={fieldSaid(field)} /></span>}
            <span className="sr-only">{step.reached ? ", reached" : ", not reached"}</span>
          </li>
        );
      })}
    </ol>
  );
}
