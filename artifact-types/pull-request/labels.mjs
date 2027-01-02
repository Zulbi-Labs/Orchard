// Tells whether a label says that nobody should merge a pull request, and who set it.

/** What a query has to ask for. A list that is cut off says so in `totalCount`. */
export const LABELS = `labels(first: 100) { totalCount nodes { name } }
  labeled: timelineItems(itemTypes: [LABELED_EVENT], last: 100) { nodes { ... on LabeledEvent { label { name } actor { login } } } }`;

/** `Do-Not-Merge`, `do_not_merge` and `DoNotMerge` are the same words. */
const words = (text) => text.replace(/['’]/g, "").replace(/(\p{Ll})(\p{Lu})/gu, "$1 $2").toLowerCase().split(/[^\p{L}\p{N}]+/u).filter(Boolean);
/** Only whole words that stand side by side, so `threshold` is no hold. Nobody has to part them, as in `donotmerge`. */
const says = (label, wanted) => {
  const all = words(wanted).join("");
  if (!all) return label.includes(wanted);
  const shown = words(label);
  return shown.some((_, from) => shown.some((_, to) => shown.slice(from, to + 1).join("") === all));
};

/** `on` is null if GitHub does not show every label. That is never a "no". */
export function heldBy(pr, hidden, settings) {
  // An entry can have no letter at all, such as a stop sign. A dash alone means none.
  const wanted = settings.hold_labels.split(",").map((one) => one.trim()).filter((one) => one && one !== "-");
  const shown = (pr.labels?.nodes ?? []).filter(Boolean).map(({ name }) => name);
  const holds = shown.filter((name) => wanted.some((one) => says(name, one)));
  if (holds.length) {
    const events = (pr.labeled?.nodes ?? []).filter(Boolean);
    const who = (name) => events.findLast(({ label }) => label?.name === name)?.actor?.login;
    return { on: true, by: holds.map((name) => `the label “${name}”, ${who(name) ? `set by ${who(name)}` : "and GitHub does not say who set it"}`).join("; ").slice(0, 2000) };
  }
  const whole = !hidden.has("labels") && pr.labels && shown.length === pr.labels.totalCount;
  return { on: whole ? false : null, by: null };
}
