import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { cn } from "cn";
import * as paths from "../api/paths.ts";
import type { AgreeToKind, FieldType, Kind, KindAction, Kinds, TakeBackKind, WhoMay } from "../api/types.ts";
import { Button } from "../components/button.tsx";
import { cardVariants } from "../components/card.tsx";
import { Tick } from "../components/choice.tsx";
import { ChevronRight } from "../components/icons.tsx";
import { Input } from "../components/input.tsx";
import { Textarea } from "../components/textarea.tsx";
import { Sign } from "../frame/Glyph.tsx";
import { PanelLink, PanelTitle } from "../frame/SidePanel.tsx";
import { plain } from "../text/inert.ts";
import { Inert } from "../text/Text.tsx";
import { actionOverride, actionPlaces, alsoOrders, canEdit, editedAction, extraOverrideActions, fieldOverride, fieldTypeWord, hiddenDefaultActions, limitsFrom, overridePlaces, valueSaid, ruleSaid, whoIn, whoLabel, widerAction, withActionOverride, withFieldReset, withoutActionOverrides, type ActionEdit } from "../ui/kinds.ts";
import { Act, Facts, Field, Missing, More, Title, Wait, When } from "../ui/parts.tsx";
import { closeThis, href } from "../ui/route.ts";
import { useShown } from "../ui/shown.ts";
import { useChange, useDraft, useRead } from "../ui/use.ts";
import { count, list } from "../ui/words.ts";
import { KindIcon, Trust } from "./Artifact.tsx";
import { OneOf } from "./Choices.tsx";
import { Different, DifferentNow, LooksThenYes, LookThenYes } from "./Different.tsx";
import { BringIn, CopyAgain, LeaveNewer, TakeOut } from "./KindFolder.tsx";

// Sorts of artifacts, each from one folder with a program. Its program runs with the owner's rights, so the owner reads
// what it is and says yes to exactly these files.

/** Address parameter for opening one action of a type in the right panel. */
export const actionPanelId = (kindId: string, actionName: string) => `action.${encodeURIComponent(kindId)}:${encodeURIComponent(actionName)}`;

/** Parses the parameter after `action.` back into kind ID and action name. */
export function parseActionPanel(of: string): { kindId: string; actionName: string } | undefined {
  const split = of.indexOf(":");
  if (split <= 0 || split === of.length - 1) return undefined;
  try {
    return { kindId: decodeURIComponent(of.slice(0, split)), actionName: decodeURIComponent(of.slice(split + 1)) };
  } catch {
    return undefined;
  }
}

/** What waits for the owner comes first. */
const rank = ({ agreedAt, yesAt, changed, newer }: Kind) => (agreedAt === undefined ? (yesAt !== undefined || changed.length ? 0 : 1) : newer ? 1 : 2);

const Mono = ({ text }: { text: string }) => <span className="font-mono text-sm wrap-anywhere"><Inert text={text} /></span>;

const ChangedMark = ({ label = "Changed" }: { label?: string }) => (
  <span className="inline-flex shrink-0 items-center rounded-sm bg-accent px-1.5 py-0.5 text-xs font-semibold text-primary">{label}</span>
);

const PANEL = "It brings a panel of its own. The panel can decide nothing here. In Safari a panel that is made for it could pass on what it shows.";

/** Inside Settings: calm list of every artifact type. */
export function KindsSection() {
  return (
    <div className="grid grid-cols-[minmax(0,1fr)] content-start gap-5">
      <Wait of={useRead(paths.read.kinds)} what="artifact types">
        {({ refused, missing, attached, folder }) => (
          <>
            {attached.map(({ id, rename }) => rename && <p className="note" key={id}><Inert text={id} /> · <Inert text={rename} /></p>)}
            {refused.map((one) => (
              <section key={one.folder} aria-label="A folder that is left out" className="grid gap-1 rounded-lg bg-destructive-soft px-3.5 py-3 text-sm">
                <p className="font-semibold text-destructive">Left out: <Mono text={one.folder} /></p>
                <p><Inert text={one.why} /></p>
              </section>
            ))}
            {missing.length > 0 && (
              <p className="note"><b>Not here any more: <Inert text={list(missing)} />.</b> Its artifacts stay as Orchard read them last. Bring its folder in again to read them again.</p>
            )}
            {attached.length === 0 ? <p className="text-sm text-muted-foreground">No artifact types yet.</p> : (
              <ul className="list-none divide-y divide-border overflow-hidden rounded-lg border border-border bg-background">
                {[...attached].sort((a, b) => rank(a) - rank(b)).map((one) => <KindRow key={one.id} kind={one} />)}
              </ul>
            )}
            <More title="Add a type">{() => (
              <div className="grid w-full grid-cols-[minmax(0,1fr)] gap-3">
                <BringIn />
                <p className="text-sm text-muted-foreground">A folder in <Mono text={folder} /> is found too. That one is no copy, so each change of its files stops it until you agree again.</p>
              </div>
            )}</More>
          </>
        )}
      </Wait>
    </div>
  );
}

