import { Fragment, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore, type ReactNode } from "react";
import type { Host } from "./api/host.ts";
import { read } from "./api/paths.ts";
import { BarEnd } from "./frame/Bar.tsx";
import { Ended, Notices } from "./frame/Notices.tsx";
import { Search, useCommandKey } from "./frame/Search.tsx";
import { useWalk } from "./frame/lines.ts";
import { newTaskIn, Rail, Sidebar, useFolds, useWork, type Here } from "./frame/Sidebar.tsx";
import { Body, SidePanel, usePanelFocus, type Panel } from "./frame/SidePanel.tsx";
import { TopBar, Where } from "./frame/TopBar.tsx";
import { Walk } from "./frame/Walk.tsx";
import { wayComes, whereIs } from "./frame/where.ts";
import { JustArchived } from "./screens/Archived.tsx";
import { MenuArea } from "./screens/ThingMenu.tsx";
import { SignIn } from "./screens/SignIn.tsx";
import { Place } from "./ui/parts.tsx";
import { go, NEW, promptAt, usePlace } from "./ui/route.ts";
import { choose, useClock, useSettings } from "./ui/settings.ts";
import { FRAME, Troubles } from "./ui/trouble.ts";
import { focusOn, HostContext, VoiceContext, useHost, useRead, useStatus, useWide, type Voice } from "./ui/use.ts";
import { countOnWindow } from "./ui/window.ts";

/** `pages` is drawn anew for each session. */
export function App({ host, pages }: { host: Host; pages: ReactNode }) {
  return <HostContext value={host}><Gate pages={pages} /></HostContext>;
}

function Gate({ pages }: { pages: ReactNode }) {
  const { phase } = useStatus();
  const out = phase.kind === "signed_out";
  // The icon can still show the number of a session that ended while no page was there.
  useEffect(() => { if (out) countOnWindow(undefined); }, [out]);
  if (phase.kind === "opening") return <p className="alone quiet">Opening Orchard…</p>;
  if (phase.kind === "unreachable") {
    return (
      <main className="alone">
        <h1>Orchard is not answering</h1>
        <p role="status">
          It may not be running on this computer. Start it in a terminal. This page keeps trying and opens by itself.
        </p>
      </main>
    );
  }
  if (out) return <><SignIn ended={phase.ended} problem={phase.problem} /><Ended byItself={phase.ended === "itself"} /></>;
  return <Fragment key={phase.session}>{pages}</Fragment>;
}

/** What stands around every page. `panel` is open at its right, or in its place where there is no room. */
export function Shell({ panel, room, children }: { panel: Panel | undefined; room: boolean; children: ReactNode }) {
  const [said, setSaid] = useState({ text: "", n: 0 });
  const voice = useMemo<Voice>(() => ({ say: (text) => setSaid((last) => ({ text, n: last.n + 1 })), troubles: new Troubles() }), []);
  const { hash, path } = usePlace();
  const place = path.join("/");
  const here = useMemo(() => placeOf(path), [place]);
  const folds = useFolds();
  const work = useWork();
  const wide = useWide("(min-width: 40rem)");
  const target = newTaskIn(work, here);
  const kinds = useRead((path[0] === "artifact-types" || path[0] === "kinds") && path[1] !== undefined ? read.kinds : undefined).value;
  const packs = useRead(path[0] === "packs" && path[1] !== undefined ? read.packs : undefined).value;
  const steps = whereIs(path, work, kinds?.attached, packs?.flatMap(({ workflows }) => workflows));
  useEffect(() => () => voice.troubles.set(undefined), [place, voice]);
  const [searching, setSearching] = useState(false);
  const search = useCallback(() => setSearching((was) => !was), []);
  useEffect(() => setSearching(false), [hash]);
  useCommandKey("k", search);
  useNewTaskKey(target, place);
  const { sidebar, text } = useSettings();
  // The browser measures the window without the larger text, which needs more of it.
  const usual = !useWide(text === "large" ? "(min-width: 101.25rem)" : "(min-width: 90rem)");
  // It folds for the page only as long as the panel is there. The owner can unfold it meanwhile. What they chose for all pages stays as it is.
  const spreads = room && usual && panel?.spreads === true;
  const [anyway, setAnyway] = useState(false);
  useEffect(() => { if (!spreads) setAnyway(false); }, [spreads]);
  const folded = spreads ? !anyway : sidebar === "folded";
  useLayoutEffect(() => {
    if (spreads) document.documentElement.dataset.spread = folded ? "folded" : "open";
    return () => { delete document.documentElement.dataset.spread; };
  }, [spreads, folded]);
  const fold = useCallback(() => {
    // What had the focus in there goes with it.
    const inside = document.activeElement?.closest("[data-frame]");
    if (spreads) setAnyway(folded);
    else choose({ sidebar: folded ? undefined : "folded" });
    if (inside) focusOn("fold");
  }, [folded, spreads]);
  useCommandKey("b", fold, wide);
  // The page stays there behind it, as it is.
  const full = room && panel?.full === true;
  usePanelFocus(panel, place, room);
  const frame = { work, here, onSearch: search };
  const walk = useWalk() && <Walk brief={panel !== undefined} />;

  return (
    <VoiceContext value={voice}>
      <a className="skip" href="#main" onClick={(event) => {
        event.preventDefault();
        (full ? document.querySelector<HTMLElement>("[data-panel]") : document.getElementById("main"))?.focus();
      }}>Skip to the page</a>
      <MenuArea><div className={`grid min-h-dvh max-sm:grid-rows-[auto_1fr] ${panel && room ? "grid-cols-[var(--side)_minmax(0,1fr)_var(--panel)]" : "grid-cols-[var(--side)_minmax(0,1fr)]"}`}>
        {wide
          // Not sticky: the browser would scroll the page for what has the focus in there.
          ? <div data-frame="" className="fixed inset-y-0 left-0 w-(--side) border-r border-border">{folded ? <Rail {...frame} onFold={fold} /> : <Sidebar {...frame} folds={folds} onFold={fold} />}</div>
          : <TopBar place={place} steps={steps} searching={searching} needs={work.needs} target={target} onSearch={search}><MenuArea near="drawer"><Sidebar {...frame} folds={folds} /></MenuArea></TopBar>}
        {/* As high as the window at least. A page that fills it takes with `grow` whatever is left below what stands above it. */}
        <div inert={full} className={`stage col-start-2 flex flex-col ${full ? "invisible" : ""}`}>
          {(wide || !panel) && <Where steps={steps} up={!wide} comes={wayComes(path, work)} />}
          <Offline />
          <Old />
          {!panel && walk && <BarEnd><span className="-order-1">{walk}</span></BarEnd>}
          <main id="main" tabIndex={-1} className="flex grow flex-col *:shrink-0">{children}</main>
        </div>
        {panel && room && <SidePanel panel={panel} walk={walk} above={full && <><Offline /><Old /></>} />}
        {panel && <Body panel={panel} room={room} />}
      </div></MenuArea>
      <Search open={searching} setOpen={setSearching} work={work} target={target} />
      <JustArchived />
      <div className="warning"><Place id={FRAME} /></div>
      <Needs count={work.needs} />
      <Notices inbox={work.inbox} projects={work.projects} />
      {/* What lies above the page hides all of it from a screen reader, but not what says `aria-live` itself. So this stays, and only its words are new. */}
      <p className="unseen top-0" role="status" aria-live="polite"><span key={said.n % 2}>{said.text}</span></p>
    </VoiceContext>
  );
}

