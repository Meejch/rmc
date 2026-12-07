#!/usr/bin/env bash
# End-to-end test of the launcher's remote control (rmc connect/disconnect/status) against the
# local FreeRDP shadow server. Everything runs isolated (own XDG directories, own launcher
# instance, launcher in the tray without window, sessions without window); a running RMC of
# the user is not touched.
#
#   FREERDP_PREFIX=... tools/test/remote-e2e.sh
#
# Needs: Xvfb, target/release/rmc (or RMC_E2E_BIN), the example secret_probe
# (cargo build --release -p rdp-session --example secret_probe).
set -uo pipefail
REPO=$(cd "$(dirname "$0")/../.." && pwd)
PREFIX=${FREERDP_PREFIX:-$HOME/.local/opt/freerdp-rmc}
BIN=$(realpath "${RMC_E2E_BIN:-$REPO/target/release/rmc}")
PROBE=$REPO/target/release/examples/secret_probe
DISP=${DISP:-:81}; PORT=${PORT:-3395}
TMP=$(mktemp -d); SERVER=; XVFB=; fail=0
export XDG_CONFIG_HOME=$TMP/c XDG_STATE_HOME=$TMP/s XDG_DATA_HOME=$TMP/d XDG_CACHE_HOME=$TMP/k
export RDPC_INSTANCE=rmc-remote-e2e-$$ RDPC_NO_TRAY=1 RDPC_TEST_HEADLESS=1 RDPC_SECRET_BACKEND=creds
# a display name that does not exist: the launcher must work without ever opening a window
export WAYLAND_DISPLAY=rmc-e2e-none
launcher_pid() { "$BIN" status | sed -n 's/.*"pid":\([0-9]*\).*/\1/p'; }
cleanup() {
	local p; p=$(launcher_pid); [[ -n "$p" ]] && kill "$p" 2>/dev/null
	[[ -n "$SERVER" ]] && kill "$SERVER" 2>/dev/null
	[[ -n "$XVFB" ]] && kill "$XVFB" 2>/dev/null
	wait 2>/dev/null; rm -rf "$TMP"
}
trap cleanup EXIT INT TERM
ok() { echo "  ok      $1"; }
bad() { echo "  FEHLER  $1"; echo "          Status: $("$BIN" status)"; fail=1; }
check() { if eval "$2"; then ok "$1"; else bad "$1"; fi; }
status() { "$BIN" status; }
# waits up to $2 seconds until `rmc status` matches the regex $1
wait_status() { for _ in $(seq "$2"); do status | grep -qE "$1" && return 0; sleep 1; done; return 1; }
server_up() {
	DISPLAY="$DISP" WAYLAND_DISPLAY= LD_LIBRARY_PATH="$PREFIX/lib64" "$PREFIX/bin/freerdp-shadow-cli" \
		/bind-address:127.0.0.1 "/port:$PORT" /sec:nla "/sam-file:$TMP/sam" >>"$TMP/shadow.log" 2>&1 &
	SERVER=$!; sleep 2
}
server_down() { kill "$SERVER" 2>/dev/null; wait "$SERVER" 2>/dev/null; SERVER=; }

[[ -x "$PROBE" ]] || { echo "secret_probe fehlt (siehe Kopf des Skripts)" >&2; exit 1; }
Xvfb "$DISP" -screen 0 1280x720x24 -nolisten tcp >/dev/null 2>&1 & XVFB=$!
sleep 1
PW=$(head -c 24 /dev/urandom | base64 | tr -d '/+=' | head -c 20)
"$PREFIX/bin/winpr-hash" -u rdptest -p "$PW" -f sam >"$TMP/sam"
mkdir -p "$XDG_CONFIG_HOME/rmc"
cat >"$XDG_CONFIG_HOME/rmc/favorites.toml" <<TOML
[[favorite]]
name = "Testrechner"
host = "127.0.0.1:$PORT"
user = "rdptest"
entra = false
connect_wait = 120
TOML
"$PROBE" application=rdp-client kind=password account=rdptest "host=127.0.0.1:$PORT" --store "$PW" >/dev/null

# Trust the server certificate once (the launcher would ask in its window otherwise).
server_up
echo yes | RDP_PASSWORD="$PW" "$BIN" --host 127.0.0.1 --port "$PORT" --user rdptest --cert-prompt \
	--headless --duration 3 >"$TMP/trust.log" 2>&1
server_down

echo "Fernsteuerung des Launchers:"
check "status ohne Launcher" 'status | grep -q "\"launcher\":false"'
out=$("$BIN" connect Testrechner --wait=60); rc=$?
check "connect --wait startet den Launcher und wartet (Exit 0)" '[[ $rc == 0 && "$out" == *Warte* ]]'
check "status: Launcher läuft, Favorit wartet" 'status | grep -q "\"waiting_seconds_left\":[0-9]"'
out=$("$BIN" connect Testrechner --wait); check "zweites connect: wartet bereits" '[[ "$out" == *"bereits"* ]]'
server_up
check "Server erreichbar: Launcher verbindet von selbst" 'wait_status "\"session\":\"connected\"" 40'
check "Warten ist beendet" '! status | grep -q "\"waiting_seconds_left\":[0-9]"'
out=$("$BIN" connect Testrechner); check "connect bei offener Sitzung: bereits verbunden" '[[ "$out" == *"bereits verbunden"* ]]'
out=$("$BIN" disconnect Testrechner); check "disconnect trennt" '[[ "$out" == *getrennt* ]]'
check "Sitzung beendet" 'wait_status "\"session\":\"ended\"" 20'
server_down
out=$("$BIN" connect Testrechner --wait=6)
check "Zeitüberschreitung: Warten endet ohne Verbindung" 'sleep 12; ! status | grep -qE "waiting_seconds_left\":[0-9]|\"session\":\"(starting|connected)\""'
out=$("$BIN" connect Gibtsnicht 2>&1); rc=$?
check "unbekannter Favorit: Exit 1 mit Meldung" '[[ $rc == 1 && "$out" == *"nicht gefunden"* ]]'
out=$("$BIN" connect Testrechner --decoder vaapi 2>&1); rc=$?
check "Sitzungsoptionen ohne --standalone werden abgelehnt" '[[ $rc != 0 && "$out" == *standalone* ]]'
out=$("$BIN" disconnect --all); check "disconnect --all ohne offene Verbindung" '[[ "$out" == *"Keine Verbindung"* ]]'
echo
if [[ $fail == 0 ]]; then echo "Fernsteuerung: alle Prüfungen bestanden"; else echo "Fernsteuerung: FEHLER (Logs in $TMP bleiben nicht erhalten; Lauf mit bash -x wiederholen)"; fi
exit $fail
