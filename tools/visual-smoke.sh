#!/bin/bash
# Run in an isolated Xvfb display, against the packaged native GUI.
set -euo pipefail
exe=$1
mcp=$2
qa=$3
mkdir -p "$qa"
qa=$(cd "$qa" && pwd)
export OUTTAKE_DATA="$qa/state" XDG_DATA_HOME="$qa/data" LP_NUM_THREADS=2
mkdir -p "$OUTTAKE_DATA" "$XDG_DATA_HOME"
python3 - "$mcp" "$qa" <<'PY'
import pathlib,sys
sys.path.insert(0,"crates/mcp/tests")
from stdio_smoke import Client
root=pathlib.Path(sys.argv[2]);c=Client(pathlib.Path(sys.argv[1]).resolve(),root)
try:
 p=c.call("project_create",{"name":"Visual QA","width":640,"height":360,"fps":{"n":30,"d":1}})
 r=c.call("edit_batch",{"expected_revision":p["revision"],"operations":[{"op":"add_shape","at":0,"duration":3,"track_id":1,"figure":"Box","fill":[.1,.2,.3,1]},{"op":"add_shape","at":0.5,"duration":1.5,"track_id":2,"figure":"Oval","fill":[.1,.7,.5,1]},{"op":"add_text","at":0,"duration":3,"track_id":2,"text":"Outtake","size":.1,"y":-.28}]})
 c.call("project_save",{"path":"visual.outtake","expected_revision":r["revision"]})
 c.finish()
finally:c.close()
PY
"$exe" "$qa/visual.outtake" >"$qa/native.log" 2>&1 &
pid=$!
trap 'kill "$pid" 2>/dev/null || true; wait "$pid" 2>/dev/null || true' EXIT
win=""
for i in $(seq 1 80); do
    win=$(xdotool search --onlyvisible --class outtake 2>/dev/null | head -n1 || true)
    [ -n "$win" ] && break
    kill -0 "$pid" || { cat "$qa/native.log"; exit 1; }
    sleep .25
done
[ -n "$win" ] || { cat "$qa/native.log"; echo "No native Outtake window"; exit 1; }
xdotool windowfocus "$win"
# A restored 1440x900 default must be fitted on our 1360x850 display.
eval "$(xdotool getwindowgeometry --shell "$win")"
read -r sw sh < <(xdotool getdisplaygeometry)
[ "$WIDTH" -le "$sw" ] && [ "$HEIGHT" -le "$sh" ] || { echo "Native window extends beyond display: ${WIDTH}x${HEIGHT}"; exit 1; }
xdotool windowmove "$win" 0 0
# Verify the desktop identity and actual native icon (metadata, not synthetic).
xprop -id "$win" WM_CLASS _NET_WM_ICON > "$qa/window-properties.txt"
grep 'WM_CLASS.*outtake' "$qa/window-properties.txt"
grep '_NET_WM_ICON.*Icon (' "$qa/window-properties.txt"
sleep 2
import -window "$win" "$qa/editor.png"
xdotool key ctrl+equal
sleep .6
import -window "$win" "$qa/timeline-zoom.png"
xdotool key ctrl+e
sleep .5
import -window "$win" "$qa/export.png"
xdotool key Escape
sleep .5
xdotool windowsize "$win" 1000 640
sleep .7
import -window "$win" "$qa/editor-compact.png"
xdotool key ctrl+e
sleep .5
import -window "$win" "$qa/export-compact.png"
xdotool key Escape
sleep .5
xdotool key ctrl+q
for i in $(seq 1 20); do kill -0 "$pid" 2>/dev/null || break; sleep .25; done
if kill -0 "$pid" 2>/dev/null; then echo "Native GUI did not close"; exit 1; fi
wait "$pid"
trap - EXIT