/** Which row of the sidebar an address belongs to. */
function placeOf([first = "", id, more]: string[]): Here {
  if (["", "home", "inbox", "needs-you", "answers"].includes(first)) return { page: "home" };
  if (first === "tasks") return { page: "tasks", task: id };
  if (first === "initiatives") return { page: "initiatives", initiative: id };
  if (first === NEW) return { page: "new-task" };
  if (first === "threads") return id === undefined || id === "new" ? { page: "new-thread" } : { page: "thread", thread: id };
  if (first !== "projects") return { page: ["accounts", "packs", "artifact-types", "kinds", "connected-tools"].includes(first) ? "settings" : first };
  if (id === undefined) return { page: "settings" };
  return id === "new" ? { page: "new-project" } : { page: more === "new" ? "new-task" : "projects", project: id };
}

/** Option and N, or Alt and N, wherever the owner is not typing. On a Mac the letter that arrives is another one. */
function useNewTaskKey(project: string | undefined, place: string): void {
  // Pressed while the projects still load. Whatever the owner does next takes that back.
  const early = useRef(false);
  useEffect(() => {
    const forget = () => { early.current = false; };
    addEventListener("pointerdown", forget);
    return () => { forget(); removeEventListener("pointerdown", forget); };
  }, [place]);
  useEffect(() => {
    if (project !== undefined && early.current) go(promptAt(project));
    const press = (event: KeyboardEvent) => {
      early.current = false;
      if (event.code !== "KeyN" || !event.altKey || event.metaKey || event.ctrlKey || event.shiftKey || event.repeat) return;
      if ((event.target as Element).closest("input:not([type=radio], [type=checkbox]), textarea, select")) return;
      // Asks what covers the page, not where the focus is: that comes into a dialog a moment after the dialog.
      if (document.querySelector("[role=dialog][data-open]")) return;
      event.preventDefault();
      if (project === undefined) early.current = true;
      else go(promptAt(project));
    };
    addEventListener("keydown", press);
    return () => removeEventListener("keydown", press);
  }, [project]);
}

/** Says when something new needs the owner, without moving anything on the page. */
function Needs({ count }: { count: number | undefined }): ReactNode {
  const [last, setLast] = useState(count);
  const [notice, setNotice] = useState("");
  useEffect(() => countOnWindow(count), [count]);
  useEffect(() => () => countOnWindow(undefined), []);
  useEffect(() => {
    if (count === last) return;
    setLast(count);
    setNotice(count !== undefined && last !== undefined && count > last
      ? count === 1 ? "One thing needs you" : `${count} things need you`
      : "");
  }, [count, last]);
  // A tap can make the count go up. Its answer must not be replaced by the count.
  return <span className="unseen top-0" aria-live="polite" aria-atomic="true">{notice}</span>;
}

function Offline() {
  const { online, heardAt, failedAt } = useStatus();
  const clock = useClock();
  return (
    <div role="status">
      {/* A page that still loads for the first time has lost nothing, however long that takes. */}
      {!online && (heardAt ?? failedAt) && (
        <div className="offline">
          <b>Orchard is not answering.</b> {heardAt ? `This is how things were at ${clock(heardAt)}.` : "Not everything here has loaded."}{" "}
          You can read, but nothing can be sent or kept to send later. It reconnects by itself.
        </div>
      )}
    </div>
  );
}

/** The owner decides when, because what they are writing goes with this page. */
function Old() {
  const { old, online } = useStatus();
  const host = useHost();
  const loses = useSyncExternalStore(host.subscribe, () => host.hasDrafts());
  return old && online ? (
    <div role="status" className="offline">
      <b>Orchard was started again and this page is from before.</b> {loses ? "Send what you are writing or copy it, then" : "Nothing is lost if you"}{" "}
      <button type="button" className="link" onClick={() => location.reload()}>load the page again</button>.
    </div>
  ) : null;
}
