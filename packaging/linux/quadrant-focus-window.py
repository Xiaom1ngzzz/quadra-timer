#!/usr/bin/env python3
"""Show 象限专注 in its own desktop window."""

import sys

import gi

gi.require_version("Gtk", "3.0")
try:
    gi.require_version("WebKit2", "4.1")
except ValueError:
    gi.require_version("WebKit2", "4.0")
from gi.repository import Gtk, WebKit2


def main() -> None:
    if len(sys.argv) != 2:
        raise SystemExit("usage: quadrant-focus-window.py URL")

    window = Gtk.Window(title="象限专注")
    window.set_default_size(1120, 780)
    window.set_position(Gtk.WindowPosition.CENTER)
    try:
        window.set_icon_from_file(
            "/usr/share/icons/hicolor/256x256/apps/quadrant-focus.png"
        )
    except Exception:
        pass

    view = WebKit2.WebView()
    settings = view.get_settings()
    settings.set_enable_developer_extras(False)
    view.load_uri(sys.argv[1])

    window.add(view)
    window.connect("destroy", Gtk.main_quit)
    window.show_all()
    Gtk.main()


if __name__ == "__main__":
    main()
