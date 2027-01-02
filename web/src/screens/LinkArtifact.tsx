import { useEffect, useRef, type RefObject } from "react";
import { cn } from "cn";
import * as paths from "../api/paths.ts";
import type { Artifact, ArtifactSummary, FoundArtifact, Kind, LinkArtifact as LinkBody, Task } from "../api/types.ts";
import { Button } from "../components/button.tsx";
import { ArrowLeft, ChevronRight } from "../components/icons.tsx";
import { Input } from "../components/input.tsx";
import { plain } from "../text/inert.ts";
import { Inert, Where } from "../text/Text.tsx";
import { ofArtifact, openableAddress } from "../ui/chips.ts";
import { arrive, fades, isUnheard, onTab, onTop, writesElsewhere } from "../ui/focus.ts";
import { asFound, classifyAddress, knownForProject, linkMeaning, shortKindName } from "../ui/linkArtifact.ts";
import { Act, Field, More, Wait } from "../ui/parts.tsx";
import { href } from "../ui/route.ts";
import { useShown } from "../ui/shown.ts";
import { useChange, useDraft, useRead } from "../ui/use.ts";
import { count, list } from "../ui/words.ts";
import { actsChanged, ActsThen, leadChanged, workerChanged } from "./ActsThen.tsx";
import { KindIcon } from "./Artifact.tsx";
import { Address, OpenOutside } from "./OpenLink.tsx";

// One shared panel for linking an artifact: live local kind recognition while typing, a guided choice without
// an address, and a plain statement of what linking actually allows before the tap (answered by the Host).

interface Draft {
  text: string;
  /** What Orchard asked the artifact types about last. */
  asked?: string;
  /** Which of what they found when more than one artifact type matched. */
  chosen?: string;
  /** Guided choice step 1: chosen kind ID. */
  guidedKind?: string;
  /** Guided choice step 2: an artifact Orchard already read, chosen by ID. */
  pickedId?: string;
  /** In guided choice, keep the address field open even when known artifacts exist or arrive later. */
  typing?: boolean;
  /** What the artifact is for on this task. */
  role?: string;
}

type FocusTarget = "list" | "address" | "card" | "back" | { kind: string } | { picked: string };

const STATE_TONES = { good: "bg-done-soft text-done", bad: "bg-destructive-soft text-destructive", working: "bg-working-soft text-working" };
const nameOf = ({ kindId, theirs }: FoundArtifact) => `${kindId} ${theirs}`;

