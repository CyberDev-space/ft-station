#!/usr/bin/env bash
# Mutation testing of what changed in the logic crate: cargo-mutants breaks each changed line in
# turn and runs the crate's tests. A mutant that survives is a change no test notices.
#
#   scripts/mutants.sh           what differs from HEAD
#   scripts/mutants.sh b6fd32b^  what differs from that commit
#
# It needs cargo-mutants (`cargo install --locked cargo-mutants`). About a second and a half a mutant.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

command -v cargo-mutants >/dev/null || {
    echo "mutants: cargo-mutants is not installed (cargo install --locked cargo-mutants)" >&2
    exit 2
}
base=${1:-HEAD}
diff=$(mktemp)
trap 'rm -f "$diff"' EXIT
git diff "$base" -- crates/fts-core/src >"$diff"
# A file git does not know yet is in no diff: a new module would pass as "nothing changed", with
# no mutant tried.
git ls-files -o --exclude-standard -z -- crates/fts-core/src |
    while IFS= read -r -d '' new; do
        git diff --no-index -- /dev/null "$new" >>"$diff" || true
    done
if [[ ! -s $diff ]]; then
    echo "mutants: crates/fts-core/src is as in $base"
    exit 0
fi
# The copy of the tree it works on stays under target/, not in /tmp.
mkdir -p target/mutants-tmp
TMPDIR=$PWD/target/mutants-tmp cargo mutants -p fts-core --in-diff "$diff" -j 3 --no-shuffle -o target
