import { useContext, useEffect, useId, useState, useSyncExternalStore, type ReactNode } from "react";
import { cn } from "cn";
import * as paths from "../api/paths.ts";
import type { Project } from "../api/types.ts";
import { Button } from "../components/button.tsx";
import { Choice, Choices } from "../components/choice.tsx";
import { ChevronRight } from "../components/icons.tsx";
import { Segmented } from "../components/segmented.tsx";
import { Glyph, NeedsNumber, Sign } from "../frame/Glyph.tsx";
import { groupColor, isQuiet, type State } from "../frame/state.ts";
import { useWork } from "../frame/Sidebar.tsx";
import { Inert, OneLine } from "../text/Text.tsx";
import { writesElsewhere } from "../ui/focus.ts";
import { toSettings } from "../ui/groups.ts";
import { Place, Summary, Title, Wait } from "../ui/parts.tsx";
import { Setting } from "../ui/setting.tsx";
import { menuOf, MoreAbout } from "../ui/more.tsx";
import { ProjectLine, ProjectName } from "../ui/project.tsx";
import { cameBack, href, NEW, promptAt } from "../ui/route.ts";
import { choose, useSettings } from "../ui/settings.ts";
import { askToNotify, sendTest, usePermission } from "../ui/teller.ts";
import { focusOn, useHost, useRead, useStatus, VoiceContext } from "../ui/use.ts";
import { clock, stateWord, usualHours } from "../ui/words.ts";
import { AccountsSection } from "./Accounts.tsx";
import { ArchivedProjects } from "./Archived.tsx";
import { ConnectedToolsSection } from "./ConnectedTools.tsx";
import { Size } from "./Files.tsx";
import { KindsSection } from "./Kinds.tsx";
import { NEEDS_PERSON, NeedsPersonGroup } from "./NeedsPerson.tsx";
import { PacksSection } from "./Packs.tsx";
import { StorageSection } from "./Storage.tsx";
import { Wrong } from "./Wrong.tsx";
import { REVIEW_VIEWS, showReviews } from "./ReviewView.ts";

export type Section = "appearance" | "notifications" | "accounts" | "connected-tools" | "packs" | "kinds" | "person" | "projects" | "storage";

const SECTIONS: { label: string; to: string; section: Section }[] = [
  { label: "Appearance", to: href(["settings", "appearance"]), section: "appearance" },
  { label: "Notifications", to: href(["settings", "notifications"]), section: "notifications" },
  { label: "Agents and plans", to: href(["accounts"]), section: "accounts" },
  { label: "Connected tools", to: href(["connected-tools"]), section: "connected-tools" },
  { label: "Workflows", to: href(["packs"]), section: "packs" },
  { label: "Artifact types", to: href(["artifact-types"]), section: "kinds" },
  { label: NEEDS_PERSON, to: href(["settings", "person"]), section: "person" },
  { label: "Projects", to: href(["settings", "projects"]), section: "projects" },
  { label: "Storage", to: href(["settings", "storage"]), section: "storage" },
];

const SCHEMES = { system: "System", light: "Light", dark: "Dark" };
const STATES = { standard: "Standard", "blue-orange": "Red–green alternative" };
const TEXT_SIZES = { small: "Small", default: "Default", large: "Large" };
const MOTIONS = { system: "System", reduce: "Reduce" };
const THEMES = [
  ["orchard", "Orchard"],
  ["lake", "Lake"],
  ["stone", "Stone"],
  ["paper", "Paper"],
  ["ink", "Ink"],
  ["dusk", "Dusk"],
  ["plum", "Plum"],
] as const;

const CHANGED = { files: [], more: [{ path: "", added: 15, removed: 2 }] };

function StateExamples() {
  return (
    <>
      <span className={groupColor.done}><Sign state="done">Merged</Sign></span>
      <Sign state="question">Needs you</Sign>
      <span className="font-semibold"><Wrong>Failed</Wrong></span>
      <span className={groupColor.working}><Sign state="working">Working</Sign></span>
    </>
  );
}

