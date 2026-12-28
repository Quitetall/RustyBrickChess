#!/usr/bin/env bash
set -eu
a="${TMPDIR:?use isolated scratch}"
app="$a/candidate/usr/lib/RustyBrickChess"
dest="$1"
mkdir -p "$dest" "$a/profile" "$a/runtime"
chmod 700 "$a/runtime"
export HOME="$a/profile" XDG_CONFIG_HOME="$a/profile/config" XDG_DATA_HOME="$a/profile/data" XDG_CACHE_HOME="$a/profile/cache" XDG_RUNTIME_DIR="$a/runtime"
export RBC_RESTORE=1 RBC_HANDOFFS="${RBC_HANDOFFS:-}" GIO_USE_VFS=local NO_AT_BRIDGE=1 RBC_ISOLATED_X=1 GDK_BACKEND=x11 WEBKIT_DISABLE_COMPOSITING_MODE=0 LIBGL_ALWAYS_SOFTWARE=1 PULSE_SERVER=unix:"$a/no-pulse" PIPEWIRE_REMOTE=rbc-no-audio TMPDIR="$a" TESSDATA_PREFIX="$a" PYTHONDONTWRITEBYTECODE=1
unset WAYLAND_DISPLAY DBUS_SESSION_BUS_ADDRESS
exec timeout 220 xvfb-run -a -s "-screen 0 1700x1120x24 -nolisten tcp" dbus-run-session -- bash -ec '
openbox >/dev/null 2>&1 &
wm=$!
trap "kill $wm 2>/dev/null || true" EXIT
for _ in {1..100}; do xprop -root _NET_SUPPORTING_WM_CHECK | grep -q "window id" && break; sleep .05; done
a="${TMPDIR:?use isolated scratch}"
bwrap --ro-bind / / --bind "$a" "$a" --bind "$1" "$1" --dev-bind /dev /dev --proc /proc --overlay-src /usr --overlay-src "$a/candidate/usr" --ro-overlay /usr "$a/venv/bin/python" -u scripts/rbc_native_parity.py /usr/bin/rusty-brick-chess-desktop "$1" /usr/lib/RustyBrickChess/frontend
' bash "$dest" "$app"
