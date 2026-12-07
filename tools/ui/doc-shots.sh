#!/usr/bin/env bash
# Screenshots for the documentation (docs/images/launcher.png, einstellungen.png, sitzung.png)
# with demo data: placeholder favorites, a connected session against the local shadow server,
# status lights green (RDP), yellow (port open, no RDP) and grey, a neutral desktop picture,
# demo printers. No local hardware shows up (CPU decoding, software Vulkan). Everything runs
# isolated (own HOME/XDG directories and launcher instance, nested invisible KWin).
#
#   FREERDP_PREFIX=... tools/ui/doc-shots.sh [out-dir]      (default: docs/images)
#
# Needs: Xvfb, ImageMagick, target/release/rmc, the example secret_probe
# (cargo build --release -p rdp-session --example secret_probe).
set -euo pipefail
REPO=$(cd "$(dirname "$0")/../.." && pwd)
PREFIX=${FREERDP_PREFIX:-$HOME/.local/opt/freerdp-rmc}
OUT=$(realpath -m "${1:-$REPO/docs/images}")
BIN=$REPO/target/release/rmc
DISP=${DISP:-:83}; PORT=3394; NORDP=3396
# window 1280x910 plus title bar: the nested screen is exactly one window
SCREEN=1280x940
TMP=$(mktemp -d); PIDS=()
cleanup() { for p in "${PIDS[@]}"; do kill "$p" 2>/dev/null || true; done; wait 2>/dev/null || true; rm -rf "$TMP"; }
trap cleanup EXIT INT TERM
cd "$REPO"
export XDG_CONFIG_HOME=$TMP/c XDG_STATE_HOME=$TMP/s XDG_DATA_HOME=$TMP/d XDG_CACHE_HOME=$TMP/k
export RDPC_INSTANCE=rmc-doc-shots-$$ RDPC_NO_TRAY=1 RDPC_TEST_HEADLESS=1 RDPC_SECRET_BACKEND=creds
export RMC_VULKAN_DEVICE=llvmpipe
# demo printers instead of the local ones
mkdir -p "$TMP/bin"
printf '#!/bin/sh\nprintf "Drucker_Buero\\nDrucker_Farbe\\n"\n' >"$TMP/bin/lpstat"
chmod +x "$TMP/bin/lpstat"
export PATH="$TMP/bin:$PATH"
# neutral desktop picture for the session
magick -size 1600x896 -define gradient:center=1150,300 -define gradient:radii=1300,900 \
	radial-gradient:'#3f7fd8'-'#0a1b3c' -depth 8 "$TMP/desktop.ppm"

# server desktop and shadow server
Xvfb "$DISP" -screen 0 1600x896x24 -nolisten tcp >/dev/null 2>&1 & PIDS+=($!)
sleep 1
target/release/gen-fixtures still "$TMP/source.ppm" --width 1600 --height 896 >/dev/null
DISPLAY="$DISP" target/xprobe/xprobe "$TMP/source.ppm" >/dev/null 2>&1 & PIDS+=($!)
PW=$(head -c 24 /dev/urandom | base64 | tr -d '/+=' | head -c 20)
"$PREFIX/bin/winpr-hash" -u demo -p "$PW" -f sam >"$TMP/sam"
DISPLAY="$DISP" WAYLAND_DISPLAY= LD_LIBRARY_PATH="$PREFIX/lib64" "$PREFIX/bin/freerdp-shadow-cli" \
	/bind-address:127.0.0.1 "/port:$PORT" /sec:nla "/sam-file:$TMP/sam" >/dev/null 2>&1 & PIDS+=($!)
# a port that accepts connections but does not speak RDP (yellow light)
python3 -I -c '
import socket, sys
s = socket.socket(); s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
s.bind(("127.0.0.1", int(sys.argv[1]))); s.listen()
while True:
    c, _ = s.accept(); c.sendall(b"hello\r\n"); c.close()
' "$NORDP" & PIDS+=($!)
sleep 2

mkdir -p "$XDG_CONFIG_HOME/rmc"
printf '[defaults]\ndecoder = "software"\n' >"$XDG_CONFIG_HOME/rmc/settings.toml"
cat >"$XDG_CONFIG_HOME/rmc/favorites.toml" <<TOML
[[favorite]]
name = "Testumgebung"
host = "127.0.0.1:$PORT"
user = "demo"
domain = "EXAMPLE"
entra = false
connect_on_start = true
last_connected = "2026-12-07 08:45"

[[favorite]]
name = "Büro-PC"
host = "pc01.example.invalid"
user = "benutzer@example.com"
entra = true
last_connected = "2026-12-04 17:12"

[[favorite]]
name = "Build-Server"
host = "127.0.0.1:$NORDP"
user = "build"
entra = false
last_connected = "2026-12-02 09:27"

[[favorite]]
name = "Schulungsraum"
host = "schulung.example.invalid"
user = "trainer@example.com"
entra = true
TOML
target/release/examples/secret_probe application=rdp-client kind=password account='EXAMPLE\demo' \
	"host=127.0.0.1:$PORT" --store "$PW" >/dev/null
# trust the server certificate once (the launcher would ask otherwise)
echo yes | RDP_PASSWORD="$PW" "$BIN" --host 127.0.0.1 --port "$PORT" --user demo --domain EXAMPLE \
	--cert-prompt --headless --duration 3 >/dev/null 2>&1

shot() { # <file> <seconds> [env...]
	local f=$1 secs=$2; shift 2
	# own HOME for the launcher: paths show as "~/…"
	env "$@" tools/ui/nested-shot.sh "$TMP/full.png" "$secs" "$SCREEN" -- \
		env HOME="$TMP/home" XDG_STATE_HOME="$TMP/home/.local/state" "$BIN" >/dev/null
	magick "$TMP/full.png" -strip "$OUT/$f"
	echo "$OUT/$f"
}
mkdir -p "$OUT" "$TMP/home"
shot launcher.png 12
shot einstellungen.png 12 RDPC_TEST_PAGE=settings
# the session window with the bar and its menu (own shadow server, window cut out)
env -u RDPC_TEST_HEADLESS SOURCE_PPM="$TMP/desktop.ppm" RDPC_TEST_MENU=1 FREERDP_PREFIX="$PREFIX" \
	tools/ui/shadow-shot.sh "$TMP/session.png" 10 --name Testumgebung --decoder software >/dev/null
magick "$TMP/session.png" -trim +repage -strip "$OUT/sitzung.png"
echo "$OUT/sitzung.png"
