"""Compare Windows and X11 starter screenshots at 100% scale, excluding font rasterization."""
from pathlib import Path
import sys
import gi

gi.require_version("GdkPixbuf", "2.0")
from gi.repository import GdkPixbuf


def cube(path):
    frame = GdkPixbuf.Pixbuf.new_from_file(str(path))
    pixels = frame.get_pixels()
    stride, channels = frame.get_rowstride(), frame.get_n_channels()
    # The three lit cube faces all share the base material's channel ratios.
    points = {}
    for y in range(frame.get_height()):
        for x in range(frame.get_width()):
            pos = y * stride + x * channels
            r, g, b = pixels[pos:pos+3]
            if g >= 70 and abs(235*r - 135*g) < 235 and abs(235*b - 194*g) < 235:
                points[x, y] = (r, g, b)
    assert len(points) > 1000, f"No cube visible in {path}"
    left = min(x for x, y in points)
    top = min(y for x, y in points)
    return {(x-left, y-top): color for (x, y), color in points.items()}


def compare(prefix):
    before = cube(Path(f"{prefix}-scene.png"))
    after = cube(Path(f"{prefix}-scene-after.png"))
    assert before != after, "rotation did not change the cube"
    return before, after


windows, linux = map(compare, sys.argv[1:])
for phase, a, b in zip(["initial", "rotated"], windows, linux):
    assert a == b, f"{phase}: different cube pixels ({len(a)} vs {len(b)})"
    print(f"{phase}: {len(a)} matching cube pixels")