export function LinkArtifact({ task, open }: { task: Task; open: (id: string) => void }) {
  const [kept, keep] = useDraft<Draft>(`add-artifact ${task.id}`);
  const draft: Draft = kept ?? { text: "" };
  const { text, asked, guidedKind, pickedId, typing } = draft;
  const kinds = useRead(paths.read.kinds).value;
  const artifacts = useRead(paths.read.artifacts).value;
  const projects = useRead(paths.read.projects).value;
  const projectTasks = useRead(paths.read.tasks(task.projectId)).value;
  const rootRef = useRef<HTMLDivElement>(null);
  const addressRef = useRef<HTMLInputElement>(null);
  const allTypesRef = useRef<HTMLButtonElement>(null);
  const knownListRef = useRef<HTMLUListElement>(null);
  const kindsListRef = useRef<HTMLUListElement>(null);
  const cardRef = useRef<HTMLDivElement>(null);
  const moveFocus = useRef<{ target: FocusTarget; late: boolean } | undefined>(undefined);
  const wantFocus = (target: FocusTarget, late = false) => { moveFocus.current = { target, late }; };

  const attached = kinds?.attached ?? [];
  const enabled = attached.filter(({ agreedAt }) => agreedAt !== undefined);
  const project = projects?.find((one) => one.id === task.projectId);
  const projectTaskIds = projectTasks ? new Set(projectTasks.map((one) => one.id)) : undefined;
  const wanted = text.trim();
  const classified = classifyAddress(wanted, attached);
  const matched = classified.state === "matched" ? classified.kinds : [];
  const uncertain = classified.state === "uncertain" ? classified.kinds : [];
  const selectedKind = guidedKind === undefined ? undefined : attached.find((one) => one.id === guidedKind);
  const picked = pickedId === undefined ? undefined : artifacts?.find((one) => one.id === pickedId);

  const save = (next: Draft | undefined) => keep(next && (next.text || next.guidedKind !== undefined || next.pickedId !== undefined || next.asked !== undefined) ? next : undefined);

  const knownOf = (kindId: string) => (artifacts && projectTaskIds ? knownForProject(artifacts, kindId, task, project, projectTaskIds) : undefined);
  const guidedKnown = selectedKind ? knownOf(selectedKind.id) : undefined;
  const showAddressField = picked === undefined && (!selectedKind || text.length > 0 || typing === true || (selectedKind.agreedAt !== undefined && guidedKnown !== undefined && guidedKnown.available.length === 0));

  // Once a chosen type opens into the address field because nothing was known yet, keep the field open
  // so newly arriving artifacts never replace an empty focused input mid-keystroke.
  useEffect(() => {
    if (selectedKind && selectedKind.agreedAt !== undefined && !picked && !typing && text.length === 0 && guidedKnown !== undefined && guidedKnown.available.length === 0) {
      if (moveFocus.current?.target === "list") moveFocus.current = { ...moveFocus.current, target: "address" };
      save({ text: "", guidedKind: selectedKind.id, typing: true });
    }
  }, [selectedKind?.id, selectedKind?.agreedAt, picked?.id, typing, text.length, guidedKnown?.available.length]);

  // Restore keyboard focus cleanly after every step transition instead of letting unmounted controls drop focus to BODY.
  // If the target arrives late (after an async load), move focus only when the owner is still here or nowhere and nothing lies on top.
  useEffect(() => {
    const pending = moveFocus.current;
    if (!pending) return;
    const { target } = pending;
    const el: HTMLElement | null | undefined = target === "address"
      ? addressRef.current
      : target === "list"
        ? knownListRef.current?.querySelector<HTMLButtonElement>("button")
        : target === "card"
          ? cardRef.current?.querySelector<HTMLElement>("input, [data-open]") ?? cardRef.current?.querySelector<HTMLElement>("button")
          : target === "back"
            ? allTypesRef.current
            : "picked" in target
              ? knownListRef.current?.querySelector<HTMLButtonElement>(`[data-artifact="${CSS.escape(target.picked)}"]`)
                ?? knownListRef.current?.querySelector<HTMLButtonElement>("button")
                ?? addressRef.current
              : kindsListRef.current?.querySelector<HTMLButtonElement>(`[data-kind="${CSS.escape(target.kind)}"]`)
                ?? addressRef.current;
    if (!el) {
      pending.late = true;
      return;
    }
    moveFocus.current = undefined;
    if (pending.late) {
      const active = document.activeElement;
      const stillHere = active === null || active === document.body || active === document.documentElement || (rootRef.current?.contains(active) ?? false);
      if (!stillHere || onTop() || fades() || writesElsewhere() || onTab() || isUnheard(el)) return;
    } else if (onTop() || fades() || isUnheard(el)) {
      return;
    }
    arrive(el);
  });

  const detectedBadge = wanted ? (
    classified.state === "matched" && matched.length === 1 ? (
      <span data-detected={matched[0]!.id} className={cn("inline-flex shrink-0 items-center gap-1.5 rounded-md border border-border px-2 py-0.5 text-xs font-semibold", matched[0]!.agreedAt !== undefined ? "bg-accent text-foreground" : "bg-muted text-muted-foreground")}>
        <KindIcon icon={matched[0]!.icon} />
        <Inert text={shortKindName(matched[0]!)} />
      </span>
    ) : classified.state === "matched" && matched.length > 1 ? (
      <span data-detected="multiple" className="inline-flex shrink-0 items-center gap-1.5 rounded-md border border-border bg-accent px-2 py-0.5 text-xs font-semibold text-foreground">
        <KindIcon icon={matched[0]!.icon} />
        <span>{matched.length} types</span>
      </span>
    ) : classified.state === "uncertain" ? (
      <span data-detected="uncertain" className="inline-flex shrink-0 items-center gap-1 rounded-md border border-border bg-muted px-2 py-0.5 text-xs font-semibold text-muted-foreground">
        <span aria-hidden="true">?</span>{" "}
        <span>Not recognized</span>
      </span>
    ) : (
      <span data-detected="none" className="inline-flex shrink-0 items-center gap-1 rounded-md border border-border bg-muted px-2 py-0.5 text-xs font-semibold text-muted-foreground">
        <span aria-hidden="true">?</span>{" "}
        <span>No match</span>
      </span>
    )
  ) : selectedKind ? (
    <span aria-hidden="true" className="inline-flex shrink-0 items-center text-muted-foreground">
      <KindIcon icon={selectedKind.icon} />
    </span>
  ) : null;

  const selectedUnagreedShownInline = selectedKind !== undefined
    && matched.length === 1
    && matched[0]!.id === selectedKind.id
    && selectedKind.agreedAt === undefined
    && asked !== wanted;
  const showEmptyGuidedNote = selectedKind !== undefined
    && selectedKind.agreedAt !== undefined
    && !picked
    && !wanted
    && guidedKnown !== undefined
    && guidedKnown.available.length === 0;
  const showSupportedKinds = wanted.length > 0
    && kinds !== undefined
    && attached.length > 0
    && (classified.state === "none" || (classified.state === "uncertain" && asked !== wanted));

  return (
    <div ref={rootRef} className="grid w-full grid-cols-[minmax(0,1fr)] gap-4">
      {selectedKind && (
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-border pb-2.5">
          <div className="flex min-w-0 items-center gap-2">
            <KindIcon icon={selectedKind.icon} />
            <span className="font-semibold"><Inert text={shortKindName(selectedKind)} /></span>
            {selectedKind.title !== shortKindName(selectedKind) && <span className="truncate text-sm text-muted-foreground"><Inert text={selectedKind.title} /></span>}
          </div>
          <Button
            ref={allTypesRef}
            variant="ghost"
            size="sm"
            className="touch:min-h-touch"
            onClick={() => {
              wantFocus(text.length > 0 ? "address" : { kind: selectedKind.id });
              save(text.length > 0 ? { text } : undefined);
            }}
          >
            <ArrowLeft className="size-4" />All types
          </Button>
        </div>
      )}

      {selectedKind && selectedKind.agreedAt === undefined && !selectedUnagreedShownInline && (
        <p className="note">“<Inert text={selectedKind.title} />” waits for your yes before Orchard can read it. <a className="text-primary" href={href(["artifact-types", selectedKind.id])}>Open artifact types</a></p>
      )}

      {picked && (
        <div ref={cardRef} className="grid grid-cols-[minmax(0,1fr)] gap-3">
          <LinkCard
            one={asFound(picked)}
            kind={attached.find((one) => one.id === picked.kindId)}
            task={task}
            draft={draft}
            keep={save}
            open={open}
            back={() => {
              wantFocus({ picked: picked.id });
              save({ text: "", guidedKind: picked.kindId });
            }}
          />
        </div>
      )}

      {selectedKind && selectedKind.agreedAt !== undefined && !picked && !typing && text.length === 0 && (
        <GuidedKnown
          kind={selectedKind}
          known={guidedKnown}
          listRef={knownListRef}
          onPick={(one) => {
            wantFocus("card");
            save({ text: "", guidedKind: selectedKind.id, pickedId: one.id });
          }}
          onPaste={() => {
            wantFocus("address");
            save({ text: "", guidedKind: selectedKind.id, typing: true });
          }}
        />
      )}

      {showEmptyGuidedNote && (
        <EmptyKnownNote kind={selectedKind} alreadyCount={guidedKnown.alreadyOnTask.length} />
      )}

      {showAddressField && (
        <form className="grid w-full grid-cols-[minmax(0,1fr)] gap-3" onSubmit={(e) => { e.preventDefault(); if (wanted) save({ ...draft, text, asked: wanted }); }}>
          <Field label="Paste a link or a path">
            {(ids) => (
              <div className="flex min-h-touch w-full items-center gap-2 rounded-md border border-input bg-background px-2.5 transition-colors duration-100 focus-within:border-ring focus-within:outline-2 focus-within:-outline-offset-1 focus-within:outline-ring">
                {detectedBadge}
                <input
                  {...ids}
                  ref={addressRef}
                  type="text"
                  value={text}
                  autoComplete="off"
                  spellCheck={false}
                  className="min-h-touch min-w-0 flex-1 border-0 bg-transparent py-2 text-base outline-none placeholder:text-muted-foreground touch:text-field"
                  onChange={(e) => {
                    const next = e.target.value;
                    if (next) {
                      save({ text: next, ...(selectedKind && { guidedKind: selectedKind.id }), ...(typing && { typing: true }) });
                    } else {
                      save(selectedKind ? { text: "", guidedKind: selectedKind.id, ...(typing && { typing: true }) } : undefined);
                    }
                  }}
                />
              </div>
            )}
          </Field>

          {wanted && (
            <div role="status" className="grid grid-cols-[minmax(0,1fr)] gap-2 text-sm">
              {classified.state === "matched" && matched.length === 1 && matched[0]!.agreedAt !== undefined && (
                <p className="text-muted-foreground">
                  Recognized as <span className="font-medium text-foreground"><Inert text={shortKindName(matched[0]!)} /></span>
                  {matched[0]!.title !== shortKindName(matched[0]!) && <> (<Inert text={matched[0]!.title} />)</>}.
                </p>
              )}
              {classified.state === "matched" && matched.length === 1 && matched[0]!.agreedAt === undefined && asked !== wanted && (
                <p className="note">“<Inert text={matched[0]!.title} />” waits for your yes before Orchard can read it. <a className="text-primary" href={href(["artifact-types", matched[0]!.id])}>Open artifact types</a></p>
              )}
              {classified.state === "matched" && matched.length > 1 && (
                <p className="text-muted-foreground">Could fit <Inert text={list(matched.map((one) => shortKindName(one)))} />.</p>
              )}
              {classified.state === "uncertain" && asked !== wanted && (
                <p className="text-muted-foreground">Orchard does not recognize this address yet — use “Look what it is” to ask <Inert text={list(uncertain.map((one) => shortKindName(one)))} />.</p>
              )}
              {classified.state === "none" && kinds && attached.length > 0 && (
                <p className="text-muted-foreground">This address fits no artifact type here.</p>
              )}
            </div>
          )}

          <div className="flex flex-wrap items-center gap-2">
            <Button type="submit" variant="outline" className="justify-self-start" disabled={!wanted} focusableWhenDisabled>Look what it is</Button>
            {selectedKind && typing && guidedKnown && guidedKnown.available.length > 0 && (
              <Button
                type="button"
                variant="ghost"
                size="sm"
                className="touch:min-h-touch"
                onClick={() => {
                  wantFocus("list");
                  save({ text: "", guidedKind: selectedKind.id });
                }}
              >
                Choose from already read
              </Button>
            )}
          </div>
        </form>
      )}

      {asked !== undefined && asked === wanted && !picked && (
        <FoundList key={asked} asked={asked} task={task} kinds={attached} draft={draft} keep={save} open={open} />
      )}

      {showSupportedKinds && <SupportedKinds kinds={attached} />}

      {showAddressField && selectedKind && !wanted && selectedKind.finds.length > 0 && (
        <KindExamples kind={selectedKind} />
      )}

      {kinds && enabled.length === 0 && !selectedKind && (
        <p className="note">Orchard may not run any artifact type yet, so it knows nothing about links. <a className="text-primary" href={href(["artifact-types"])}>Open artifact types</a></p>
      )}

      {!wanted && !selectedKind && !picked && kinds && attached.length > 0 && (
        <section aria-label="Choose by type" className="grid grid-cols-[minmax(0,1fr)] gap-2 border-t border-border pt-3">
          <p className="text-sm font-semibold">Or choose a type</p>
          <ul ref={kindsListRef} className="grid list-none grid-cols-[minmax(0,1fr)] gap-2 @sm:grid-cols-2">
            {attached.map((kind) => {
              const short = shortKindName(kind);
              const known = kind.agreedAt !== undefined ? knownOf(kind.id) : undefined;
              const detail = kind.agreedAt === undefined
                ? "Not enabled"
                : known && known.available.length > 0
                  ? `${count(known.available.length, "known")} in this project`
                  : kind.title !== short
                    ? kind.title
                    : "Paste an address";
              return (
                <li key={kind.id}>
                  <button
                    type="button"
                    data-kind={kind.id}
                    className="flex min-h-touch w-full cursor-pointer items-center gap-2.5 rounded-lg border border-border bg-background px-3 py-2.5 text-left hover:bg-hover"
                    onClick={() => {
                      const nextKnown = kind.agreedAt !== undefined ? knownOf(kind.id) : undefined;
                      const empty = kind.agreedAt !== undefined && nextKnown !== undefined && nextKnown.available.length === 0;
                      wantFocus(kind.agreedAt === undefined ? "back" : empty ? "address" : "list", kind.agreedAt !== undefined && nextKnown === undefined);
                      save({ text: "", guidedKind: kind.id, ...(empty && { typing: true }) });
                    }}
                  >
                    <KindIcon icon={kind.icon} />
                    <span className="grid min-w-0 flex-1 gap-0.5">
                      <span className="truncate font-semibold text-foreground"><Inert text={short} /></span>
                      <span className="truncate text-xs text-muted-foreground"><Inert text={detail} /></span>
                    </span>
                    <ChevronRight className="size-4 shrink-0 text-muted-foreground" />
                  </button>
                </li>
              );
            })}
          </ul>
        </section>
      )}
    </div>
  );
}