function KindRow({ kind }: { kind: Kind }) {
  const { id, title, icon, agreedAt, changed, newer, override, actions, description } = kind;
  const needs = (agreedAt === undefined && changed.length > 0) || Boolean(newer);
  const rests = (override?.rests.length ?? 0) > 0;
  const diffCount = override?.changes.length ?? 0;
  const subtitle = rests
    ? "Some of your changes don’t fit any more"
    : diffCount > 0
      ? count(diffCount, "change") + " from Orchard’s version"
      : actions.length > 0
        ? actions.slice(0, 3).map((a) => a.title).join(", ")
        : description;
  return (
    <li>
      <a href={href(["artifact-types", id])} className="flex min-h-touch items-center gap-3 px-4 py-3 text-foreground no-underline hover:bg-hover">
        <KindIcon icon={icon} />
        <span className="grid min-w-0 flex-1 gap-0.5">
          <span className="flex flex-wrap items-center gap-2">
            <span className="font-semibold"><Inert text={title} /></span>
            {needs ? <span className="text-xs"><Sign state="action">{newer ? "Update waiting" : "Needs your yes"}</Sign></span>
              : agreedAt === undefined ? <span className="rounded-sm bg-muted px-1.5 py-0.5 text-xs text-muted-foreground">Not enabled</span>
              : rests ? <span className="rounded-sm bg-destructive-soft px-1.5 py-0.5 text-xs font-semibold text-destructive">Needs attention</span>
              : diffCount > 0 && <ChangedMark />}
          </span>
          <span className={cn("line-clamp-1 text-xs", rests ? "text-destructive" : "text-muted-foreground")}><Inert text={subtitle} /></span>
        </span>
        <ChevronRight className="size-4 shrink-0 text-muted-foreground" />
      </a>
    </li>
  );
}

/** One artifact type on its own calm page, readable without ever seeing JSON. */
export function KindPage({ id }: { id: string }) {
  const loaded = useRead(paths.read.kinds);
  return (
    <Wait of={loaded} what="the artifact type">
      {({ attached }) => {
        const kind = attached.find((one) => one.id === id);
        if (!kind) return <Missing title="This artifact type does not exist" />;
        return <KindDetail key={kind.id} kind={kind} />;
      }}
    </Wait>
  );
}

/** The text is made of what counts when it is shown, so it takes back nothing that was changed meanwhile. */
type Reset = (label: string, text: (kind: Kind) => string | undefined) => void;

