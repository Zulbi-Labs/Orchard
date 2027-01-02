// Between plain text and the way in which Slack writes a message.
import { createHash } from "node:crypto";

const SIGNS = { "&": "&amp;", "<": "&lt;", ">": "&gt;" };
const BACK = Object.fromEntries(Object.entries(SIGNS).map(([sign, code]) => [code, sign]));
const unescaped = (text) => text.replace(/&(?:amp|lt|gt);/g, (code) => BACK[code]);

/** Text stays text: nothing in it becomes a mention or the name of a link. */
export const written = (text) => text.replaceAll("\r\n", "\n").replace(/[&<>]/g, (sign) => SIGNS[sign]);

/** In a link or an e-mail address @here calls nobody. Each part begins only where no longer one could, so a long text takes no longer than its length. */
const WORD = "[\\p{L}\\p{N}-]+";
const ADDRESS = `https?:\\/\\/[^\\s<>]+|(?<![\\p{L}\\p{N}.-])${WORD}(?:\\.${WORD})+\\/[^\\s<>]+|(?<![\\p{L}\\p{N}._%+-])[\\p{L}\\p{N}][\\p{L}\\p{N}._%+-]*(?<!\\.)@${WORD}(?:\\.${WORD})+`;
const CALL = new RegExp(`${ADDRESS}|(?<![\\p{L}\\p{N}_./@-])@(?<call>here|channel|everyone)(?![\\p{L}\\p{N}_-])`, "gu");
/** With the words that call everybody. Only here they are more than signs. */
export function calling(text) {
  let [all, from] = ["", 0];
  for (const { 0: found, index, groups } of text.matchAll(CALL)) {
    all += written(text.slice(from, index)) + (groups.call ? `<!${groups.call}>` : written(found));
    from = index + found.length;
  }
  return all + written(text.slice(from));
}
export const callsEverybody = (text) => [...text.matchAll(CALL)].some(({ groups }) => groups.call);

/** Whether somebody could read it as a call to everybody or to a group, in whatever letters. */
export function calls(text) {
  const seen = text.normalize("NFKC").replace(/\p{Default_Ignorable_Code_Point}/gu, "").toLowerCase().replace(new RegExp(ADDRESS, "gu"), " ");
  return /(?<![\p{L}\p{N}])@\s*(here|channel|everyone|group)(?![\p{L}\p{N}])|<!\s*(here|channel|everyone|group|subteam)/u.test(seen);
}

const bare = (url) => url.replace(/^(https?:\/\/|mailto:|tel:)/i, "").replace(/\/$/, "");

/** What a person reads there. `nameOf` knows the people. What others typed cannot look like Slack's own marks, because Slack writes their < as &lt; */
export function plain(text, nameOf) {
  return unescaped(text.replace(/<([^<>]*)>/g, (_, mark) => {
    const [, what, label] = mark.match(/^([^|]*)\|?([^]*)$/);
    const [first, rest] = [what[0], what.slice(1)];
    if (first === "@") return `@${nameOf(rest)}`;
    if (first === "#") return `#${label || rest}`;
    if (first !== "!") return !label || bare(label) === bare(what) ? label || what : `${label} (${what})`;
    const [command, group] = rest.split("^");
    if (command === "subteam") return label ? `@${label.replace(/^@/, "")}` : `@${group}`;
    return ["here", "channel", "everyone"].includes(command) ? `@${command}` : label || `(${command})`;
  }));
}
/** The people that a text mentions. */
export const mentioned = (text) => [...text.matchAll(/<@([A-Z0-9]+)/g)].map(([, id]) => id);

