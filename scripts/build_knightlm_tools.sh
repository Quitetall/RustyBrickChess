#!/usr/bin/env bash
# Build the knightlm-tools wheel (crates/cli/pyproject.toml): copy the contract schemas into the
# package, then run maturin. Extra arguments go to `maturin build` (for example --out DIR).
# `--prepare` writes the schemas and rules.json and stops (CI then builds in a manylinux container).
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
dest=$root/crates/cli/python/knightlm_tools/schemas
rm -rf "$dest"
mkdir -p "$dest"
cp "$root"/crates/contract/schemas/*.json "$dest"/
# The rules provenance a corpus records (model/corpus/s0.py rules_revision): the git tree ids of the
# rules-layer crates at the commit this wheel is built from, and the shakmaty version in Cargo.lock.
shakmaty=$(awk '/^name = "shakmaty"$/ {getline; gsub(/version = |"/, ""); print; exit}' "$root/Cargo.lock")
dirty=false
if [ -n "$(git -C "$root" status --porcelain -- crates/core crates/notation)" ]; then dirty=true; fi
cat > "$root/crates/cli/python/knightlm_tools/rules.json" <<JSON
{"commit": "$(git -C "$root" rev-parse HEAD)", "core_tree": "$(git -C "$root" rev-parse HEAD:crates/core)", "notation_tree": "$(git -C "$root" rev-parse HEAD:crates/notation)", "dirty": $dirty, "shakmaty": "$shakmaty"}
JSON
if [ "${1:-}" = "--prepare" ]; then exit 0; fi
# MATURIN may hold a command with arguments (for example "uvx maturin@1.17.0").
# shellcheck disable=SC2086
exec ${MATURIN:-maturin} build --release --locked -m "$root/crates/cli/Cargo.toml" "$@"
