#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Screen-reader check on Linux: start a D-Bus session with the AT-SPI bus
# enabled (what a running Orca does), run the `a11y` example in it and drive
# it with scripts/a11y-atspi-probe.py. Needs an X or Wayland display, the
# built example, at-spi2-core and python3-gi with the Atspi typelib.
set -euo pipefail
cd "$(dirname "$0")/.."
if [ -z "${A11Y_IN_SESSION:-}" ]; then
  exec env A11Y_IN_SESSION=1 dbus-run-session -- "$0" "$@"
fi
/usr/libexec/at-spi-bus-launcher --launch-immediately &
for _ in $(seq 50); do
  gdbus call --session --dest org.a11y.Bus --object-path /org/a11y/bus \
    --method org.a11y.Bus.GetAddress >/dev/null 2>&1 && break
  sleep 0.2
done
gdbus call --session --dest org.a11y.Bus --object-path /org/a11y/bus \
  --method org.freedesktop.DBus.Properties.Set org.a11y.Status IsEnabled '<true>' >/dev/null
draft="hello from a screen reader"
./target/debug/examples/a11y --close-after 15000 --draft "$draft" &
app=$!
status=0
python3 scripts/a11y-atspi-probe.py "$draft" || status=$?
wait "$app" || status=$?
exit "$status"
