import { cn } from "cn";
import type { ArtifactSummary } from "../api/types.ts";
import { Check } from "../components/icons.tsx";
import { Inert } from "../text/Text.tsx";
import { ReviewCounts } from "../ui/ReviewCounts.tsx";
import { outcomes } from "../ui/review.ts";
import { fieldSaid } from "../ui/kinds.ts";

export function StepBar({ of }: { of: ArtifactSummary }) {
  const review = of.reviewFiles !== undefined && of.kindId === "orchard/pull-request";
  const { steps, fields, title } = of;
  if (steps.length === 0) return null;
  const next = steps.findIndex(({ reached }) => !reached);
  return (
    <ol aria-label={`Steps of ${title}`} className="flex w-full list-none gap-1 text-xs">
      {steps.map((step, i) => {
        const field = fields.find(({ name }) => name === step.shows);
        const counts = review ? outcomes(of, step.shows) : [];
        const failed = counts.some(({ bad }) => bad) || review && (
          step.shows === "checks" && field?.value === "failed" ||
          step.shows === "review" && field?.value === "changes_requested"
        );
        const checks = review && step.shows === "checks";
        const none = checks && field?.value === "none";
        const unknown = checks && field?.value === undefined && !counts.length;
        const label = none ? "No checks" : unknown ? "Unknown" : field?.value !== undefined ? fieldSaid(field) : undefined;
        const reached = step.reached && !failed && !unknown && !none;
        const only = counts.length === 1 ? counts[0] : undefined;
        const passed = checks && reached && only?.label === "passed" &&
          (field?.value === "passed" || field?.value === "passed_some_skipped");
        return (
          <li key={i} aria-current={i === next ? "step" : undefined} className="min-w-0 flex-1">
            <span aria-hidden="true" className={cn("mb-1 block h-1.25 rounded-full forced-colors:border", failed ? "bg-destructive" : reached ? "bg-done" : i === next ? "bg-input" : "bg-border")} />
            <span className={cn("block wrap-anywhere", failed ? "font-semibold text-destructive" : i === next ? "font-semibold text-foreground" : "text-muted-foreground")}>{reached && <Check className="mr-1 inline size-3 align-[-.1em] text-done" />}<Inert text={step.title} /></span>
            {!passed && counts.length > 0 && (!failed || counts[0]?.bad)
              ? <ReviewCounts counts={counts} />
              : label !== undefined && <span className={cn("block wrap-anywhere", failed ? "text-destructive" : "text-muted-foreground")}>
                <Inert text={label} />{passed && ` (${only.count}${field.value === "passed" ? "" : " passed"})`}
              </span>}
            {!none && <span className="sr-only">{reached ? ", reached" : ", not reached"}</span>}
          </li>
        );
      })}
    </ol>
  );
}
