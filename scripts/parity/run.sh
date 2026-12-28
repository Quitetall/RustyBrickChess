#!/usr/bin/env bash
# One immutable candidate per directory. No fallbacks to old run data.
set -euo pipefail
cd "$(dirname "$0")/../.."
lane=${1:?choose a lane}
out=$(realpath -m "${2:?evidence directory}")
pkg=${RBC_CHECK_PACKAGE:-}
export PYTHONDONTWRITEBYTECODE=1
mkdir -p "$out"
case "$lane" in
 verify)
    for phase in offline metrics browser native; do
      timeout 90 python3 -B "scripts/parity/$phase.py" "$out"
    done
    exit ;;
 native|handoffs)
    dest=hosted-linux
    if [[ $lane == handoffs ]]; then export RBC_HANDOFFS=hosted; dest=hosted-handoffs; fi
    exec bash scripts/parity/linux.sh "$out/$dest" ;;
 performance)
    exec timeout 900 cargo test --locked --manifest-path apps/rusty-brick-chess/Cargo.toml --lib baseline -- --ignored --nocapture --test-threads=1 ;;
 storage)
    timeout 600 cargo test --locked -p rbc-db
    exec timeout 600 cargo test --locked --manifest-path apps/rusty-brick-chess/Cargo.toml --lib api::storage ;;
esac
: "${pkg:?set RBC_CHECK_PACKAGE to the extracted build}"
args=(python3 -B scripts/check_rbc_browser.py --server "$pkg/rusty-brick-chess" --static "$pkg/frontend/public" --evidence "$out/$lane")
case "$lane" in
 prepare)
    sha=$(cat "$out/revision")
    [[ $sha =~ ^[a-f0-9]{40}$ ]]
    mkdir "$pkg/model-runtime"
    git show "$sha:packaging/model-runtime.files" | grep -Ev '^(#|$)' | while read -r item; do
      mkdir -p "$pkg/model-runtime/$(dirname "$item")"
      git show "$sha:$item" > "$pkg/model-runtime/$item"
    done
    ;;
 acceptance)
    export RBC_CHECK_SCRATCH="$out/acceptance"
    timeout 2800 bash scripts/check_all.sh --cdp 2>&1 | tee "$out/acceptance.log" ;;
 offline|training)
    mapfile -t suites < <(jq -er '.[]' scripts/parity/offline.json)
    [[ ${#suites[@]} -ge 50 ]]
    if [[ $lane == training ]]; then suites=(cdp_daily cdp_repetition cdp_mistake_extraction cdp_puzzle_training); fi
    home=$(mktemp -d)
    trap '/usr/bin/rm -rf -- "$home"' EXIT
    timeout 2200 env -i HOME="$home" PATH="$PATH" TMPDIR="${TMPDIR:-/tmp}" RBC_CDP_NO_AI=1 \
      unshare -Urn bash -ec 'ip link set lo up; exec "$@"' bash "${args[@]}" "${suites[@]}" 2>&1 | tee "$out/$lane.log" ;;
 accounts|services|knight)
    case "$lane" in
      accounts) suites=(live_online_accounts) ;;
      services) suites=(live_cloud_tablebase live_vision_editor) ;;
      knight) suites=(live_model_controls) ;;
    esac
    timeout 700 "${args[@]}" --runtime "$pkg/model-runtime" "${suites[@]}" 2>&1 | tee "$out/$lane.log" ;;
 *) echo "unknown lane $lane" >&2; exit 2 ;;
esac
