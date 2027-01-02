import { useCallback, useEffect, useLayoutEffect, useRef, useState, type RefObject } from "react";
import { flushSync } from "react-dom";
import { cn } from "cn";
import type { Artifact, InputValue, Kind } from "../api/types.ts";
import { Button } from "../components/button.tsx";
import { Inert } from "../text/Text.tsx";
import { isField } from "../ui/focus.ts";
import { shifts } from "../ui/moved.ts";
import { answer, begin, hear, input, knowsLink, lookOf, looksNow, refuse, result } from "../ui/panel.ts";
import { alive, forget, wasLeft } from "../ui/stuck.ts";

/** What the owner's answer was, for the panel that suggested it. */
export type Answered = { state: "did" | "asked" | "refused" | "unsure" | "declined"; says: string };

/** `suggest` and `open` say whether Orchard shows its question. The owner's answer comes later. */
export interface Asks {
  suggest: (action: string, input: InputValue[], proposal: string | undefined, answered: (how: Answered) => void) => string | undefined;
  open: (url: string) => boolean;
  /** The title of an action of this artifact type. */
  named: (action: string) => string | undefined;
  look: () => void;
}

/** A panel has this long to say its first word. */
const PATIENCE = 6000;
/** A panel that is ready has this long to say how high it wants to be. */
const SETTLES = 300;
const LOWEST = 120;
const HIGHEST = 640;
/** As high as the owner can make a panel: all of it, but never more than fits on the screen with what stands around it. */
const largest = (wanted = Infinity) => Math.round(Math.min(wanted, innerHeight * 0.82));
/** A tap counts so long after the finger went up, in milliseconds. */
const RELEASES = 300;
/** More messages than this in a second are no conversation. */
const LOUD = 60;

/** How a frame holds a stranger's page. The Host's policy for it says the rest. */
export const CLOSED_FRAME = { sandbox: "allow-scripts", allow: "", referrerPolicy: "no-referrer" } as const;

const CLOSED = {
  left: "This page ended while the panel was open, so Orchard does not open it by itself again.",
  silent: "The panel did not answer.",
  took: "The panel took the keyboard while you were typing somewhere else, so Orchard closed it. What you typed is still there, but one letter may be missing.",
  loud: "The panel sent more messages than anybody can read, so Orchard closed it.",
  closed: "You closed the panel.",
} as const;
type Why = keyof typeof CLOSED;

/**
 * The artifact type's own page in a closed frame. It gets one artifact and can only ask; whatever it asks is decided outside
 * of it. The panel says how high it wants to be before anybody sees it. After that nothing around it moves because of it,
 * and before that nothing moves while the owner presses: what is below would slip away, and the browser drops their tap.
 */
export function Panel({ artifact, kind, asks }: { artifact: Artifact; kind: Pick<Kind, "id" | "title">; asks: Asks }) {
  const { panel } = artifact;
  const which = `${kind.id} ${panel?.version}`;
  const [closed, close] = useState<Why | undefined>(() => (wasLeft(which) ? "left" : undefined));
  /** It closes without a tap of the owner, and what stands below it moves up. */
  const ends = useCallback((why: Why) => shifts(() => flushSync(() => close(why))), []);
  const [large, setLarge] = useState(false);
  const [more, setMore] = useState(true);
  const [tries, again] = useState(0);
  if (!panel) return null;
  return (
    <section aria-label={`Panel by ${kind.id}`} className="grid grid-cols-[minmax(0,1fr)] overflow-clip rounded-lg border border-input">
      <div className="flex min-h-9 flex-wrap items-center gap-x-3 gap-y-0.5 border-b border-border bg-muted py-0.5 pr-1 pl-3 text-xs text-muted-foreground">
        <p className="min-w-0 flex-1 py-1">Panel by <b className="font-semibold text-foreground"><Inert text={kind.id} /></b></p>
        {!closed && <span className="flex">
          <Button variant="ghost" size="sm" className={cn(!large && !more && "invisible")} onClick={() => setLarge(!large)}>{large ? "Smaller" : "Larger"}</Button>
          <Button variant="ghost" size="sm" aria-label="Close this view" onClick={() => close("closed")}>Close</Button>
        </span>}
      </div>
      {closed ? (
        <div className="grid justify-items-start gap-2.5 px-3 py-3.5">
          <p role="status">{CLOSED[closed]} Everything else on this page works without it.</p>
          <Button variant="outline" onClick={() => { forget(which); again(tries + 1); close(undefined); }}>{closed === "closed" ? "Open the panel" : "Open it all the same"}</Button>
        </div>
      ) : <Frame key={`${artifact.id} ${which} ${tries}`} which={which} name={`Panel by ${kind.id}`} artifact={artifact} asks={asks} large={large} close={ends} setMore={setMore} />}
    </section>
  );
}

