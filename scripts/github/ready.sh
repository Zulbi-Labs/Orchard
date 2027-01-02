#!/usr/bin/env bash
# Makes one of GitHub's own computers ready for a part of a check: the tools of mise.toml, and with `room` also what the closed
# room needs, and with `room service` a systemd of its own for whoever runs the tests. With `web` only Node and pnpm, plus Rust when
# a browser try builds the page. Only for a computer that is thrown away after the job. It changes the whole system.
# Every job begins with this, so what does not need each other runs at once, and nothing is kept from one job for another.
set -euo pipefail
[ "${RUNNER_ENVIRONMENT:-}" = github-hosted ] || { echo "Only a computer that GitHub throws away after the job may be changed like this."; exit 1; }
# Only mise asks GitHub something.
asks=${GITHUB_TOKEN:-}
unset GITHUB_TOKEN
version=2026.10.25
case $(uname -s)-$(uname -m) in
  Linux-x86_64) kind=linux-x64 sum=5d362ecc578dc7c146679b841dda949d6472cbf86ff5635db7afdca1b6b3fd87 ;;
  Darwin-arm64) kind=macos-arm64 sum=8a3ef00765b009278197aba627ac00d6e9c63f6aeb04d4f4b2cfe0e59ddc2fd6 ;;
  *) echo "Nobody wrote down the sum of mise for this computer."; exit 1 ;;
esac
# Now and then such a computer reaches nothing for a while. mise tries again for 5 seconds only, and a part that has no tools makes
# a whole run of `main` worth nothing. So whatever is downloaded here gets two minutes more.
patiently() {
  local pause
  for pause in 5 15 40 60; do
    "$@" && return
    echo "That failed, so it runs once more in $pause seconds: $1" >&2
    sleep "$pause"
  done
  "$@"
}
# One that fails ends the job. `wait` says that of one at a time only, so each is asked for by itself.
all=()
beside() {
  "$@" &
  all+=("$!")
}
bin=$HOME/.local/bin
mkdir -p "$bin"
# Else a program that begins before all tools are there would load the rest itself, a second time.
export MISE_EXEC_AUTO_INSTALL=false
# A Mac already has all that its rooms need.
if [ "${1:-}" = room ] && [ "$(uname -s)" = Linux ]; then
  # Ubuntu lets no program do much in a namespace of its own, and these tests need it as on a Linux without that limit. Its narrower
  # way, in docs/start-on-linux.md, is not enough for the tests that play a network. An owner never needs this and should not do it.
  sudo sysctl -q -w kernel.apparmor_restrict_unprivileged_userns=0
  # Nobody here needs these 8 GB. To delete them takes up to 26 seconds, so only a computer with little room does it. Most have
  # 85 GB free (2026-12-29), and check.mjs wants 25.
  [ "$(df -Pk . | awk 'NR == 2 { print $4 }')" -ge 40000000 ] || sudo rm -rf /usr/share/dotnet /opt/hostedtoolcache/CodeQL
  # The computer comes with lists of a few weeks ago. Only if a package is no longer where they say does it need new ones. By itself
  # `update` ends well without a network, and only warns.
  packages() {
    sudo apt-get install -y -qq bubblewrap socat tmux > /dev/null \
      || { sudo apt-get -o APT::Update::Error-Mode=any update -qq && sudo apt-get install -y -qq bubblewrap socat tmux > /dev/null; }
  }
  beside patiently packages
fi
# It ends a download that stands still or gets less than 100 kB in a second, and none that only takes long.
patiently curl -fsSL --connect-timeout 10 --speed-limit 100000 --speed-time 15 -o "$bin/mise" "https://github.com/jdx/mise/releases/download/v$version/mise-v$version-$kind"
echo "$sum  $bin/mise" | shasum -a 256 -c - > /dev/null
chmod +x "$bin/mise"
echo "$bin" >> "$GITHUB_PATH"
"$bin/mise" trust --quiet
# It takes three times as long as the others together.
rust() {
  GITHUB_TOKEN=$asks patiently "$bin/mise" install rust
  # A test builds with packages that were downloaded before.
  [ "$1" != room ] || patiently "$bin/mise" exec -- cargo fetch --quiet --locked
}
if [ "${1:-}" = web ]; then
  GITHUB_TOKEN=$asks patiently "$bin/mise" install node pnpm
  if [ "${GITHUB_JOB:-}" = try ]; then rust web; fi
  # The next steps should not load the others either.
  echo "MISE_EXEC_AUTO_INSTALL=false" >> "$GITHUB_ENV"
  exit
fi
beside rust "${1:-}"
GITHUB_TOKEN=$asks patiently "$bin/mise" install node pnpm uv
if [ "${1:-}" = room ]; then
  # Tests use public clients against a scripted server. Keep them away from Node, where some journeys expect no agents.
  # npm can silently skip a platform package. Both programs must answer before a test starts.
  tools="$HOME/.local/share/orchard-check-tools"
  claude="$tools/node_modules/@anthropic-ai/claude-code-${kind/macos/darwin}/claude"
  clients() {
    rm -rf "$tools" && mkdir -p "$tools" &&
      cp "${0%/*}/tools/package.json" "${0%/*}/tools/package-lock.json" "$tools/" &&
      "$bin/mise" exec -- npm ci --prefix "$tools" --ignore-scripts --no-audit --no-fund --silent &&
      "$bin/mise" exec -- "$tools/node_modules/.bin/codex" --version > /dev/null &&
      chmod +x "$claude" && "$bin/mise" exec -- "$claude" --version > /dev/null
  }
  patiently clients
  ln -s "$tools/node_modules/.bin/codex" "$bin/codex"
  ln -s "$claude" "$bin/claude"
fi
for one in "${all[@]}"; do wait "$one"; done
# Whatever else mise.toml names one day.
GITHUB_TOKEN=$asks patiently "$bin/mise" install
if [ "${2:-}" = service ]; then
  # The systemd that somebody who signed in has. The tests of Orchard as a service make units there.
  sudo loginctl enable-linger "$USER"
  XDG_RUNTIME_DIR=/run/user/$(id -u)
  export XDG_RUNTIME_DIR
  timeout 30 sh -c 'until systemctl --user show-environment > /dev/null 2>&1; do sleep 1; done' || echo "No systemd runs for $USER after 30 seconds."
  echo "XDG_RUNTIME_DIR=$XDG_RUNTIME_DIR" >> "$GITHUB_ENV"
fi
