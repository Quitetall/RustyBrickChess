#!/usr/bin/env bash
# Run everything: formatting, lints, both test profiles, and every browser check.
#
# One command, because the alternative is remembering which suites need
# `--all-features`, which need a model behind the server, and which ports are
# free. Each browser suite gets its own Chrome on its own debugging port, and
# the server for them runs on its own database so a check cannot inherit state
# from a previous run.
#
#   scripts/check_all.sh              # everything
#   scripts/check_all.sh --rust       # just fmt, clippy and cargo test
#   scripts/check_all.sh --cdp        # just the browser checks
#   scripts/check_all.sh --repeat 3   # run each browser check three times
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APP="$ROOT/apps/rusty-brick-chess"
REPEAT=1
DO_RUST=1
DO_CDP=1

while [ $# -gt 0 ]; do
  case "$1" in
    --rust) DO_CDP=0; shift ;;
    --cdp) DO_RUST=0; shift ;;
    --repeat) REPEAT="$2"; shift 2 ;;
    -h|--help) sed -n '2,12p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

[[ "$REPEAT" =~ ^[1-9][0-9]*$ ]] || exit 2
FAILURES=0
step() { printf '\n=== %s ===\n' "$*"; }
fail() { FAILURES=$((FAILURES + 1)); echo "FAIL: $*"; }

# --- rust ------------------------------------------------------------------

if [ "$DO_RUST" = 1 ]; then
  step "cargo fmt --check"
  (cd "$ROOT" && cargo fmt --all -- --check) || fail "fmt"

  step "clippy (workspace and all features), warnings are errors"
  (cd "$ROOT" && cargo clippy --workspace --all-targets --locked -j 2 -- -D warnings) || fail "clippy"
  (cd "$ROOT" && cargo clippy --workspace --all-targets --all-features --locked -j 2 -- -D warnings) \
    || fail "clippy --all-features"

  # Two runs on purpose: default features skip the provider and host suites, and
  # a run that only compiles them is how they broke before.
  step "cargo test --workspace"
  (cd "$ROOT" && cargo test --workspace --locked -j 2) || fail "cargo test"

  step "cargo test --workspace --all-features"
  (cd "$ROOT" && cargo test --workspace --all-features --locked -j 2) || fail "cargo test --all-features"

  # `apps/*` is excluded from the workspace, so nothing above touches the two
  # crates the application is actually made of. They were carrying 21 and 41
  # warnings when this step was added, and neither could fail a gate.
  step "the application crates (outside the workspace)"
  (cd "$ROOT" && ./scripts/check_apps.sh) || fail "check_apps.sh"
fi

# Compare and study Rust suites run in the workspace above. Their browser
# scenarios run below against the same candidate as all other suites.
if [ "$DO_CDP" = 1 ]; then
  runtime=()
  if [ -z "${RBC_CHECK_PACKAGE:-}" ]; then
    (cd "$APP" && cargo build --locked && cd frontend && ./deploy.sh) || exit 1
    server="$APP/target/debug/rusty-brick-chess"
    assets="$APP/frontend/public"
  else
    server="$RBC_CHECK_PACKAGE/rusty-brick-chess"
    assets="$RBC_CHECK_PACKAGE/frontend/public"
    runtime=(--runtime "$RBC_CHECK_PACKAGE/model-runtime")
  fi
  evidence="${RBC_CHECK_SCRATCH:-$(mktemp -d "${TMPDIR:-/tmp}/rbc-evidence-XXXXXX")}"
  echo "Browser evidence: $evidence"
  python3 -B "$ROOT/scripts/check_rbc_browser.py" --server "$server" \
    --static "$assets" --evidence "$evidence/mcp" mcp || fail "MCP transports"
  for ((run=1; run<=REPEAT; run++)); do
    python3 -B "$ROOT/scripts/check_rbc_browser.py" --server "$server" \
      --static "$assets" "${runtime[@]}" --evidence "$evidence/run-$run" || fail "browser run $run"
  done
fi

step "summary"
if [ "$FAILURES" -eq 0 ]; then
  echo "ALL CHECKS PASSED"
  exit 0
fi
echo "$FAILURES check(s) failed"
exit 1