function KindDetail({ kind }: { kind: Kind }) {
  const { id, title, version, icon, description, agreedAt, yesAt, changed, why, own, people, everyone, copiedFrom, newer, override, settings } = kind;
  const again = agreedAt === undefined && changed.length > 0;
  const [reverting, setReverting] = useState<{ label: string; text: (kind: Kind) => string | undefined }>();
  // The tap was further down on the page.
  const reset = useRef<HTMLElement>(null);
  useEffect(() => { reset.current?.focus(); }, [reverting]);
  const hidden = hiddenDefaultActions(kind);
  const extras = extraOverrideActions(kind);
  const hasActions = kind.actions.length > 0 || hidden.length > 0 || extras.length > 0;
  return (
    <div className="mx-auto grid w-full max-w-[calc(var(--col-reading)+2*var(--gutter))] grid-cols-[minmax(0,1fr)] content-start gap-7 px-(--gutter) pt-4 pb-16 font-sans text-base sm:pt-7">
      {/* Header: name, version, and what this artifact type is for. */}
      <header className="grid gap-2">
        <div className="flex items-start gap-3">
          <span className="mt-1"><KindIcon icon={icon} large /></span>
          <div className="grid min-w-0 flex-1 gap-0.5">
            <div className="flex flex-wrap items-baseline gap-x-2.5 gap-y-1">
              <Title name={title} className="font-sans text-xl font-bold tracking-tight"><Inert text={title} /></Title>
              <span className="text-sm text-muted-foreground"><Inert text={version} />{own && " · Comes with Orchard"}</span>
            </div>
            <p className="text-muted-foreground"><Inert text={description} /></p>
          </div>
        </div>
      </header>

      {kind.rename && <p className="note"><Inert text={kind.rename} /></p>}
      {newer?.rename && <p className="note"><Inert text={newer.rename} /></p>}
      {/* Safety gate: a new or changed type waits for the owner's yes before its program runs. */}
      {agreedAt === undefined && (
        <article className={cardVariants({ tone: again ? "needs" : "calm" })} aria-labelledby={`kind-${id}`}>
          <h2 id={`kind-${id}`} tabIndex={-1} className="text-base font-semibold">
            {again ? "Its files changed — waiting for your yes" : "Not enabled yet"}
          </h2>
          {again && (
            <div className="grid gap-1 text-sm">
              <p>Its files are not what you agreed to:</p>
              <ul className="grid list-disc gap-1 pl-5">{changed.map((one) => <li key={one}><Mono text={one} /></li>)}</ul>
              <p>Its program does not run until you agree again. Your rules for its actions rest until you save each of them again.</p>
            </div>
          )}
          <What kind={kind} />
          <p className="text-sm font-semibold">Its program runs with your rights on this computer, also when it only looks. Orchard cannot see what it really does.</p>
          {kind.hasPanel && <p className="text-sm text-muted-foreground">{PANEL}</p>}
          {override && <DifferentNow of={override} />}
          <Agree key={yesAt} kind={kind} />
        </article>
      )}

      {newer && <Newer id={id} newer={newer} />}
      {why !== undefined && <p className="note"><Inert text={why} /></p>}

      {override && override.rests.length > 0 && (
        <div className="note bad grid gap-1.5" role="alert">
          <p><b>Something you changed does not fit any more, so it does nothing.</b></p>
          <ul className="grid list-disc gap-1 pl-5 text-sm">{override.rests.map(({ at, why: reason }) => <li key={`${at} ${reason}`}><Inert text={`${at}: ${reason}.`} /></li>)}</ul>
        </div>
      )}

      {override && override.unusedPlaces.length > 0 && (
        <p className="note">Nothing in Orchard is from <Inert text={list(override.unusedPlaces)} />. Check how you wrote it if something should be.</p>
      )}

      {/* One-tap reset preview card when the owner clicks "Back to original" on an action, field, or the whole type. */}
      {reverting && (
        <section key={reverting.label} ref={reset} tabIndex={-1} aria-label="Reset to Orchard’s version" className="grid gap-3 rounded-lg border border-border bg-muted p-4">
          <div className="flex items-start justify-between gap-3">
            <p className="font-semibold"><Inert text={reverting.label} /></p>
            <Button variant="ghost" size="sm" onClick={() => setReverting(undefined)}>Cancel</Button>
          </div>
          <LookThenYes kind={kind} text={reverting.text(kind)} sent={`reset ${id}`} say={`“${title}” updated`} done={() => setReverting(undefined)}>
            Confirm reset
          </LookThenYes>
        </section>
      )}

      {/* Section 1: Actions with who may do each, changed marks, and one tap to edit or reset. */}
      <section aria-labelledby="what-can-be-done" className="grid gap-3">
        <div className="flex flex-wrap items-baseline justify-between gap-2">
          <h2 id="what-can-be-done" className="text-lg font-semibold">What can be done</h2>
          {kind.place && <span className="text-xs text-muted-foreground">Tap an action to customize it everywhere or per <Inert text={kind.place.title.toLowerCase()} /></span>}
        </div>
        {!hasActions ? <p className="text-sm text-muted-foreground">Only reads — no actions.</p> : (
          <div className="overflow-hidden rounded-lg border border-border bg-background">
            <div className="hidden grid-cols-[minmax(0,1.05fr)_minmax(0,1.5fr)_11.5rem] gap-4 border-b border-border bg-hover px-4 py-2 text-xs font-medium text-muted-foreground sm:grid">
              <span>Action</span>
              <span>What it does</span>
              <span className="text-right">Who may</span>
            </div>
            <ul className="list-none divide-y divide-border">
              {kind.actions.map((action) => (
                <ActionRow key={action.name} kind={kind} action={action} onReset={(label, text) => setReverting({ label, text })} />
              ))}
              {hidden.map((name) => (
                <HiddenActionRow key={name} name={name} onReset={(label, text) => setReverting({ label, text })} />
              ))}
              {extras.map((name) => (
                <ExtraActionRow key={name} kind={kind} name={name} onReset={(label, text) => setReverting({ label, text })} />
              ))}
            </ul>
          </div>
        )}
      </section>

      {/* Section 2: Where it differs from Orchard's version, with one tap back to the original. */}
      {override && override.changes.length > 0 && (
        <section aria-labelledby="different-from-orchard" className="grid gap-3 rounded-lg border border-border bg-background p-4">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex flex-wrap items-center gap-2">
              <h2 id="different-from-orchard" className="text-base font-semibold">Different from Orchard’s version</h2>
              <ChangedMark label={count(override.changes.length, "change")} />
            </div>
            <Button variant="outline" size="sm" onClick={() => setReverting({ label: `Reset all changes on “${title}” back to Orchard’s version?`, text: () => undefined })}>
              Back to original
            </Button>
          </div>
          <ul className="grid list-disc gap-1 pl-5 text-sm">
            {override.changes.map((one) => <li key={one} className="wrap-anywhere"><Inert text={one} /></li>)}
          </ul>
          <p className="text-xs text-muted-foreground">Changed <When at={override.at} /></p>
        </section>
      )}

      {/* Section 3: Its facts in a quiet table. */}
      {kind.fields.length > 0 && <KindFacts kind={kind} onReset={(label, text) => setReverting({ label, text })} />}

      {/* Section 4: Kind settings, if any. */}
      {settings.length > 0 && (
        <section aria-labelledby="kind-settings" className="grid gap-3">
          <h2 id="kind-settings" className="text-lg font-semibold">Settings</h2>
          <dl className="divide-y divide-border overflow-hidden rounded-lg border border-border bg-background text-sm">
            {settings.map(({ name, title: label, value, from }) => (
              <div key={name} className="grid grid-cols-[minmax(0,1fr)] gap-x-4 gap-y-0.5 px-4 py-2.5 sm:grid-cols-[14rem_minmax(0,1fr)]">
                <dt className="flex items-center gap-2 text-muted-foreground">
                  <span><Inert text={label} /></span>
                  {from !== undefined && <ChangedMark />}
                </dt>
                <dd className="min-w-0 font-medium text-foreground"><Inert text={valueSaid(undefined, value)} /></dd>
              </div>
            ))}
          </dl>
        </section>
      )}

      {/* Everything else folded: JSON file, technical details, trusted people, and destructive controls. */}
      <div className="grid grid-cols-[minmax(0,1fr)] divide-y divide-border rounded-lg border border-border bg-background px-4">
        <div className="py-1.5">
          <More title={<>Show the file{override && <span className="font-normal text-muted-foreground"> ({count(override.changes.length, "change")})</span>}</>}>
            {() => <Different kind={kind} />}
          </More>
        </div>

        <div className="py-1.5">
          <More title="Details">{() => (
            <div className="grid w-full grid-cols-[minmax(0,1fr)] gap-4">
              {agreedAt !== undefined && <p className="text-sm text-muted-foreground">Enabled <When at={agreedAt} />. If one of its files changes, Orchard stops running it and asks you again.</p>}
              <What kind={kind} />
              {kind.hasPanel && <p className="text-sm text-muted-foreground">{PANEL}</p>}
              {(people.length > 0 || everyone) && (
                <div className="grid gap-2 border-t border-border pt-3">
                  <p className="text-sm font-semibold">Whose words go to agents without asking</p>
                  {everyone && <Trust kindId={id} person={undefined} name="everybody" chosen />}
                  {people.map((one) => <Trust key={one.id} kindId={id} person={one.id} name={one.name} chosen />)}
                </div>
              )}
              {copiedFrom !== undefined && (
                <div className="grid gap-2 border-t border-border pt-3">
                  <p className="text-sm text-muted-foreground">Copied from <Mono text={copiedFrom} /></p>
                  <CopyAgain from={copiedFrom} />
                </div>
              )}
              {agreedAt !== undefined && (
                <div className="border-t border-border pt-2">
                  <More title="Take back your yes">{() => <Back kind={kind} at={yesAt ?? agreedAt} />}</More>
                </div>
              )}
              {copiedFrom !== undefined && (
                <div className="border-t border-border pt-2">
                  <More title="Take it out of Orchard">{() => <TakeOut kind={kind} />}</More>
                </div>
              )}
            </div>
          )}</More>
        </div>
      </div>
    </div>
  );
}

