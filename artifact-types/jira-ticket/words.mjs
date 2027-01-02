// Between plain text and Atlassian's document format, in which the Cloud keeps descriptions and comments.
const time = (stamp) => {
  // The documentation shows seconds, and other programs write milliseconds.
  const date = new Date(Number(stamp) * (Number(stamp) < 1e11 ? 1000 : 1));
  return Number.isNaN(date.getTime()) ? "(a date)" : date.toISOString().slice(0, 10);
};
const ALONE = {
  hardBreak: () => "\n",
  rule: () => "---",
  mention: ({ text, id }) => text || `@${id}`,
  emoji: ({ text, shortName }) => text || shortName,
  status: ({ text }) => `[${text}]`,
  date: ({ timestamp }) => time(timestamp),
  media: ({ alt }) => (alt ? `(the file ${alt})` : "(a file)"),
  mediaInline: ({ alt }) => (alt ? `(the file ${alt})` : "(a file)"),
  inlineCard: ({ url }) => url || "(a link)",
  blockCard: ({ url }) => url || "(a link)",
  embedCard: ({ url }) => url || "(a link)",
};
const ONE_LINE = ["paragraph", "heading", "codeBlock", "caption", "taskItem", "decisionItem"];

/** What a person reads there. A server of one's own has a text already. */
export function plain(node) {
  if (!node || typeof node === "string") return node ?? "";
  const { type, text, attrs = {}, marks = [], content } = node;
  if (type === "text") {
    // A link can say one address and go to another one.
    const to = marks.find((mark) => mark.type === "link")?.attrs?.href;
    return to && to !== text ? `${text} (${to})` : text ?? "";
  }
  if (Object.hasOwn(ALONE, type)) return ALONE[type](attrs) ?? "";
  const box = type === "taskItem" || type === "blockTaskItem" ? (attrs.state === "DONE" ? "[x] " : "[ ] ") : "";
  if (!content) return type === "doc" || type === "tableCell" || ONE_LINE.includes(type) ? box : "(something that only Jira can show)";
  const inside = content.map(plain);
  if (ONE_LINE.includes(type)) return box + inside.join("");
  // The title of a part that opens.
  if (attrs.title) inside.unshift(attrs.title);
  if (type === "listItem") return `- ${inside.join("\n")}`;
  return box + inside.join(type === "tableRow" ? " | " : "\n");
}

/** Text stays text: nothing in it becomes a link, a mention or a format. It is one paragraph, because `plain` then gives back exactly these lines, and Orchard knows its own words. */
export function written(text) {
  const line = (words, at) => [...(at ? [{ type: "hardBreak" }] : []), ...(words ? [{ type: "text", text: words }] : [])];
  return { type: "doc", version: 1, content: [{ type: "paragraph", content: text.replaceAll("\r\n", "\n").split("\n").flatMap(line) }] };
}

/** One line, because a name can hold what Orchard refuses in a place. */
export function short(text, most = 100) {
  const line = String(text).replace(/[\p{C}\p{Zl}\p{Zp}\p{Default_Ignorable_Code_Point}\s]+/gu, " ").trim();
  return line.length > most ? `${line.slice(0, most - 1)}…` : line;
}

/** Whether two names are the same to a person. */
export const same = (one, other) => one.normalize("NFC").trim().toLowerCase() === other.normalize("NFC").trim().toLowerCase();
