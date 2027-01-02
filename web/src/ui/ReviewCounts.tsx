import { Fragment } from "react";
import type { Outcome } from "./review.ts";

export function ReviewCounts({ counts }: { counts: Outcome[] }) {
  if (!counts.length) return null;
  return <span className="text-xs font-normal text-muted-foreground">
    {counts.map(({ label, count, bad }, index) => (
      <Fragment key={label}>
        {index > 0 && " · "}
        <span className={bad ? "font-semibold text-destructive" : undefined}>{count} {label}</span>
      </Fragment>
    ))}
  </span>;
}
