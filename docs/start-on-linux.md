# Start on Linux

The shortest way that worked, from a new machine without a screen to the page in the browser of your laptop. Tried on 2026-12-23 on a fresh Ubuntu 24.04 server with an ARM processor and 4 GB of memory, and steps 2 to 6 on 2026-12-24 under WSL, without `ssh`, `loginctl enable-linger` and a restart of the machine. Both times a script did the work and not a real agent.

You need a normal user who may use `sudo`, at least 4 GB of free space, and `ssh` from the laptop to the machine. If you sit at the machine itself, you need no `ssh` and leave out [step 4](#4-open-it-on-your-laptop): open the link there.

## 1. Install what is missing

A compiler, git, `jq`, which Antigravity needs, `socat`, without which Claude Code's own sandbox does not start, and the sandbox that checks run in. Ubuntu lets nobody build such a sandbox until an administrator allows it for this one program, which the last two commands do.

```sh
sudo apt update
sudo apt install -y build-essential curl git jq socat bubblewrap apparmor-profiles
sudo install -m 644 /usr/share/apparmor/extra-profiles/bwrap-userns-restrict /etc/apparmor.d/
sudo apparmor_parser -r /etc/apparmor.d/bwrap-userns-restrict
```

Checks need no more than that. An account that you pay by use needs [one more step on Ubuntu](#one-sandbox-inside-another).

Then [mise](https://mise.jdx.dev/installing-mise.html), which brings the right versions of everything else:

```sh
curl -fsS https://mise.run | sh
export PATH="$HOME/.local/bin:$PATH"
```

A new login finds `mise` without the second line. You need not activate mise in your shell. It also has [signed packages](https://mise.jdx.dev/installing-mise.html#apt).

### One sandbox inside another

**For an account that you pay by use.** Orchard gives the tool a network of its own. The tool then builds a sandbox for its commands. Ubuntu's profile refuses the second sandbox with `No permissions to create new namespace`. The following change lets bubblewrap start inside itself. It was enough for Codex. **Claude Code still could not run commands.** Read what this opens before deciding.

```sh
for name in bwrap-userns-restrict unpriv_bwrap; do
  echo 'allow px /usr/bin/bwrap -> bwrap,' | sudo tee -a "/etc/apparmor.d/local/$name"
done
sudo apparmor_parser -r /etc/apparmor.d/bwrap-userns-restrict
```

**This opens something, for every program and user of the machine.** Ubuntu keeps ordinary programs away from parts of the kernel that only an administrator uses, because attackers often found holes there. With these lines a program can still get there on purpose: it starts bubblewrap and puts itself in the place of `/usr/bin/bwrap` in that sandbox. We tried it, and it reached the kernel's firewall for a network of its own. That alone does not make it an administrator of the machine. Programs that do not know this way, such as `unshare`, are refused as before. So do this on a machine that only you use, and leave it if you do not need such an account.

To take it back, remove that line from both files and run the last command again. Keep the machine's protection on.

### Which tools worked

On Ubuntu 24.04.5 ARM64 with Ubuntu's kernel `6.8.0-147-generic`, bubblewrap 0.9.0 and both steps above, we tried real clients with a local script answering as the gateway. No model or sign-in was involved.

- **Codex 0.179.0** ran commands in its own sandbox, changed a file and reached only the gateway.
- **Claude Code 2.1.354** reached only the gateway. Every command failed before it ran. Its `apply-seccomp` helper got `Permission denied` writing `/proc/self/setgroups`, even without Orchard's network around it. See [Claude Code #43454](https://github.com/anthropics/claude-code/issues/43454) and [sandbox-runtime #429](https://github.com/anthropics/sandbox-runtime/issues/429).

In a separate trial on the same disposable machine, Claude Code ran its commands with a wider AppArmor profile for bubblewrap (`flags=(unconfined)` with `userns`). This lets **any program of any user** start through bubblewrap with all rights in a namespace of its own. Only the computer’s owner can make that choice. We recommend choosing another tool.

Some [tests](https://github.com/Zulbi-Labs/Orchard/issues/81) also put the Host itself inside an extra sandbox or change network interfaces to simulate a network. The Host needs neither permission in ordinary use.

## 2. Get Orchard and build it

Clone it to where it can stay, because the program reads its packs from there:

```sh
git clone https://github.com/Zulbi-Labs/Orchard.git ~/orchard
cd ~/orchard
```

If the repository asks for a sign-in, a new machine has none yet: add an [SSH key](https://docs.github.com/en/authentication/connecting-to-github-with-ssh) to your GitHub account, or use `gh auth login` from the package `gh`.

Build it with the [four commands in the README](../README.md#build).

## 3. Start it

```sh
mise exec -- target/release/orchard serve
```

It should say "Checks run in a sandbox made by /usr/bin/bwrap". If not, it says what to do. Leave this terminal open: Orchard ends with it, until you [make it a service](#6-keep-it-running). Add `--demo` for a look at a made-up project, without an account.

## 4. Open it on your laptop

Orchard answers only on the machine itself. Make its port reachable **on the laptop**, there only and for nobody else in the network. Write this into `~/.ssh/config` on the laptop, once, with your user and machine:

```
Host orchard-page
    HostName <machine>
    User <user>
    ExitOnForwardFailure yes
    LocalForward 127.0.0.1:4777 127.0.0.1:4777
    LocalForward [::1]:4777 127.0.0.1:4777
    LocalForward 127.0.0.1:21800 127.0.0.1:21800
    LocalForward [::1]:21800 127.0.0.1:21800
```

Then start this in a second terminal on the laptop, and leave that open too:

```sh
ssh -N orchard-page
```

Then open the link that Orchard printed in Chrome on the laptop. It works once, for 10 minutes. Enter in Orchard's terminal prints a new one. You also need a new one after you quit the browser.

- **Both numbers have to be the same.** Orchard answers only at the address it prints. If the laptop already uses 4777, start Orchard with `--port 4801`, for example, and write 4801 in place of 4777 everywhere in the block.
- **The second port is for "Try it",** which opens the page of your project as a result changes it. Orchard always takes the first free number from 21800, and the page names it beside the link. If it is another one, write that one in place of 21800.
- **`bind … Address already in use`** means that a program on the laptop has this number, and `ssh` has ended. Stop that program, or for 4777 take another port, and start `ssh` again.
- **`bind [::1]… Cannot assign requested address`** means that the laptop has no IPv6. Leave out the two lines with `[::1]`.
- **Keep all four lines otherwise,** and do not use `ssh -L 4777:127.0.0.1:4777`. A browser may ask at either address, and `ssh` then says nothing if a program on the laptop has one of them. The browser can show that program.
- `channel … open failed: administratively prohibited` means that the machine's administrator does not allow forwards.

## 5. Your first task

Go on with [your own project](../README.md#use-it-on-a-project-of-yours). The project is a folder on the machine, not on the laptop. Codex, Antigravity and Claude Code have to be installed and signed in there, by the same user and before Orchard starts. Orchard keeps its data in `~/.local/share/orchard`.

In **Agents and plans**, ask Claude Code again after a repair. Orchard checks locally whether Linux allows a step that Claude Code needs for commands. It uses system programs and asks no model. A different version or a rule for one particular program can give a different result. If Linux refuses or Orchard cannot tell, choose another tool. On a task you can also choose **Try anyway** once, with the sandbox still on. That can cost money even if no command runs.

**Checks that need a server** have to start it themselves. On Linux a check has a network of its own, and nothing opens the one of the machine to it, also not "May use this computer's own network" in the project's settings.

**With Codex on Linux,** scripts of your project that start other programs through Node's `execSync` can fail with `EPERM` while a worker runs them. It is [a known problem of Codex](https://github.com/openai/codex/issues/41175), up to 0.180.0 at least. Orchard tells the worker about it, and its own checks do not have it.

## 6. Keep it running

So far Orchard ends when you close its terminal. As a service of your own user it stays after you log out, and starts again with the machine. Stop the one in the terminal with Ctrl-C first, because only one Orchard can have the data. Then, once:

```sh
mkdir -p ~/.config/systemd/user
cp ~/orchard/docs/orchard.service ~/.config/systemd/user/
systemctl --user enable --now orchard
loginctl enable-linger
```

Without the last command it ends some seconds after your last logout. If the machine refuses it, an administrator has to run `sudo loginctl enable-linger <user>` once.

**Sign in:** the service shows no link, because others may read its log. Ask for one in a terminal of the machine:

```sh
~/orchard/target/release/orchard link
```

Or from the laptop, with the user and machine from step 4:

```sh
ssh -t <user>@<machine> '~/orchard/target/release/orchard link'
```

You need a new one after each start of Orchard, because that signs everyone out. Nothing puts `orchard` on your `PATH`, so wherever you read `orchard link`, it is this command.

| What | How |
|---|---|
| Is it running, and what did it say? | `systemctl --user status orchard`, `journalctl --user -u orchard` |
| Stop, start | `systemctl --user stop orchard`, `systemctl --user start orchard`. Agents are stopped, and their unsaved edits are kept apart. A check that ran starts again. |
| Another port | `systemctl --user edit orchard`, with the three lines below, between the two comments that the editor shows. Then `systemctl --user restart orchard`. `orchard link` finds the new port by itself. Forward that one from the laptop. |
| It says `failed`, and `start-limit-hit` | It started more than five times in five minutes, for example because an Orchard in a terminal still had the data. The log says why. Repair that, then `systemctl --user reset-failed orchard` and start it. |
| A new version | Stop it **before** you change anything, because a running Orchard starts parts of itself from this folder. Then `git pull`, the [build](../README.md#build), and start it. If `docs/orchard.service` changed, copy it again as above and run `systemctl --user daemon-reload` before the start: the service uses its own copy. Orchard brings older data up to date by itself, and [you can go back](#go-back-to-the-older-orchard). |

```ini
[Service]
ExecStart=
ExecStart=/usr/bin/env mise exec -- target/release/orchard serve --port 4801
```

**After a crash** what ran is ended first, and then it starts again by itself. That usually takes some seconds, and at most about a minute. Programs of your own that you started elsewhere, such as `tmux`, go on and hold nothing up.

One case is left: something also ended the small process that watches over a worker. A task may then say that Orchard has not confirmed yet that the last worker stopped, because it cannot tell programs of your own that you started after it from what the worker left. The end of the worker's log names them by number, and `ps -p` with the number shows which program it is. End them, or restart your computer.

If your copy of `orchard.service` says `KillMode=mixed`, that happens after every crash. Copy the file again as above.

**Programs it doesn't find.** A service doesn't read your shell's settings, so its `PATH` is short: `~/.local/bin`, the system's folders and what mise adds. Agents and plans shows every folder that Orchard looked in. If yours is another one, add it with `systemctl --user edit orchard`, for example `Environment=PATH=%h/.npm-global/bin:%h/.local/bin:/usr/local/bin:/usr/bin:/bin` below `[Service]`, and restart it.

**Don't harden the file** with options such as `PrivateTmp`, `ProtectSystem` or `ProtectHome`. With them no check can build its sandbox, and Orchard says so when it starts.

### Go back to the older Orchard

An older Orchard refuses data that a newer one has changed. So Orchard makes a copy before it changes older data, and says where. If that does not work, it changes nothing and says why. The way back is the same on a Mac:

1. Stop Orchard.
2. Run `~/orchard/target/release/orchard go-back`, with **the newer program** and before you change anything in its folder. It shows the copies and asks which one. If you start Orchard with `--data`, use the same here. If it breaks off, run it again.
3. Go back to the older program. `git reflog` in `~/orchard` shows which commit you had. Check that one out, [build it](../README.md#build) and start it.

If it says that runs may still work, start the newer Orchard once, so that it ends them, and stop it again. The older Orchard does not know these runs and would start a second agent beside each. An agent that ran through a plugin, the newer one cannot end. Look for it where it ran, end it there, and say so on the Agents and plans page. If the newer one cannot start any more, end those agents yourself and add `--runs-may-go-on`.

Until then, start no older program with this data, also not one that still reads it, such as a build from a few days before. One from before 2026-12-28 does not know that the owner has to look for an agent first. It counts such a run as stopped, and a second agent can start beside the first.

**Nothing that you allowed to happen by itself goes along,** because only the newer data knows what you took back since. The older Orchard asks you again for what it has of these:

- work that starts by itself, with its next tries
- the rules for what happens without asking you, and who accepts a result
- a Lead that starts by itself
- accounts that start work by themselves, and their budget
- what follows when the limit of an account is reached
- people whose comments go to an agent
- artifact types, with what you set differently there, and any plugin accounts in the older copy
- connected tools: connect each of them again
- flags that open step by step. Whoever has one keeps it, and nobody watches its numbers or turns it off until you say yes to it again. Look at each open flag now. An Orchard from after 2026-12-29 also asks you about each one that somebody can have

Checks that still waited do not run. Accepted work whose branch is not in your repository yet is open again, with the phases after it, if you opened it again, dropped it or put its project away since, or if the newer data cannot be read. **All else is as it was then.** A project that you paused or put away since is not, and an account that you removed since is there again. Look at these before you start work.

**What you did with the newer Orchard is not there afterwards.** It is in a folder with a name like `newer-2026-12-24-213005` in `~/.local/share/orchard/private`, on a Mac in `~/Library/Application Support/Orchard/private`. What already reached your repository or GitHub stays there.

**Unfinished work from before the upgrade is where the older Orchard's tasks say.** Some of it can lie in such a folder all the same: if you went back with an Orchard from before 2026-12-27, if the newer one saved it meanwhile, or if the disk refused to move it. `go-back` names each such work and where it is, before anything else, and writes the same into `unfinished-work.txt` in that folder. If several fit, it names all of them and leaves it to you. With the newer program you can ask again for what a task says it kept and does not have: run `go-back` and choose no copy, and nothing is changed. It then also names what a run of the same name left in a `newer-` folder if the data says that this run left nothing.

**A `newer-` folder can hold the only copy of work,** in `work`, `kept` and the Git copies in `private/projects`. That is what the runs of the newer Orchard left, and until you have it back, also what `go-back` named. So keep the folder as long as you may need any of that. Another copy in `before` can also mean work in there, and going back to that one brings it to its place again.

**The newest three copies stay,** in the folder `before` beside it. They are on the same disk, so this is no backup. A copy also has what you removed later, such as an account or a text. You may delete a `data-<number>` there once you will not go back to it and need nothing that it alone has.
