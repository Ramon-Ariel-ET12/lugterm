#!/usr/bin/env bash
# Release-build TUI validation with an isolated Lugterm server and tmux harness.
#
# Never touches the user's default socket, XDG state, or tmux server.
# Procedure:
#   1. Build the latest Release binary.
#   2. Stop any previous server on the dedicated validation socket and verify
#      its process actually exited.
#   3. Start a fresh Release server on that socket.
#   4. Verify the server PID and executable path (/proc/<pid>/exe on Linux).
#   5. Connect a real tmux-hosted attach client, drive a keyboard workflow, and
#      verify both rendered capture output and authoritative CLI state.
#   6. Run the full TUI integration suites against the Release binary via
#      LUGTERM_TEST_BIN.
#   7. Gracefully stop the validation server and clean up isolated resources.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

BIN="$ROOT/target/release/lugterm"
VALIDATE_ROOT="${LUGTERM_VALIDATE_ROOT:-${TMPDIR:-/tmp}/lugterm-release-validation-$(id -u)}"
SOCKET="$VALIDATE_ROOT/lugterm.sock"
TMUX_TMP="$VALIDATE_ROOT/tmux"
LOG_DIR="$VALIDATE_ROOT/logs"
TMUX_NAME="lugterm-release-validate"
SCREEN_LOG="$LOG_DIR/release-tui-screen.txt"
VALIDATION_PID=""

mkdir -p "$VALIDATE_ROOT"/{config,data,state,cache,run,logs} "$TMUX_TMP"

# Keep Rust toolchain discovery working after HOME is moved to the isolated
# validation root for Lugterm server/client data.
ORIG_HOME="$HOME"
export RUSTUP_HOME="${RUSTUP_HOME:-$ORIG_HOME/.rustup}"
export CARGO_HOME="${CARGO_HOME:-$ORIG_HOME/.cargo}"
export HOME="$VALIDATE_ROOT"
export SHELL=/bin/sh
export TERM=xterm-256color
export LANG=C.UTF-8
export XDG_CONFIG_HOME="$VALIDATE_ROOT/config"
export XDG_DATA_HOME="$VALIDATE_ROOT/data"
export XDG_STATE_HOME="$VALIDATE_ROOT/state"
export XDG_CACHE_HOME="$VALIDATE_ROOT/cache"
export XDG_RUNTIME_DIR="$VALIDATE_ROOT/run"
export LUGTERM_SOCKET="$SOCKET"
export TMUX_TMPDIR="$TMUX_TMP"

tmux_cmd() {
    tmux -L "$TMUX_NAME" -f /dev/null -u "$@"
}

cleanup() {
    local status=$?
    tmux_cmd kill-server >/dev/null 2>&1 || true
    if [ -n "${VALIDATION_PID:-}" ] && process_alive "$VALIDATION_PID"; then
        "$BIN" --socket "$SOCKET" server stop --yes >/dev/null 2>&1 || true
        local tries=30
        while [ "$tries" -gt 0 ] && process_alive "$VALIDATION_PID"; do
            tries=$((tries - 1))
            sleep 0.1
        done
    fi
    rm -rf "$TMUX_TMP"
    exit "$status"
}
trap cleanup EXIT

wait_until() {
    local description="$1"
    shift
    local tries=100
    while [ "$tries" -gt 0 ]; do
        if "$@" >/dev/null 2>&1; then
            return 0
        fi
        tries=$((tries - 1))
        sleep 0.1
    done
    echo "FAIL: timed out waiting for $description" >&2
    return 1
}

process_alive() {
    [ -n "${1:-}" ] && kill -0 "$1" 2>/dev/null
}

status_json() {
    "$BIN" --socket "$SOCKET" --json server status 2>/dev/null
}

server_pid() {
    status_json | python3 -c 'import json,sys; print(json.load(sys.stdin).get("pid",""))' 2>/dev/null || true
}

verify_release_executable() {
    local pid="$1"
    process_alive "$pid" || { echo "FAIL: server pid $pid is not alive" >&2; return 1; }
    if [ -r "/proc/$pid/exe" ]; then
        local actual expected
        actual="$(readlink -f "/proc/$pid/exe")"
        expected="$(readlink -f "$BIN")"
        if [ "$actual" != "$expected" ]; then
            echo "FAIL: server pid $pid runs $actual, expected $expected" >&2
            return 1
        fi
        echo "verified release server pid=$pid exe=$actual"
    else
        local actual
        actual="$(ps -p "$pid" -o comm= 2>/dev/null | tr -d '[:space:]')"
        if [ "$actual" != "$(basename "$BIN")" ]; then
            echo "FAIL: server pid $pid runs '$actual', expected $(basename "$BIN")" >&2
            return 1
        fi
        echo "verified release server pid=$pid comm=$actual (no /proc; path check limited)"
    fi
}