function SupportedKinds({ kinds }: { kinds: Kind[] }) {
  return (
    <ul aria-label="Supported artifact types" className="grid list-none divide-y divide-border rounded-lg border border-border bg-background text-sm">
      {kinds.map((kind) => {
        const short = shortKindName(kind);
        return (
          <li key={kind.id} className="grid gap-1 px-3 py-2">
            <div className="flex flex-wrap items-center gap-2">
              <KindIcon icon={kind.icon} />
              <span className="font-semibold text-foreground"><Inert text={short} /></span>
              {kind.title !== short && <span className="text-xs text-muted-foreground"><Inert text={kind.title} /></span>}
              {kind.agreedAt === undefined && <span className="rounded-sm bg-muted px-1.5 py-0.5 text-xs text-muted-foreground">Not enabled</span>}
            </div>
            <ul className="grid list-none gap-1 pl-6">
              {kind.finds.map((find, i) => (
                <li key={i} className="grid gap-0.5">
                  <code className="text-xs wrap-anywhere text-foreground"><Inert text={find.example} /></code>
                  <span className="text-xs text-muted-foreground"><Inert text={find.says} /></span>
                </li>
              ))}
            </ul>
          </li>
        );
      })}
    </ul>
  );
}

function KindExamples({ kind }: { kind: Kind }) {
  return (
    <div className="grid gap-1 rounded-lg border border-border bg-hover px-3 py-2 text-xs">
      <p className="font-semibold text-foreground">What its address looks like</p>
      <ul className="grid list-none gap-1">
        {kind.finds.map((find, i) => (
          <li key={i} className="grid gap-0.5">
            <code className="wrap-anywhere text-foreground"><Inert text={find.example} /></code>
            <span className="text-muted-foreground"><Inert text={find.says} /></span>
          </li>
        ))}
      </ul>
    </div>
  );
}