/** One miniature page of Orchard in a theme and scheme, drawn from the same tokens as the pages. */
function Preview({ scheme, title, project, state, needs }: {
  scheme: "light" | "dark"; title: string; project: Pick<Project, "name" | "identity">; state: State; needs: number;
}) {
  return (
    <span data-scheme={scheme} className="grid min-w-0 grid-cols-[6.25rem_minmax(0,1fr)] overflow-hidden rounded-md border border-border bg-background text-xs text-foreground sm:grid-cols-[6.75rem_minmax(0,1fr)]">
      <span className="flex min-w-0 flex-col gap-1 border-r border-border bg-muted p-1.5">
        <span className="flex items-center justify-between gap-1 rounded-sm border border-border bg-background px-1.5 py-0.5 font-semibold text-primary">
          <span className="truncate">Home</span>
          <NeedsNumber n={needs} />
        </span>
        <span className="truncate px-1.5 text-muted-foreground">All work</span>
        <ProjectLine of={project} className="gap-1 px-1.5 text-muted-foreground [&>svg]:size-3.5" />
      </span>
      <span className="flex min-w-0 flex-col divide-y divide-border bg-background">
        <span className="flex items-center gap-2 px-2.5 py-2">
          <Glyph state={state} />
          <span className="min-w-0 flex-1">
            <OneLine text={title} className="block font-semibold text-foreground" />
            <span className="block truncate text-muted-foreground">{stateWord[state]}</span>
          </span>
          <span className="shrink-0 rounded-sm bg-primary px-2 py-0.5 font-semibold text-primary-foreground">Open</span>
        </span>
        <span className="flex flex-col gap-1 px-2.5 py-1.5">
          <span className="max-w-[85%] self-end truncate rounded-md rounded-br-sm bg-muted px-2 py-0.5 text-foreground">Ready to ship?</span>
          <span className="truncate text-foreground">Tests pass. Ready for you.</span>
        </span>
        <span className="flex flex-wrap items-center gap-x-3 gap-y-1 px-2.5 py-1.5">
          <StateExamples />
          <span className="text-muted-foreground"><Size of={CHANGED} /></span>
        </span>
      </span>
    </span>
  );
}

const SAMPLE = { name: "Orchard", identity: { icon: "leaf", color: "#0e7490", key: "ORC" } } as const;

/** A theme in light and in dark, using the owner's own work so themes can be compared side by side. */
function Sample({ theme }: { theme: string }) {
  const { projects, tasks, states, needs } = useWork();
  // Always one that needs the owner, because that has to be seen best in each theme.
  const task = tasks?.find(({ id }) => { const state = states?.get(id); return state !== undefined && !isQuiet(state); });
  const state = (task && states?.get(task.id)) ?? "result";
  const title = task?.title ?? "A task of yours";
  const project = (task && projects?.find(({ id }) => id === task.projectId)) ?? SAMPLE;
  const count = needs || 2;
  return (
    <span data-theme={theme} aria-hidden="true" className="grid min-w-0 grid-cols-1 gap-2 @2xl:grid-cols-2">
      <Preview scheme="light" title={title} project={project} state={state} needs={count} />
      <Preview scheme="dark" title={title} project={project} state={state} needs={count} />
    </span>
  );
}

/** The two ways, as this browser's language writes them. */
function hourChoices(): Record<"12" | "24", string> {
  const at = new Date(2020, 0, 1, 14, 37);
  return { 12: clock(at, 12, at), 24: clock(at, 24, at) };
}