echo "== 1/7 build latest Release binary =="
cargo build --release -p lugterm --locked
"$BIN" --version

echo "== 2/7 stop previous isolated validation server (if any) =="
OLD_PID="$(server_pid || true)"
if [ -S "$SOCKET" ] && [ -n "$OLD_PID" ]; then
    echo "stopping previous isolated server pid=$OLD_PID socket=$SOCKET"
    "$BIN" --socket "$SOCKET" server stop --yes >/dev/null 2>&1 || true
    wait_until "previous server pid $OLD_PID to exit" bash -c "! kill -0 '$OLD_PID' 2>/dev/null"
    echo "previous server pid=$OLD_PID exited"
elif [ -e "$SOCKET" ]; then
    rm -f "$SOCKET"
fi

echo "== 3/7 start fresh Release server in isolated environment =="
rm -rf "$VALIDATE_ROOT"/{config,data,state,cache,run}
mkdir -p "$VALIDATE_ROOT"/{config,data,state,cache,run,logs}
rm -f "$SOCKET"
"$BIN" --socket "$SOCKET" server start >/dev/null
PID="$(server_pid)"
[ -n "$PID" ] || { echo "FAIL: could not read validation server pid" >&2; exit 1; }
VALIDATION_PID="$PID"
echo "started release server pid=$PID socket=$SOCKET"

echo "== 4/7 verify server process identity and executable path =="
verify_release_executable "$PID"

echo "== 5/7 launch tmux-hosted attach client and drive keyboard workflow =="
"$BIN" --socket "$SOCKET" session new dev -d --cmd sh >/dev/null
LAUNCHER="$VALIDATE_ROOT/attach-launcher.sh"
cat >"$LAUNCHER" <<EOF
#!/bin/sh
exec "$BIN" --socket "$SOCKET" attach dev
EOF
chmod 755 "$LAUNCHER"

tmux_cmd new-session -d -s "$TMUX_NAME" -x 120 -y 35 "$LAUNCHER"

capture() {
    tmux_cmd capture-pane -p -t "$TMUX_NAME"
}
wait_capture() {
    local needle="$1"
    local tries=100
    while [ "$tries" -gt 0 ]; do
        if capture | grep -Fq -- "$needle"; then
            return 0
        fi
        tries=$((tries - 1))
        sleep 0.1
    done
    echo "FAIL: capture missing '$needle'; screen:" >&2
    capture >&2
    return 1
}
send_literal() {
    tmux_cmd send-keys -t "$TMUX_NAME" -l "$1"
}
send_key() {
    tmux_cmd send-keys -t "$TMUX_NAME" "$1"
}
send_leader() {
    send_literal $'\033 '
    send_literal "$1"
}
json_panes() {
    "$BIN" --socket "$SOCKET" --json pane list -t dev
}
json_windows() {
    "$BIN" --socket "$SOCKET" --json window list -t dev
}
pane_count_at_least() {
    local want="$1"
    json_panes | python3 -c 'import json,sys; sys.exit(0 if len(json.load(sys.stdin)["panes"]) >= int(sys.argv[1]) else 1)' "$want"
}
pane_width() {
    local id="$1"
    json_panes | python3 -c 'import json,sys; panes=json.load(sys.stdin)["panes"]; pane=next((p for p in panes if p["id"]==sys.argv[1]), None); print(pane["width"] if pane else 0)' "$id"
}
active_pane_is() {
    local id="$1"
    json_panes | python3 -c 'import json,sys; panes=json.load(sys.stdin)["panes"]; sys.exit(0 if any(p["id"]==sys.argv[1] and p["active"] for p in panes) else 1)' "$id"
}
cursor_flag() {
    tmux_cmd display-message -p -t "$TMUX_NAME" '#{cursor_flag}'
}
cursor_position() {
    tmux_cmd display-message -p -t "$TMUX_NAME" '#{cursor_x},#{cursor_y}'
}
visual_cursor_visible() {
    [ "$(cursor_flag)" = "1" ]
}
visual_cursor_moved() {
    [ "$(cursor_position)" != "$CURSOR_BEFORE" ]
}
pane_width_gt() {
    [ "$(pane_width "$1")" -gt "$2" ]
}
pane_width_eq() {
    [ "$(pane_width "$1")" -eq "$2" ]
}
zoom_active() {
    json_panes | python3 -c 'import json,sys; sys.exit(0 if any(bool(p["zoomed"]) for p in json.load(sys.stdin)["panes"]) else 1)'
}
zoom_restored() {
    json_panes | python3 -c 'import json,sys; sys.exit(0 if all(not bool(p["zoomed"]) for p in json.load(sys.stdin)["panes"]) else 1)'
}
window_count_at_least() {
    local want="$1"
    json_windows | python3 -c 'import json,sys; sys.exit(0 if len(json.load(sys.stdin)["windows"]) >= int(sys.argv[1]) else 1)' "$want"
}
window_named() {
    local name="$1"
    json_windows | python3 -c 'import json,sys; want=sys.argv[1]; sys.exit(0 if any(w["name"]==want for w in json.load(sys.stdin)["windows"]) else 1)' "$name"
}
window_first_named() {
    local name="$1"
    json_windows | python3 -c 'import json,sys; want=sys.argv[1]; ws=json.load(sys.stdin)["windows"]; ws.sort(key=lambda w: w["index"]); sys.exit(0 if ws and ws[0]["index"]==1 and ws[0]["name"]==want else 1)' "$name"
}