function ActionRow({ kind, action, onReset }: { kind: Kind; action: KindAction; onReset: Reset }) {
  const def = actionOverride(kind, action.name);
  const places = actionPlaces(kind, action.name);
  const changed = Object.keys(action.from).length > 0 || def !== undefined || places.length > 0;
  const defaultWho = whoIn(kind, action.name)?.who;
  const whoText = whoLabel[defaultWho ?? "owner"];
  const titleOf = (name: string) => kind.actions.find((one) => one.name === name)?.title ?? name;
  const runsBase = def?.does && def.does !== action.name ? titleOf(def.does) : undefined;
  const placeSummaries = places.map((place) => {
    const over = actionOverride(kind, action.name, place);
    if (!over) return null;
    const parts: string[] = [];
    if (over.hide) parts.push("hidden");
    if (over.does) parts.push(`does “${titleOf(over.does)}”`);
    if (over.title) parts.push(`called “${over.title}”`);
    if (over.with) for (const [k, v] of Object.entries(over.with)) parts.push(`${action.input.find((one) => one.name === k)?.title ?? k}: ${valueSaid(undefined, v)}`);
    if (over.who) parts.push(whoLabel[over.who.may]);
    return { place, summary: parts.join(", ") || "changed" };
  }).filter((one): one is { place: string; summary: string } => one !== null);

  return (
    <li className="grid grid-cols-[minmax(0,1fr)] items-start gap-x-4 gap-y-2 px-4 py-3 sm:grid-cols-[minmax(0,1.05fr)_minmax(0,1.5fr)_11.5rem]">
      <div className="grid min-w-0 gap-1">
        <div className="flex flex-wrap items-center gap-2">
          <PanelLink panel={actionPanelId(kind.id, action.name)} className="inline-flex min-h-6 items-center font-semibold text-foreground no-underline hover:underline touch:min-h-touch">
            <Inert text={action.title} />
          </PanelLink>
          {changed && <ChangedMark />}
        </div>
        {action.standsInFor && (
          <p className="text-xs text-muted-foreground">
            <s className="text-muted-foreground"><Inert text={action.standsInFor} /></s> → <span className="font-medium text-foreground"><Inert text={action.title} /></span>
          </p>
        )}
      </div>
      <div className="grid min-w-0 gap-1 text-sm text-muted-foreground">
        <p><Inert text={action.says} /></p>
        {runsBase && <p className="text-xs text-muted-foreground">Uses <span className="font-medium text-foreground"><Inert text={runsBase} /></span></p>}
        {action.fixed.length > 0 && (
          <p className="text-xs text-foreground">
            {action.fixed.map(({ name, title, value, valueTitle }, i) => (
              <span key={name}>{i > 0 && " · "}<span className="text-muted-foreground"><Inert text={title} />: </span><code className="rounded-sm bg-muted px-1 py-0.5 font-mono"><Inert text={valueTitle ?? valueSaid(undefined, value)} /></code></span>
            ))}
          </p>
        )}
        {placeSummaries.map(({ place, summary }) => (
          <p key={place} className="text-xs text-foreground">
            <code className="rounded-sm bg-muted px-1 py-0.5 font-mono"><Inert text={summary} /></code>{" "}
            <span className="text-muted-foreground">for <Inert text={place} /></span>
          </p>
        ))}
      </div>
      <div className="flex flex-wrap items-center gap-2 sm:flex-col sm:items-end">
        <PanelLink panel={actionPanelId(kind.id, action.name)} className="inline-flex min-h-8 items-center gap-1.5 rounded-md border border-border bg-background px-2.5 py-1 text-xs font-medium text-foreground no-underline hover:bg-hover touch:min-h-touch">
          <span>{whoText}</span>
          <ChevronRight className="size-3.5 text-muted-foreground" />
        </PanelLink>
        {changed && (
          <button type="button" className="link text-xs" onClick={() => onReset(`Reset “${action.title}” back to Orchard’s version?`, (now) => withoutActionOverrides(now, action.name))}>
            Back to original
          </button>
        )}
      </div>
    </li>
  );
}

