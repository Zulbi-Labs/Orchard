# Orchard

Orchard runs coding agents such as Codex on your own computer and keeps the decisions with you. You approve what is to be done, agents do it in copies of your repository, and nothing reaches your branches or GitHub before you said yes, once or by a rule that you set.

**It is young.** One person began it on December 21, 2026, and agents wrote most of the code. It changes every day, there is no release and no installer, and you build it yourself. Use it with repositories that you trust and can restore.

## What you see

Home shows what needs you: briefs and designs that wait for your yes, questions of agents, and results.

![Home, with a list of designs, questions and stopped work of a bookshop](docs/img/home.png)

A task shows how far it is, what the agent says it made, and whether the project's checks passed. Here one failed, so the filled button asks for changes.

![A task whose result waits for a decision](docs/img/result.png)

The same page in a narrow window:

<img src="docs/img/home-narrow.png" width="300" alt="Home in a narrow window, with a question that can be answered in place">

The pictures show Orchard's page with a made-up bookshop. No agent worked for them. They are a little older, so they still call a brief a design.

## Try it

You need a Mac or Linux, Chrome, git 2.43 or newer, and [mise](https://mise.jdx.dev), which installs the versions of Rust, Node, pnpm and uv that [mise.toml](mise.toml) names. On a Mac, git comes with `xcode-select --install`. If mise comes from Homebrew, it has to be 2026.12.2 or newer, because an older one [refuses to install pnpm](https://github.com/jdx/mise/issues/16409). **On Linux, or on a machine that you reach by SSH, begin with [Start on Linux](docs/start-on-linux.md).**

### Build

In this folder. The first time it downloads packages and takes a while.

```sh
mise install
mise exec -- pnpm --dir web install --frozen-lockfile
mise exec -- pnpm --dir web build
mise exec -- cargo build --release --locked -p orchard-host
```

Then look at the demo. It needs no account and asks no model:

```sh
mise exec -- target/release/orchard serve --demo
```

After about half a minute it prints a link, which works once. Scripts play the agents of a made-up company. Ctrl-C ends it and removes what it made.

All five commands ran on a Mac on December 28, 2026, with the tools and packages already downloaded. The steps below are read from the code and were not tried again that day.

## Use it on a project of yours

1. Start it without `--demo`, and open the link: `mise exec -- target/release/orchard serve`
2. Under Settings, look at Agents and plans. It names each agent tool that Orchard found, and whether it is signed in.
3. Add the project: its folder, the branch that work starts from, and your check commands.
4. Tell the Lead what you want, and say yes to its list. An agent asks what is open and writes the design. Once you approve that, another agent builds it. A small change goes straight from the brief to the build.
5. Read the result and accept it. Your repository then has a new branch, `orchard/<task>-<phase>`. Your files and other branches stay as they are.

[Use Orchard](docs/use-it.md) has the details, and what to do if something does not work.

## Agents and plans

| Tool | Who pays | What we know |
|---|---|---|
| Codex | Your ChatGPT plan | Did real tasks, also on Orchard itself, on a Mac |
| Antigravity | Your Google plan | Did real tasks on a Mac |
| Claude Code | Your Claude plan | Did [two small tasks](https://github.com/Zulbi-Labs/Orchard/issues/228#issuecomment-8203722234) on a Mac on December 29, 2026, with Haiku. Not tried at real work or on Linux. |
| Claude Code or Codex | By use, at their maker or [a gateway](docs/pay-by-use.md) | The real tools worked against a stand-in on Linux. No real gateway was tried. |

Orchard starts the tool that you installed, with your own sign-in, and never copies the sign-in. **Whether your plan or your company allows that is for you to find out.** [What we read in the makers' terms](docs/decisions/003-dispatch.md#what-the-providers-say) has links and a date. It is no legal advice.

## What works, and what does not

| Works | Not yet |
|---|---|
| A task from the brief to an accepted branch, with checks, questions, and reviews by a second agent | Windows, and use from a phone. Another computer reaches Orchard only [through SSH](docs/start-on-linux.md#4-open-it-on-your-laptop). |
| [Opening a pull request](docs/decisions/014-publishing.md) with a tap, and [following it](artifact-types/pull-request/README.md) and its deployment | An installer, releases, and updates by itself |
| Work that goes on after Orchard was killed, and [the way back](docs/start-on-linux.md#go-back-to-the-older-orchard) to an older version | More than one person |
| [A schedule](docs/decisions/020-rollout.md) for a feature flag, so far only with flags and numbers in files | Counting what an account costs that is paid by use |
| [Your own workflows and types of artifacts](docs/use-it.md#add-your-own) | Proof with a real Jira or Slack. Both were only tried against stand-ins. |

On Linux the tests pass, and a script went from a new Ubuntu to an accepted result. Nobody has worked with it there yet.

## What it reads, sends and starts

- **Reads:** the files and history of the projects that you add, and never runs their hooks. It asks git for your name and mail address, which then stand in the commit of a pull request. It asks your agent tools whether you are signed in, which model they offer and what is left of your limits.
- **Writes:** its own data in `~/Library/Application Support/Orchard`, on Linux in `~/.local/share/orchard`, and a branch in your repository for each result that you accept. Agent tools also write into their own folders, such as `~/.codex`.
- **Sends:** Orchard has no telemetry and looks for no updates. **But each agent sends what it reads, such as your code, to its maker.** If you connect a project to GitHub, Orchard asks there about once a minute with the sign-in of `gh`. Each artifact type that you allow also asks its own service while you follow something there, and those for pull requests and for deployments get your GitHub token. A pull request, a comment or a merge leaves only after your tap, or by a rule that you made for it.
- **Starts:** the agent tools, `git`, `gh`, your project's checks, and programs of artifact types that you agreed to. While it runs, its page answers only on your own computer, and only after you signed in with a link from the terminal.

## What the sandboxes protect against

Orchard starts agent tools itself. Each tool puts its commands in a sandbox. Orchard runs project checks in a separate sandbox. **None of this makes code safe that you do not trust.**

| | Kept out | Not kept out |
|---|---|---|
| **A check** of your project, in Orchard's own sandbox (`sandbox-exec` on a Mac, bubblewrap on Linux). Without a sandbox no check runs. | Your home folder and sign-ins, the network, other programs, and what an earlier check left | The package caches that your projects share. On a Mac also most files outside of home folders, such as in `/opt`, and a program that hides from Orchard can outlive its check. If you allow a check this computer's own network, on a Mac it reaches every program that listens there, and other computers may reach the check. |
| **The commands of an agent**, in the sandbox of its own tool | With Codex, Antigravity and Claude Code we tried this on a Mac: writing outside the worker's folder, reading your home folder and sign-ins, and the network | The package caches that your projects share, so code of your private packages in there can go to the agent's maker. Antigravity's commands can use `/tmp`. Claude Code's can write into `.git` of their own copy, which Orchard does not trust, and Anthropic itself says of that sandbox that it "isn't a security boundary". |
| **The agent tool itself** | Nothing. It runs as you, with your sign-in. | It can reach what you can reach. On an account that is paid by use, Linux holds its network to the one gateway, but it can still send through programs such as Docker. A Mac does not hold it. |
| **Artifact types** | Nothing. You agree to their files before they run. | They run as you. |

The [runner's notes](crates/runner/README.md#what-each-tools-sandbox-stops) say what was tested, with which version, and what stays open. Found a hole? [Report it privately](SECURITY.md).

## More

- You are welcome to read, use and fork Orchard. Issues, comments and pull requests are [closed for now](CONTRIBUTING.md).
- [Working on the code](CONTRIBUTING.md): the checks and how the code is laid out
- [Glossary](docs/glossary.md), [decisions with their reasons](docs/decisions), and [where the work stands](docs/handoff.md)
- Licence: [Apache-2.0](LICENSE). [NOTICE](NOTICE) names the code and the signs that were copied from others. The signs of Claude and OpenAI are their trademarks.