wait_capture "NORMAL"
send_leader "%"
wait_until "two panes after leader %" pane_count_at_least 2

send_leader "h"
wait_until "p1 focused for resize" active_pane_is p1

# Five-mode workflows: SCROLL -> SEARCH -> SCROLL -> NORMAL, then VISUAL.
"$BIN" --socket "$SOCKET" pane send -t %1 "clear; seq -w 1 80 | sed 's/^/RL/'" --enter >/dev/null
wait_capture "RL80"
send_leader "["
wait_capture "SCROLL"
wait_capture "j/k line"
send_literal "g"
wait_capture "RL01"
send_literal "/"
wait_capture "SEARCH"
send_literal "RL40"
wait_capture "/RL40"
send_key "Enter"
wait_capture "SEARCH: /RL40"
wait_capture "1/1"
send_key "Escape"
wait_capture "SCROLL"
send_key "Escape"
wait_capture "NORMAL"
wait_capture "SCROLLED"

# Visual text cursor: mode entry must show a visible terminal cursor inside
# the pane content and respond to cell movement; selection copy is verified
# by the full integration suites in step 6.
send_leader "v"
wait_capture "VISUAL:"
wait_capture "no selection"
wait_until "visual cursor visible" visual_cursor_visible
CURSOR_BEFORE="$(cursor_position)"
send_literal "l"
wait_until "visual cursor moved" visual_cursor_moved
send_key "Escape"
wait_capture "NORMAL"

send_leader "z"
wait_until "zoom active" zoom_active
send_leader "z"
wait_until "zoom restored" zoom_restored

# Direct repeatable Leader resize: grow right then shrink right restores width.
WIDTH_BEFORE="$(pane_width p1)"
send_leader "L"
wait_until "pane grew right" pane_width_gt p1 "$WIDTH_BEFORE"
send_leader "}"
wait_until "pane shrink restored width" pane_width_eq p1 "$WIDTH_BEFORE"
wait_capture "NORMAL"

send_leader "c"
wait_until "second window" window_count_at_least 2
send_leader "t"
wait_capture "Rename window"
send_key "C-u"
send_literal "release-check"
send_key "Enter"
wait_until "window renamed" window_named "release-check"
send_leader "<"
wait_until "window reordered to index 1" window_first_named "release-check"
wait_capture "release-check"
capture >"$SCREEN_LOG"
grep -Fq -- "release-check" "$SCREEN_LOG"
grep -Fq -- "NORMAL" "$SCREEN_LOG"
echo "captured rendered screen saved to $SCREEN_LOG"

send_leader "d"
wait_until "attach detach session exit" bash -c "! tmux -L '$TMUX_NAME' -f /dev/null -u has-session -t '$TMUX_NAME' 2>/dev/null"
wait_until "server still alive after detach" bash -c "kill -0 '$PID' 2>/dev/null"
verify_release_executable "$PID"

echo "== 6/7 run full TUI integration suites against Release binary =="
LUGTERM_TEST_BIN="$BIN" cargo test -p lugterm --test tui --test tmux_tui --locked

echo "== 7/7 gracefully stop validation server and verify exit =="
"$BIN" --socket "$SOCKET" server stop --yes >/dev/null
wait_until "validation server pid $PID to exit" bash -c "! kill -0 '$PID' 2>/dev/null"
VALIDATION_PID=""
echo "validation server pid=$PID stopped cleanly"
echo "RELEASE TUI VALIDATION PASSED (binary=$BIN)"
