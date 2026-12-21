"""Run under xvfb-run only. Verify visible state changes in the generated starters."""
import os
import subprocess
import sys
import time
from pathlib import Path
import gi

gi.require_version("Gdk", "3.0")
from gi.repository import Gdk


def capture(window):
    # A foreign X11 wrapper can retain its original dimensions after a resize.
    geometry = window.get_geometry()
    width, height = geometry.width, geometry.height
    frame = Gdk.pixbuf_get_from_window(window, 0, 0, width, height)
    assert frame and width > 360 and height > 350
    return frame


def click(window, x, y):
    subprocess.run(["xdotool", "mousemove", "--window", str(window), str(x), str(y),
                    "click", "1"], check=True)
    time.sleep(0.25)


def verify_edit(window, wid):
    def command(*args):
        subprocess.run(["xdotool", *map(str,args)],check=True)
        time.sleep(0.12)

    def count(color):
        return capture(window).get_pixels().count(bytes.fromhex(color))

    command("windowfocus", wid)
    click(wid, 315, 210)
    seen = set()
    for _ in range(14):
        seen.add(count("168bd6") > 0)
        time.sleep(0.1)
    assert len(seen) == 2, f"caret did not blink: {seen}"
    command("click", "--repeat", 2, "--delay", 90, 1)
    assert count("86bdf6") > 200, "double click did not select"
    command("key", "x")
    assert count("86bdf6") == 0
    command("mousemove", "--window",wid,300,210, "mousedown",1,
            "mousemove","--window",wid,450,210, "mouseup",1)
    assert count("86bdf6") > 200, "drag did not select"
    command("key","BackSpace")
    assert count("86bdf6") == 0
    command("type","hello")
    command("key","ctrl+a")
    assert count("86bdf6") > 200, "select all failed"
    command("key","ctrl+x")
    assert count("86bdf6") == 0
    command("key","ctrl+v")
    command("key","ctrl+a")
    assert count("86bdf6") > 200, "clipboard paste failed"


def verify_forms(window, wid):
    def run(*args):
        subprocess.run(["xdotool", *map(str, args)], check=True)
        time.sleep(0.18)

    def shot(name):
        frame = capture(window)
        if os.getenv("SPRIG_CAPTURE"):
            frame.savev(str(Path(os.environ["SPRIG_CAPTURE"]) / ("forms-" + name + ".png")), "png", [], [])
        return frame.get_pixels()

    run("windowfocus", wid)
    first = shot("start")
    run("key", "Tab", "ctrl+a", "ctrl+c", "Tab", "ctrl+a", "ctrl+v", "Return")
    run("type", "Second line")
    edited = shot("text")
    run("key", "Tab", "Down", "Tab", "space", "Tab", "space", "Tab", "Tab", "space")
    after = shot("preview")
    assert first != edited and after != edited
    amber = bytes.fromhex("ffc666")
    assert after.count(amber) > first.count(amber) * 1.5, "checkbox or radio state failed"
    assert after[-110*window.get_width()*3:] != first[-110*window.get_width()*3:], "preview did not update"
    run("windowsize", wid, 820, 460)
    run("key", "Page_Up")
    top = shot("top")
    run("key", "Page_Down")
    bottom = shot("bottom")
    assert top != bottom and bottom.count(bytes.fromhex("355476")) > 5000, "Page Down failed"
    gi.require_version("Gtk", "3.0")
    from gi.repository import Gtk
    def selected():
        run("key", "ctrl+a", "ctrl+c")
        return Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD).wait_for_text()

    run("key", "Tab", "space", "Tab")
    assert selected() == "Highlight 1", "painted to native Tab"
    run("type", "Edited")
    run("key", "shift+Tab", "Tab")
    assert selected() == "Edited", "reverse Tab or row editing"
    run("key", *(["Tab"] * 8))
    assert selected() == "Highlight 5", "dynamic insert or scroll reveal"
    run("key", "Tab", "Tab", "space", "shift+Tab", "shift+Tab")
    assert selected() == "Edited", "keyed reversal"
    run("key", "Tab", "space")
    shot("removed")
    run("key", "Page_Up")
    assert shot("return").count(amber) == top.count(amber), "Page Up failed"


def verify(binary):
    cli = os.getenv("SPRIG_CLI")
    if cli:
        app = subprocess.Popen([cli, "run", "--locked", "-q"], cwd=Path("target") / binary.name, start_new_session=True)
    else:
        app = subprocess.Popen([binary])
    try:
        query = ["xdotool", "search", "--sync", "--onlyvisible", "--pid", str(app.pid)]
        if cli:
            query[-2:] = ["--name", "^" + binary.name + "$"]
        wid = int(subprocess.check_output(query, timeout=12).splitlines()[0])
        display = Gdk.Display.get_default()
        from gi.repository import GdkX11
        window = GdkX11.X11Window.foreign_new_for_display(display, wid)
        time.sleep(0.5)
        if binary.name.endswith("forms"):
            verify_forms(window,wid)
            print(binary.name, "passed")
            return
        if binary.name.endswith("input"):
            verify_edit(window,wid)
            print(binary.name, "passed")
            return
        before = capture(window)
        buf = before.get_pixels()
        stride, channels = before.get_rowstride(), before.get_n_channels()
        # Find the primary button by fill, without assuming desktop font metrics.
        candidates = [(x, y) for y in range(before.get_height() - 1, 150, -3)
                      for x in range(0, before.get_width(), 4)
                      if buf[y*stride+x*channels:y*stride+x*channels+3] == bytes.fromhex("97ebc5")]
        assert candidates, "missing primary button"
        x, y = candidates[0]
        # A Cairo path accidentally joined the title to the button in an earlier build.
        # The mint button fill must stay inside its row.
        assert all(y - cy < 70 for _, cy in candidates), "button fill leaked into content"
        if os.getenv("SPRIG_CAPTURE"):
            before.savev(str(Path(os.environ["SPRIG_CAPTURE"]) / (binary.name + ".png")), "png", [], [])
        click(wid, x + 20, y - 15)
        changed = capture(window)
        if os.getenv("SPRIG_CAPTURE"):
            changed.savev(str(Path(os.environ["SPRIG_CAPTURE"]) / (binary.name + "-after.png")), "png", [], [])
        after = changed.get_pixels()
        assert buf[:(y-60)*stride] != after[:(y-60)*stride], "click did not change the counter or scene"
        if binary.name.endswith("counter"):
            click(wid, x + 130, y - 15)
            assert capture(window).get_pixels() == buf, "reset did not restore the first frame"
        print(binary.name, "passed")
    finally:
        if cli:
            import signal
            os.killpg(app.pid, signal.SIGTERM)
        else:
            app.terminate()
        app.wait(timeout=5)


for arg in sys.argv[1:]:
    verify(Path(arg))
