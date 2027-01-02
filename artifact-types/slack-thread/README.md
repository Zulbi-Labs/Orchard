# Slack thread

One message in a channel of Slack, with its answers. [artifact-type.json](artifact-type.json) says what it reads and changes, for an owner. This page has the sign-in, and what somebody needs who changes the artifact type.

**Nobody tried it against a real Slack yet.** It is written from Slack's documentation, and its tests ask a [small stand-in](stand-in.mjs) with answers as they stand there. [What to try first](#what-to-try-first).

It does not read whole channels, search, or read or write direct messages.

## The sign-in

The artifact type asks for a token by running `orchard-slack-sign-in`. **You write this small program yourself,** because only you know where your token is. It prints the token in one line. For more than one workspace, put `;` between the tokens. Slack itself says which workspace a token is for. The first token of a workspace counts. **If Slack does not accept one, those behind it are not tried,** because the next one could write under another name. The artifact type then says which one it is.

1. [Make an app](https://api.slack.com/apps) for your workspace, from this manifest. The two scopes with `groups` are only for private channels, so leave them out if you do not need them.

   ```yaml
   display_information: { name: Orchard }
   features: { bot_user: { display_name: Orchard } }
   oauth_config:
     scopes:
       bot: ["channels:history", "channels:read", "groups:history", "groups:read", "users:read", "chat:write", "reactions:write"]
   ```

2. Install it, and take the “Bot User OAuth Token”. It begins with `xoxb-`.
3. Invite the app to each channel whose threads you link: `/invite @Orchard`.
4. Put the token into the keyring of your computer. Both commands ask for it, so it does not stand in the history of your terminal:

   ```sh
   secret-tool store --label "Slack for Orchard" service orchard-slack     # Linux
   security add-generic-password -s orchard-slack -a slack -w              # macOS
   ```

5. Save this as `orchard-slack-sign-in` in a folder of your `PATH`, and make it executable:

   ```sh
   #!/bin/sh
   # On macOS: exec security find-generic-password -s orchard-slack -w
   exec secret-tool lookup service orchard-slack
   ```

| Scope | What for |
|---|---|
| `channels:history`, `groups:history` | The messages of the thread |
| `channels:read`, `groups:read` | The name of the channel, and whether it is private, shared or closed |
| `users:read` | The names. Messages only have numbers. |
| `chat:write`, `reactions:write` | The actions. Without them the artifact type reads all the same. |

**A token of a person (`xoxp-`) works too, and then everything is written in the name of that person.** Each question says so, such as “appears as kim (a person, not an app)”, and no rule allows an answer or a reaction that way. An app is the better choice.

**Make your own app, and do not take one that somebody offers to others.** Since 29 May 2025 Slack gives apps that are offered outside of its Marketplace 15 messages at once and one such question in a minute. An app of your own workspace keeps 50 and more. With the low limit a thread of more than 15 messages cannot be read, and the artifact type says why. **Shorter ones can be read, but hardly acted on:** Orchard looks right before an action and the program reads once more, and only one of them gets an answer in that minute.

## What the words mean at Slack

| Here | At Slack |
|---|---|
| The ID | The team, the channel and the `ts` of the first message. The link of an answer finds the same thread. |
| `start` | `deleted` if the answers are there and the first message is not. |
| `answers`, `answered_by` | The messages after the first one. Deleted ones are not there any more. |
| `shared` | `is_ext_shared` or `is_pending_ext_shared`: the channel is shared with another company, or one was invited. **It does not see guests.** A guest of your workspace can be from anywhere and read the channel, also if this says no. |
| `closed` | `is_archived` or `is_frozen`. |
| `as_app` | `auth.test` names a `bot_id` for the token. |
| `calls_without_you` | Always no. `call` wants a yes in each rule, so no rule can ever allow it. |
| `version` | No number of Slack's, because it has none. It is a digest of the account that writes, of whether the channel is private or shared, also inside your own organization, and of all messages as Slack keeps them: time, author, text, files, the time of an edit, and what an app shows besides its text. Names and reactions are not in it. |

## What is surprising

- **`answer` refuses `@here`, `@channel`, `@everyone` and marks of groups,** whoever sends it. In a link or an e-mail address they are no call, for `call` neither. `call` is an action of its own for them, and its question says that everybody there gets a notice. An agent can only prepare it as a draft for the owner.
- **`@kim`, `@cooks` and links stay signs.** The artifact type escapes `&`, `<` and `>`, so a text cannot mention anybody. Slack still reads its own simple marks, such as `*bold*`.
- **Slack says no with 200 and `ok: false`.** After a message was sent only a word that surely means no counts as one. After `internal_error`, `fatal_error`, a word that this program does not know, or any other number than 200 and 429, nobody knows.
- **An answer is never sent twice.** It carries the number of the operation as metadata, and only that proves after a lost answer that it was written. The mark counts only at a message of this account, because **other apps in the workspace can read it** and could copy it.
- **Slack gives 🍳 back as `:fried_egg:`.** Then Orchard would not know its own words. So the metadata also has the emoji of the text, one after the other, and a digest of the text. They are put back only if that gives exactly the words that were sent. In a text such as `a:b🍳` nobody can tell them apart, and then Slack's text stands there.
- **For a reaction the proof is that yours is there.** The list of people at a reaction can be incomplete, and if you are missing in it, nobody knows.
- **Slack compares no version.** The artifact type reads the thread and the channel right before it writes, and what somebody changes in the second between is not noticed.
- **A thread is never `gone`.** Slack has one word for a thread that was deleted and for one that it does not show.
- **The name of an app is that of its registration.** Slack lets an app write under any name, such as that of a colleague. The artifact type does not show that one.
- **“(of another workspace)” stands behind a name** if the person is not from this one. There anybody can call themselves like a colleague of yours.
- **Whoever edited a message is its author here,** because the words are theirs then.
- **If one name cannot be read now, the whole reading is unknown.** Otherwise each text with that name would look edited. A new name of a person still does that to the texts that mention them. After 60 people the rest have only their numbers.
- **A thread of more than 200 messages has only the newest 200 as entries.** The first one still stands in the panel. With more than 4,000 the artifact type reads nothing and says so.
- **What only Slack can draw is named, and not shown:** files by their name, and blocks without a text as “(something that only Slack can show)”. If Slack shows more than the text of a message, or something else, the entry says “(Slack shows more of this message)”. A change of that is another version, but its words stand only in Slack. That is so for each block and attachment that the artifact type cannot explain, such as a forwarded message.
- **Only two things beside a text do not count:** the same words once more as `rich_text`, and the preview of a link, because it comes later. It is one only if a person wrote exactly that link, and it does not lead to Slack.

## `data` for a panel

| Name | One item, or the value |
|---|---|
| `start` | The first message in the shape of an entry, or `null` if it was deleted. In a long thread it is older than the oldest entry that is here. |
| `reactions` | `message` (the ID of the entry), `name`, `count`. 500 at most. |

## What nobody proved

The documentation leaves this open:

- What is there instead of a first message that was deleted. It only says that the answers stay, with a placeholder that people see. The artifact type takes the `tombstone` that people describe, and also a list without the first message.
- Whether the `ts` of an answer gives the whole thread or only that answer. The artifact type takes both.
- That metadata comes back with these scopes alone, and exactly as it was sent. If not, a lost answer stays unknown, and an answer with an emoji looks like somebody else's.
- What else Slack changes in a text: spaces, long lists or addresses without `https://`. If a word is different, Orchard shows its own answer as somebody else's.
- How a preview and a forwarded message look. The documentation has no word about `from_url`, `is_share` and `is_msg_unfurl`, and programs that read messages show them. If `from_url` is missing or written differently, a preview is another version, and the message looks edited once.
- How `text` writes down a list or a quote that `rich_text` has. If it is not what the artifact type expects, the entry says that Slack shows more, although it does not.
- That a deleted file has the `mode` `tombstone` or `is_tombstoned`. If not, it is not noticed.
- That the answer to `chat.postMessage` names the thread. The example in the documentation is no answer in a thread. If it does not, each answer is unknown at first and then found by its mark.
- That it has the text as a later look has it. If not, the version that the artifact type names does not fit, and Orchard again takes its own answer for somebody else's.
- The address of links in an Enterprise organization, such as `acme.enterprise.slack.com`. The artifact type then asks Slack for its own link of that message and compares the address.
- A channel that is shared with another company has the same number there. That a private one can get a new number when it is shared is documented, and then the link has to be added again.
- Whether an app sees people of another company with their names.
- That a public channel cannot be read without an invitation. If it can, the first answer fails with a sentence that says so.
- The names of the emoji. The artifact type translates about twenty. For another one you write the name, such as `:fried_egg:`.
- GovSlack (`slack-gov.com`) is not supported.

### What to try first

With a thread in a channel where nothing matters, in this order:

1. Link the first message, and then an answer in the same thread. Both have to be the same artifact.
2. Write an answer with an empty line, `<b>`, `&`, a link, `@kim` and an emoji. In Orchard it has to have exactly these words and be named as its own. Nobody may get a notice.
3. Write something in Slack while Orchard's question is open, and say yes.
4. Add a reaction, twice.
5. Delete the first message, and look again.
6. Take the app out of the channel, look again, and try to answer.
7. Only in a channel with nobody else: `call` with `@here`.

## Where the facts are from

- Methods: [conversations.replies](https://docs.slack.dev/reference/methods/conversations.replies), [conversations.info](https://docs.slack.dev/reference/methods/conversations.info), [chat.postMessage](https://docs.slack.dev/reference/methods/chat.postMessage), [reactions.add](https://docs.slack.dev/reference/methods/reactions.add), [reactions.get](https://docs.slack.dev/reference/methods/reactions.get), [auth.test](https://docs.slack.dev/reference/methods/auth.test), [users.info](https://docs.slack.dev/reference/methods/users.info), [bots.info](https://docs.slack.dev/reference/methods/bots.info), [chat.getPermalink](https://docs.slack.dev/reference/methods/chat.getPermalink)
- [How a text is written and escaped](https://docs.slack.dev/messaging/formatting-message-text), [metadata](https://docs.slack.dev/messaging/message-metadata), [reading messages](https://docs.slack.dev/messaging/retrieving-messages), [changing them](https://docs.slack.dev/messaging/modifying-messages), [messages and their edits](https://docs.slack.dev/reference/events/message), [`rich_text`](https://docs.slack.dev/reference/block-kit/blocks/rich-text-block), [previews of links](https://docs.slack.dev/messaging/unfurling-links-in-messages)
- [The web API and `ok: false`](https://docs.slack.dev/apis/web-api/), [pages](https://docs.slack.dev/apis/web-api/pagination), [limits and `Retry-After`](https://docs.slack.dev/apis/web-api/rate-limits), [the lower limits since 2025](https://docs.slack.dev/changelog/2025/05/29/rate-limit-changes-for-non-marketplace-apps)
- [Tokens](https://docs.slack.dev/authentication/tokens), [channels, private and shared](https://docs.slack.dev/apis/web-api/using-the-conversations-api), [Slack Connect](https://docs.slack.dev/apis/slack-connect), [large organizations](https://docs.slack.dev/enterprise/developing-for-enterprise-orgs)

## Try it

```sh
orchard check-artifact-type artifact-types/slack-thread
node artifact-types/slack-thread/check.mjs
```

`check-artifact-type` plays the recorded cases. `check.mjs` asks the same program about a Slack that remembers what was written. It has what a record cannot show, breaks each rule on purpose to see that a test notices, and looks that no token gets out. After a change, `node artifact-types/slack-thread/record.mjs` writes the cases anew, and you read what is different.