function HiddenActionRow({ name, onReset }: { name: string; onReset: Reset }) {
  return (
    <li className="grid grid-cols-[minmax(0,1fr)] items-center gap-x-4 gap-y-2 px-4 py-3 text-muted-foreground sm:grid-cols-[minmax(0,1.05fr)_minmax(0,1.5fr)_11.5rem]">
      <div className="flex flex-wrap items-center gap-2">
        <span className="font-semibold line-through"><Inert text={name} /></span>
        <ChangedMark label="Hidden" />
      </div>
      <p className="text-sm">Hidden everywhere — nobody can see or run it.</p>
      <div className="flex items-center gap-2 sm:justify-end">
        <Button variant="outline" size="sm" onClick={() => onReset(`Show “${name}” again as Orchard brings it?`, (now) => withoutActionOverrides(now, name))}>
          Back to original
        </Button>
      </div>
    </li>
  );
}

function ExtraActionRow({ kind, name, onReset }: { kind: Kind; name: string; onReset: Reset }) {
  const places = actionPlaces(kind, name);
  const reset = () => {
    onReset(`Remove custom action “${name}”?`, (now) => withoutActionOverrides(now, name));
  };
  return (
    <li className="grid grid-cols-[minmax(0,1fr)] items-center gap-x-4 gap-y-2 px-4 py-3 sm:grid-cols-[minmax(0,1.05fr)_minmax(0,1.5fr)_11.5rem]">
      <div className="flex flex-wrap items-center gap-2">
        <PanelLink panel={actionPanelId(kind.id, name)} className="inline-flex min-h-6 items-center font-semibold text-foreground no-underline hover:underline touch:min-h-touch"><Inert text={name} /></PanelLink>
        <ChangedMark label="Custom" />
      </div>
      <p className="text-sm text-muted-foreground">Customized for <Inert text={list(places)} /></p>
      <div className="flex items-center gap-2 sm:justify-end">
        <button type="button" className="link text-xs" onClick={reset}>Back to original</button>
      </div>
    </li>
  );
}

const FACTS_SHOWN = 8;

function KindFacts({ kind, onReset }: { kind: Kind; onReset: Reset }) {
  const [all, setAll] = useState(kind.fields.length <= FACTS_SHOWN + 2);
  const shown = all ? kind.fields : kind.fields.slice(0, FACTS_SHOWN);
  return (
    <section aria-labelledby="kind-facts" className="grid gap-3">
      <h2 id="kind-facts" className="text-lg font-semibold">Facts it reads</h2>
      <div className="overflow-hidden rounded-lg border border-border bg-background">
        <dl className="divide-y divide-border text-sm">
          {shown.map((field) => {
            const over = fieldOverride(kind, field.name);
            return (
              <div key={field.name} className="grid grid-cols-[minmax(0,1fr)] items-baseline gap-x-4 gap-y-0.5 px-4 py-2.5 sm:grid-cols-[15rem_minmax(0,1fr)_auto]">
                <dt className="flex flex-wrap items-center gap-2 font-medium text-foreground">
                  <span><Inert text={field.title} /></span>
                  {over && <ChangedMark />}
                </dt>
                <dd className="min-w-0 text-muted-foreground"><Inert text={fieldTypeWord(field)} /></dd>
                {over && (
                  <dd className="sm:justify-self-end">
                    <button type="button" className="link text-xs" onClick={() => onReset(`Reset “${field.title}” back to Orchard’s version?`, (now) => withFieldReset(now, field.name))}>
                      Back to original
                    </button>
                  </dd>
                )}
              </div>
            );
          })}
        </dl>
      </div>
      {kind.fields.length > FACTS_SHOWN + 2 && (
        <Button variant="link" className="h-auto justify-self-start px-0 text-sm" aria-expanded={all} onClick={() => setAll(!all)}>
          {all ? "Show fewer facts" : `Show all ${kind.fields.length} facts`}
        </Button>
      )}
    </section>
  );
}

/** Right-side panel for editing one action of an artifact type without JSON. */
export function KindActionPanel({ of }: { of: string }) {
  const parsed = parseActionPanel(of);
  const loaded = useRead(paths.read.kinds);
  if (!parsed) {
    return (
      <>
        <PanelTitle name="Action">Action</PanelTitle>
        <p className="p-4 text-sm text-muted-foreground">This action could not be opened.</p>
      </>
    );
  }
  return (
    <Wait of={loaded} what="the artifact type">
      {({ attached }) => {
        const kind = attached.find((one) => one.id === parsed.kindId);
        if (!kind) {
          return (
            <>
              <PanelTitle name="Action">Action</PanelTitle>
              <p className="p-4 text-sm text-muted-foreground">This artifact type does not exist.</p>
            </>
          );
        }
        const action = kind.actions.find((one) => one.name === parsed.actionName);
        return <ActionEditor kind={kind} actionName={parsed.actionName} action={action} close={() => closeThis(`action.${of}`)} />;
      }}
    </Wait>
  );
}

/** What the owner is changing, kept until it is saved. `about` is what it began from. */
interface Editing extends ActionEdit { about?: string; place?: string }

