#!/usr/bin/env python3
"""Verify every `// spec: <ID>` code anchor resolves to a live FEATURES.md row.

A dangling anchor means the catalog and the code disagree: either the feature
was retired (drop the anchor) or it was never catalogued (add the row). This
is the gate that kept the chatmail->QXP merge from orphaning anchored
features.

Usage:
    spec-coverage.py                 # check: scan the default repos for dangling
    spec-coverage.py core tui        # check only these
    spec-coverage.py --matrix        # per-platform implementation matrix
    spec-coverage.py --matrix ios    # matrix for chosen platforms

check mode exits 1 if any anchor points at an ID absent from FEATURES.md.
matrix mode derives per-platform progress from anchors (✓ = implemented) —
the living replacement for the old hand-maintained status docs / roadmaps.
"""

import re
import sys
from pathlib import Path

SPEC_DIR = Path(__file__).resolve().parent.parent
# FEATURES.md lives next to this script's parent after the flatten; fall back
# to the pre-flatten protocol/ location so the script works either way.
FEATURES = next(
    (p for p in (SPEC_DIR / "FEATURES.md", SPEC_DIR / "protocol" / "FEATURES.md") if p.exists()),
    None,
)

# Default scan set: the sibling repos that carry spec anchors.
DEFAULT_REPOS = ["core", "server", "tui", "desktop", "ios"]
# Matrix columns: who implements client-catalog features (the engine + the
# clients). `server` is excluded — it's the relay; its progress is tracked by
# plans/server.md S-milestones, not FEATURES IDs.
MATRIX_PLATFORMS = ["core", "tui", "desktop", "ios"]
CODE_GLOBS = ("*.rs", "*.ts", "*.svelte", "*.swift")
SKIP_DIRS = {"node_modules", "target", "dist", ".git", "libs"}

ID_RE = re.compile(r"\b[A-Z]+-[0-9][0-9.]*[0-9]\b|\b[A-Z]+-[0-9]\b")
ROW_RE = re.compile(r"^\|\s*([A-Z]+-[0-9][0-9.]*)\s", re.M)
ANCHOR_RE = re.compile(r"spec:\s*([A-Z0-9 ._-]+)")


def live_ids(features_path):
    return set(ROW_RE.findall(features_path.read_text()))


def anchors_in(path):
    """Yield (lineno, id) for every spec-anchor ID in a file."""
    for n, line in enumerate(path.read_text(errors="replace").splitlines(), 1):
        m = ANCHOR_RE.search(line)
        if not m:
            continue
        for tok in m.group(1).split():
            if ID_RE.fullmatch(tok):
                yield n, tok


def scan(root):
    for glob in CODE_GLOBS:
        for path in root.rglob(glob):
            if SKIP_DIRS & set(path.parts):
                continue
            yield from ((path, n, i) for n, i in anchors_in(path))


def anchored_ids(root):
    """Set of FEATURES IDs anchored anywhere in a repo = its implemented set."""
    return {fid for _, _, fid in scan(root)} if root.exists() else set()


# Row with disposition + the domain header it sits under, in file order.
ROW_DISP_RE = re.compile(r"^\|\s*([A-Z]+-[0-9][0-9.]*)\b[^|]*\|[^|]*\|\s*([^|]*?)\s*\|")


def catalog_rows(features_path):
    """Yield (domain, id, disp) for every catalog row, in document order."""
    domain = "—"
    for line in features_path.read_text().splitlines():
        if line.startswith("## "):
            domain = line[3:].split("—")[0].strip()
        m = ROW_DISP_RE.match(line)
        if m:
            yield domain, m.group(1), (m.group(2) or "").strip()


def check(argv):
    valid = live_ids(FEATURES)
    repos = [Path(a) for a in argv] or [SPEC_DIR.parent / r for r in DEFAULT_REPOS]
    dangling = 0
    for repo in repos:
        if not repo.exists():
            continue
        for path, lineno, fid in scan(repo):
            if fid not in valid:
                rel = path.relative_to(SPEC_DIR.parent) if SPEC_DIR.parent in path.parents else path
                print(f"{rel}:{lineno}: dangling anchor {fid} (no FEATURES.md row)")
                dangling += 1
    if dangling:
        print(f"\n{dangling} dangling anchor(s) — add the row or drop the anchor.")
        return 1
    print(f"ok — every spec anchor resolves ({len(valid)} live feature IDs)")
    return 0


def matrix(argv):
    """Per-platform implementation matrix, derived from code anchors.

    A `// spec: <ID>` anchor in a platform's code means that feature is
    implemented there. Blank = not yet. Never stale — it reads the code.
    """
    plats = argv or MATRIX_PLATFORMS
    impl = {p: anchored_ids(SPEC_DIR.parent / p) for p in plats}
    rows = list(catalog_rows(FEATURES))

    idw = max((len(i) for _, i, _ in rows), default=8)
    pw = {p: max(len(p), 3) for p in plats}
    header = f"{'ID':<{idw}}  {'disp':<4}  " + "  ".join(f"{p:<{pw[p]}}" for p in plats)
    print(header)
    print("-" * len(header))

    domain = None
    totals = {p: 0 for p in plats}
    for dom, fid, disp in rows:
        if dom != domain:
            domain = dom
            print(f"\n# {domain}")
        cells = []
        for p in plats:
            hit = fid in impl[p]
            totals[p] += hit
            cells.append(f"{'✓' if hit else '·':<{pw[p]}}")
        print(f"{fid:<{idw}}  {disp:<4}  " + "  ".join(cells))

    total = len(rows)
    print("\n" + "-" * len(header))
    print(
        f"{'coverage':<{idw}}  {'':<4}  "
        + "  ".join(f"{f'{totals[p]}/{total}':<{pw[p]}}" for p in plats)
    )
    return 0


def main(argv):
    if FEATURES is None:
        print("FATAL: FEATURES.md not found", file=sys.stderr)
        return 2
    if "--matrix" in argv:
        return matrix([a for a in argv if a != "--matrix"])
    return check(argv)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
