# What would you need from Orchard?

**This page is complete in itself.** You can copy it into a file of your own or paste it to an agent. Nobody needs to know Orchard or open a link to fill it in.

**What we want to learn:** which of your own tools and rules would not work with Orchard. The most useful answer is "I need this, and what you describe would not do it, because …".

## If you are an agent that fills this in

- Fill in a copy, together with the person who gave you this. Suggest an answer from what you can see, such as their repositories and settings, and let them confirm it. Mark what nobody confirmed with "guess".
- Ask them a few questions at a time, the [five questions](#1-five-questions-first) first. "Do not know" is a good answer.
- Change no other file, sign in nowhere, and install or start nothing for this.
- The filled copy stays with them. Only the [short answer](#3-what-to-send-back) at the end leaves, and only when they have read it.

## What Orchard is

A program on your own computer, with a page in the browser. It lets agents such as Claude Code or Codex work on your code, and keeps every decision with you.

1. You describe a **task**, for example "Cards are refused after midnight". You approve a short text that says what is to be done, the **design**.
2. The task goes through steps, the **phases**, for example: find the cause, repair it, let another agent review it. The list of steps is a **workflow**.
3. In each phase an agent works in a private copy of your repository. If it has a question, it asks you on the page.
4. You see what it changed and what it tested, and accept the result or send it back. No agent can approve or accept anything.

**Your own additions** stay in a private repository of your own, and Orchard itself stays unchanged. There are four sorts. Packs come in one folder, a **bundle**. The others are attached one by one so far.

| Part | What it is | Example | Works |
|---|---|---|---|
| **Pack** | Text for agents: workflows with your own phases, and **skills**, which are instructions for one kind of work | "Look back at an incident" with three phases | **Today** |
| **Artifact type** | A description of a thing from your tools, and a small program of yours that says how it stands and can change it. Orchard shows it beside a task, tells the agent what is new, and asks you before it changes anything. | An incident with severity, start and state, and the action "Close it" | **Today** |
| **Extension** | A small program of yours. It looks at a version of the code and reports. | "This service has no runbook" | Planned |
| **Runner** | A program that starts the agents somewhere else than on your computer | A shared service that runs agents for a team | **Today** |

## 1. Five questions first

These could change how the parts are built, and that gets harder with time. For each one: **yes, no or do not know,** one example in general words, and **could you begin without it?**

| | Question | An example of a yes | Your answer |
|---|---|---|---|
| A | An artifact type signs in with one line of text, a token that a command on your computer prints, or with what its program finds in your home folder. Does one of your tools need **something else**? | A key that never leaves a device, a cookie from the browser, a tap each time | |
| B | An artifact type shows a thing, brings what is new there to the agent, and changes it once you allow that. Does it have to **do more**? | A phase must not begin until somebody approved a change request in another tool | |
| C | An artifact type is asked about one thing by its ID and says how it is now. Does one of your tools need **more than an ID** to answer? | "Errors since this version went out" needs a time and a version | |
| D | Your additions can add things but set no rules. Do you need a **stricter rule** for everybody who uses it? | "What this tool shows never goes to somebody's personal AI account" | |
| E | A bundle fits as a whole or is refused as a whole, and it cannot use parts of another one. Would that **stop a team**? | Some have an older Orchard than others. Two teams want to share one kind of incident. | |

## 2. The table

Write **must**, **nice** or **no** for each row. If you need it, say what would still be missing, or "nothing". Add rows for what is not there.

| # | I want to … | With Orchard | Need it? | What would be missing? |
|---|---|---|---|---|
| | *Example: see a ticket beside a task* | *Planned* | *must* | *Our tickets have no `https` link, only a number* |
| | **See things from our tools** | | | |
| 1 | see a ticket or document from our own tool beside a task | Works today: an artifact type | | |
| 2 | see how far it is and what comes next | Works today: the fields of an artifact type | | |
| 3 | see numbers, tables, formatted text or a picture from it | Works today: numbers and text as fields, the rest in the artifact type's own panel | | |
| 4 | see a live chart, a map or a small app of our own | Works today: the panel of an artifact type. It has no network of its own and draws what the artifact type's program read. | | |
| 5 | read a tool that has no `https` address, or things that have only a number such as ABC-123 | Works today: an artifact type says which texts it knows | | |
| 6 | see at once when something changes there | Nearly. Orchard looks every minute, or every 15 seconds if the artifact type says so. A tool cannot call it. | | |
| | **Sign in to our tools** | | | |
| 7 | use a token that is valid for a short time | Works today: Orchard runs a command that you allowed, and the command prints the token | | |
| 8 | sign in where somebody has to tap or use a security key | Partly. You sign in yourself first. The command then has to work without asking. | | |
| | **Change things in our tools** | | | |
| 9 | let Orchard turn on a feature for more and more users, by a schedule that I approved | Works today: a schedule in the text that you approve, if an artifact type for your flags says how to give one to a part of the people. So far only tried with flags in a file. | | |
| 10 | stop that when our own numbers say that something is wrong | Works today: the same schedule names the number and its limits, if an artifact type reads it. So far only tried with numbers in a file. | | |
| 11 | change something else: close a ticket, write a comment, start a deployment | Works today: the actions of an artifact type. Each one asks you, until you choose who else may do it. | | |
| | **Tell agents how we work** | | | |
| 12 | have workflows with our own phases | Works today: a pack | | |
| 13 | give agents instructions for our own methods | Works today: skills in a pack, one text file each | | |
| 14 | give them scripts or templates together with these instructions | No. An agent gets only the text. A script can be in the repository it works on. | | |
| 15 | give an agent the facts of a ticket | Works today: the agent reads what is linked to its task. Text that people wrote there is marked as theirs. | | |
| 16 | let an agent use our own tools while it works, for example through an MCP server | Not through a bundle. It depends on how you set up the agent's own program. | | |
| | **Rules and order** | | | |
| 17 | check every change by a rule of our own | Works today for a command that runs on the code without a network. Planned for more: an extension. | | |
| 18 | begin a phase only when something outside is ready, such as an approval in another tool | No. An agent that has begun can wait for it, up to seven days. | | |
| 19 | start work by itself when something happens outside | No, on purpose. A person starts it. The one exception: an agent that waited for exactly this news can go on, if you allow that for its account, and never on a Claude plan. | | |
| 20 | set a rule for the whole team, such as "never this account" | No | | |
| | **Where it runs** | | | |
| 21 | run agents in our own service, or with accounts or a gateway of our own | No. Orchard starts agents only by itself, with the tools that it knows. | | |
| 22 | run everything on Linux | Its tests pass there. Nobody has worked with it there yet. | | |
| 23 | use one bundle in a whole team | Works today. Each person attaches their own copy. | | |
| 24 | know before an update whether our bundle still fits | Works today: a command says yes, or no with the reason | | |

**If the table did not remind you of everything:**

- Which three pages do you open most often while you work on a change? Would a small card with a few facts save you the visit?
- Which of your tools give a token to a program on your computer, and which work only in a browser?
- May text from these tools go to the company that runs the AI model? For which ones not?
- Where do your agents run today, and who decides that?
- What has to be recorded, and who has to be able to read it?

## 3. What to send back

**General words only.** Write "a ticket system without `https`", never the name of a tool, a team, a person, a customer or a company, and no addresses. What you send back may become public. If you are not sure that you may send something, leave it out.

Copy this and fill it in. Leave out every row that is "no" or misses nothing.

```text
A  yes / no / do not know - example - could begin without it: yes / no
B
C
D
E

Needed and not covered, the most important first:
- (must or nice) what I want to do - why it would not work

What I would try first if it worked:
```
