#!/bin/bash
# Actual installed native GUI: change language/motion, close, upgrade and reopen
# from a different working directory with a deliberately invalid XDG path.
set -euo pipefail
pkg=$(cd "$1" && pwd); qa=$2
mkdir -p "$qa"; qa=$(cd "$qa" && pwd)
export HOME="$qa/home" XDG_DATA_HOME=relative-data LP_NUM_THREADS=2
unset OUTTAKE_DATA XDG_CACHE_HOME XDG_CONFIG_HOME
mkdir -p "$HOME" "$qa/cwd1" "$qa/cwd2"
# Installer and application must both ignore a relative XDG path.
(cd "$qa/cwd1"; bash "$pkg/install.sh")
test -f "$HOME/.local/share/applications/outtake.desktop"
test ! -e "$qa/cwd1/relative-data"
exe="$HOME/.local/bin/outtake"; state="$HOME/.local/share/outtake/settings.json"
pid=
trap 'if [[ -n "$pid" ]]; then kill "$pid" 2>/dev/null || true; wait "$pid" 2>/dev/null || true; fi' EXIT
show() {
  (cd "$qa/$1"; exec "$exe") >>"$qa/native.log" 2>&1 &
  pid=$!; win=""
  for i in $(seq 1 80); do
    win=$(xdotool search --onlyvisible --class outtake 2>/dev/null | head -n1 || true)
    [[ -n "$win" ]] && break
    kill -0 "$pid" || { cat "$qa/native.log"; exit 1; }
    sleep .25
  done
  [[ -n "$win" ]]
  xdotool windowmove "$win" 0 0
  xdotool windowfocus "$win"; sleep 1.5
  xdotool key ctrl+comma; sleep .6
  eval "$(xdotool getwindowgeometry --shell "$win")"
}
closeapp() {
  xdotool key Escape; sleep .2; xdotool key ctrl+q
  for i in $(seq 1 40); do kill -0 "$pid" 2>/dev/null || break; sleep .25; done
  if kill -0 "$pid" 2>/dev/null; then echo "Outtake did not exit"; exit 1; fi
  wait "$pid"; pid=""
}
show cwd1
# Settings modal's fixed centered geometry at the tested 1360×850 screen.
xdotool mousemove --window "$win" "$((WIDTH/2+105))" "$((HEIGHT/2-179))" click 1
sleep .4
xdotool mousemove --window "$win" "$((WIDTH/2+193))" "$((HEIGHT/2-10))" click 1
sleep .5
import -window "$win" "$qa/settings-before-close.png"
# User preferences must already be durable before the normal-close hook.
python3 - "$state" <<'PY'
import json,sys
s=json.load(open(sys.argv[1])); assert s["lang"]=="Vi" and s["calm"] is True,s
PY
closeapp
sha256sum "$state" >"$qa/settings-before-upgrade.sha"
(cd "$qa/cwd2"; bash "$pkg/install.sh")
sha256sum -c "$qa/settings-before-upgrade.sha"
show cwd2
import -window "$win" "$qa/settings-after-restart.png"
closeapp
python3 - "$state" <<'PY'
import json,sys
s=json.load(open(sys.argv[1])); assert s["lang"]=="Vi" and s["calm"] is True,s
PY
test ! -e "$qa/cwd1/relative-data"
test ! -e "$qa/cwd2/relative-data"
echo "Native settings persisted immediately, survived installation update and normal restart from another CWD"
