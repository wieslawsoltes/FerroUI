"""The pinned PDFium revision of FerroUI (`external/pdfium/REVISION`, #285).

Shared by `apply_patch.py`, `build.py` and their tests. Only the standard library.
"""

import os

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
REVISION_FILE = os.path.join(ROOT, "external", "pdfium", "REVISION")
PATCH_DIR = os.path.join(ROOT, "external", "pdfium", "patches")
REQUIRED_KEYS = ("branch", "commit", "release")


def read_revision(path=REVISION_FILE):
    """The keys of the revision file as a dictionary: `branch`, `commit` and `release`."""
    values = {}
    with open(path, encoding="utf-8") as handle:
        for number, line in enumerate(handle, 1):
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            if "=" not in line:
                raise ValueError(f"{path}:{number}: expected key=value, found {line!r}")
            key, value = (part.strip() for part in line.split("=", 1))
            values[key] = value
    missing = [key for key in REQUIRED_KEYS if not values.get(key)]
    if missing:
        raise ValueError(f"{path}: missing {', '.join(missing)}")
    commit = values["commit"]
    if len(commit) != 40 or any(c not in "0123456789abcdef" for c in commit):
        raise ValueError(f"{path}: commit must be a full lowercase SHA-1, found {commit!r}")
    return values


def patch_files(directory=PATCH_DIR):
    """The patch files, in the order they are applied."""
    return sorted(
        os.path.join(directory, name) for name in os.listdir(directory) if name.endswith(".patch")
    )