function EmptyKnownNote({ kind, alreadyCount }: { kind: Kind; alreadyCount: number }) {
  const short = shortKindName(kind).toLowerCase();
  return (
    <p className="text-sm text-muted-foreground" role="status">
      {alreadyCount > 0
        ? <>Every <Inert text={short} /> Orchard read for this project is already on this task. Paste another address below.</>
        : <>Orchard has not read any <Inert text={short} /> for this project yet. Paste its address below.</>}
    </p>
  );
}

function GuidedKnown({ kind, known, listRef, onPick, onPaste }: {
  kind: Kind;
  known: { available: ArtifactSummary[]; alreadyOnTask: ArtifactSummary[] } | undefined;
  listRef: RefObject<HTMLUListElement | null>;
  onPick: (one: ArtifactSummary) => void;
  onPaste: () => void;
}) {
  if (!known) return <p className="text-sm text-muted-foreground" role="status" aria-busy="true">Loading what Orchard already read…</p>;
  const { available, alreadyOnTask } = known;
  if (available.length === 0) return null;
  return (
    <div className="grid grid-cols-[minmax(0,1fr)] gap-3">
      <p className="text-sm font-semibold">Already read in this project</p>
      <ul ref={listRef} aria-label={`Known ${plain(shortKindName(kind))} in this project`} className="grid list-none divide-y divide-border overflow-hidden rounded-lg border border-border bg-background">
        {available.map((one) => {
          const words = ofArtifact(one);
          const idPart = words.name !== words.thing ? words.name : undefined;
          const sub = one.place ?? one.link?.replace(/^https:\/\//, "");
          return (
            <li key={one.id}>
              <button
                type="button"
                data-artifact={one.id}
                className="flex min-h-touch w-full cursor-pointer items-center gap-2.5 px-3 py-2.5 text-left hover:bg-hover"
                onClick={() => onPick(one)}
              >
                <KindIcon icon={one.icon ?? kind.icon} />
                <span className="grid min-w-0 flex-1 gap-0.5">
                  <span className="flex flex-wrap items-center gap-x-1.5 gap-y-0.5">
                    {idPart !== undefined && <span className="text-sm font-semibold text-foreground"><Inert text={idPart} /></span>}
                    {words.state && (
                      <span data-state="" className={cn("inline-block rounded-full px-1.5 py-px text-xs font-semibold", words.state.tone ? STATE_TONES[words.state.tone] : "bg-muted text-muted-foreground")}>
                        <Inert text={words.state.word} />
                      </span>
                    )}
                    <span className="min-w-0 font-medium wrap-anywhere text-foreground"><Inert text={words.title ?? one.title} /></span>
                  </span>
                  {sub && !one.title.includes(sub) && <span className="truncate text-xs text-muted-foreground"><Inert text={sub} /></span>}
                </span>
                <ChevronRight className="size-4 shrink-0 text-muted-foreground" />
              </button>
            </li>
          );
        })}
      </ul>
      {alreadyOnTask.length > 0 && <p className="text-xs text-muted-foreground">{count(alreadyOnTask.length, "other")} already on this task.</p>}
      <Button type="button" variant="outline" size="sm" className="justify-self-start touch:min-h-touch" onClick={onPaste}>
        Paste another address
      </Button>
    </div>
  );
}

function FoundList({ asked, task, kinds, draft, keep, open }: {
  asked: string; task: Task; kinds: Kind[]; draft: Draft; keep: (next: Draft | undefined) => void; open: (id: string) => void;
}) {
  const found = useRead(paths.read.find(asked));
  return (
    <div className="grid w-full grid-cols-[minmax(0,1fr)] gap-3" role="status">
      <Wait of={found} what="what the artifact types say about it">
        {({ found: all, problems, hints }) => {
          const one = all.find((each) => nameOf(each) === draft.chosen) ?? (all.length === 1 ? all[0] : undefined);
          return (
            <>
              {all.length === 0 && problems.map((why) => <p key={why} className="note"><Inert text={why} /></p>)}
              {all.length === 0 && problems.length === 0 && <p className="text-sm">No artifact type knows this. <a className="text-primary" href={href(["artifact-types"])}>See what each type takes</a></p>}
              {all.length === 0 && hints.map((why) => <p key={why} className="note"><Inert text={why} /></p>)}
              {all.length > 1 && (
                <fieldset className="grid gap-1.5">
                  <legend className="mb-1 font-semibold">More than one type knows it. Which one is it?</legend>
                  {all.map((each) => (
                    <label key={nameOf(each)} className="flex min-h-8 items-center gap-2 touch:min-h-touch">
                      <input type="radio" name={`which ${task.id}`} checked={each === one} onChange={() => { const { role: _, ...rest } = draft; keep({ ...rest, chosen: nameOf(each) }); }} />
                      <span><Inert text={each.title} /> <span className="text-muted-foreground"><Inert text={kinds.find(({ id }) => id === each.kindId)?.title ?? each.kindId} /></span></span>
                    </label>
                  ))}
                </fieldset>
              )}
              {one && <LinkCard one={one} kind={kinds.find(({ id }) => id === one.kindId)} task={task} draft={draft} keep={keep} open={open} />}
              {all.length > 0 && problems.length > 0 && <More title="Not every type could say whether it knows this">{() => problems.map((why) => <p key={why}><Inert text={why} /></p>)}</More>}
            </>
          );
        }}
      </Wait>
    </div>
  );
}

function LinkCard({ one, kind, task, draft, keep, open, back }: {
  one: FoundArtifact; kind: Kind | undefined; task: Task; draft: Draft; keep: (next: Draft | undefined) => void; open: (id: string) => void; back?: () => void;
}) {
  const title = kind?.title ?? one.kindId;
  const role = draft.role ?? `The ${title.toLowerCase()} of this task`;
  const there = task.artifacts.some(({ artifact }) => artifact.id === one.artifactId);
  const address = openableAddress(one.link);
  return (
    <div className="grid grid-cols-[minmax(0,1fr)] gap-3 rounded-lg border border-border bg-background px-3.5 py-3">
      <div className="flex items-start gap-3">
        <span className="mt-0.5 inline-flex shrink-0"><KindIcon icon={kind?.icon} /></span>
        <div className="min-w-0 flex-1">
          <p className="font-semibold wrap-anywhere"><Inert text={one.title} /></p>
          <p className="text-sm text-muted-foreground"><Inert text={title} />, {address ? <Address url={address} /> : <Where text={one.link ?? one.theirs} />}</p>
        </div>
        <span className="flex shrink-0 items-center gap-1">
          {address !== undefined && <OpenOutside address={address} about={one.title} />}
          {back && <Button type="button" variant="ghost" size="sm" className="shrink-0 touch:min-h-touch" onClick={back}>Change</Button>}
        </span>
      </div>
      {there ? <Button data-open="" variant="outline" className="justify-self-start" onClick={() => open(one.artifactId!)}>It is on this task. Open it</Button> : (
        <>
          <Field label="What it is here" hint="An agent reads this too.">{(ids) => <Input {...ids} value={role} onChange={(e) => keep({ ...draft, role: e.target.value })} />}</Field>
          <AddIt one={one} kind={kind} task={task} role={role} open={open} />
        </>
      )}
    </div>
  );
}

/** States what linking actually allows before the tap, and carries the rules that were on screen. */
function AddIt({ one, kind, task, role, open }: { one: FoundArtifact; kind: Kind | undefined; task: Task; role: string; open: (id: string) => void }) {
  const change = useChange();
  const { value, refusal } = useRead(paths.read.would(task.id, one));
  const shown = useShown(
    value && {
      kindId: one.kindId,
      theirs: one.theirs,
      ...(one.place !== undefined && { place: one.place }),
      byItself: value.byItself,
      lead: value.lead,
      worker: value.worker,
      endsYes: !!value.endsYes,
    },
    {
      kindId: "its artifact type",
      theirs: "what was found",
      place: "where it is",
      byItself: actsChanged,
      lead: leadChanged,
      worker: workerChanged,
      endsYes: "what happens to your approval",
    },
  );
  const meaning = value ? linkMeaning({ kind, would: value }) : undefined;
  return (
    <>
      {!value && refusal && <p className="note"><Inert text={refusal.message} /></p>}
      {!value && !refusal && (
        <section className="grid gap-1 rounded-md border border-border bg-hover px-3 py-2 text-sm" aria-label="What linking allows">
          <p className="text-muted-foreground" role="status" aria-busy="true">Checking what your rules allow…</p>
        </section>
      )}
      {value && meaning && (
        <section className="grid gap-1 rounded-md border border-border bg-hover px-3 py-2 text-sm" aria-label="What linking allows">
          <p className="text-foreground"><Inert text={meaning.summary} /></p>
          {meaning.agentNotes.map((note) => <p key={note} className="font-medium text-foreground"><Inert text={note} /></p>)}
          <ActsThen of={value.byItself} />
        </section>
      )}
      <Act change={change} shown={shown} look="go" off={!role.trim() && "Say what it is here."} late="Orchard reads it for the first time…" onAct={(was) => void change.send<Artifact, LinkBody>(paths.artifacts, { ...was, taskId: task.id, role: role.trim(), wants: [] }, {
        say: `“${plain(one.title)}” is on this task`, sent: `add-artifact ${task.id}`, next: ({ id }) => open(id),
      })}>Add it to this task</Act>
    </>
  );
}
