"""The knightlm binaries and the RBC model contract schemas, shipped as one pinned wheel.

from knightlm_tools import binary, schemas_dir
binary()              # path to the `knightlm` executable installed with this wheel
binary("knightlm-uci")
schemas_dir() / "model_tools.json"
rules_revision()      # the rules-layer git trees and shakmaty version it was built from
"""

import json
import shutil
import sysconfig
from importlib.metadata import version
from pathlib import Path

__version__ = version("knightlm-tools")


def binary(name="knightlm"):
    """Path to a binary installed with this wheel (the environment's scripts folder)."""
    found = shutil.which(name, path=sysconfig.get_path("scripts"))
    if found is None:
        raise FileNotFoundError(f"{name} is not installed in {sysconfig.get_path('scripts')}")
    return Path(found)


def schemas_dir():
    """The contract schemas (crates/contract/schemas at the commit the wheel was built from)."""
    return Path(__file__).resolve().parent / "schemas"


def rules_revision():
    """{"commit", "core_tree", "notation_tree", "dirty", "shakmaty"} of the build (model/corpus/s0.py)."""
    return json.loads((Path(__file__).resolve().parent / "rules.json").read_text())
