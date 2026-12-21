#!/usr/bin/env bash
# The gate: everything a machine can check about a change, in one command.
# The same script runs by hand, from Claude Code's hooks (.claude/settings.json) and in CI.
#
#   scripts/gate.sh                  the whole gate; a pass stamps the tree's state green
#   scripts/gate.sh --fix            formatting and the lints' own fixes first, then the gate
#   scripts/gate.sh --ci             the gate without the Windows lint pass and without the stamps:
#                                    the decoder's tests run whatever has changed
#   scripts/gate.sh --session-start  hook: remembers the state a session started from
#   scripts/gate.sh --edited         hook: marks a session that has edited what the gate checks
#   scripts/gate.sh --stop-hook      hook: runs nothing; says once that a changed tree has not passed
#
# It needs cargo-deny (`cargo install --locked cargo-deny`), Node.js with npx for the page's checks,
# Python 3.11 for the guards of the rules (scripts/guards.py), jq for the hooks and, for the
# Windows pass, mingw-w64, as the lab's build does.
# Exit: 0 green, 1 a check failed, 2 the hook's "not passed" or a missing tool, 3 the bench is running.
set -euo pipefail
# The tree this script lies in, wherever it is called from: a hook runs where its session stands.
cd "$(dirname "${BASH_SOURCE[0]}")/.."

# What a gate run depends on. A change to anything else (documents, notes) needs no new run.
PATHS=(Cargo.toml Cargo.lock clippy.toml deny.toml rust-toolchain.toml biome.jsonc
       crates apps bench assets testdata scripts .github)
STAMPS="$(git rev-parse --git-dir)/gate"
BIOME=@biomejs/biome@2.6.11

listing() { # every file the gate depends on, with the hash of what is in it
    git ls-files -c -o --exclude-standard -z -- "${PATHS[@]}" 2>/dev/null |
        { xargs -0 -r sha256sum 2>/dev/null || true; }
    # The map of the rules, which git ignores: it is on the developer's machine only.
    if [[ -f docs/invariants.md ]]; then sha256sum docs/invariants.md; fi
}
# Sorted: git lists a file nobody has staged before the rest, and a commit that adds a file
# would change the state of a tree whose files are what they were.
state() { listing | LC_ALL=C sort | sha256sum | cut -d' ' -f1; }

# What the owner would look for in the diff, counted: the gate's last line.
summary() {
    local d
    # A suppression as it may be written: an attribute of its own, one given through cfg_attr on
    # the same line, or on a line of its own where rustfmt has broken a long cfg_attr.
    local attr='.*#!?\[(allow|expect)\('
    local in_cfg_attr='.*cfg_attr\(.*[^.[:alnum:]_](allow|expect)\('
    local on_its_line='[[:space:]]*(allow|expect)\(([[:space:]]*[a-z_]+(::[a-z_]+)*[[:space:]]*[,)]|[[:space:]]*$)'
    d=$(git diff HEAD -U0 -- "${PATHS[@]}" 2>/dev/null | grep -E '^[+-][^+-]' || true)
    # A file git does not know yet is new from its first line to its last: without this, nothing
    # that a module nobody has staged adds would be counted.
    d+=$'\n'$(git ls-files -o --exclude-standard -z -- "${PATHS[@]}" 2>/dev/null |
        { grep -z '\.rs$' || true; } | xargs -0 -r sed 's/^/+/' 2>/dev/null || true)
    count() { grep -cE -- "$1" <<<"$d" || true; }
    printf 'tests +%s -%s, suppressions +%s, #[ignore] +%s, unsafe +%s, new packages %s, untracked files %s' \
        "$(count '^\+[[:space:]]*#\[(tokio::)?test')" "$(count '^-[[:space:]]*#\[(tokio::)?test')" \
        "$(count "^\\+($attr|$in_cfg_attr|$on_its_line)")" \
        "$(count '^\+.*(#\[ignore|cfg_attr\(.*[^[:alnum:]_]ignore([^[:alnum:]_]|$))')" \
        "$(count '^\+.*\bunsafe\b')" \
        "$(git diff HEAD -U0 -- Cargo.lock 2>/dev/null | grep -c '^+name = ' || true)" \
        "$(git ls-files -o --exclude-standard -- "${PATHS[@]}" 2>/dev/null | wc -l)"
}

