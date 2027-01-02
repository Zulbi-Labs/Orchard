# Jira ticket

Tickets in Atlassian's Jira: a site of its Cloud such as `acme.atlassian.net`, or a server of a company's own (Data Center). [artifact-type.json](artifact-type.json) says what it reads and changes, for an owner. This page has the sign-in, and what somebody needs who changes the artifact type.

**Nobody tried it against a real Jira yet.** It is written from Atlassian's documentation, and its tests ask a [small stand-in](stand-in.mjs) with answers as they stand there. [What to try first](#what-to-try-first).

## The sign-in

The artifact type asks for a token by running `orchard-jira-sign-in`. **You write this small program yourself,** because only you know where your token is. It prints one line without spaces and without a line break in it:

| Jira | What it prints |
|---|---|
| Cloud | `<token>,acme.atlassian.net,<your e-mail address>` |
| Cloud, with a token that has scopes | `<token>,acme.atlassian.net,<your e-mail address>,<cloud ID>` |
| A server of a company's own | `<token>,jira.cafe.example` or `<token>,jira.cafe.example/work` |

For more than one Jira, put `;` between them. Orchard knows the whole line as one token, and takes it out of what the artifact type says if it finds how the line begins. **So Orchard hides only the first token, and only because it stands first.** The artifact type itself takes each token out of the answers of its own Jira, and sends it only to the Jira that stands beside it.

