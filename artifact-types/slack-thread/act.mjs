// Writes into one thread. Slack compares no version, so each action reads the thread right before.
import { isOwn, Refused } from "./slack.mjs";
import { accountOf, channelOf, isDeleted, MARK, read, versionOf } from "./look.mjs";
import { calling, calls, callsEverybody, emojiName, short, signsOf, written } from "./words.mjs";

/** Slack can make several messages of a longer one. */
const LONGEST = 4000;

let sent = false;
function write(at, ...request) {
  sent = true;
  return at.post(...request);
}

function no(why) {
  throw new Refused(why);
}

/** Before anything else reads the text, because only Slack's own number of characters counts. */
function fits(text) {
  if (text.length > LONGEST) no(`The answer is too long. Slack takes ${LONGEST} characters in one message, and this one has ${text.length} there.`);
  return text;
}

async function answer({ at, info, channel, root, messages, operation, input }, text) {
  if (!input.text.trim()) no("The answer has no words.");
  if (isDeleted(messages, root)) no("The first message of the thread was deleted, so nobody would find an answer.");
  const { ts, message, channel: where } = await write(at, "chat.postMessage", {
    channel, thread_ts: root, text, reply_broadcast: false, unfurl_links: false, unfurl_media: false,
    metadata: { event_type: MARK, event_payload: { operation, ...signsOf(input.text) } },
  });
  if (!ts || where !== channel || message?.thread_ts !== root) throw new Error("Slack took the answer, but does not say that it stands in this thread.");
  // If somebody else wrote as well, the next look has another version than this one.
  return { entry: `message-${ts}`, ...(message.text && { version: versionOf(at, info, [...messages, { ...message, ts }]) }) };
}

const actions = {
  async answer(all) {
    const text = fits(written(all.input.text));
    if (calls(all.input.text)) no("This text calls everybody or a group, with a word such as @here or @channel. Only you can do that, with the action “Answer and call everybody”.");
    return { says: "The answer is there.", ...await answer(all, text) };
  },

  async call(all) {
    fits(written(all.input.text));
    if (!callsEverybody(all.input.text)) no("This text calls nobody. Write @here, @channel or @everyone in it, in small letters and as a word of its own, or choose “Answer”.");
    return { says: "The answer is there, and Slack was asked to tell everybody.", ...await answer(all, fits(calling(all.input.text))) };
  },

  async react({ at, channel, messages, input: { message, emoji } }) {
    const name = emojiName(emoji) ?? no(`Write the name that “${short(emoji)}” has in Slack, such as :eyes:. You see it there if you point at the emoji.`);
    const { ts } = messages.find((one) => `message-${one.ts}` === message && one.subtype !== "tombstone") ?? no("This message is not in the thread any more.");
    try {
      await write(at, "reactions.add", { channel, timestamp: ts, name });
    } catch (error) {
      if (error.code !== "already_reacted") throw error;
      return { says: `Your reaction :${name}: was there already.` };
    }
    return { says: `Your reaction :${name}: is there.` };
  },
};

export async function act(team, channel, root, { artifact: { version }, action, input, operation }) {
  try {
    const at = await accountOf(team);
    const messages = await read(at, channel, root);
    // As late as possible, because the answer goes to whoever is there now.
    const info = await channelOf(at, channel);
    if (versionOf(at, info, messages) !== version) no("Something is different since you looked: a message of the thread, who can read the channel, or the account that writes.");
    return { did: await actions[action]({ at, info, channel, root, messages, operation, input }) };
  } catch (error) {
    return sent && !(error instanceof Refused) ? { unsure: error.message } : { refused: error.message };
  }
}

export async function didIt(team, channel, root, { action, input, operation }) {
  try {
    const at = await accountOf(team);
    const messages = await read(at, channel, root);
    if (action === "react") {
      const name = emojiName(input.emoji);
      const reactions = messages.find(({ ts }) => `message-${ts}` === input.message)?.reactions ?? [];
      if (reactions.some((one) => emojiName(one.name) === name && one.users?.includes(at.user))) return { did: { says: `Your reaction :${name}: is there.` } };
    } else {
      const mine = messages.find((one) => one.metadata?.event_type === MARK && one.metadata.event_payload?.operation === operation && isOwn(at, one));
      if (mine) return { did: { says: "The answer is there.", entry: `message-${mine.ts}` } };
    }
    return { unsure: "Slack shows no sign of it. It can still have happened, so look there before you try again." };
  } catch (error) {
    return { unsure: error.message };
  }
}
