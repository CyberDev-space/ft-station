#!/usr/bin/env bash
# The gate: everything a machine can check about a change, in one command.
# The same script runs by hand, from Claude Code's hooks (.claude/settings.json) and in CI.
#
#   scripts/gate.sh                  the whole gate; a pass stamps the tree's state green
#   scripts/gate.sh --fix            formatting and the lints' own fixes first, then the gate
#   scripts/gate.sh --ci             the gate without the Windows lint pass and without the stamp
#   scripts/gate.sh --session-start  hook: remembers the state a session started from
#   scripts/gate.sh --stop-hook      hook: runs nothing; says once that a changed tree has not passed
#
# It needs cargo-deny (`cargo install --locked cargo-deny`), Node.js with npx for the page's checks,
# jq for the hooks and, for the Windows pass, mingw-w64, as the lab's build does.
# Exit: 0 green, 1 a check failed, 2 the hook's "not passed" or a missing tool, 3 the bench is running.
set -euo pipefail
# The tree this script lies in, wherever it is called from: a hook runs where its session stands.
cd "$(dirname "${BASH_SOURCE[0]}")/.."

# What a gate run depends on. A change to anything else (documents, notes) needs no new run.
PATHS=(Cargo.toml Cargo.lock clippy.toml deny.toml rust-toolchain.toml biome.jsonc
       crates apps bench assets testdata scripts .github)
STAMPS="$(git rev-parse --git-dir)/gate"
BIOME=@biomejs/biome@2.6.11

state() {
    git ls-files -c -o --exclude-standard -z -- "${PATHS[@]}" 2>/dev/null |
        { xargs -0 -r sha256sum 2>/dev/null || true; } | sha256sum | cut -d' ' -f1
}

# What the owner would look for in the diff, counted: the gate's last line.
summary() {
    local d
    d=$(git diff HEAD -U0 -- "${PATHS[@]}" 2>/dev/null | grep -E '^[+-][^+-]' || true)
    count() { grep -cE -- "$1" <<<"$d" || true; }
    printf 'tests +%s -%s, suppressions +%s, #[ignore] +%s, unsafe +%s, new packages %s, untracked files %s' \
        "$(count '^\+[[:space:]]*#\[(tokio::)?test')" "$(count '^-[[:space:]]*#\[(tokio::)?test')" \
        "$(count '^\+.*#!?\[(allow|expect)\(')" "$(count '^\+.*#\[ignore')" \
        "$(count '^\+.*\bunsafe\b')" \
        "$(git diff HEAD -U0 -- Cargo.lock 2>/dev/null | grep -c '^+name = ' || true)" \
        "$(git ls-files -o --exclude-standard -- "${PATHS[@]}" 2>/dev/null | wc -l)"
}

mode=${1:-}
case $mode in
--session-start | --stop-hook)
    session=$(jq -r '.session_id // empty' 2>/dev/null || true)
    session=${session//[^A-Za-z0-9_-]/}
    session=${session:-none}
    mkdir -p "$STAMPS"
    find "$STAMPS" \( -name '*.start' -o -name '*.told' \) -mtime +7 -delete 2>/dev/null || true
    start=$STAMPS/$session.start told=$STAMPS/$session.told
    now=$(state)
    # A session answers only for what changed while it ran: the state it started from is its own.
    [[ -f $start ]] || echo "$now" >"$start"
    [[ $mode == --session-start ]] && exit 0
    if [[ -f $STAMPS/green && $(<"$STAMPS/green") == "$now" ]]; then
        if [[ ! -f $STAMPS/shown || $(<"$STAMPS/shown") != "$now" ]]; then
            echo "$now" >"$STAMPS/shown"
            jq -cn --arg m "gate: green ($(<"$STAMPS/summary"))" '{systemMessage: $m}'
        fi
        exit 0
    fi
    [[ $(<"$start") == "$now" ]] && exit 0
    # Told once per state: a session that cannot make it green (another session's files, a question
    # to the owner, the bench running) is let go the second time, and the owner is told.
    if [[ -f $told && $(<"$told") == "$now" ]]; then
        jq -cn '{systemMessage: "gate: this state of the tree has NOT passed scripts/gate.sh"}'
        exit 0
    fi
    echo "$now" >"$told"
    echo "The tree changed in this session and scripts/gate.sh has not passed on it. Run" \
        "scripts/gate.sh --fix and fix what it reports. If it cannot be run or made green now" \
        "(the bench is running, a file of another session fails, you are asking the owner)," \
        "say so in one line and stop." >&2
    exit 2
    ;;
"" | --fix | --ci) ;;
*)
    sed -n '2,13s/^# \{0,1\}//p' scripts/gate.sh >&2
    exit 2
    ;;
