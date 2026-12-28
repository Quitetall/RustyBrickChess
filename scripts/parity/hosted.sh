#!/usr/bin/env bash
# Fetch immutable artifacts and receipts from the official hosted workflow.
set -euo pipefail
cd "$(dirname "$0")/../.."
mode=${1:?installer or native or handoffs}
run=${2:?workflow run id}
out=$(realpath -m "${3:?evidence root}")
[[ $run =~ ^[0-9]+$ ]]
repo=Quitetall/RustyBrickChess
url="repos/$repo/actions/runs/$run"
mkdir -p "$out"
dir="$out/run-$run"
mkdir "$dir"
timeout 30 gh api "$url" --jq '{id,head_sha,conclusion,event,html_url,path}' > "$dir/run.json"
jq -e '.conclusion=="success" and .event=="workflow_dispatch" and .path==".github/workflows/rbc-test-installers.yml"' "$dir/run.json" >/dev/null
download() { timeout 180 gh run download "$run" --repo "$repo" "$@"; }
case "$mode" in
 installer)
    sha=$(jq -r .head_sha "$dir/run.json")
    [[ $sha =~ ^[a-f0-9]{40}$ ]]
    : "${TMPDIR:?use fresh scratch}" "${RBC_CHECK_PACKAGE:?use empty package directory}"
    pkg=$RBC_CHECK_PACKAGE
    mkdir -p "$pkg/frontend"
    mkdir "$TMPDIR/candidate"
    download -n "rbc-browser-server-$sha" -D "$pkg"
    download -n "rbc-test-linux-x64-$sha" -D "$TMPDIR/installer"
    deb=("$TMPDIR"/installer/rbc-desktop-target/release/bundle/deb/*.deb)
    [[ ${#deb[@]} == 1 ]]
    ar p "${deb[0]}" "$(ar t "${deb[0]}"|grep '^data')" | bsdtar -xf - -C "$TMPDIR/candidate"
    cp "$TMPDIR"/installer/*.txt "$out/"
    cp -R "$TMPDIR/candidate/usr/lib/RustyBrickChess/frontend" "$pkg/frontend/public"
    grep -Fx "commit $sha" "$out/rbc-build-receipt.txt"
    (cd "$pkg/frontend/public"; tail -n+2 "$out/rbc-build-receipt.txt" | sha256sum -c -)
    chmod +x "$pkg/rusty-brick-chess"
    sha256sum "${deb[0]}" "$pkg/rusty-brick-chess" "$TMPDIR"/candidate/usr/bin/* > "$out/hosted-linux-build.txt"
    cp "$dir/run.json" "$out/installers.json"
    echo "$sha" > "$out/revision"
    git rev-parse HEAD > "$out/suite-revision"
    bash scripts/parity/run.sh prepare "$out" ;;
 native|handoffs)
    timeout 30 gh api "$url/jobs" --jq '.jobs[]|select(.name|startswith("Native "))|{name,conclusion,html_url}' > "$dir/jobs.json"
    for platform in macos-arm64 windows-x64; do
      lane=$platform
      if [[ $mode == handoffs ]]; then lane=${platform%%-*}-handoffs; fi
      [[ ! -e $out/$lane ]]
      download -n "native-$platform-$run" -D "$out/$lane"
      cp "$dir/run.json" "$out/$lane/"
      jq -e --arg p "Native $platform" 'select(.name==$p and .conclusion=="success")' "$dir/jobs.json" > "$out/$lane/job.json"
      grep -Fx "commit $(cat "$out/revision")" "$out/$lane/rbc-build-receipt.txt"
    done ;;
 *) exit 2 ;;
esac