function Appearance() {
  const { scheme, theme = "orchard", states, text, motion, hours, review } = useSettings();
  const group = useId();
  return (
    <div className="grid divide-y divide-border">
      <Setting name="Light or dark">
        {(names) => <Segmented {...names} options={SCHEMES} value={scheme ?? "system"} onValueChange={(next) => choose({ scheme: next === "system" ? undefined : next })} />}
      </Setting>
      <Setting name="Colors for states">
        {(names) => (
          <>
            <Segmented {...names} options={STATES} value={states ?? "standard"} onValueChange={(next) => choose({ states: next === "standard" ? undefined : next })} />
            <div role="group" aria-label="State and change colors" className="flex w-full flex-wrap items-center gap-x-3 gap-y-1 text-xs font-semibold">
              <StateExamples />
              <span className="text-done">+ Added</span>
              <span className="text-destructive">− Removed</span>
            </div>
          </>
        )}
      </Setting>
      <Setting name="Theme">
        {(names) => (
          <div role="radiogroup" {...names} className="w-full">
            <ul className="@container grid w-full list-none gap-2.5">
              {THEMES.map(([key, label]) => (
                <li key={key}>
                  <label className="grid min-h-touch cursor-pointer gap-2 rounded-lg border border-border bg-background p-3 font-normal hover:bg-hover has-checked:border-primary has-checked:bg-accent has-focus-visible:outline-2 has-focus-visible:-outline-offset-2 has-focus-visible:outline-ring">
                    <span className="flex items-center gap-2.5">
                      <input type="radio" name={group} checked={theme === key} onChange={() => choose({ theme: key === "orchard" ? undefined : key })}
                        className="m-0 grid size-4.5 shrink-0 cursor-[inherit] appearance-none place-content-center rounded-full border-[1.5px] border-foreground bg-background before:hidden before:size-2.5 before:rounded-full before:bg-foreground before:content-[''] checked:before:block focus-visible:outline-none forced-colors:before:bg-[SelectedItem]" />
                      <span className="font-semibold text-foreground">{label}</span>
                    </span>
                    <Sample theme={key} />
                  </label>
                </li>
              ))}
            </ul>
          </div>
        )}
      </Setting>
      <Setting name="Text size">
        {(names) => <Segmented {...names} options={TEXT_SIZES} value={text ?? "default"} onValueChange={(next) => choose({ text: next === "default" ? undefined : next })} />}
      </Setting>
      <Setting name="Reduced motion">
        {(names) => <Segmented {...names} options={MOTIONS} value={motion ?? "system"} onValueChange={(next) => choose({ motion: next === "system" ? undefined : next })} />}
      </Setting>
      <Setting name="Time">
        {(names) => <Segmented {...names} options={hourChoices()} value={`${hours ?? usualHours()}`} onValueChange={(next) => choose({ hours: next === "12" ? 12 : 24 })} />}
      </Setting>
      <Setting name="Findings of a review">
        {(names) => <Segmented {...names} options={REVIEW_VIEWS} value={review ?? "beside"} onValueChange={showReviews} />}
      </Setting>
    </div>
  );
}

const NOTIFY = [
  { key: "off", label: "Off" },
  { key: "bare", label: "Private", about: "Hides project and task names.", preview: "Something needs you" },
  { key: "all", label: "Show details", preview: "Review: refunds go back to the card" },
] as const;

