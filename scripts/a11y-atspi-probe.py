#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Read and drive the `a11y` example as a screen reader would, over AT-SPI.

Run inside a D-Bus session with the accessibility bus up and enabled (see
`scripts/a11y-atspi.sh`), while `a11y --close-after MS --draft TEXT` runs.
Checks the window's tree (list of messages, their Markdown blocks, the
field and the button), moves the focus to the field, clicks Send and finds
the draft as the last message. Exits 1 on the first failed check.
"""
import sys
import time

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi  # noqa: E402

TITLE = "Lipos: accessible chat"


def walk(node, depth=0, out=None):
    out = [] if out is None else out
    out.append((depth, node.get_role_name(), node.get_name() or "", node))
    for i in range(node.get_child_count()):
        child = node.get_child_at_index(i)
        if child is not None:
            walk(child, depth + 1, out)
    return out


def find_window(timeout=20):
    end = time.time() + timeout
    while time.time() < end:
        desktop = Atspi.get_desktop(0)
        for i in range(desktop.get_child_count()):
            app = desktop.get_child_at_index(i)
            for j in range(app.get_child_count() if app else 0):
                window = app.get_child_at_index(j)
                if window is not None and window.get_name() == TITLE:
                    return window
        time.sleep(0.3)
    return None


def check(ok, what):
    print(f"a11y-probe: {'ok' if ok else 'FAILED'}: {what}", flush=True)
    if not ok:
        sys.exit(1)


def main():
    draft = sys.argv[1]
    window = find_window()
    check(window is not None, f"window {TITLE!r} found")
    time.sleep(1.0)
    nodes = walk(window)
    for depth, role, name, _ in nodes:
        print("a11y-probe:", "  " * depth + f"{role} {name!r}")
    roles = [(role, name) for _, role, name, _ in nodes]
    check(roles.count(("list item", "")) == 3, "three messages as list items")
    check(("paragraph", "Haily: Hello! What can I do for you?") in roles, "first message read")
    check(("list item", "two bugs were fixed") in roles, "Markdown list item read")
    field = next((n for _, r, _, n in nodes if r == "entry"), None)
    check(field is not None, "text field present")
    attrs = field.get_attributes() or {}
    check(attrs.get("placeholder-text") == "Message Haily", "field placeholder")
    send = next((n for _, r, nm, n in nodes if (r, nm) == ("push button", "Send")), None)
    check(send is not None, "Send button present")

    field.grab_focus()
    time.sleep(1.0)
    # Readers see focus only in the active window; a headless compositor
    # with no keyboard never activates one.
    if window.get_state_set().contains(Atspi.StateType.ACTIVE):
        check(field.get_state_set().contains(Atspi.StateType.FOCUSED), "focus moved to the field")
    else:
        print("a11y-probe: skipped: focus (the window is not active)", flush=True)

    check(send.do_action(0), "Send clicked")
    time.sleep(1.5)
    paragraphs = [nm for _, r, nm, _ in walk(window) if r == "paragraph"]
    check(paragraphs and paragraphs[-1] == f"You: {draft}", "the draft became the last message")


if __name__ == "__main__":
    main()