esac

for tool in cargo-deny node npx; do
    command -v "$tool" >/dev/null || {
        echo "gate: $tool is not installed (the head of scripts/gate.sh says what the gate needs)" >&2
        exit 2
    }
done

log=$(mktemp)
trap 'rm -f "$log"' EXIT
export CARGO_TERM_COLOR=never

if [[ $mode == --fix ]]; then
    cargo fmt --all
    # `--fix` implies all targets; it applies only what the lints mark as safe to apply.
    cargo clippy --workspace --all-targets --locked --fix --allow-dirty --allow-staged >/dev/null 2>&1 || true
    cargo fmt --all
fi

# Every warning of the local crates is an error here and nowhere else; it does not rebuild
# dependencies, unlike RUSTFLAGS=-Dwarnings.
export CARGO_BUILD_WARNINGS=deny

step() { # name, command...: one line when it passes, the end of its output when it does not
    local name=$1 t0=$SECONDS
    shift
    if "$@" >"$log" 2>&1; then
        printf 'ok    %-16s %4ds\n' "$name" $((SECONDS - t0))
    else
        printf 'FAIL  %-16s %4ds\n' "$name" $((SECONDS - t0))
        tail -n 120 "$log"
        exit 1
    fi
}

step fmt cargo fmt --all --check
step clippy cargo clippy --workspace --all-targets --locked --message-format=short
step dependencies cargo deny --locked check bans licenses sources
step page-syntax node --check apps/ft-station-web/web/app.js
step page-lint npx --yes "$BIOME" lint --error-on-warnings apps/ft-station-web/web

# The cheap checks are done. The rest loads the machine for minutes, and a run of the bench must
# not share it: its timing is measured, and the deadlines of the tests are real.
if pgrep -x decode-bench >/dev/null; then
    echo "gate: decode-bench is running: tests not run. Run the gate again when it ends." >&2
    exit 3
fi

if [[ $mode != --ci ]]; then
    # The code under cfg(windows), which no test here compiles.
    step clippy-windows cargo clippy --workspace --all-targets --locked --message-format=short \
        --target x86_64-pc-windows-gnu
fi
step tests cargo test --workspace --locked
step docs env RUSTDOCFLAGS=-Dwarnings cargo doc --workspace --no-deps --locked

# New advisories appear without any change here: reported, never a reason to fail a change.
if ! cargo deny --locked check advisories >"$log" 2>&1; then
    found=$(grep -cE '^(error|warning)\[' "$log" || true)
    if ((found)); then
        echo "note  advisories: $found finding(s), see cargo deny check advisories"
    else
        echo "note  advisories: not checked (no network?)"
    fi
fi

# The tests that drive a transceiver through Hamlib pass by where the library is not found
# (FTS_HAMLIB names one elsewhere); CI installs it. Said, so that green is not taken for more.
if [[ -z ${FTS_HAMLIB:-} && $(ldconfig -p 2>/dev/null || true) != *libhamlib.so.4* ]]; then
    echo "note  hamlib: no libhamlib.so.4 here, the tests that need it passed by"
fi

if [[ $mode != --ci ]]; then
    mkdir -p "$STAMPS"
    summary >"$STAMPS/summary"
    state >"$STAMPS/green"
fi
echo "gate: green ($(summary))"
