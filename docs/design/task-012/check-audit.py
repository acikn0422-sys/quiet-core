"""Read-only documentation links and deterministic contrast verification."""
from pathlib import Path
import json, re
root = Path(__file__).resolve().parent
links = 0
for p in root.rglob("*.md"):
    for href in re.findall(r"\]\(([^)]+)\)", p.read_text()):
        if "://" not in href:
            assert (p.parent / href.split("#")[0]).exists(), (p, href)
            links += 1
def luminance(color):
    rgb = [int(color[i:i+2], 16) / 255 for i in (1, 3, 5)]
    lin = [c / 12.92 if c <= .04045 else ((c + .055) / 1.055)**2.4 for c in rgb]
    return sum(c * w for c, w in zip(lin, [.2126, .7152, .0722]))
rows = json.loads((root / "contrast.json").read_text())
for row in rows:
    low, high = sorted([luminance(row["foreground"]), luminance(row["background"])])
    ratio = (high + .05) / (low + .05)
    assert round(ratio, 3) == row["ratio"]
    assert (ratio >= 4.5) == row["normalTextAA"]
print(f"PASS: {links} local links; {len(rows)} contrast pairs")