function ActionEditor({ kind, actionName, action, close }: { kind: Kind; actionName: string; action: KindAction | undefined; close: () => void }) {
  const places = overridePlaces(kind);
  // One that is only there for a place has nothing to change everywhere.
  const [scope, setScope] = useState(() => (action || actionOverride(kind, actionName) ? "" : actionPlaces(kind, actionName)[0] ?? ""));
  const scopeId = useId();
  const key = `action ${kind.id} ${actionName} ${scope}`;
  const [draft, keep] = useDraft<Editing>(key);
  const edit = draft ?? {};
  const place = scope === ANOTHER ? edit.place?.trim() || undefined : scope || undefined;
  const nowhere = scope === ANOTHER && place === undefined;
  const about = `${kind.shown} ${kind.override?.number ?? 0}`;
  const old = draft !== undefined && draft.about !== about;
  const set = (next: Partial<Editing>) => keep({ ...edit, about: edit.about ?? about, ...next });

  const saved = nowhere ? undefined : actionOverride(kind, actionName, place);
  const wider = widerAction(kind, actionName, place);
  const base = edit.original ? undefined : saved;
  const next = editedAction(saved, wider, edit);
  const text = withActionOverride(kind, actionName, next, place);
  const dirty = !nowhere && text !== withActionOverride(kind, actionName, saved, place);

  // At a place it can do something else than everywhere, with other values.
  const does = next?.does ?? wider?.does;
  const runs = place !== undefined && does !== undefined && does !== (actionOverride(kind, actionName)?.does ?? actionName) ? kind.actions.find(({ name }) => name === does) : action;
  const inputs = valuesOf(runs, { ...wider?.with, ...base?.with, ...edit.with });
  const name = action?.title ?? base?.title ?? actionName;
  const hidden = edit.hide ?? base?.hide ?? wider?.hide ?? false;
  const mayNow = base?.who?.may;
  const may = edit.who ?? mayNow ?? "";
  const itself = limitsFrom(base?.who, wider?.who)?.may === "by_itself";
  const who = may || (place === undefined ? "owner" : "");
  const counts = (who || wider?.who?.may) ?? "owner";
  // Also while the owner is choosing: these are the limits that would be saved.
  const limited = next?.who && Object.keys(next.who).length > 1 && text !== undefined ? whoIn({ override: { text } }, actionName, place) : undefined;
  const orders = runs && alsoOrders({ ...runs, title: name }, counts);

  return (
    <div className="flex min-h-full flex-col">
      <PanelTitle name={name}><Inert text={name} /></PanelTitle>
      <div className="grid flex-1 content-start gap-4 p-4">
        {(base?.says ?? runs?.says) !== undefined && <p className="text-sm text-muted-foreground"><Inert text={(base?.says ?? runs?.says)!} /></p>}
        {!canEdit(kind) ? (
          <p className="note">Orchard cannot read what you changed here before, and a change in this form would drop it. Repair it under “Show the file”.</p>
        ) : (
          <>
            {kind.place && (
              <div className="grid gap-2">
                <label htmlFor={scopeId} className="text-sm font-semibold">For</label>
                <OneOf id={scopeId} label="For" value={scope} onChange={setScope} options={[
                  { value: "", name: "Everywhere" },
                  ...places.map((one) => ({ value: one, name: one })),
                  { value: ANOTHER, name: `Another ${kind.place.title.toLowerCase()}…` },
                ]} />
                {scope === ANOTHER && <Input aria-label={plain(kind.place.title)} placeholder={plain(kind.place.example)} value={edit.place ?? ""} autoComplete="off" spellCheck={false} onChange={(e) => set({ place: e.target.value })} />}
              </div>
            )}

            <Tick checked={hidden} onTick={(hide) => set({ hide })}>Hide this action{place !== undefined && <> for <Inert text={place} /></>}</Tick>

            {!hidden && (
              <>
                <Field label="Name" hint={place === undefined ? "Leave it empty for the original name." : "Leave it empty for the name that counts everywhere."}>
                  {(ids) => <Input {...ids} value={edit.title ?? base?.title ?? ""} placeholder={place === undefined && action?.from.title !== undefined ? undefined : plain(name)} autoComplete="off" onChange={(e) => set({ title: e.target.value })} />}
                </Field>

                <Field label="Who may" hint={counts === "owner" ? "What an agent wants is a draft for you." : counts === "lead" ? "The project’s Lead does this without asking." : counts === "worker" ? "The worker of a linked task does this without asking." : "Orchard does this as soon as its conditions hold. Change those at an artifact or under “Show the file”."}>
                  {({ id, "aria-describedby": describedBy }) => (
                    <OneOf id={id} describedBy={describedBy} label="Who may" value={who} onChange={(next) => set({ who: next as WhoMay | "" })} options={[
                      ...(place !== undefined ? [{ value: "" as const, name: `As everywhere (${whoLabel[wider?.who?.may ?? "owner"]})` }] : []),
                      // The conditions of a rule by itself would not go along to an agent, so that is a step of its own.
                      ...(itself ? mayNow === "by_itself" ? ["owner", "by_itself"] as const : ["owner"] as const : ["owner", "lead", "worker"] as const).map((one) => ({ value: one, name: whoLabel[one] })),
                    ]} />
                  )}
                </Field>
                {limited && <p className="text-sm text-muted-foreground"><Inert text={ruleSaid(kind, { title: name, input: runs?.input ?? [] }, { ...limited, scope: place === undefined ? "everywhere" : "place" }, place)} /></p>}
                {orders !== undefined && <p className="note"><Inert text={orders} /></p>}

                {inputs.length > 0 && (
                  <div className="grid gap-3 border-t border-border pt-3">
                    <p className="text-sm font-semibold">Fixed values</p>
                    {inputs.map((one) => <FixedValue key={one.name} of={one} value={edit.with?.[one.name] ?? (edit.with?.[one.name] === null ? undefined : base?.with?.[one.name])} wide={place === undefined ? undefined : wider?.with?.[one.name]} set={(value) => set({ with: { ...edit.with, [one.name]: value } })} />)}
                  </div>
                )}
              </>
            )}
          </>
        )}
      </div>

      <div className="bottom-0 grid gap-3 border-t lg:sticky lg:max-h-[60dvh] lg:overflow-y-auto border-border bg-background px-4 py-3">
        {old ? (
          <div className="note grid justify-items-start gap-2" role="status">
            <p>What is different for you, or the files of this type, changed after you began here.</p>
            <Button variant="outline" size="sm" onClick={() => keep({ ...edit, about })}>Go on with what I changed</Button>
          </div>
        ) : dirty && <LooksThenYes kind={kind} text={text} sent={key} say={`“${name}” is saved`} done={close}>Save</LooksThenYes>}
        {nowhere && draft !== undefined && <p className="text-sm text-muted-foreground">Say first for which <Inert text={kind.place?.title.toLowerCase() ?? "place"} />.</p>}
        {!dirty && !old && <Button className="justify-self-end" disabled>Save</Button>}
        <div className="flex flex-wrap justify-end gap-2 empty:hidden">
          {draft !== undefined && <Button variant="ghost" onClick={() => keep(undefined)}>Discard changes</Button>}
          {saved && !edit.original && canEdit(kind) && <Button variant="outline" onClick={() => keep({ about, original: true, ...(edit.place !== undefined && { place: edit.place }) })}>{place === undefined ? "Back to original" : "As everywhere"}</Button>}
        </div>
      </div>
    </div>
  );
}

