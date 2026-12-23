#!/usr/bin/env python3
"""Dev-time subsetting of the welcome fonts (Task 9).

Subsets the full SF Pro / SF Mono OTFs under docs/prototype/fonts/
(Latin only) to WOFF2 in prototype/tessera-browser/assets/fonts/.
The generated .woff2 files are committed; the full OTFs are not
shipped. This script is not a runtime dependency.

Requires fonttools + brotli (pip install fonttools brotli); uses
`python -m fontTools.subset` (the pyftsubset CLI) with
--layout-features='kern,liga,tnum'.
"""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
SOURCE_DIR = REPO / "docs" / "prototype" / "fonts"
OUTPUT_DIR = REPO / "prototype" / "tessera-browser" / "assets" / "fonts"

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


def main() -> int:
    OUTPUT_DIR.mkdir(parents=True, exist_ok=True)
    total = 0
    display_text_total = 0
    for name in FONTS:
        source = SOURCE_DIR / f"{name}.otf"
        output = OUTPUT_DIR / f"{name}.woff2"
        if not source.is_file():
            print(f"missing source font: {source}", file=sys.stderr)
            return 1
        cmd = [
            sys.executable,
            "-m",
            "fontTools.subset",
            str(source),
            f"--output-file={output}",
            "--flavor=woff2",
            f"--unicodes={UNICODES}",
            "--layout-features=kern,liga,tnum",
            "--no-hinting",
            "--desubroutinize",
        ]
        subprocess.run(cmd, check=True)
        size = output.stat().st_size
        total += size
        if name.startswith("SF-Pro-"):
            display_text_total += size
        print(f"{output.name}: {size} bytes")
    print(f"total: {total} bytes")
    print(f"Display/Text: {display_text_total} bytes (target < 204800)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
