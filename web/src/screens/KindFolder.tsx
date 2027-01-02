import { useId, useState } from "react";
import * as paths from "../api/paths.ts";
import type { BringKind, Kind, KindUse, Kinds, TakeOutKind } from "../api/types.ts";
import { Input } from "../components/input.tsx";
import { Inert } from "../text/Text.tsx";
import { Act, Field } from "../ui/parts.tsx";
import { go, href } from "../ui/route.ts";
import { useNothingShown, useShown } from "../ui/shown.ts";
import { useChange, useDraft } from "../ui/use.ts";

// How the folder of an artifact type comes in, and goes out again. Orchard keeps a copy of its own, so what somebody writes in
// that folder later changes nothing here before the owner copies it again and agrees again.

/** What came of a copy, and at which artifact type to look. The same folder can hold what is here already. */
function cameOf({ attached }: Kinds, folder: string): [says: string, id: string | undefined] {
  const newer = attached.find((one) => one.newer?.copiedFrom === folder);
  if (newer) return [`Copied. “${newer.title}” ${newer.newer!.version} waits for your yes. Until then the one you agreed to goes on.`, newer.id];
  const its = attached.filter((one) => one.copiedFrom === folder);
  const waits = its.find((one) => one.agreedAt === undefined);
  if (waits) return [`Copied. “${waits.title}” waits for your yes.`, waits.id];
  return ["Nothing is different. You agreed to exactly these files.", its[0]?.id];
}

function useCopy(folder: string, sent?: string) {
  const change = useChange();
  const [came, setCame] = useState<string>();
  const copy = () => {
    setCame(undefined);
    void change.send<Kinds, BringKind>(paths.kinds, { folder }, {
      say: (kinds) => cameOf(kinds, folder)[0], shows: paths.read.kinds, ...(sent !== undefined && { sent }),
      done: (kinds) => setCame(cameOf(kinds, folder)[0]), focus: (kinds) => [`kind-${cameOf(kinds, folder)[1] ?? ""}`, "title"],
    });
  };
  return { change, copy, came: came !== undefined && <p className="text-muted-foreground"><Inert text={came} /></p> };
}

const DRAFT = "kind-folder";

export function BringIn() {
  const [text = "", set] = useDraft<string>(DRAFT);
  const folder = text.trim();
  const { change, copy, came } = useCopy(folder, DRAFT);
  const shown = useNothingShown();
  const off = !folder ? "Enter the folder of the artifact type." : !folder.startsWith("/") ? "Enter the full path of the folder, starting with “/”." : undefined;
  return (
    <>
      <Field label="Folder of the artifact type" hint="The full path on the computer where Orchard runs. Orchard copies it and runs nothing of it before your yes. If you have this artifact type already, that is an update.">
        {(ids) => <Input {...ids} className="font-mono" value={text} placeholder="/Users/you/code/my-artifact-type" spellCheck={false} autoCapitalize="off" onChange={(e) => set(e.target.value || undefined)} />}
      </Field>
      <Act look="go" change={change} shown={shown} off={off} onAct={copy} sending="Copying…">Copy this folder</Act>
      {came}
    </>
  );
}

/** For whoever works on an artifact type: the same folder once more, with one tap. */
export function CopyAgain({ from }: { from: string }) {
  const { change, copy, came } = useCopy(from);
  const shown = useShown({ from }, { from: "the folder" });
  return (
    <>
      <Act change={change} shown={shown} onAct={copy} sending="Copying…">Look for an update there</Act>
      {came}
    </>
  );
}

const ids = (uses: KindUse[]) => uses.map(({ id }) => id);

export function TakeOut({ kind: { id, title, shown: files, uses } }: { kind: Kind }) {
  const change = useChange();
  const name = useId();
  const shown = useShown({ files, uses: ids(uses) }, { files: "its files", uses: "what uses it" });
  return (
    <>
      {uses.length > 0 && (
        <>
          <p id={name} className="font-semibold">You still use it here:</p>
          <ul aria-labelledby={name} className="grid list-disc gap-1 pl-5">
            {uses.map((one) => <li key={one.id}>{one.artifactId === undefined ? <>Your rule: <Inert text={one.says} /></> : <a className="link" href={href(["artifacts", one.artifactId])}><Inert text={one.says} /></a>}</li>)}
          </ul>
          <p>Artifacts stay as Orchard read them last, and rules do nothing. Bring the artifact type in again and agree to it, and they go on.</p>
        </>
      )}
      <p>Orchard deletes its copy and never touches your folder. Your yes to it ends.</p>
      <Act look="stop" change={change} shown={shown} onAct={(was) => void change.send<Kinds, TakeOutKind>(`${paths.kind(id)}/take-out`, { shown: was.files, uses: was.uses }, { say: `“${title}” is not in Orchard any more`, shows: paths.read.kinds, next: () => go(href(["artifact-types"])) })}>Take it out</Act>
    </>
  );
}

/** Only the copy that waits goes away. */
export function LeaveNewer({ id, title, newer }: { id: string; title: string; newer: Kind }) {
  const change = useChange();
  const shown = useShown({ files: newer.shown }, { files: "its files" });
  return <Act change={change} shown={shown} onAct={(was) => void change.send<Kinds, TakeOutKind>(`${paths.kind(id)}/take-out`, { shown: was.files, uses: [] }, { say: `“${title}” stays as it is`, shows: paths.read.kinds, focus: "title" })}>Keep the one I have</Act>;
}
