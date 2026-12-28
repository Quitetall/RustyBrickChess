import json
import sys
from pathlib import Path

if not __debug__ or len(sys.argv) != 2:
    raise SystemExit("Run without -O and pass the evidence directory")
here = Path(__file__).resolve().parent
e = Path(sys.argv[1]).resolve()
r = json.loads((e / "offline/run.json").read_text())
a = json.loads((e / "acceptance/run-1/run.json").read_text())
assert all(r[k] == a[k] for k in ["scripts", "resources", "assets", "server_sha256"])
assert (
    r["runtime"] is None and r["suites"] == json.loads((here / "offline.json").read_text()) and len(r["suites"]) >= 50
)
log = (e / "offline.log").read_text()
for n in r["suites"]:
    assert "PASS " + n + ":" in log and (e / "offline" / n / "test.log").read_text().strip().endswith("_PASS"), n
    assert "MODEL_URL: None" in (e / "offline" / n / "server.log").read_text(), n
print(len(r["suites"]), "offline checks passed with MODEL_URL: None")
