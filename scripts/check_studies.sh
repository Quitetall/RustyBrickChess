#!/usr/bin/env bash
# Every study test in one command: storage, tools, authoring, approval, bundle,
# progress, versions, and the browser editor.
#
# The point is one place to look when a study regresses; the same tests also run
# in `cargo test --workspace`, so this is a convenience rather than a second gate.
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT" || exit 1

step() { printf '\n== %s\n' "$*"; }
fail() { printf 'FAIL: %s\n' "$*" >&2; exit 1; }

step "storage: CRUD, order, revisions"
cargo test -p rbc-db --test db --test foundation --test study_versions --test study_progress \
  || fail "rbc-db study tests"

step "tools: authoring, registry, locks"
cargo test -p rbc-ai --all-features --test study_tools --test write_tools \
  || fail "study tool tests"

step "approval gate for study writes"
cargo test -p rbc-ai --all-features --test study_authoring_approval --test approvals \
  || fail "study approval tests"

step "bundle: round trip, unknown fields, lineage"
cargo test -p rbc-ai --all-features --test study_bundle || fail "bundle tests"

APP="$ROOT/apps/rusty-brick-chess"
(cd "$APP" && cargo build --locked && cd frontend && ./deploy.sh) || fail "app build"
python3 -B scripts/check_rbc_browser.py --server "$APP/target/debug/rusty-brick-chess" \
  --static "$APP/frontend/public" --evidence "$(mktemp -d)/evidence" cdp_study cdp_study_authoring cdp_study_lifecycle || fail "browser"
echo STUDY_SUITE_PASS