/** What the panel asked for while nobody could say whether the owner tapped in it. */
interface Wish { what: string; look: () => void; no: () => void }
const BUSY = "Orchard is asking something already.";

function Frame({ which, name, artifact, asks, large, close, setMore }: { which: string; name: string; artifact: Artifact; asks: Asks; large: boolean; close: (why: Why) => void; setMore: (more: boolean) => void }) {
  const frame = useRef<HTMLIFrameElement>(null);
  // Another address for the same file is no reason to begin again.
  const [address] = useState(artifact.panel!.address);
  const [ready, setReady] = useState(false);
  const [height, setHeight] = useState(416);
  /** What it said last. It only counts for how large "Larger" is, from the owner's next tap on. */
  const [wanted, setWanted] = useState<number>();
  useEffect(() => { setMore(largest(wanted) > height); }, [setMore, wanted, height]);
  const now = useRef({ artifact, asks, ready: false, settled: false });
  useLayoutEffect(() => { Object.assign(now.current, { artifact, asks }); });

  const tap = useTap();
  const [wish, setWish] = useState<Wish>();
  const offered = useRef<Wish>(undefined);
  const offer = useCallback((next: Wish | undefined) => { offered.current = next; setWish(next); }, []);

  const send = useCallback((message: object) => frame.current?.contentWindow?.postMessage(message, "*"), []);
  const box = () => ({ width: frame.current?.clientWidth ?? 0, height: frame.current?.clientHeight ?? 0 });

  useEffect(() => alive(which), [which]);

  // It begins anew with every page that loads in the frame, also one that the panel went to itself.
  const [loads, loaded] = useState(0);
  const words = useRef({ ready: 0, before: 0 });
  const onLoad = () => {
    // A quick panel is ready before its page has loaded.
    const { ready: said, before } = words.current;
    now.current.ready = said > before;
    words.current.before = said;
    loaded((n) => n + 1);
  };
  const since = useRef(0);
  useEffect(() => {
    // Its first page has this long to load, and then this long to answer. Until its height is settled, another page in the
    // frame gets no time of its own: so long everything below can still move.
    if (loads < 2 || now.current.settled) since.current = performance.now();
    const timer = setTimeout(() => { if (!now.current.ready) close("silent"); }, since.current + PATIENCE - performance.now());
    return () => clearTimeout(timer);
  }, [loads, close]);

  useEffect(() => {
    const heard: number[] = [];
    let looked = 0;
    let settled = false;
    let settles: ReturnType<typeof setTimeout> | undefined;
    // Browsers draw nothing in a frame that is out of sight, so a panel that measures itself while it is drawn cannot say
    // its height there. It gets its time once it is in sight, and one that said its height does not need that.
    let [begun, said, inSight] = [false, false, false];
    // Without a tap in it, a panel could put one question after the other before the owner. So then it only says what it wants.
    const want = (what: string, id: string | number, look: () => void) => {
      if (offered.current) return send(refuse(id, BUSY));
      if (tap.inside()) return look();
      offer({ what, look, no: () => send(answer(id, { state: "declined", says: "" })) });
    };
    let pressed = false;
    let released: ReturnType<typeof setTimeout> | undefined;
    let waits: (() => void)[] = [];
    const still = (then: () => void) => { if (pressed) waits.push(then); else then(); };
    const press = ({ button }: PointerEvent) => { if (button === 0) { clearTimeout(released); pressed = true; } };
    const release = ({ type, target }: Event) => {
      if (type === "blur" && target !== window) return; // The press itself takes the focus from something.
      clearTimeout(released);
      released = setTimeout(() => { pressed = false; const all = waits; waits = []; all.forEach((then) => then()); }, RELEASES);
    };
    // After some menus of the system no release comes.
    const ends = ["pointerup", "pointercancel", "contextmenu", "blur"] as const;
    addEventListener("pointerdown", press, true);
    for (const end of ends) addEventListener(end, release, true);
    const settle = (): void => { settled = now.current.settled = true; still(() => setReady(true)); };
    const next = () => {
      if (settled || !begun) return;
      if (said || inSight) settles ??= setTimeout(settle, SETTLES);
      else { clearTimeout(settles); settles = undefined; }
    };
    const sight = new IntersectionObserver((all) => { inSight = all.at(-1)!.isIntersecting; next(); });
    sight.observe(frame.current!);
    const listen = ({ source, data }: MessageEvent) => {
      if (!frame.current || source !== frame.current.contentWindow) return;
      const at = performance.now();
      while (heard.length && heard[0]! < at - 1000) heard.shift();
      if (heard.push(at) > LOUD) return close("loud");
      const asked = hear(data);
      if (!asked) return;
      const { artifact: of, asks: ask } = now.current;
      switch (asked.what) {
        case "start": return send(begin(asked.id, lookOf(), box(), navigator.language));
        case "ready":
          now.current.ready = true;
          words.current.ready += 1;
          begun = true;
          next();
          send(input);
          return send(result(of));
        case "size":
          // Before the height, because that asks for it as it is drawn.
          setWanted(Math.ceil(asked.height));
          // Drawn at once: left to React, it would come a moment later, and by then the owner can be pressing.
          if (!settled) still(() => shifts(() => flushSync(() => setHeight(Math.round(Math.min(HIGHEST, Math.max(LOWEST, asked.height)))))));
          said = true;
          return next();
        case "ping": return send(answer(asked.id));
        case "look":
          // Whoever looks all the time would run the artifact type's program all the time.
          if (at - looked < 10_000 && looked) return send(refuse(asked.id, "Orchard looked a moment ago."));
          looked = at;
          ask.look();
          return send(answer(asked.id));
        case "link": {
          const { id, url } = asked;
          if (!knowsLink(of, url)) return send(refuse(id, "Orchard only opens an address that stands in the artifact."));
          return want("open an address", id, () => { if (ask.open(url)) send(answer(id)); else send(refuse(id, BUSY)); });
        }
        case "suggest": {
          const { id, action, input: values, proposal } = asked;
          const title = ask.named(action);
          if (title === undefined) return send(refuse(id, "This artifact type has no such action."));
          return want(`“${title}”`, id, () => {
            const no = ask.suggest(action, values, proposal, (how) => send(answer(id, how)));
            if (no !== undefined) send(refuse(id, no));
          });
        }
        case "nothing": return asked.id === undefined ? undefined : send(refuse(asked.id, asked.why, asked.code));
      }
    };
    addEventListener("message", listen);
    return () => {
      removeEventListener("message", listen);
      removeEventListener("pointerdown", press, true);
      for (const end of ends) removeEventListener(end, release, true);
      sight.disconnect();
      clearTimeout(settles);
      clearTimeout(released);
    };
  }, [send, close, tap, offer]);

  // Everything it shows can be old now.
  const { reading, version, readAt, state, data, entries, actions } = artifact;
  useEffect(() => { if (now.current.ready) send(result(now.current.artifact)); }, [send, reading, version, readAt, state, data, entries.length, actions.length]);

  useEffect(() => {
    const tell = () => { if (now.current.ready) send(looksNow(lookOf(), box())); };
    const look = new MutationObserver(tell);
    look.observe(document.documentElement, { attributes: true, attributeFilter: ["data-scheme", "data-theme"] });
    const size = new ResizeObserver(tell);
    size.observe(frame.current!);
    const dark = matchMedia("(prefers-color-scheme: dark)");
    dark.addEventListener("change", tell);
    return () => { look.disconnect(); size.disconnect(); dark.removeEventListener("change", tell); };
  }, [send]);

  // The policy of the page allows no style in the markup.
  const around = useRef<HTMLDivElement>(null);
  const full = useRef(wanted);
  useLayoutEffect(() => { full.current = wanted; });
  useLayoutEffect(() => { around.current!.style.height = large ? `${Math.max(height, largest(full.current))}px` : `${height}px`; }, [height, large]);
  const shield = useShield(frame, () => close("took"));
  return (
    <div ref={around} className={"relative"}>
      <iframe
        ref={frame} {...CLOSED_FRAME} src={address} title={name} onLoad={onLoad}
        data-shown={ready || undefined}
        className={cn("block size-full border-0 bg-transparent", !ready && "pointer-events-none opacity-0")}
      />
      {wish && (
        <div role="status" className="absolute inset-x-0 top-0 z-1 flex flex-wrap items-center gap-x-3 gap-y-1.5 border-b border-border bg-popover px-3 py-2 shadow-sm">
          <p className="min-w-0 flex-1">The panel wants to <Inert text={wish.what} />.</p>
          <span className="flex gap-1.5">
            <Button variant="outline" size="sm" onClick={() => { offer(undefined); wish.look(); }}>Look at it…</Button>
            <Button variant="ghost" size="sm" onClick={() => { offer(undefined); wish.no(); }}>No</Button>
          </span>
        </div>
      )}
      <div ref={shield} hidden className="absolute inset-0" data-slot="shield" />
      {!ready && <p className="absolute inset-0 grid place-content-center text-muted-foreground" aria-busy="true">Opening the panel…</p>}
    </div>
  );
}

