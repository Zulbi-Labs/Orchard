// In Safari a panel shares its process with the page, so one that never ends freezes both and no line of Orchard's runs
// any more. What is left is to know it afterwards: while a panel is open this browser keeps a sign of life, and one that
// was left behind says that the page ended with it open. Then nobody opens that panel but the owner.

const KEY = "orchard-panels";
const BEAT = 1000;
/** A sign older than this was left behind. Another tab renews its own. */
const LEFT = 4 * BEAT;

type Signs = Record<string, number>;

function read(): Signs {
  try {
    const all: unknown = JSON.parse(localStorage.getItem(KEY) ?? "{}");
    return typeof all === "object" && all !== null ? Object.fromEntries(Object.entries(all).filter(([, at]) => typeof at === "number")) as Signs : {};
  } catch {
    return {};
  }
}

function write(change: (signs: Signs) => void): void {
  try {
    const signs = read();
    change(signs);
    if (Object.keys(signs).length) localStorage.setItem(KEY, JSON.stringify(signs));
    else localStorage.removeItem(KEY);
  } catch { /* Then nobody remembers it. */ }
}

/** Whether the page ended while the panel of this artifact type, with these files, was open. */
export const wasLeft = (panel: string, now = Date.now()): boolean => {
  const at = read()[panel];
  return at !== undefined && now - at > LEFT;
};

export const forget = (panel: string): void => write((signs) => void delete signs[panel]);

/** Keeps the sign while the panel is open. A page that is put away or closed takes it along. */
export function alive(panel: string): () => void {
  const beat = () => { if (!document.hidden) write((signs) => { signs[panel] = Date.now(); }); };
  const rest = () => (document.hidden ? forget(panel) : beat());
  const gone = () => forget(panel);
  beat();
  const timer = setInterval(beat, BEAT);
  document.addEventListener("visibilitychange", rest);
  addEventListener("pagehide", gone);
  return () => {
    clearInterval(timer);
    document.removeEventListener("visibilitychange", rest);
    removeEventListener("pagehide", gone);
    gone();
  };
}
