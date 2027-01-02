import { useId } from "react";
import type { TaskArtifact } from "../api/types.ts";
import { ChevronRight } from "../components/icons.tsx";
import { Sign } from "../frame/Glyph.tsx";
import { Inert } from "../text/Text.tsx";
import { openableAddress, verifiedAddress } from "../ui/chips.ts";
import { menuOf, MoreAbout } from "../ui/more.tsx";
import { artifactPanel } from "../ui/tabs.ts";
import { firstFields } from "../ui/kinds.ts";
import { FieldValue, KindIcon } from "./Artifact.tsx";
import { Called, tapped, type Opens } from "./Artifacts.tsx";
import { Address, OpenOutside } from "./OpenLink.tsx";
import { onItsWay } from "./pullRequestView.ts";
import { StepBar } from "./StepBar.tsx";

/** A pull request or a flag that belongs to a task, with its own steps. All else about it opens beside the task. */
export function OutsideCard({ of: { artifact, held }, taskId, chosen, open, to }: { of: TaskArtifact } & Opens) {
  const { id, state, asks, why } = artifact;
  const heading = useId();
  const about = artifactPanel(taskId, id);
  const address = openableAddress(artifact.link);
  const review = artifact.reviewFiles !== undefined && artifact.kindId === "orchard/pull-request";
  const waiting = review && onItsWay(taskId, [artifact]);
  const shown = review ? [] : firstFields(artifact.fields).filter(({ name }) => !artifact.steps.some(({ shows }) => shows === name));
  return (
    <section aria-labelledby={heading} className="grid grid-cols-[minmax(0,1fr)] gap-2.5 rounded-lg border border-border px-4 py-2.5">
      <div className="flex min-h-8 flex-wrap items-center gap-x-2.5 gap-y-1">
        <div className="flex min-w-[min(13rem,100%)] flex-1 items-center gap-2.5">
          <KindIcon icon={artifact.icon} />
          <h3 id={heading} className="min-w-0 flex-1 truncate font-semibold"><a {...menuOf(about)} href={to(id)} onClick={(event) => tapped(event, id, open)} aria-current={id === chosen || undefined} className="text-foreground no-underline hover:underline touch:-my-3.5 touch:py-3.5"><Called of={artifact} /></a></h3>
        </div>
        {!verifiedAddress(artifact) && <Address url={address} />}
        <span className="ml-auto flex shrink-0 items-center gap-2">
          {asks + held.length > 0 && <span className="shrink-0 text-sm"><Sign state="action">Needs you</Sign></span>}
          {address !== undefined && <OpenOutside address={address} about={artifact.title} />}
          <MoreAbout about={about} name={artifact.title} className="size-touch" />
          <ChevronRight className="size-4 shrink-0 text-muted-foreground touch:hidden" />
        </span>
      </div>
      {state === "gone" ? <p className="text-muted-foreground">It is gone.</p> : state === "new" ? <p className="text-muted-foreground">Not read yet.</p> : (
        <>
          {state === "unknown" && !artifact.accessDenied && <p className="text-muted-foreground">Cannot be read now. This is how it was last.{why && <> <Inert text={why} /></>}</p>}
          <StepBar of={artifact} />
          {waiting && <p className={waiting.wrong ? "text-sm text-destructive" : "text-sm"}><Inert text={waiting.says} /></p>}
          {shown.length > 0 && <p className="flex flex-wrap gap-x-4 text-sm text-muted-foreground">{shown.map((field) => <span key={field.name} className="inline-flex gap-1"><Inert text={field.title} />: <span className="text-foreground"><FieldValue field={field} /></span></span>)}</p>}
        </>
      )}
    </section>
  );
}