/** Off until the owner chooses otherwise here. Then the browser asks them, and its answer counts. */
function Notifications() {
  const { notify } = useSettings();
  const allowed = usePermission();
  const group = useId();
  const [unanswered, setUnanswered] = useState(false);
  const [test, setTest] = useState<"sent" | "failed">();
  const value = allowed === "granted" ? notify ?? "off" : "off";

  const send = () => sendTest().then(() => setTest("sent"), () => setTest("failed"));
  const pick = async (next: typeof value) => {
    if (next === "off") { setUnanswered(false); setTest(undefined); return choose({ notify: undefined }); }
    const answer = await askToNotify();
    setUnanswered(answer === "default");
    if (answer !== "granted") return;
    choose({ notify: next });
    if (value === "off") await send();
  };

  const hint = allowed === "missing" ? "This browser cannot show notifications for Orchard."
    : allowed === "denied" ? "This browser refuses them. Allow notifications for Orchard in your browser’s site settings, then choose again."
    : value !== "off"
      ? test === "failed" ? "Could not send a test notification. Allow notifications for this browser in your browser and system settings, check Do Not Disturb, and try again."
      : test === "sent" ? "Test notification sent. Nothing appeared? Allow this browser in your system’s notification settings and check Do Not Disturb."
      : "Nothing appears? Allow this browser in your system’s notification settings and check Do Not Disturb."
    : unanswered ? "No answer from the browser yet. Choose again and allow notifications when it asks."
    : undefined;

  return (
    <div className="grid gap-5">
      <p className="text-sm text-muted-foreground">Requires an open, connected Orchard tab.</p>
      {allowed !== "missing" && (
        <div role="radiogroup" aria-label="Notifications">
          <Choices>
            {NOTIFY.map((one) => (
              <Choice key={one.key} group={group} title={one.label} checked={value === one.key} onChoose={() => void pick(one.key)}>
                {"preview" in one && <>
                  {"about" in one && one.about}
                  <span aria-hidden="true" className="mt-1.5 flex w-fit items-center gap-2 rounded-md border border-border bg-popover px-3 py-2 text-foreground">
                    <Glyph state="result" />{one.preview}
                  </span>
                </>}
              </Choice>
            ))}
          </Choices>
        </div>
      )}
      {/* The line is always there, or a screen reader would not say what comes into it. */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <p role="status" className="min-w-0 flex-1 basis-60 text-sm">{hint}</p>
        {value !== "off" && <Button variant="outline" onClick={() => void send()}>Send a test</Button>}
      </div>
      <details>
        <Summary className="text-sm font-medium text-muted-foreground">Details</Summary>
        <p className="pt-2 text-sm text-muted-foreground">They come only while you look away from Orchard. A sign-in lasts 12 hours, or until Orchard starts again. If Orchard stops answering for some minutes, one says so.</p>
      </details>
    </div>
  );
}

function Projects() {
  return (
    <div className="grid grid-cols-[minmax(0,1fr)] gap-4">
      <Wait of={useRead(paths.read.projects)} what="projects">
        {(all) => all.length === 0 ? <p className="text-sm text-muted-foreground">No projects yet.</p> : (
          <ul className="list-none divide-y divide-border overflow-hidden rounded-lg border border-border bg-background">
            {all.map((one) => { const { id, paused, upstream, repo } = one; return (
              <li key={id} className="flex">
                <a {...menuOf(`project.${id}`)} href={toSettings(id)} className="flex min-h-touch min-w-0 flex-1 items-center justify-between gap-4 px-4 py-3 text-foreground no-underline hover:bg-hover">
                  <span className="min-w-0 wrap-anywhere">
                    <span className="block font-semibold"><ProjectName of={one} />{paused && <span className="font-normal text-muted-foreground"> · Paused</span>}</span>
                    <span className="block text-xs text-muted-foreground"><Inert text={upstream?.repository ?? repo} /></span>
                  </span>
                  <ChevronRight className="size-4 shrink-0 text-muted-foreground" />
                </a>
                <MoreAbout about={`project.${id}`} name={one.name} className="w-touch shrink-0" />
              </li>
            ); })}
          </ul>
        )}
      </Wait>
      <div className="flex flex-wrap gap-x-5 gap-y-2 text-sm">
        <a href={promptAt(NEW)} className="inline-flex min-h-8 items-center text-primary touch:min-h-touch">Add a project</a>
      </div>
      <ArchivedProjects />
    </div>
  );
}

function PersonSection({ params }: { params: URLSearchParams }) {
  const at = params.get("at");
  useEffect(() => { if (at !== null && !cameBack()) focusOn(at); }, [at]);
  return <NeedsPersonGroup at={{ space: true }} named />;
}

const PAGES: Record<Section, [title: string, page: (of: { params: URLSearchParams }) => ReactNode]> = {
  appearance: ["Appearance", Appearance], notifications: ["Notifications", Notifications],
  accounts: ["Agents and plans", AccountsSection], packs: ["Workflows", PacksSection],
  "connected-tools": ["Connected tools", ConnectedToolsSection], kinds: ["Artifact types", KindsSection], person: [NEEDS_PERSON, PersonSection], projects: ["Projects", Projects],
  storage: ["Storage", StorageSection],
};

const HEADING = "font-sans text-xl font-bold tracking-tight";

const NONE = new URLSearchParams();

/** Once it worked, the page to sign in takes the place of everything here. If not, the owner hears of it wherever they are by then. */
function SignOut() {
  const host = useHost();
  const { troubles } = useContext(VoiceContext);
  const goes = useSyncExternalStore(host.subscribe, host.isLeaving, host.isLeaving);
  const place = useId();
  const tap = async () => {
    troubles.set(undefined);
    const [from, had] = [location.hash, document.activeElement];
    const outcome = await host.signOut();
    const text = outcome.kind === "refused" ? outcome.refusal.message : outcome.kind === "unknown" ? "Orchard did not answer, so you may still be signed in. Try again." : undefined;
    const stayed = location.hash === from;
    if (text) troubles.set({ text, places: stayed ? [place] : [], focus: stayed && !writesElsewhere(had), at: place });
  };
  return (
    <div className="contents *:[.note]:basis-full">
      <Button variant="outline" aria-disabled={goes} onClick={() => void (goes || tap())}>{goes ? "Signing out…" : "Sign out"}</Button>
      <Place id={place} />
    </div>
  );
}

/** The list of sections beside the chosen one. On a phone each is a page of its own. */
export function SettingsPage({ section, params = NONE }: { section?: Section; params?: URLSearchParams }) {
  const { phase } = useStatus();
  const active = section ?? "appearance";
  const [title, Page] = PAGES[active];
  return (
    <div className="mx-auto grid w-full max-w-[calc(var(--col-table)+2*var(--gutter))] grid-cols-[minmax(0,1fr)] items-start gap-10 px-(--gutter) pt-4 pb-16 font-sans text-base sm:pt-7 min-[56rem]:grid-cols-[13rem_minmax(0,1fr)]">
      <div className={cn("grid gap-5 min-[56rem]:sticky min-[56rem]:top-7", section && "max-[56rem]:hidden")}>
        {section ? <p className={cn(HEADING, "px-2.5 min-[56rem]:hidden")}>Settings</p> : <Title name="Settings" className={cn(HEADING, "min-[56rem]:sr-only")}>Settings</Title>}
        <nav aria-label="Settings" className="grid gap-0.5 max-[56rem]:gap-0 max-[56rem]:divide-y max-[56rem]:divide-border max-[56rem]:rounded-lg max-[56rem]:border max-[56rem]:border-border max-[56rem]:bg-background">
          {SECTIONS.map(({ label, to, section: its }) => (
            <a key={label} href={to} aria-current={its === active ? "page" : undefined}
              className="flex min-h-touch items-center justify-between gap-2 px-4 font-medium text-foreground no-underline hover:bg-hover min-[56rem]:min-h-8.5 min-[56rem]:rounded-md min-[56rem]:px-2.5 min-[56rem]:text-sm min-[56rem]:text-muted-foreground min-[56rem]:aria-[current=page]:bg-hover min-[56rem]:aria-[current=page]:font-semibold min-[56rem]:aria-[current=page]:text-foreground touch:min-h-touch">
              {label}<ChevronRight className={"size-4 shrink-0 text-muted-foreground min-[56rem]:hidden"} />
            </a>
          ))}
        </nav>
        <div className="flex flex-wrap items-center justify-between gap-2.5 border-t border-border px-2.5 pt-4">
          <p className="text-sm text-muted-foreground">Signed in as <Inert text={phase.kind === "signed_in" ? phase.owner : ""} /></p>
          <SignOut />
        </div>
      </div>
      <div className={cn("grid max-w-(--col-reading) min-w-0 grid-cols-[minmax(0,1fr)] gap-5", !section && "max-[56rem]:hidden")}>
        {/* A new one for each section, so that it takes the focus. */}
        {section ? <Title key={section} name={title} className={HEADING}>{title}</Title> : <h2 className={HEADING}>{title}</h2>}
        <Page params={params} />
      </div>
    </div>
  );
}
