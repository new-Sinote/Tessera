#!/usr/bin/env python3
"""Dev-time subsetting of the welcome fonts (Task 9).

Subsets the full SF Pro / SF Mono OTFs under docs/prototype/fonts/
(Latin only) to WOFF2 in prototype/tessera-browser/assets/fonts/.
The generated .woff2 files are committed; the full OTFs are not
shipped. This script is not a runtime dependency.

Source OTF provenance: the mockup font drop documented in
docs/prototype/tessera-welcome-redesign.html — SF Pro OTFs from
bradleyhodges/SFWindows ("SF Pro" folder) plus SF Mono OTFs for
keycaps. SF Pro is proprietary Apple type; subsetting reduces size,
not distribution rights — shipping the subsets needs an owner
decision (spec §Fonts).

Requires fonttools >= 4.40 and brotli (pip install "fonttools>=4.40"
brotli); uses `python -m fontTools.subset` (the pyftsubset CLI) with
--layout-features='kern,liga,tnum'. Outputs are generated to a temp
directory first and moved into place only on full success, so a
failure never leaves a mixed set of old/new files. Fails (exit 1)
when the Display/Text total reaches the 200 KB budget.
"""

from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
SOURCE_DIR = REPO / "docs" / "prototype" / "fonts"
OUTPUT_DIR = REPO / "prototype" / "tessera-browser" / "assets" / "fonts"

MIN_FONTTOOLS = (4, 40)
DISPLAY_TEXT_BUDGET_BYTES = 200 * 1024

# Latin (basic + Latin-1 supplement) plus the punctuation the
# welcome copy uses (curly quotes, dashes, ellipsis, bullet).
UNICODES = (
    "U+0020-007E,U+00A0-00FF,U+2010-2014,U+2018-201D,U+2022,"
    "U+2026,U+20AC,U+2122"
)

FONTS = [
    "SF-Pro-Display-Regular",
    "SF-Pro-Display-Medium",
    "SF-Pro-Text-Regular",
    "SF-Pro-Text-Medium",
    "SF-Mono-Regular",
    "SF-Mono-Medium",
]


def check_toolchain() -> int:
    try:
        from fontTools import version as fonttools_version
    except ImportError:
        print("fonttools missing: pip install \"fonttools>=4.40\" brotli", file=sys.stderr)
        return 1
    parts = tuple(int(p) for p in fonttools_version.split(".")[:2] if p.isdigit())
    if parts < MIN_FONTTOOLS:
        have = ".".join(str(p) for p in parts)
        print(f"fonttools {have} < required {'.'.join(str(p) for p in MIN_FONTTOOLS)}", file=sys.stderr)
        return 1
    try:
        import brotli  # noqa: F401
    except ImportError:
        print("brotli missing: pip install brotli", file=sys.stderr)
        return 1
    print(f"fontTools {fonttools_version} OK")
    return 0


def main() -> int:
    code = check_toolchain()
    if code != 0:
        return code
    for name in FONTS:
        source = SOURCE_DIR / f"{name}.otf"
        if not source.is_file():
            print(f"missing source font: {source}", file=sys.stderr)
            return 1
    OUTPUT_DIR.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="tessera-fonts-") as tmp:
        tmp_dir = Path(tmp)
        sizes: dict[str, int] = {}
        for name in FONTS:
            source = SOURCE_DIR / f"{name}.otf"
            staged = tmp_dir / f"{name}.woff2"
            cmd = [
                sys.executable,
                "-m",
                "fontTools.subset",
                str(source),
                f"--output-file={staged}",
                "--flavor=woff2",
                f"--unicodes={UNICODES}",
                "--layout-features=kern,liga,tnum",
                "--no-hinting",
                "--desubroutinize",
            ]
            subprocess.run(cmd, check=True)
            sizes[name] = staged.stat().st_size
            print(f"{staged.name}: {sizes[name]} bytes")
        display_text_total = sum(
            size for name, size in sizes.items() if name.startswith("SF-Pro-")
        )
        total = sum(sizes.values())
        print(f"total: {total} bytes")
        print(f"Display/Text: {display_text_total} bytes (budget < {DISPLAY_TEXT_BUDGET_BYTES})")
        if display_text_total >= DISPLAY_TEXT_BUDGET_BYTES:
            print("Display/Text subsets at/over the 200 KB budget; not moving outputs", file=sys.stderr)
            return 1
        for name in FONTS:
            (tmp_dir / f"{name}.woff2").replace(OUTPUT_DIR / f"{name}.woff2")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