/** No browser counts a tap for longer than this, with a little to spare. */
const COUNTS = 5200;

/**
 * Whether the owner surely tapped in the panel a moment ago. The browser only says that they tapped somewhere on the page,
 * and a panel can take the keyboard by itself. But if the last tap outside of it is over, one that still counts was inside.
 */
function useTap() {
  const [tap] = useState(() => {
    let outside = performance.now();
    return { outside: () => { outside = performance.now(); }, inside: () => (navigator.userActivation?.isActive ?? false) && performance.now() - outside > COUNTS };
  });
  useEffect(() => {
    document.addEventListener("pointerdown", tap.outside, true);
    document.addEventListener("keydown", tap.outside, true);
    return () => {
      document.removeEventListener("pointerdown", tap.outside, true);
      document.removeEventListener("keydown", tap.outside, true);
    };
  }, [tap]);
  return tap;
}

/**
 * Once somebody tapped in a panel, no browser keeps it from taking the keyboard later, and what the owner types
 * somewhere else would go to it. So while they type, an invisible pane lies over the panel. Moving the mouse onto it, or a
 * tap, takes it away. If the keyboard goes into the panel although it is there, the panel took it. A key that falls into
 * the moment before the page takes it back goes to the panel. No browser lets a page prevent that, also not with `inert`.
 */
