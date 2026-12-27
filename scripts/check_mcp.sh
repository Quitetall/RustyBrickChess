#!/usr/bin/env bash
# MCP end-to-end: build, seed a scratch database, drive both transports.
#
# The clients live in apps/rusty-brick-chess/tests/mcp/. Each prints a result
# line; the suite passes only when both do.
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APP="$ROOT/apps/rusty-brick-chess"
set -e
(cd "$APP" && cargo build --locked)
evidence=$(mktemp -d "${RBC_MCP_SCRATCH:-${TMPDIR:-/tmp}}/rbc-mcp-XXXXXX")
echo "MCP evidence: $evidence"
python3 -B "$ROOT/scripts/check_rbc_browser.py" --server "$APP/target/debug/rusty-brick-chess" \
  --static "$APP/frontend/public" --evidence "$evidence/check" mcp
