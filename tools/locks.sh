#!/usr/bin/env bash
# Takes the packages of registry/ into every nihilo.lock here, also those that git ignores, and says what is different in each.
# Whoever changes a package runs it, and commits the lock files with the package: without it every example that has the package
# stops with E012.
#
#   tools/locks.sh [PROGRAM]      the program is target/release/nihilo if none is named
set -euo pipefail
cd "$(dirname "$0")/.."
program=$(realpath "${1:-target/release/nihilo}")
export NIHILO_REGISTRY=$PWD/registry
failed=()
while read -r lock; do
    place=$(dirname "$lock")
    said=$("$program" -C "$place" update 2>&1) || failed+=("$place")
    case $said in
        *"nothing to do"*) ;;
        *) printf '%s\n%s\n' "$place" "$said" ;;
    esac
done < <(git ls-files --cached --others '*nihilo.lock')
if ((${#failed[@]})); then
    printf 'left as it was, for the reason above: %s\n' "${failed[@]}" >&2
    exit 1
fi