const STYLES = { code: "`", strike: "~", italic: "_", bold: "*" };
const styled = (text, style = {}) => Object.entries(STYLES).reduce((all, [name, mark]) => (style[name] ? mark + all + mark : all), text);
const RICH = {
  rich_text: ({ elements }) => elements.map(rich).join("\n"),
  rich_text_section: ({ elements }) => elements.map(rich).join(""),
  rich_text_preformatted: ({ elements }) => `\`\`\`${elements.map(rich).join("")}\`\`\``,
  rich_text_quote: ({ elements }) => elements.map(rich).join("").replace(/^/gm, "&gt;"),
  rich_text_list: ({ elements, style, offset = 0 }) => elements.map((one, at) => (style === "ordered" ? `${offset + at + 1}. ` : "") + rich(one)).join("\n"),
  text: ({ text, style }) => styled(written(text), style),
  link: ({ url, text, style }) => styled(`<${written(url)}${text ? `|${written(text)}` : ""}>`, style),
  emoji: ({ name, skin_tone: tone }) => `:${name}:${tone ? `:skin-tone-${tone}:` : ""}`,
  user: ({ user_id: id, style }) => styled(`<@${id}>`, style),
  channel: ({ channel_id: id, style }) => styled(`<#${id}>`, style),
  usergroup: ({ usergroup_id: id }) => `<!subteam^${id}>`,
  broadcast: ({ range }) => `<!${range}>`,
  date: ({ fallback }) => written(fallback),
};
/** What it does not know makes it another text. */
const rich = (one) => RICH[one.type]?.(one) ?? "\0";
const bareText = (text) => plain(text.replace(/<(#\w+|!subteam\^\w+)\|[^<>]*>/g, "<$1>"), (id) => id)
  .replace(/[•◦▪]/gu, "").replace(/\s+/g, (space) => (space.includes("\n") ? "\n" : " ")).replace(/\n ?/g, "\n").replace(/^> /gm, ">").replace(/\s?```\s?/g, "```").replace(/\s/g, " ").trim();

/** Slack keeps what people write a second time in blocks. An app can write something else there, and people see only the blocks. */
export function saysTheSame(text, blocks) {
  try {
    return bareText(blocks.map(rich).join("\n")) === bareText(text);
  } catch {
    return false;
  }
}

/** The addresses that a text links to. */
export const linked = (text) => [...text.matchAll(/<(https?:[^<>|]*)/g)].map(([, url]) => unescaped(url));

const digest = (text) => createHash("sha256").update(text.replaceAll("\r\n", "\n").trim()).digest("hex");
/** Slack gives 🍳 back as `:fried_egg:`. So an answer of Orchard's own carries its signs along, one after the other, and a digest of the whole text. */
const EMOJI = /:[\p{L}\p{N}_+'\-]+:(?::skin-tone-[2-6]:)?|\p{RGI_Emoji}|\p{Extended_Pictographic}/gv;
export const signsOf = (text) => ({ signs: text.match(EMOJI)?.join(" ") ?? "", words: digest(text) });
/** The words that were sent, and nothing if that does not give exactly them. Otherwise somebody edited them, or a sign stood where nobody can tell it from the text. */
export function withSigns(text, { signs, words } = {}) {
  const all = String(signs).split(" ");
  const before = text.replace(EMOJI, () => all.shift() ?? "");
  return digest(before) === words ? before : undefined;
}

const NAMES = { "👍": "+1", "👎": "-1", "👀": "eyes", "✅": "white_check_mark", "❌": "x", "🎉": "tada", "❤": "heart", "🙏": "pray", "🙌": "raised_hands", "👏": "clap", "👋": "wave", "🚀": "rocket", "🔥": "fire", "💯": "100", "😄": "smile", "😂": "joy", "🤔": "thinking_face", "➕": "heavy_plus_sign", "⚠": "warning", "👌": "ok_hand", "💪": "muscle" };
const SAME = { thumbsup: "+1", thumbsdown: "-1" };
/** The name of an emoji in Slack, or nothing. Slack has one for each, but its documentation has no list. */
export function emojiName(text) {
  const said = text.trim();
  const tone = said.match(/[\u{1F3FB}-\u{1F3FF}]/u)?.[0];
  const sign = NAMES[said.replace(/[\u{1F3FB}-\u{1F3FF}\uFE0F]/gu, "")];
  if (sign) return tone ? `${sign}::skin-tone-${tone.codePointAt(0) - 0x1F3FB + 2}` : sign;
  const [, name, skin = ""] = said.toLowerCase().match(/^:?([\p{L}\p{N}_+'-]+)(::skin-tone-[2-6])?:?$/u) ?? [];
  return name && (SAME[name] ?? name) + skin;
}

/** One line, because a name can hold what Orchard refuses in a place. */
export function short(text, most = 100) {
  const line = String(text).replace(/[\p{C}\p{Zl}\p{Zp}\p{Default_Ignorable_Code_Point}\s]+/gu, " ").trim();
  return line.length > most ? `${line.slice(0, most - 1)}…` : line;
}