mode=${1:-}
case $mode in
--session-start | --edited | --stop-hook)
    input=$(cat)
    session=$(jq -r '.session_id // empty' <<<"$input" 2>/dev/null || true)
    session=${session//[^A-Za-z0-9_-]/}
    session=${session:-none}
    mkdir -p "$STAMPS"
    start=$STAMPS/$session.start told=$STAMPS/$session.told edited=$STAMPS/$session.edited
    if [[ $mode == --edited ]]; then
        # After Edit and Write. Only a session that has itself edited what the gate checks answers
        # at its stop for the state of the tree: another session's changes, or the owner's, are
        # not its to answer for, still less to run --fix over.
        file=$(jq -r '.tool_input.file_path // .tool_input.notebook_path // empty' <<<"$input" 2>/dev/null || true)
        rel=${file#"$PWD"/}
        if [[ $rel != "$file" ]]; then
            for path in "${PATHS[@]}"; do
                if [[ $rel == "$path" || $rel == "$path"/* ]]; then
                    : >"$edited"
                    break
                fi
            done
        fi
        exit 0
    fi
    find "$STAMPS" \( -name '*.start' -o -name '*.told' -o -name '*.edited' \) -mtime +7 -delete \
        2>/dev/null || true
    now=$(state)
    # A session answers only for what changed while it ran: the state it started from is its own.
    [[ -f $start ]] || echo "$now" >"$start"
    [[ $mode == --session-start ]] && exit 0
    if [[ -f $STAMPS/green && $(<"$STAMPS/green") == "$now" ]]; then
        if [[ ! -f $STAMPS/shown || $(<"$STAMPS/shown") != "$now" ]]; then
            echo "$now" >"$STAMPS/shown"
            jq -cn --arg m "gate: green ($(<"$STAMPS/summary"))" '{systemMessage: $m}'
        fi
        # What the session did has passed: from here it answers for what it does next.
        echo "$now" >"$start"
        rm -f "$edited"
        exit 0
    fi
    # Not this session's to answer for: a tree it has not edited, or has left as it found it.
    [[ -f $edited && $(<"$start") != "$now" ]] || exit 0
    # Told once per state: a session that cannot make it green (another session's files, a question
    # to the owner, the bench running) is let go the second time, and the owner is told.
    if [[ -f $told && $(<"$told") == "$now" ]]; then
        jq -cn '{systemMessage: "gate: this state of the tree has NOT passed scripts/gate.sh"}'
        exit 0
    fi
    echo "$now" >"$told"
    echo "This session edited the tree, and scripts/gate.sh has not passed on the state it is in" \
        "now. Run scripts/gate.sh and fix what it reports. scripts/gate.sh --fix first lets the" \
        "tools repair formatting and what the lints can fix, in every file of the workspace: not" \
        "while another session is at work in this tree. If the gate cannot be run or made green" \
        "now (the bench is running, a file of another session fails, you are asking the owner)," \
        "say so in one line and stop." >&2
    exit 2
    ;;
"" | --fix | --ci) ;;
*)
    sed -n '2,14s/^# \{0,1\}//p' scripts/gate.sh >&2
    exit 2
    ;;
esac

for tool in cargo-deny node npx python3; do
    command -v "$tool" >/dev/null || {
        echo "gate: $tool is not installed (the head of scripts/gate.sh says what the gate needs)" >&2
        exit 2
    }
done

# The bench at work: its binary, or one of the examples its profiles run. What compiles or tests
# here takes every core for minutes, and the bench must not share the machine: its timing is
# measured, and the deadlines of the tests are real.
bench() { pgrep -x 'decode-bench|ap_qso|ap_false|ap_hunt' >/dev/null; }
busy() { # what was not done
    echo "gate: the bench is running: $1. Run the gate again when it ends." >&2
    exit 3
}

log=$(mktemp)
trap 'rm -f "$log"' EXIT
export CARGO_TERM_COLOR=never

if [[ $mode == --fix ]]; then
    if bench; then busy "nothing fixed and nothing checked"; fi
    before=$(listing | sort)
    cargo fmt --all
    # `--fix` implies all targets; it applies only what the lints mark as safe to apply.
    cargo clippy --workspace --all-targets --locked --fix --allow-dirty --allow-staged >/dev/null 2>&1 || true
    cargo fmt --all
    # What the tools rewrote, to be read: a lint's fix is safe for the compiler, not for the meaning
    # (one has put a word of a sentence in backticks before now).
    fixed=$(comm -13 <(printf '%s\n' "$before") <(listing | sort) | sed 's/^[0-9a-f]*  //' | tr '\n' ' ')
    echo "fix   ${fixed:+rewritten by the tools, read the diff: }${fixed:-nothing to rewrite}"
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

# The state the checks are about to see. What is stamped green in the end is this one, and only
# if the tree is still in it: a file changed while the gate ran has not been checked.
checked=$(state)

# What compiles nothing comes first, and runs beside the bench too.
# rustfmt colours its diff by the terminal's name, whatever its output goes to.
step fmt cargo fmt --all --check -- --color never
step dependencies cargo deny --locked check bans licenses sources
step page-syntax node --check apps/ft-station-web/web/app.js
step page-lint npx --yes "$BIOME" lint --error-on-warnings apps/ft-station-web/web
# Rule 11: the recordings are the ones testdata/SHA256SUMS names, and it names every file there
# but itself and the account of where they come from.
recordings() {
    (cd testdata && sha256sum --check --quiet --strict SHA256SUMS) &&
        diff <(git ls-files -c -o --exclude-standard -- testdata | sed 's|^testdata/||' |
            grep -vxE 'SHA256SUMS|SOURCES\.md' | sort) \
            <(cut -c67- testdata/SHA256SUMS | sort)
}
step recordings recordings
# The guards of the rules are in their files as scripts/guards.toml writes them, and the tests it
# and docs/invariants.md name exist. Whether the tests still fail without the guards is
# scripts/guards.py with no argument: a quarter of an hour, not a step of the gate.
step guards python3 scripts/guards.py --check

if bench; then busy "Clippy, the tests and the documentation not run"; fi

# A finding is printed whole, with the lint's name and its advice. The short form saved lines and
# cost a second run, and Cargo keeps the output with the build: the second run repeated it.
step clippy cargo clippy --workspace --all-targets --locked
if [[ $mode != --ci ]]; then
    # The code under cfg(windows), which no test here compiles.
    step clippy-windows cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-gnu
fi
# Rule 12, and where its time goes: fts-decode's tests decode the recordings, 185 s of the 198 the
# tests took on 2026-12-21. By rule 2 the same inputs give the same decodes, so they run again only
# when something they depend on has changed since they last passed here: the decoder, the
# recordings, a manifest (the features the packages ask of a dependency are unified), the lock
# file, the compiler and the flags it is given, or this script. CI runs them every time.
decoder_inputs() {
    {
        git ls-files -c -o --exclude-standard -z -- crates/fts-decode testdata Cargo.lock \
            rust-toolchain.toml ':(glob)**/Cargo.toml' .cargo scripts/gate.sh | xargs -0 -r sha256sum
        # Cargo reads its configuration in every folder above the tree too, and in CARGO_HOME.
        local d=$PWD
        while [[ $d != / ]]; do
            d=$(dirname "$d")
            sha256sum "$d"/.cargo/config{,.toml} 2>/dev/null || true
        done
        sha256sum "${CARGO_HOME:-$HOME/.cargo}"/config{,.toml} 2>/dev/null || true
        rustc -vV
        cargo -vV
        env | grep -E '^(RUSTC|RUSTDOC|RUSTFLAGS|CARGO_ENCODED_RUSTFLAGS|CARGO_BUILD_|CARGO_PROFILE_|CARGO_TARGET_)' || true
    } | LC_ALL=C sort | sha256sum | cut -d' ' -f1
}
decoder=$(decoder_inputs) passed_before=
if [[ $mode != --ci && -f $STAMPS/decoder && $(<"$STAMPS/decoder") == "$decoder" ]]; then
    passed_before=1
    step tests cargo test --workspace --locked --exclude fts-decode
else
    step tests cargo test --workspace --locked
    # Stamped only if nothing they depend on changed while they ran.
    if [[ $mode != --ci && $(decoder_inputs) == "$decoder" ]]; then
        mkdir -p "$STAMPS"
        echo "$decoder" >"$STAMPS/decoder"
    fi
fi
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
if [[ -n $passed_before ]]; then
    echo "note  decoder: its tests not run, nothing they depend on has changed since they passed" \
        "(rm $STAMPS/decoder to run them)"
fi

if [[ $(state) != "$checked" ]]; then
    echo "gate: the tree changed while the gate ran: what it is now has not been checked." \
        "Run the gate again." >&2
    exit 1
fi

if [[ $mode != --ci ]]; then
    mkdir -p "$STAMPS"
    summary >"$STAMPS/summary"
    echo "$checked" >"$STAMPS/green"
fi
echo "gate: green ($(summary))"
