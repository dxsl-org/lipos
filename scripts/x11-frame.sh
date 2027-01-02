#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Self-drawn frame on X11: drag `two_windows`' first window by its title bar
# (DragRegion) and resize it by its bottom-right corner (ResizeBorder) with
# real pointer input under a window manager (openbox, which carries out the
# _NET_WM_MOVERESIZE requests). Needs Xvfb, openbox, xdotool and the built
# example. Exits 1 if the window did not move or grow by the pointer's path.
set -euo pipefail
cd "$(dirname "$0")/.."
display=:95
for d in $(seq 95 115); do
  if [ ! -e "/tmp/.X${d}-lock" ] && [ ! -e "/tmp/.X11-unix/X${d}" ]; then
    display=":$d"
    break
  fi
done
Xvfb "$display" -screen 0 1600x1000x24 >/dev/null 2>&1 &
xvfb=$!
sleep 1
export DISPLAY=$display
unset WAYLAND_DISPLAY
openbox >/dev/null 2>&1 &
wm=$!
sleep 0.6
log=$(mktemp)
./target/debug/examples/two_windows >"$log" 2>&1 &
app=$!
trap 'kill $app $wm $xvfb 2>/dev/null || true; rm -f "$log"' EXIT

window=""
for _ in $(seq 50); do
  window=$(xdotool search --onlyvisible --name '^Main$' 2>/dev/null | head -1 || true)
  [ -n "$window" ] && break
  sleep 0.2
done
[ -n "$window" ] || { echo "x11-frame: FAILED: no window"; exit 1; }
sleep 0.8

# Press at (x, y), move by (dx, dy) in 10 steps, release.
drag() {
  xdotool mousemove "$1" "$2"
  sleep 0.3
  xdotool mousedown 1
  sleep 0.2
  for i in $(seq 1 10); do
    xdotool mousemove $(($1 + $3 * i / 10)) $(($2 + $4 * i / 10))
    sleep 0.05
  done
  xdotool mouseup 1
  sleep 0.8
}

eval "$(xdotool getwindowgeometry --shell "$window")"
x0=$X y0=$Y w0=$WIDTH h0=$HEIGHT

# Fast clicks (touchpad tap-to-click) on DragRegion and ResizeBorder must NOT
# leave the WM in a stuck move/resize grab or swallow subsequent clicks.
xdotool mousemove $((x0 + 100)) $((y0 + 16)) click 1
sleep 0.2
xdotool mousemove $((x0 + 80)) $((y0 + 80))
sleep 0.2
eval "$(xdotool getwindowgeometry --shell "$window")"
[ "$X" -eq "$x0" ] && [ "$Y" -eq "$y0" ] && [ "$WIDTH" -eq "$w0" ] && [ "$HEIGHT" -eq "$h0" ] ||
  { echo "x11-frame: FAILED: stationary click on DragRegion stuck move grab ($X,$Y ${WIDTH}x${HEIGHT})"; exit 1; }

xdotool mousemove $((x0 + 80)) $((y0 + 3)) click 1
sleep 0.2
xdotool mousemove $((x0 + 80)) $((y0 + 80))
sleep 0.2
eval "$(xdotool getwindowgeometry --shell "$window")"
[ "$X" -eq "$x0" ] && [ "$Y" -eq "$y0" ] && [ "$WIDTH" -eq "$w0" ] && [ "$HEIGHT" -eq "$h0" ] ||
  { echo "x11-frame: FAILED: stationary click on ResizeBorder stuck resize grab ($X,$Y ${WIDTH}x${HEIGHT})"; exit 1; }

# Clicking "Open a window" right after those fast taps must still work.
xdotool click 1
sleep 0.4
grep -q "two_windows: opening window 1" "$log" ||
  { echo "x11-frame: FAILED: click after DragRegion/ResizeBorder tap did not reach button"; cat "$log"; exit 1; }
second=$(xdotool search --onlyvisible --name '^Window 1$' 2>/dev/null | head -1 || true)
[ -n "$second" ] && xdotool windowclose "$second" 2>/dev/null || true
sleep 0.3

# The title bar: 200 px in, half its 32 px height down.
drag $((x0 + 200)) $((y0 + 16)) 150 100
eval "$(xdotool getwindowgeometry --shell "$window")"
echo "x11-frame: moved from $x0,$y0 to $X,$Y"
[ "$X" -eq $((x0 + 150)) ] && [ "$Y" -eq $((y0 + 100)) ] ||
  { echo "x11-frame: FAILED: drag by the title bar"; exit 1; }

x1=$X y1=$Y
drag $((x1 + w0 - 2)) $((y1 + h0 - 2)) 100 80
eval "$(xdotool getwindowgeometry --shell "$window")"
echo "x11-frame: resized from ${w0}x${h0} to ${WIDTH}x${HEIGHT}"
[ "$WIDTH" -eq $((w0 + 100)) ] && [ "$HEIGHT" -eq $((h0 + 80)) ] && [ "$X" -eq "$x1" ] ||
  { echo "x11-frame: FAILED: resize by the corner"; exit 1; }
echo "x11-frame: ok"
