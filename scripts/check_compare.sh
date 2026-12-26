#!/usr/bin/env bash
# Every compare test in one command: the engine, its fixture matrix, the export
# and the browser.
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT" || exit 1

step() { printf '\n== %s\n' "$*"; }
fail() { printf 'FAIL: %s\n' "$*" >&2; exit 1; }

step "engine and fixture matrix"
cargo test -p rbc-ai --all-features --test diff --test diff_fixtures || fail "diff tests"

step "the read-only guarantee"
# Name the tests that exist, and fail if the filter matches none: a filtered run
# that selects zero tests exits 0 and would report a guarantee nobody checked.
for name in comparing_touches_no_table_it_does_not_read a_report_is_a_snapshot_not_a_live_handle; do
  out=$(cargo test -p rbc-ai --all-features --test diff_fixtures "$name" 2>&1) || fail "read-only: $name"
  echo "$out" | grep -qE "test result: ok\. [1-9][0-9]* passed" \
    || fail "read-only: $name selected no test ($(echo "$out" | grep 'test result' | head -1))"
done

APP="$ROOT/apps/rusty-brick-chess"
(cd "$APP" && cargo build --locked && cd frontend && ./deploy.sh) || fail "app build"
python3 -B scripts/check_rbc_browser.py --server "$APP/target/debug/rusty-brick-chess" \
  --static "$APP/frontend/public" --evidence "$(mktemp -d)/evidence" cdp_compare || fail "browser"
echo COMPARE_SUITE_PASS
