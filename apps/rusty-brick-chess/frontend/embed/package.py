"""Ship the shared board rules inside the widget's shadow root."""

import json
import shutil
import sys
from pathlib import Path

kit = Path(__file__).resolve().parent
repo = kit.parents[3]
out = Path(sys.argv[1])
styles = (kit.parent / "styles/board.css").read_text() + "\n" + (kit / "widget.css").read_text()
(out / "styles.js").write_text("export const css = " + json.dumps(styles) + ";\n")
for name in ["index.js", "index.d.ts", "index.html", "README.md"]:
    shutil.copyfile(kit / name, out / name)
shutil.copyfile(repo / "LICENSE", out / "LICENSE")
pieces = repo / "crates/brick-chess/assets/pieces"
(out / "PIECES.txt").write_text(
    "\n".join(f"{p.parent.name}\n{p.read_text()}" for p in sorted(pieces.glob("*/LICENSE")))
)