1. Make the token. In the Cloud: [API tokens](https://id.atlassian.com/manage-profile/security/api-tokens) of your Atlassian account. It ends after a year at the latest. On a server: a personal access token in your profile. It can do what you can do there.
2. Put it into the keyring of your computer. Both commands ask for it, so it does not stand in the history of your terminal:

   ```sh
   secret-tool store --label "Jira for Orchard" service orchard-jira     # Linux
   security add-generic-password -s orchard-jira -a jira -w              # macOS
   ```

3. Save this as `orchard-jira-sign-in` in a folder of your `PATH`, and make it executable:

   ```sh
   #!/bin/sh
   # On macOS: token=$(security find-generic-password -s orchard-jira -w) || exit 1
   token=$(secret-tool lookup service orchard-jira) || exit 1
   echo "$token,acme.atlassian.net,kim@acme.example"
   ```

A token with scopes needs `read:jira-work`, `write:jira-work` and `read:jira-user`. The cloud ID stands at `https://acme.atlassian.net/_edge/tenant_info`. Requests with it go to `api.atlassian.com`.

If the program prints nothing for a Jira, the artifact type says so and sends nothing there.

## What the words mean at Jira

| Here | At Jira |
|---|---|
| `status` | The name of the state, whatever a company calls it. |
| `state` | The category of the state, and every workflow has only these three: `new` is `to_do`, `indeterminate` is `in_progress`, `done` is `done`. Any other one is unknown. |
| `moves` | The transitions that Jira offers for this ticket, this account and now, by the state that they lead to. If two lead to the same one, the name says the step too, such as `Served (Good)`. A step is never taken by its own name alone. Those that want a field are only in `data`. |
| `sprint` | The sprints that are not closed. The field has another number in each Jira, so the artifact type finds it by its type. Unknown if that Jira has none. |
| `release` | The fix versions. |
| `open_blockers`, `blocked_by` | Linked tickets that are not done, if the link has one of the words in the setting `blocked_by`. These are the words that you read at the link in Jira, so another language or a link type of your own needs its own ones. |
| `version` | No number of Jira's, because it has none. It is a digest of the title, description, state, person, type, priority, sprint, version, key and blockers. The description counts as Jira keeps it, with each checkbox. The order of blockers, sprints and versions does not count. Jira's own time of the last change is not used: a comment changes it too. |

No name of a state is fixed anywhere. For what a company does differently, see [the example of Acme](../../contracts/artifact/overrides/jira-acme.json).

## What is surprising

- **A ticket is never `gone`.** Jira answers the same for a deleted ticket and for one that this account may not see.
- **An old token looks like that as well.** Jira then answers as if to a stranger. So each run asks first whose token it is.
- **Jira compares no version.** The artifact type reads the ticket right before it changes it, and what somebody does in the second between goes under. For a step Jira itself still checks that it is offered.
- **A step that wants a field is refused, with the name of the field.** The artifact type does not guess a resolution. A field that has a value or a default is no obstacle.
- **A comment is never sent twice.** It carries a property `orchard.operation`, and a step carries the same in the history. Jira does not show it on its page, but whoever may see the ticket can read it through the REST API. Only this mark of the same account proves after a lost answer that it happened. Without it the answer is that nobody knows. Giving a ticket to somebody leaves no such mark, so there Orchard asks nothing and says that it is unknown.
- **Giving it to somebody needs exactly one hit.** In the Cloud the artifact type reads the search for people to its end, and then asks for each hit whether they may have the ticket. If there are more than Jira gives (1000 there, 100 on a server), it refuses. The Cloud can hide an e-mail address, and then only the full name finds the person.
- **Whoever edited a comment is its author here,** because the words are theirs then. The same holds for the description.
- **A comment stays plain text.** `@ana`, a link or `<b>` in it are only signs. On a server of one's own, Jira itself reads its wiki marks, such as `[~ana]`.
- **A link shows its address** if its words say another one.
- **After a limit nothing is asked any more** in that run, and Orchard hears when to go on. Atlassian holds up whoever goes on asking.
- **In a project for customers (Jira Service Management) they can read a comment too.**
- **The history can begin late.** An entry older than the newest 200, or than the part that a server of one's own gives, is left out, so nothing is missing between two that are here.

## `data` for a panel

| Name | One item, or the value |
|---|---|
| `moves` | `name` (the input of `move`), `step` (the name of the transition), `state`, `needs` with the names of the fields that only a person can fill in Jira. 100 at most. |
| `blockers` | `key`, `title`, `status`, `state` or `null`, `link`. Also those that are done. 100 at most. |
| `description` | The text of the ticket. It is an entry too, but in a long ticket it is older than the oldest entry that is here. |

## What nobody proved

The documentation leaves this open, or says it only for one of the two:

- The keys `new`, `indeterminate` and `done` stand in the documentation of Jira's Java classes. The one of the REST API only has examples, with others.
- That the number of a ticket stays after a move to another project. The artifact type keeps the number, and not the key.
- What Jira answers with a token that ran out. That it treats one like a stranger is from a bug report, [JRACLOUD-82932](https://jira.atlassian.com/browse/JRACLOUD-82932).
- That the property of a comment and the mark in the history come back as they were sent, above all on a server. If not, a lost answer stays unknown.
- That a step takes a required field from the ticket if it has a value there. If not, Jira refuses, and nothing happens.
- That a server gives the newest comments first with `orderBy=-created`. The artifact type notices if it does not, and then says that it cannot read a ticket with more than 200.
- That a comment keeps its empty lines as they were sent. If not, Orchard takes its own comment for somebody else's in other tasks.
- That the search of a server leaves out who may not have the ticket before it counts to 100, and that the one of the Cloud gives an empty page only at its end. The Cloud needs the right "Browse users and groups" for it, and gives nobody without it.
- That `updateAuthor` is only another one if somebody edited the comment.
- Which part of a long history a server gives.
- How a linked ticket looks that this account may not see. Without its state, `open_blockers` is unknown.
- Whether a date in a text has seconds or milliseconds. The artifact type takes both.
- That `?focusedCommentId=` leads to a comment.
- That a server writes a sprint as the text that Atlassian [wanted to remove from the Cloud](https://developer.atlassian.com/cloud/jira/platform/deprecation-notice-tostring-representation-of-sprints-in-get-issue-response/).

### What to try first

With a ticket in a project where nothing matters, in this order:

1. Link it. Compare its state, sprint, blockers and the steps with the page in Jira.
2. Write a comment with `@`, a link and an emoji. Then ask `https://acme.atlassian.net/rest/api/3/comment/<number>/properties/orchard.operation` in your browser for the mark.
3. Move it, also to a state that wants a resolution. Then look for `historyMetadata` in `/rest/api/3/issue/<key>/changelog`.
4. Change it in Jira while Orchard's question is open, and say yes.
5. Move it to another project, and look again.
6. Take the token away in Jira, and look again. It has to say that the sign-in ended, and not that the ticket is hidden.

## Where the facts are from

- Cloud, [REST API v3](https://developer.atlassian.com/cloud/jira/platform/rest/v3/intro/): [issues, transitions and changelogs](https://developer.atlassian.com/cloud/jira/platform/rest/v3/api-group-issues/), [comments](https://developer.atlassian.com/cloud/jira/platform/rest/v3/api-group-issue-comments/), [their properties](https://developer.atlassian.com/cloud/jira/platform/rest/v3/api-group-issue-comment-properties/), [people, and who can have a ticket](https://developer.atlassian.com/cloud/jira/platform/rest/v3/api-group-user-search/), [myself](https://developer.atlassian.com/cloud/jira/platform/rest/v3/api-group-myself/)
- [The document format](https://developer.atlassian.com/cloud/jira/platform/apis/document/structure/) of comments and descriptions
- [Limits](https://developer.atlassian.com/cloud/jira/platform/rate-limiting/), [sign-in with a token](https://developer.atlassian.com/cloud/jira/platform/basic-auth-for-rest-apis/), [tokens, their end and their scopes](https://support.atlassian.com/atlassian-account/docs/manage-api-tokens-for-your-atlassian-account/)
- Data Center: [REST API v2 of 9.12](https://docs.atlassian.com/software/jira/docs/api/REST/9.12.0/), [personal access tokens](https://confluence.atlassian.com/enterprise/using-personal-access-tokens-1026032365.html), [limits](https://confluence.atlassian.com/adminjiraserver/improving-instance-stability-with-rate-limiting-983794911.html)

## Try it

```sh
orchard check-artifact-type artifact-types/jira-ticket
node artifact-types/jira-ticket/check.mjs
```

`check-artifact-type` plays the recorded cases. `check.mjs` asks the same program about a Jira that remembers what was changed. It has what a record cannot show, breaks each rule on purpose to see that a test notices, and looks that no token gets out. After a change, `node artifact-types/jira-ticket/record.mjs` writes the cases anew, and you read what is different.
