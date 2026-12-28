"""Ship the shared board rules inside the widget's shadow root."""

import json
import shutil
import sys
from pathlib import Path

kit = Path(__file__).resolve().parent
repo = kit.parents[3]
out = Path(sys.argv[1])
css = (kit.parent / "styles/app.css").read_text()


def block(first, last):
    start = css.index(first)
    end = css.index("}", css.index(last, start))
    return css[start : end + 1]


styles = "\n".join(
    [
        block(".board-wrap { position", ".promo-btn svg"),
        block(".shapes { position", ".shapes { position"),
        block(".pockets { display", ".pocket-count {"),
        block(".board.look {", ".eval-bar.flipped .eval-label.black"),
        (kit / "widget.css").read_text(),
    ]
)
(out / "styles.js").write_text("export const css = " + json.dumps(styles) + ";\n")
for name in ["index.js", "index.d.ts", "index.html", "README.md"]:
    shutil.copyfile(kit / name, out / name)
shutil.copyfile(repo / "LICENSE", out / "LICENSE")
pieces = repo / "crates/brick-chess/assets/pieces"
(out / "PIECES.txt").write_text(
    "\n".join(f"{p.parent.name}\n{p.read_text()}" for p in sorted(pieces.glob("*/LICENSE")))
)