const ANOTHER = "another place";

type Fixable = { name: string; title: string; type: FieldType; values: string[]; valueTitles: Record<string, string> };

/** What can be fixed of an action. The Host tells no type of one that is fixed already, so its value does. */
function valuesOf(action: KindAction | undefined, said: Record<string, string | number | boolean | null>): Fixable[] {
  const type = (value: unknown): FieldType => (typeof value === "boolean" ? "yes_no" : typeof value === "number" ? "number" : "text");
  const all = new Map<string, Fixable>();
  for (const { name, title, value } of action?.fixed ?? []) all.set(name, { name, title, type: type(value), values: [], valueTitles: {} });
  for (const one of action?.input ?? []) if (!one.entries.length) all.set(one.name, one);
  for (const [name, value] of Object.entries(said)) if (!all.has(name)) all.set(name, { name, title: name, type: type(value), values: [], valueTitles: {} });
  return [...all.values()];
}

function FixedValue({ of, value, wide, set }: { of: Fixable; value: string | number | boolean | undefined; wide: string | number | boolean | undefined; set: (value: string | number | boolean | null) => void }) {
  const { title, type, values } = of;
  const choices = type === "yes_no" ? ["yes", "no"] : type === "choice" ? values : [];
  const unset = wide === undefined ? "Not fixed" : `As everywhere (${valueSaid(of, wide)})`;
  const hint = choices.length
    ? wide === undefined ? "Choose “Not fixed” to fill it in each time." : undefined
    : wide === undefined ? "Leave it empty to fill it in each time." : <>Leave it empty for what counts everywhere: <Inert text={valueSaid(of, wide)} /></>;
  const current = typeof value === "boolean" ? (value ? "yes" : "no") : String(value ?? "");
  return (
    <Field label={plain(title)} hint={hint}>
      {(ids) => {
        if (choices.length) {
          const labelOf = (one: string) => (type === "yes_no" ? valueSaid(undefined, one === "yes") : valueSaid(of, one));
          const options = [
            { value: "", name: unset },
            ...(current !== "" && !choices.includes(current) ? [{ value: current, name: labelOf(current) }] : []),
            ...choices.map((one) => ({ value: one, name: labelOf(one) })),
          ];
          return (
            <OneOf id={ids.id} describedBy={ids["aria-describedby"]} label={plain(title)} value={current} options={options}
              onChange={(next) => set(next === "" ? null : type === "yes_no" ? next === "yes" : next)} />
          );
        }
        if (type === "number") return <Input {...ids} type="number" step="any" value={typeof value === "number" ? value : ""} onChange={(e) => set(Number.isNaN(e.target.valueAsNumber) ? null : e.target.valueAsNumber)} />;
        // A field of one line would take the line breaks out.
        const Text = type === "long_text" || String(value ?? "").includes("\n") ? Textarea : Input;
        return <Text {...ids} className="font-mono text-sm" value={String(value ?? "")} autoComplete="off" spellCheck={false} onChange={(e: { target: { value: string } }) => set(e.target.value || null)} />;
      }}
    </Field>
  );
}