function useShield(frame: RefObject<HTMLIFrameElement | null>, took: () => void) {
  const pane = useRef<HTMLDivElement>(null);
  const taken = useRef(took);
  useLayoutEffect(() => { taken.current = took; });
  useEffect(() => {
    let field: HTMLElement | undefined;
    const up = (one: Element | null) => {
      if (!isField(one)) return;
      field = one;
      pane.current!.hidden = false;
    };
    const down = () => {
      field = undefined;
      if (pane.current) pane.current.hidden = true;
    };
    const focus = ({ target }: FocusEvent) => (target instanceof Element && isField(target) ? up(target) : down());
    const key = ({ key: which, target }: KeyboardEvent) => (which === "Tab" ? down() : up(target as Element));
    const move = ({ pointerType, movementX, movementY }: PointerEvent) => { if (pointerType === "mouse" && (movementX || movementY)) down(); };
    const press = () => { (document.activeElement as HTMLElement | null)?.blur(); down(); };
    const lost = () => {
      if (!field || document.activeElement !== frame.current) return;
      const back = field;
      down();
      back.focus({ preventScroll: true });
      taken.current();
    };
    up(document.activeElement);
    const own = pane.current!;
    document.addEventListener("focusin", focus);
    document.addEventListener("keydown", key, true);
    own.addEventListener("pointermove", move);
    own.addEventListener("pointerdown", press);
    addEventListener("blur", lost);
    return () => {
      document.removeEventListener("focusin", focus);
      document.removeEventListener("keydown", key, true);
      own.removeEventListener("pointermove", move);
      own.removeEventListener("pointerdown", press);
      removeEventListener("blur", lost);
    };
  }, [frame]);
  return pane;
}