/** The copy of an update. It has the whole card of its own, because the yes is to all of it. */
function Newer({ id, newer }: { id: string; newer: Kind }) {
  const { title, version, changed, hasPanel } = newer;
  return (
    <section aria-label={`An update of ${plain(title)}`} className={cardVariants({ tone: "needs" })}>
      <p><b>An update waits: <Inert text={version} />.</b> Until you agree to it, the one that you have goes on.</p>
      <div className="grid gap-1 text-sm">
        <p className="font-semibold">These files are other ones:</p>
        <ul className="grid list-disc gap-1 pl-5">{changed.map((one) => <li key={one}><Mono text={one} /></li>)}</ul>
      </div>
      <What kind={newer} />
      {hasPanel && <p className="text-sm text-muted-foreground">{PANEL}</p>}
      {newer.override && <DifferentNow of={newer.override} />}
      <p className="text-sm text-muted-foreground">After your yes, your rules for its actions rest until you save each of them again.</p>
      <div className="flex flex-wrap items-start justify-end gap-2">
        <LeaveNewer id={id} title={title} newer={newer} />
        <Agree key={newer.shown} kind={newer} update />
      </div>
    </section>
  );
}

function What({ kind: { folder, command, reaches, token, finds, actions, service, supports, uses } }: { kind: Kind }) {
  return (
    <Facts rows={[
      ["Its folder", <Mono key="f" text={folder} />],
      ...(service ? [["Service", <Inert key="service" text={service} />] as [string, ReactNode]] : []),
      ...(supports ? [["Artifact type", <Inert key="form" text={(supports.form ?? supports.family).replaceAll("_", " ")} />] as [string, ReactNode]] : []),
      ...(supports?.parts.length ? [["It reads", <Inert key="parts" text={list(supports.parts.map((part) => part === "diff" ? "diff on request" : part.replaceAll("_", " ")))} />] as [string, ReactNode]] : []),
      ...(supports?.basis ? [["Compared with", <Inert key="basis" text={supports.basis} />] as [string, ReactNode]] : []),
      ...(supports?.state ? [["State", <span key="state"><Inert text={supports.state} />{supports.terminal.length > 0 && <> · Final when <Inert text={list(supports.terminal)} /></>}{supports.again && <> · Reopenings from <Inert text={supports.again} /></>}</span>] as [string, ReactNode]] : []),
      ...(uses.some((item) => item.id.startsWith("rule ")) ? [["Affected rules", <ul key="rules">{uses.filter((item) => item.id.startsWith("rule ")).map((item) => <li key={item.id}><Inert text={item.says} /></li>)}</ul>] as [string, ReactNode]] : []),
      ["Orchard runs", <Mono key="r" text={command} />],
      ...(token !== undefined ? [["Its sign-in", <span key="t">What <Mono text={token} /> prints</span>] as [string, ReactNode]] : []),
      ["It says it reaches", <ul key="e" className="grid list-none gap-1">{reaches.map((one) => <li key={one}><Inert text={one} /></li>)}</ul>],
      ["It knows", <ul key="k" className="grid list-none gap-1">{finds.map(({ says, example }) => <li key={says}><Inert text={says} /> <span className="block text-muted-foreground">For example <Mono text={example} /></span></li>)}</ul>],
      ["It can", actions.length ? <Inert key="a" text={list(actions.map(({ title }) => title))} /> : "Only read"],
    ]} />
  );
}

function Agree({ kind, update = false }: { kind: Kind; update?: boolean }) {
  const { id, title, shown: files, command, reaches, folder, token, override } = kind;
  const change = useChange();
  const shown = useShown({ files, about: { command, reaches, folder, token, service: kind.service, supports: kind.supports, uses: kind.uses }, override: override?.number }, { files: "its files", about: "what it runs or reaches", override: "what is different for you" });
  return (
    <Act look="go" change={change} shown={shown} onAct={(was) => void change.send<Kinds, AgreeToKind>(`${paths.kind(id)}/agree`, { shown: was.files, ...(was.override !== undefined && { override: was.override }) }, { say: `Orchard may run “${title}” now`, shows: paths.read.kinds, focus: "title" })}>
      {update ? <span>Let Orchard run the update</span> : <span>Let Orchard run “<Inert text={title} />”</span>}
    </Act>
  );
}

function Back({ kind: { id, title }, at }: { kind: Kind; at: string }) {
  const change = useChange();
  const shown = useShown({ at }, { at: "your yes" });
  return (
    <>
      <p className="text-sm text-muted-foreground">From your tap on its program does not run any more. Its artifacts stay as Orchard read them last, and none of its actions can happen.</p>
      <Act look="stop" change={change} shown={shown} onAct={(was) => void change.send<Kinds, TakeBackKind>(`${paths.kind(id)}/take-back`, { at: was.at }, { say: `Orchard does not run “${title}” any more`, shows: paths.read.kinds, focus: "title" })}>Take it back</Act>
    </>
  );
}

/** Under “Needs you”: what is linked cannot be read before the owner looked at the changed files. */
export function KindsWait({ ids }: { ids: string[] }) {
  const kinds = useRead(ids.length ? paths.read.kinds : undefined).value;
  if (!ids.length) return null;
  const names = ids.map((id) => kinds?.attached.find((one) => one.id === id)?.title ?? id);
  const to = ids.length === 1 ? href(["artifact-types", ids[0]!]) : href(["artifact-types"]);
  return (
    <section aria-label="Artifact types that wait for you" className={cardVariants({ tone: "needs" })}>
      <p><b>The files of <Inert text={list(names.map((one) => `“${one}”`))} /> changed.</b> Until you agree again, Orchard does not read or change anything with {ids.length === 1 ? "it" : "them"}. <a href={to}>Look at what changed</a></p>
    </section>
  );
}
